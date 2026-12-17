<script lang="ts">
  import { date, size } from "../lib/format";

  let { points, since }: { points: { at: number; free: number }[]; since: number | null } = $props();

  const W = 272;
  const H = 56;
  const first = $derived(points[0]!);
  const last = $derived(points[points.length - 1]!);
  const top = $derived(Math.max(...points.map((p) => p.free)) || 1);
  const x = $derived((at: number) => 5 + ((at - first.at) / Math.max(1, last.at - first.at)) * (W - 10));
  const y = $derived((free: number) => H - 4 - (free / top) * (H - 12));
</script>

<svg viewBox="0 0 {W} {H}" role="img" aria-label="Espace libre : {size(first.free)} le {date(first.at)}, {size(last.free)} le {date(last.at)}">
  <line x1="5" x2={W - 5} y1={H - 4} y2={H - 4} />
  {#if since !== null && since > first.at}<line x1={x(since)} x2={x(since)} y1="6" y2={H - 4} />{/if}
  <polyline points={points.map((p) => `${x(p.at).toFixed(1)},${y(p.free).toFixed(1)}`).join(" ")} />
  <circle cx={x(last.at)} cy={y(last.free)} r="4.5" />
</svg>

<style>
  svg { display: block; width: 100%; margin: 8px 0; overflow: visible; }
  line { stroke: var(--rule); }
  polyline { fill: none; stroke: var(--muted); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
  circle { fill: var(--ink); stroke: var(--panel); stroke-width: 2; }
</style>
