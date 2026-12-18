<script lang="ts" module>
  export type Tab = "overview" | "apps" | "cleanup";
</script>

<script lang="ts">
  import { windowAction } from "../lib/api";
  import { date, time } from "../lib/format";
  import type { Drive, Report } from "../lib/types";

  interface Props {
    tab: Tab;
    drive: string;
    drives: Drive[];
    report: Report | null;
    busy: boolean;
    onanalyse: () => void;
  }
  let { tab = $bindable(), drive = $bindable(), drives, report, busy, onanalyse }: Props = $props();

  const tabs: [Tab, string][] = [["overview", "Vue d’ensemble"], ["apps", "Applications"], ["cleanup", "Nettoyage"]];
</script>

<header data-tauri-drag-region>
  <span class="brand" data-tauri-drag-region>
    <svg width="22" height="20" viewBox="0 0 22 20" aria-hidden="true">
      <rect y="4" width="8" height="16" rx="1.5" fill="var(--ink)" />
      <rect x="9.5" y="13" width="7" height="7" rx="1.5" fill="#8a979e" />
      <rect x="14.5" width="7.5" height="7.5" rx="1.5" fill="var(--accent)" />
    </svg>
    <span data-tauri-drag-region>GoAway <span class="version num">{__VERSION__}</span></span>
  </span>
  <nav aria-label="Navigation">
    {#each tabs as [id, label] (id)}
      <button class="tab" aria-current={tab === id ? "page" : undefined} disabled={!report || busy} onclick={() => (tab = id)}>{label}</button>
    {/each}
  </nav>
  <span class="right" data-tauri-drag-region>
    {#if drives.length > 1}
      <select bind:value={drive} disabled={busy} aria-label="Disque à analyser">
        {#each drives as d (d.path)}<option value={d.path}>Disque {d.path.slice(0, 2)}</option>{/each}
      </select>
    {/if}
    {#if report && !busy}
      <span class="muted" data-tauri-drag-region>Analysé le {date(report.at)} à {time(report.at)}</span>
      <button class="link" onclick={onanalyse}>Relancer</button>
    {/if}
  </span>
  <span class="window">
    <button aria-label="Réduire" onclick={() => windowAction("minimize")}><svg viewBox="0 0 10 10"><path d="M.5 5h9" /></svg></button>
    <button aria-label="Agrandir" onclick={() => windowAction("toggleMaximize")}><svg viewBox="0 0 10 10"><rect x="1" y="1" width="8" height="8" rx="1" /></svg></button>
    <button aria-label="Fermer" class="close" onclick={() => windowAction("close")}><svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1l-8 8" /></svg></button>
  </span>
</header>

<style>
  header { display: flex; align-items: center; gap: 32px; height: 56px; flex: none; padding: 0 12px 0 32px; border-bottom: 1px solid var(--line); }
  .brand { display: flex; align-items: center; gap: 10px; font-weight: 600; }
  .version { font-size: 12px; font-weight: 400; color: var(--muted); }
  .brand svg { pointer-events: none; }
  nav { display: flex; gap: 24px; align-self: stretch; }
  @media (max-width: 1080px) {
    header { gap: 20px; }
    nav { gap: 18px; }
    .version { display: none; }
  }
  .tab { border: 0; border-bottom: 2px solid transparent; padding: 2px 0 0; background: none; font-weight: 500; color: var(--muted); }
  .tab[aria-current] { color: var(--ink); border-color: var(--ink); }
  .tab:hover:not(:disabled) { color: var(--ink); }
  .tab:disabled { cursor: default; opacity: 0.6; }
  .right { flex: 1; display: flex; align-items: center; justify-content: flex-end; gap: 16px; align-self: stretch; font-size: 13px; white-space: nowrap; min-width: 0; }
  select { height: 32px; padding: 0 8px; border: 1px solid var(--rule); border-radius: 6px; background: #fff; }
  .window { display: flex; gap: 2px; }
  .window button { width: 32px; height: 32px; display: grid; place-items: center; border: 0; border-radius: 6px; background: none; color: var(--muted); }
  .window button:hover { background: #e6eaeb; }
  .window .close:hover { background: #c42b1c; color: #fff; }
  .window svg { width: 10px; height: 10px; fill: none; stroke: currentColor; stroke-width: 1.2; stroke-linecap: round; }
</style>
