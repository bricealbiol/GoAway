<script lang="ts" module>
  import type { Category } from "../lib/types";

  export const colors: Record<Category | "free", { bg: string; fg: string; name: string }> = {
    windows: { bg: "var(--windows)", fg: "#fff", name: "Windows" },
    games: { bg: "var(--games)", fg: "#fff", name: "Jeux" },
    apps: { bg: "var(--apps)", fg: "var(--ink)", name: "Applications" },
    files: { bg: "var(--files)", fg: "var(--ink)", name: "Fichiers" },
    review: { bg: "var(--accent-pale)", fg: "var(--ink)", name: "À examiner" },
    removable: { bg: "var(--accent)", fg: "#fff", name: "Récupérable" },
    free: { bg: "#fff", fg: "var(--ink)", name: "Libre" },
  };
</script>

<script lang="ts">
  import { size } from "../lib/format";
  import { layout, ONE_LINE, TWO_LINES, type Tile } from "../lib/treemap";
  import type { Report } from "../lib/types";

  interface Props {
    report: Report;
    hovered: Tile | null;
    onopen: (tile: Tile) => void;
  }
  let { report, hovered = $bindable(), onopen }: Props = $props();

  let width = $state(0);
  let height = $state(0);
  const tiles = $derived(layout(report.items, report.free, width, height));
  const opens = (t: Tile) => t.id.startsWith("app:") || t.id.startsWith("cache:") || Boolean(t.location);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="map" bind:clientWidth={width} bind:clientHeight={height} onmouseleave={() => (hovered = null)}>
  {#each tiles as t (t.id)}
    {@const c = colors[t.category]}
    {@const wide = t.w >= 58 && t.h >= ONE_LINE}
    {@const tall = t.h >= TWO_LINES + 2}
    <button
      class:free={t.category === "free"}
      class:opens={opens(t)}
      style:left="{t.x}px"
      style:top="{t.y}px"
      style:width="{t.w}px"
      style:height="{t.h}px"
      aria-label="{t.label}, {c.name}, {size(t.bytes)}"
      onmouseenter={() => (hovered = t)}
      onfocus={() => (hovered = t)}
      onblur={() => (hovered = null)}
      onclick={() => opens(t) && onopen(t)}
    >
      <span class="fill" style:background={c.bg} style:color={c.fg} style:padding={wide ? `${tall ? Math.min(7, (t.h - 38) / 2) : Math.max(0, (t.h - 20) / 2)}px 10px` : "0"}>
        {#if wide}
          {#if tall}
            <span class="name">{t.short}</span><span class="num">{size(t.bytes)}</span>
          {:else}
            <span class="name">{t.short}, {size(t.bytes)}</span>
          {/if}
        {/if}
      </span>
    </button>
  {/each}
</div>

<style>
  .map { position: relative; flex: 1; min-height: 360px; margin: 0 -1px; overflow: hidden; }
  button { position: absolute; padding: 1px; overflow: hidden; border: 0; background: none; text-align: left; cursor: default; }
  .opens { cursor: pointer; }
  button:focus-visible { z-index: 1; outline-offset: -2px; border-radius: 4px; }
  .fill { display: block; width: 100%; height: 100%; border-radius: 3px; overflow: hidden; line-height: 18px; }
  .free .fill { box-shadow: inset 0 0 0 1px #8a979e; }
  .name { display: block; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  @media (hover: hover) and (pointer: fine) { button:hover .fill { filter: brightness(1.08); } .free:hover .fill { filter: none; } }
</style>
