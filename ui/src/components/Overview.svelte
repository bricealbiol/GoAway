<script lang="ts" module>
  import type { Category } from "../lib/types";

  /** Catégories masquées. Gardé d'un onglet à l'autre. */
  const hidden = $state<Partial<Record<Category | "free", boolean>>>({});
</script>

<script lang="ts">
  import { ago, isLow, shortDate, signed, size } from "../lib/format";
  import type { Tile } from "../lib/treemap";
  import type { AppInfo, Item, Report } from "../lib/types";
  import AppPanel from "./AppPanel.svelte";
  import FolderPanel from "./FolderPanel.svelte";
  import Sparkline from "./Sparkline.svelte";
  import Treemap, { colors } from "./Treemap.svelte";

  interface Props {
    report: Report;
    onapp: (id: string) => void;
    oncleanup: () => void;
    onuninstall: (app: AppInfo) => void;
    ondiscard: (item: Item) => void;
  }
  let { report, onapp, oncleanup, onuninstall, ondiscard }: Props = $props();

  let hovered = $state.raw<Tile | null>(null);
  /** Bloc ouvert dans le panneau de droite, et la liste d'où l'on vient. */
  let picked = $state("");
  let group = $state.raw<{ title: string; ids: string[] } | null>(null);

  const of = (c: Category) => report.items.filter((i) => i.category === c);
  const sum = (c: Category) => of(c).reduce((t, i) => t + i.bytes, 0);
  const removable = $derived(sum("removable"));
  const review = $derived(sum("review"));
  const legend = $derived(
    (["windows", "games", "apps", "files", "review", "removable", "free"] as const).map((c) => ({ c, bytes: c === "free" ? report.free : sum(c) })).filter((l) => l.bytes > 0),
  );
  const shown = $derived(legend.filter((l) => !hidden[l.c]));
  const filtered = $derived(shown.length < legend.length);
  const items = $derived(report.items.filter((i) => !hidden[i.category]));

  function only(c: Category | "free") {
    const alone = shown.length === 1 && shown[0]?.c === c;
    for (const l of legend) hidden[l.c] = !alone && l.c !== c;
  }

  const percent = (b: number) => {
    const p = (b / report.total) * 100;
    return p < 1 ? "moins de 1 %" : `${Math.round(p)} %`;
  };
  const readout = $derived.by(() => {
    if (!hovered) return review + removable > 0 ? `${size(removable + review)} récupérables, dont ${size(removable)} sans risque` : "Rien à récupérer sur ce disque";
    const names = hovered.merged.slice(0, 4).map((i) => i.label).join(", ") + (hovered.merged.length > 4 ? "…" : "");
    const what = hovered.merged.length ? names : hovered.label;
    const weight = `${size(hovered.bytes)}, ${percent(hovered.bytes)} du disque`;
    // Un nom de dossier seul ne dit pas d'où il vient.
    return hovered.id.startsWith("sous:") ? `${hovered.detail} : ${weight}` : `${what} : ${weight}`;
  });

  function open(t: Tile) {
    if (t.merged.length) {
      picked = "";
      group = { title: `${t.merged.length} autres`, ids: t.merged.map((i) => i.id) };
    } else {
      group = null;
      pick(t.id);
    }
  }
  function pick(id: string) {
    if (id.startsWith("cache:")) oncleanup();
    else picked = id;
  }
  function back() {
    if (picked) picked = "";
    else group = null;
    if (!group) picked = "";
  }

  const item = $derived(report.items.find((i) => i.id === picked));
  const app = $derived(picked.startsWith("app:") ? report.apps.find((a) => `app:${a.id}` === picked) : undefined);
  const members = $derived(group ? report.items.filter((i) => group!.ids.includes(i.id)).sort((a, b) => b.bytes - a.bytes) : []);

  const toReview = $derived(
    of("review").map((i) => {
      const app = report.apps.find((a) => `app:${a.id}` === i.id);
      return { ...i, app, note: app?.lastUsed ? `Pas utilisé depuis ${ago(app.lastUsed, report.at)}` : i.detail };
    }),
  );
</script>

<div class="screen">
  <main>
    <div class="head">
      <div>
        <h1 class="disk">Disque {report.drive}</h1>
        <p class="free"><span class="hero" class:low={isLow(report.free, report.total)}>{size(report.free)}</span> libres sur {size(report.total)}</p>
      </div>
      <span class="readout muted num" title={hovered?.detail}>{readout}</span>
    </div>
    {#if shown.length}
      <Treemap {items} free={hidden.free ? 0 : report.free} bind:hovered onopen={open} />
    {:else}
      <p class="muted nothing">Tout est masqué. Cochez une catégorie ci-dessous pour la voir.</p>
    {/if}
    <ul class="legend num" aria-label="Catégories affichées">
      {#each legend as l (l.c)}
        {@const c = colors[l.c]}
        <li class:off={hidden[l.c]}>
          <input type="checkbox" aria-label="Afficher {c.name}" checked={!hidden[l.c]} onchange={(e) => (hidden[l.c] = !e.currentTarget.checked)} style:--color={c.bg} style:--tick={c.fg} class:outline={l.c === "free"} />
          <button title={shown.length === 1 && shown[0]?.c === l.c ? "Tout afficher" : `Ne voir que : ${c.name}`} onclick={() => only(l.c)}>{c.name}</button>
          <b>{size(l.bytes)}</b>
        </li>
      {/each}
      {#if filtered}<li><button class="link" onclick={() => legend.forEach((l) => (hidden[l.c] = false))}>Tout afficher</button></li>{/if}
    </ul>
  </main>
  <aside>
    {#if item || app || group}
      <button class="link back" onclick={back}>{picked && group ? `Retour aux ${group.title}` : "Retour au résumé"}</button>
    {/if}
    {#if app}
      <AppPanel {app} {report} {onuninstall} />
    {:else if item}
      <FolderPanel {item} {report} onapp={(id) => (picked = `app:${id}`)} {ondiscard} />
    {:else if group}
      <h2 class="members">{group.title}</h2>
      {#each members as i (i.id)}<div class="row"><button class="pick" title={i.detail} onclick={() => pick(i.id)}>{i.label}</button><span class="num">{size(i.bytes)}</span></div>{/each}
    {:else}
    <h2>Récupérable sans risque</h2>
    <p class="hero total">{size(removable)}</p>
    {#each report.caches.filter((c) => c.safe && c.removable > 0).sort((a, b) => b.removable - a.removable).slice(0, 4) as c (c.id)}
      <div class="row"><span>{c.name}</span><span class="num">{size(c.removable)}</span></div>
    {/each}
    <button class="btn primary detail" onclick={oncleanup}>Voir le détail</button>

    {#if toReview.length}
      <h2 class="next">À examiner</h2>
      {#each toReview.slice(0, 3) as i (i.id)}
        <div class="row tall">
          <span>{i.label}{#if i.note}<span class="small">{i.note}</span>{/if}</span>
          {#if i.app}<button class="link num" onclick={() => onapp(i.app!.id)}>{size(i.bytes)}</button>{:else}<button class="link num" onclick={oncleanup}>{size(i.bytes)}</button>{/if}
        </div>
      {/each}
    {/if}

    <h2 class="next between">
      {#if report.trend.since !== null}Depuis le {shortDate(report.trend.since)}<span class="num">{signed(report.trend.freeDelta)} libres</span>{:else}Ce qui grossit{/if}
    </h2>
    {#if report.trend.since !== null}
      <Sparkline points={report.trend.points} since={report.trend.since} />
      {#each report.trend.changes.slice(0, 4) as c (c.id)}
        <div class="change"><span class="dot" style:background={colors[c.category].bg}></span><span>{c.label}</span><span class="num">{signed(c.delta)}</span></div>
      {:else}
        <p class="muted">Rien n’a grossi de façon notable.</p>
      {/each}
    {:else}
      <p class="muted">C’est la première analyse. À la prochaine, GoAway dira ce qui a pris de la place entre les deux.</p>
    {/if}
    {/if}
  </aside>
</div>

<style>
  .head { display: flex; align-items: flex-end; justify-content: space-between; gap: 24px; margin-bottom: 16px; }
  .disk { font-size: 14px; line-height: 20px; font-weight: 600; }
  .free { margin-top: 4px; font-size: 16px; white-space: nowrap; }
  .free .hero { margin-right: 6px; }
  .low { color: var(--alert); }
  .readout { text-align: right; min-height: 20px; max-width: 60%; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .nothing { flex: 1; display: grid; place-items: center; min-height: 360px; border: 1px solid var(--line); border-radius: 3px; }
  .back { align-self: flex-start; margin-bottom: 12px; padding-top: 0; }
  .members { margin-bottom: 8px; }
  .pick { flex: 1; min-width: 0; padding: 8px 0; border: 0; background: none; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pick:hover { color: var(--accent); text-decoration: underline; text-underline-offset: 2px; }
  .legend { display: flex; flex-wrap: wrap; gap: 4px 24px; margin-top: 14px; list-style: none; }
  .legend li { display: flex; align-items: center; gap: 8px; min-height: 24px; }
  .legend input { appearance: none; width: 16px; height: 16px; margin: 0; flex: none; border-radius: 3px; background: var(--color); cursor: pointer; display: grid; place-items: center; }
  .legend input:checked::after { content: ""; width: 4px; height: 8px; margin-top: -2px; border: solid var(--tick); border-width: 0 2px 2px 0; transform: rotate(45deg); }
  .legend input:not(:checked) { background: #fff; box-shadow: inset 0 0 0 1.5px #8a979e; }
  .legend li > button:not(.link) { padding: 2px 0; border: 0; background: none; }
  .legend li > button:not(.link):hover { text-decoration: underline; text-underline-offset: 2px; }
  .off, .off b { color: var(--muted); }
  .dot { width: 10px; height: 10px; border-radius: 2px; flex: none; }
  .legend b { font-weight: 400; color: var(--muted); }
  .outline { box-shadow: inset 0 0 0 1px #8a979e; }
  .total { margin: 4px 0 12px; }
  .detail { margin-top: 4px; }
  .next { margin-top: 28px; padding-bottom: 8px; }
  .between { display: flex; justify-content: space-between; gap: 12px; }
  .between span { font-weight: 400; }
  .tall { min-height: 50px; }
  .change { display: flex; align-items: center; gap: 10px; min-height: 28px; }
  .change span:nth-child(2) { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
