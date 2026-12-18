<script lang="ts">
  import { count, size } from "../lib/format";
  import type { Drive, Progress } from "../lib/types";

  interface Props {
    drive: string;
    info: Drive | undefined;
    progress: Progress | null;
    first: boolean;
    onanalyse: () => void;
    oncancel: () => void;
  }
  let { drive, info, progress, first, onanalyse, oncancel }: Props = $props();

  const name = $derived(drive.slice(0, 2));
  // Certains dossiers sont illisibles et d'autres comptés deux fois : on ne promet jamais 100 %.
  const part = $derived(progress && info ? Math.min(0.97, progress.bytes / Math.max(1, info.total - info.free)) : 0);
</script>

<main>
  <div>
    {#if progress}
      <h1>Analyse du disque {name}</h1>
      <div class="bar" role="progressbar" aria-label="Avancement de l’analyse" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(part * 100)}><span style:transform="scaleX({part})"></span></div>
      <p class="num muted">{count(progress.files)} fichiers lus, {size(progress.bytes)}</p>
      <button class="btn" onclick={oncancel}>Annuler</button>
    {:else}
      <h1>{first ? "Qu’est-ce qui remplit ce PC ?" : `Le disque ${name} n’a pas encore été analysé`}</h1>
      {#if info}<p class="num">{size(info.free)} libres sur {size(info.total)}</p>{/if}
      <p class="muted">GoAway lit la taille des fichiers, jamais leur contenu. Vos fichiers ne quittent pas ce PC, et rien n’est supprimé sans votre accord.</p>
      <button class="btn primary" onclick={onanalyse}>Analyser le disque {name}</button>
    {/if}
  </div>
</main>

<style>
  main { flex: 1; display: grid; place-items: center; padding: 32px; }
  div { display: flex; flex-direction: column; gap: 12px; width: 100%; max-width: 440px; }
  .btn { margin-top: 12px; align-self: flex-start; min-width: 200px; }
  .bar { display: block; height: 8px; margin-top: 8px; border-radius: 4px; background: var(--soft); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--accent); transform-origin: left; transition: transform 150ms linear; }
</style>
