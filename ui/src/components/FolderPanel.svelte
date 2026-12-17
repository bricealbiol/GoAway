<script lang="ts">
  import { reveal } from "../lib/api";
  import { size } from "../lib/format";
  import type { Item, Report } from "../lib/types";

  interface Props {
    item: Item;
    report: Report;
    onapp: (id: string) => void;
    ondiscard: (item: Item) => void;
  }
  let { item, report, onapp, ondiscard }: Props = $props();

  let failed = $state("");
  const app = $derived(report.apps.find((a) => a.id === item.app));

  async function open() {
    failed = "";
    try {
      await reveal("item", item.id);
    } catch (e) {
      failed = String(e);
    }
  }
</script>

<h2>{item.label}</h2>
<p class="hero total">{size(item.bytes)}</p>
{#if item.detail && !item.id.startsWith("sous:")}<p class="muted">{item.detail}.</p>{/if}
{#if app}
  <p>Ce dossier appartient sans doute à {app.name}. Désinstaller l’application permet de le supprimer aussi.</p>
{:else if item.orphan}
  <p>Aucune application installée ne porte ce nom. C’est peut-être ce qu’a laissé un programme désinstallé.</p>
{/if}
{#if item.location}
  <h2 class="place">Emplacement</h2>
  <p class="select-text">{#each item.location.split("\\") as part, i (i)}{#if i}\<wbr />{/if}{part}{/each}</p>
{/if}
<div class="end">
  {#if failed}<p role="alert" class="failed">{failed}</p>{/if}
  {#if item.location}<button class="btn" onclick={open}>Ouvrir l’emplacement</button>{/if}
  {#if app}
    <button class="btn primary" onclick={() => onapp(app.id)}>Voir {app.name}</button>
  {:else if item.orphan}
    <button class="btn primary" onclick={() => ondiscard(item)}>Mettre à la corbeille</button>
  {/if}
</div>

<style>
  .total { margin: 4px 0 16px; }
  .place { margin: 24px 0 4px; }
  .failed { color: var(--alert); }
</style>
