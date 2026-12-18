<script lang="ts">
  import { onMount } from "svelte";
  import { emptyBin } from "../lib/api";
  import { size } from "../lib/format";
  import type { Report } from "../lib/types";

  let { report, onreport, onclose }: { report: Report; onreport: (report: Report) => void; onclose: () => void } = $props();

  let dialog = $state<HTMLDialogElement>();
  let step = $state<"ask" | "work" | "done">("ask");
  let failed = $state("");
  let freed = $state(0);
  // Gardé tel quel : le rapport change pendant qu'on vide.
  // svelte-ignore state_referenced_locally
  const { drive, caches } = report;
  const bytes = caches.find((c) => c.id === "corbeille")?.removable ?? 0;

  onMount(() => dialog?.showModal());

  async function confirm() {
    failed = "";
    step = "work";
    try {
      const done = await emptyBin();
      freed = done.freed;
      step = "done";
      onreport(done.report);
    } catch (e) {
      failed = String(e);
      step = "ask";
    }
  }
  function close() {
    if (step === "work") return;
    dialog?.close();
    onclose();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="titre-corbeille" oncancel={(e) => { e.preventDefault(); close(); }}>
  {#if step === "ask"}
    <h2 id="titre-corbeille">Vider la corbeille du disque {drive} ?</h2>
    <p class="muted">{bytes > 0 ? `${size(bytes)} seront supprimés définitivement` : "Son contenu sera supprimé définitivement"}, y compris ce que vous y avez mis vous-même.</p>
    {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
    <div class="buttons">
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn" autofocus onclick={close}>Annuler</button>
      <button class="btn danger" onclick={confirm}>Vider la corbeille</button>
    </div>
  {:else if step === "work"}
    <h2 id="titre-corbeille">La corbeille se vide</h2>
    <p class="muted" role="status">Cela peut prendre un moment s’il y a beaucoup de fichiers.</p>
  {:else}
    <h2 id="titre-corbeille">La corbeille est vide</h2>
    {#if freed > 0}<p class="hero">{size(freed)}</p><p>libérés sur le disque.</p>{/if}
    <div class="buttons">
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn primary" autofocus onclick={close}>Fermer</button>
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(440px, calc(100vw - 48px)); }
  .hero { margin-top: 8px; }
  .failed { margin-top: 12px; color: var(--alert); }
</style>
