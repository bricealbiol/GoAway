<script lang="ts" module>
  import type { Category } from "../lib/types";

  /** Catégories masquées. Gardé d'un onglet à l'autre. */
  const hidden = $state<Partial<Record<Category | "free", boolean>>>({});
</script>

<script lang="ts">
  import { ago, isLow, sameDay, shortDate, signed, size, time } from "../lib/format";
  import { block, blocks, leaves, type Block, type Tile } from "../lib/treemap";
  import type { AppInfo, Item, Report } from "../lib/types";
  import AppPanel from "./AppPanel.svelte";
  import FolderPanel from "./FolderPanel.svelte";
  import Sparkline from "./Sparkline.svelte";
  import Treemap, { colors } from "./Treemap.svelte";

  interface Props {
    report: Report;
    onapp: (id: string) => void;
    oncleanup: () => void;
    onwindows: () => void;
    onuninstall: (app: AppInfo) => void;
    ondiscard: (item: Item) => void;
  }
  let { report, onapp, oncleanup, onwindows, onuninstall, ondiscard }: Props = $props();

  let hovered = $state.raw<Tile | null>(null);
  /** Élément ouvert dans le panneau de droite. */
  let picked = $state("");
  /** Listes traversées pour y arriver : « 40 autres », puis « Nacre ». `flat` : déjà une marque. */
  let trail = $state.raw<{ title: string; ids: string[]; flat: boolean }[]>([]);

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
    const weight = `${size(hovered.bytes)}, ${percent(hovered.bytes)} du disque`;
    if (isBrand(hovered)) return `${hovered.label}, ${hovered.merged.length} éléments : ${weight}`;
    const names = hovered.merged.slice(0, 4).map((i) => i.short).join(", ") + (hovered.merged.length > 4 ? "…" : "");
    // Un nom de dossier seul ne dit pas d'où il vient.
    return `${names || (hovered.id.startsWith("sous:") ? hovered.detail : hovered.label)} : ${weight}`;
  });

  const isBrand = (b: Block) => b.id.startsWith("groupe:");
  function open(b: Block) {
    if (b.merged.length) trail = [...trail, { title: b.label, ids: leaves(b), flat: isBrand(b) }];
    else if (b.id.startsWith("cache:")) oncleanup();
    else picked = b.id;
  }
  /** Depuis la carte, on repart du début. */
  function start(b: Block) {
    trail = [];
    picked = "";
    open(b);
  }
  function back() {
    if (picked) picked = "";
    else trail = trail.slice(0, -1);
  }

  const item = $derived(report.items.find((i) => i.id === picked));
  const app = $derived(picked.startsWith("app:") ? report.apps.find((a) => `app:${a.id}` === picked) : undefined);
  const level = $derived(trail.at(-1));
  const members = $derived.by(() => {
    if (!level) return [];
    const of = report.items.filter((i) => level.ids.includes(i.id));
    return level.flat ? of.map(block).sort((a, b) => b.bytes - a.bytes) : blocks(of);
  });
  /** Où mène le bouton de retour. */
  const before = $derived(picked ? level?.title : trail.at(-2)?.title);

  const toReview = $derived(
    blocks(of("review")).map((b) => {
      const app = report.apps.find((a) => `app:${a.id}` === b.id);
      const note = b.merged.length ? `${b.merged.length} dossiers` : app?.lastUsed ? `Pas utilisé depuis ${ago(app.lastUsed, report.at)}` : b.detail;
      return { b, app, note };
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
      <Treemap {items} free={hidden.free ? 0 : report.free} bind:hovered onopen={start} />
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
    {#if item || app || level}
      <button class="link back" onclick={back}>{before ? `Retour à « ${before} »` : "Retour au résumé"}</button>
    {/if}
    {#if app}
      <AppPanel {app} {report} {onuninstall} />
    {:else if item}
      <FolderPanel {item} {report} onapp={(id) => (picked = `app:${id}`)} {ondiscard} {onwindows} />
    {:else if level}
      <h2>{level.title}</h2>
      <p class="hero total">{size(members.reduce((t, m) => t + m.bytes, 0))}</p>
      {#if members.some((m) => report.items.find((i) => i.id === m.id)?.orphan)}
        <p class="muted">GoAway n’a trouvé aucun programme qui se sert de ces dossiers, et rien n’y a changé depuis un mois. Ouvrez-les un par un avant de les jeter.</p>
      {/if}
      {#each members as m (m.id)}
        <div class="row tall">
          <button class="pick" title={m.detail} onclick={() => open(m)}>{m.label}{#if m.merged.length}<span class="small">{m.merged.length} éléments</span>{:else if level.flat}<span class="small">{m.detail ?? "Application"}</span>{/if}</button>
          <span class="num">{size(m.bytes)}</span>
        </div>
      {:else}
        <p class="muted">Il n’y a plus rien ici.</p>
      {/each}
    {:else}
    <h2>Récupérable sans risque</h2>
    <p class="hero total">{size(removable)}</p>
    {#each report.caches.filter((c) => c.safe && c.removable > 0).sort((a, b) => b.removable - a.removable).slice(0, 4) as c (c.id)}
      <div class="row"><span>{c.name}</span><span class="num">{size(c.removable)}</span></div>
    {/each}
    <button class="btn primary detail" onclick={oncleanup}>Voir le détail</button>

    {#if toReview.length}
      <h2 class="next">À examiner</h2>
      {#each toReview.slice(0, 3) as { b, app, note } (b.id)}
        <div class="row tall">
          <span>{b.label}{#if note}<span class="small">{note}</span>{/if}</span>
          <button class="link num" onclick={() => (app ? onapp(app.id) : open(b))}>{size(b.bytes)}</button>
        </div>
      {/each}
    {/if}

    <h2 class="next between">
      {#if report.trend.since !== null}Depuis {sameDay(report.trend.since, report.at) ? time(report.trend.since) : `le ${shortDate(report.trend.since)}`}<span class="num">{signed(report.trend.freeDelta)} libres</span>{:else}Ce qui grossit{/if}
    </h2>
    {#if report.trend.since !== null}
      <Sparkline points={report.trend.points} since={report.trend.since} />
      {#each report.trend.changes.slice(0, 4) as c (c.id)}
        <div class="change"><span class="dot" style:background={colors[c.category].bg}></span><span>{c.label}</span><span class="num">{signed(c.delta)}</span></div>
      {:else}
        <p class="muted">{report.trend.detailed === false ? "GoAway découpe maintenant le disque plus finement. Il dira ce qui a grossi dès la prochaine analyse." : "Rien n’a grossi de façon notable."}</p>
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
  .pick { flex: 1; min-width: 0; padding: 4px 0; border: 0; background: none; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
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
