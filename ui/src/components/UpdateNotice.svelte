<script lang="ts">
  import { onMount } from "svelte";
  import { checkUpdate, installUpdate, onUpdateProgress } from "../lib/api";

  let version = $state("");
  let notes = $state("");
  /** Avancement du téléchargement, de 0 à 1. `null` : pas commencé. */
  let progress = $state<number | null>(null);
  let failed = $state("");

  onMount(() => {
    const stop = onUpdateProgress((p) => {
      if (progress !== null) progress = p ?? progress;
    });
    void checkUpdate().then((found) => {
      version = found?.version ?? "";
      notes = found?.notes ?? "";
    });
    return () => void stop.then((f) => f());
  });

  async function install() {
    failed = "";
    progress = 0;
    try {
      await installUpdate();
    } catch (e) {
      failed = String(e);
    }
    progress = null;
  }
</script>

{#if version}
  <div class="notice" role="status">
    {#if progress !== null}
      <span>Téléchargement de GoAway {version}… {Math.round(progress * 100)} %. L’application va se fermer, puis se rouvrir.</span>
    {:else}
      <span title={notes}>{failed || `GoAway ${version} est disponible.`}</span>
      <button class="link" onclick={install}>{failed ? "Réessayer" : "Mettre à jour"}</button>
      <button class="link later" onclick={() => (version = "")}>Plus tard</button>
    {/if}
  </div>
{/if}

<style>
  .notice { flex: none; display: flex; align-items: center; gap: 20px; min-height: 40px; padding: 4px 32px; background: var(--accent-tint); border-bottom: 1px solid var(--line); }
  .later { color: var(--muted); }
</style>
