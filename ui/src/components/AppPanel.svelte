<script lang="ts">
  import { reveal } from "../lib/api";
  import { date, size } from "../lib/format";
  import type { AppInfo, Report } from "../lib/types";
  import Contents from "./Contents.svelte";

  let { app, report, onuninstall }: { app: AppInfo; report: Report; onuninstall: (app: AppInfo) => void } = $props();

  let failed = $state("");
  // Dossiers de données rangés ailleurs, comme AppData.
  const data = $derived(report.items.filter((i) => i.app === app.id && i.id.startsWith("sous:")));

  const source = (a: AppInfo) =>
    ({
      running: "Ouverte pendant l’analyse.",
      steam: "Date donnée par Steam.",
      windows: "Date donnée par l’historique de Windows.",
      unknown: "Windows n’a gardé aucune trace de lancement. Cela ne veut pas dire que l’application est inutilisée.",
    })[a.useFrom];

  async function open() {
    failed = "";
    try {
      await reveal("app", app.id);
    } catch (e) {
      failed = String(e);
    }
  }
</script>

<h2>{app.name}</h2>
<p class="hero total">{size(app.bytes + (app.data ?? 0))}</p>
<div class="row"><span>Type</span><span>{app.kind === "game" ? "Jeu" : "Logiciel"}</span></div>
{#if app.publisher}<div class="row"><span>Éditeur</span><span class="value">{app.publisher}</span></div>{/if}
<div class="row"><span>Dernière utilisation</span><span class="num">{app.lastUsed === null ? "Inconnue" : date(app.lastUsed)}</span></div>
<p class="muted note">{source(app)}</p>
{#if app.sizeFrom === "declared"}<p class="muted note">Taille annoncée par l’installateur : le dossier n’a pas été trouvé.</p>{/if}
{#if data.length}
  <h2 class="place">Où va cette place</h2>
  <div class="row"><span class="value left">L’application</span><span class="num">{size(app.bytes)}</span></div>
  {#each data as d (d.id)}<div class="row"><span class="value left">{d.detail}</span><span class="num">{size(d.bytes)}</span></div>{/each}
{/if}
{#if app.location && app.sizeFrom === "measured"}<Contents kind="app" id={app.id} />{/if}
{#if app.location}
  <h2 class="place">Emplacement</h2>
  <p class="select-text">{#each app.location.split("\\") as part, i (i)}{#if i}\<wbr />{/if}{part}{/each}</p>
{/if}
<div class="end">
  {#if failed}<p role="alert" class="failed">{failed}</p>{/if}
  {#if app.location}<button class="btn" onclick={open}>Ouvrir l’emplacement</button>{/if}
  {#if app.way && app.way !== "none"}
    <button class="btn primary" onclick={() => onuninstall(app)}>Désinstaller</button>
  {:else}
    <p class="muted small">{#if !app.way}Relancez l’analyse pour pouvoir désinstaller depuis GoAway.{:else}Windows ne connaît pas de programme de désinstallation pour cette application.{/if}</p>
  {/if}
</div>

<style>
  .total { margin: 4px 0 16px; }
  .value { text-align: right; overflow-wrap: anywhere; }
  .left { text-align: left; }
  .note { margin-top: 8px; }
  .place { margin: 24px 0 4px; }
  .failed { color: var(--alert); }
</style>
