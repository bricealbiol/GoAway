<script lang="ts">
  import { reveal } from "../lib/api";
  import { size } from "../lib/format";
  import type { Item, Report } from "../lib/types";
  import Contents from "./Contents.svelte";

  interface Props {
    item: Item;
    report: Report;
    onapp: (id: string) => void;
    ondiscard: (item: Item) => void;
    onwindows: () => void;
  }
  let { item, report, onapp, ondiscard, onwindows }: Props = $props();

  let failed = $state("");
  const app = $derived(report.apps.find((a) => a.id === item.app));
  /** Ces blocs réunissent plusieurs dossiers : en montrer un seul tromperait. */
  const several = $derived(["donnees-applis", "autres-programmes"].includes(item.id));

  /** Parts de Windows que GoAway sait réduire. */
  const cleanable = $derived(item.category === "windows" && ["windows-pilotes", "windows-reserve", "windows-plantages", "protege"].includes(item.id));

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
  <p>GoAway n’a trouvé aucun programme qui s’en sert, et rien n’y a changé depuis un mois. C’est sans doute ce qu’a laissé une application désinstallée.</p>
  <p class="muted">Regardez dedans avant : un jeu peut y avoir laissé vos sauvegardes.</p>
{:else if item.id.startsWith("sous:")}
  <p class="muted">GoAway ne peut pas dire à coup sûr qui se sert de ce dossier. Il le compte, mais n’y touche pas.</p>
{/if}
{#if item.location && !several}
  <Contents kind="item" id={item.id} />
{/if}
{#if item.location}
  <h2 class="place">Emplacement</h2>
  <p class="select-text">{#each item.location.split("\\") as part, i (i)}{#if i}\<wbr />{/if}{part}{/each}</p>
{/if}
<div class="end">
  {#if failed}<p role="alert" class="failed">{failed}</p>{/if}
  {#if item.location}<button class="btn" onclick={open}>Ouvrir l’emplacement</button>{/if}
  {#if cleanable}<button class="btn primary" onclick={onwindows}>Voir ce qui peut partir</button>{/if}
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
