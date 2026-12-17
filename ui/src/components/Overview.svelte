<script lang="ts">
  import { ago, isLow, shortDate, signed, size } from "../lib/format";
  import { reveal } from "../lib/api";
  import type { Tile } from "../lib/treemap";
  import type { Category, Report } from "../lib/types";
  import Sparkline from "./Sparkline.svelte";
  import Treemap, { colors } from "./Treemap.svelte";

  let { report, onapp, oncleanup }: { report: Report; onapp: (id: string) => void; oncleanup: () => void } = $props();

  let hovered = $state.raw<Tile | null>(null);
  let error = $state("");

  const of = (c: Category) => report.items.filter((i) => i.category === c);
  const sum = (c: Category) => of(c).reduce((t, i) => t + i.bytes, 0);
  const removable = $derived(sum("removable"));
  const review = $derived(sum("review"));
  const legend = $derived(
    (["windows", "games", "apps", "files", "review", "removable"] as const).map((c) => ({ c, bytes: sum(c) })).filter((l) => l.bytes > 0),
  );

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
    error = "";
    if (t.id.startsWith("app:")) onapp(t.id.slice(4));
    else if (t.id.startsWith("cache:")) oncleanup();
    else reveal("item", t.id).catch((e) => (error = String(e)));
  }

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
    {#if error}<p class="problem" role="alert">{error}</p>{/if}
    <Treemap {report} bind:hovered onopen={open} />
    <ul class="legend num">
      {#each legend as l (l.c)}
        <li><span style:background={colors[l.c].bg}></span>{colors[l.c].name} <b>{size(l.bytes)}</b></li>
      {/each}
      <li><span class="outline"></span>Libre <b>{size(report.free)}</b></li>
    </ul>
  </main>
  <aside>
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
  </aside>
</div>

<style>
  .head { display: flex; align-items: flex-end; justify-content: space-between; gap: 24px; margin-bottom: 16px; }
  .disk { font-size: 14px; line-height: 20px; font-weight: 600; }
  .free { margin-top: 4px; font-size: 16px; white-space: nowrap; }
  .free .hero { margin-right: 6px; }
  .low { color: var(--alert); }
  .readout { text-align: right; min-height: 20px; max-width: 60%; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .problem { margin-bottom: 8px; color: var(--alert); }
  .legend { display: flex; flex-wrap: wrap; gap: 4px 24px; margin-top: 14px; list-style: none; }
  .legend li { display: flex; align-items: center; gap: 8px; }
  .legend span, .dot { width: 10px; height: 10px; border-radius: 2px; flex: none; }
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
