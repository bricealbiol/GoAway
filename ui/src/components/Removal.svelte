<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import * as api from "../lib/api";
  import { size } from "../lib/format";
  import type { AppInfo, Item, Leftover, Removed, Report } from "../lib/types";

  interface Props {
    /** Application à désinstaller, ou dossier sans propriétaire à jeter. */
    target: { app: AppInfo } | { folder: Item };
    onreport: (report: Report) => void;
    /** `bin` : la personne veut vider la corbeille maintenant. */
    onclose: (bin: boolean) => void;
  }
  let { target, onreport, onclose }: Props = $props();

  type Step = "ask" | "wait" | "search" | "choose" | "work" | "done";
  let step = $state<Step>("ask");
  let dialog = $state<HTMLDialogElement>();
  let failed = $state("");
  /** Le programme s'est fermé, mais l'application est toujours là. */
  let stuck = $state(false);
  let list = $state.raw<Leftover[]>([]);
  let picked = $state<Record<number, boolean>>({});
  let result = $state.raw<Removed | null>(null);
  let alive = true;

  const app = $derived("app" in target ? target.app : null);
  const name = $derived("app" in target ? target.app.name : target.folder.label);
  const sure = $derived(list.filter((l) => l.sure));
  const check = $derived(list.filter((l) => !l.sure));
  const chosen = $derived(list.filter((l) => picked[l.id]));
  const admin = $derived(chosen.filter((l) => l.admin).length);
  const weight = $derived(chosen.reduce((t, l) => t + l.bytes, 0));

  const guide = $derived(
    app?.way === "steam"
      ? "Steam s’ouvre et vous demande de confirmer."
      : app?.way === "epic"
        ? `Epic Games s’ouvre. Dans la bibliothèque, cliquez sur les trois points à côté de ${name}, puis sur Désinstaller.`
        : app?.way === "xbox"
          ? `Les paramètres de Windows s’ouvrent. Cherchez ${name}, cliquez sur les trois points, puis sur Désinstaller.`
          : app?.way === "store"
            ? `Windows retire ${name}.`
            : `Suivez les étapes du programme de désinstallation de ${name}.`,
  );

  onMount(() => dialog?.showModal());
  onDestroy(() => (alive = false));

  const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));

  async function attempt(work: () => Promise<void>, back: Step) {
    failed = "";
    try {
      await work();
    } catch (e) {
      failed = String(e);
      step = back;
    }
  }

  const start = () =>
    attempt(async () => {
      if (!app) {
        step = "work";
        return done(await api.discardFolder((target as { folder: Item }).folder.id));
      }
      stuck = false;
      step = "wait";
      await api.uninstall(app.id);
      let closed = 0;
      let gone = 0;
      while (alive && step === "wait") {
        await pause(1500);
        const s = await api.uninstallState();
        if (!alive || step !== "wait") return;
        closed = s.running ? 0 : closed + 1;
        stuck = s.installed && app.way === "windows" && closed >= 4;
        gone = s.installed ? 0 : gone + 1;
        // Un désinstalleur reste parfois ouvert sur sa dernière page : on ne l'attend pas.
        if (gone >= (s.running ? 5 : 2)) return search();
      }
    }, "ask");

  async function search() {
    step = "search";
    list = await api.findLeftovers();
    picked = Object.fromEntries(list.map((l) => [l.id, l.sure]));
    if (list.length) step = "choose";
    else await finish([]);
  }

  async function finish(ids: number[]) {
    step = "work";
    done(await api.finishUninstall(ids));
  }

  function done(r: Removed) {
    result = r;
    step = "done";
    onreport(r.report);
  }

  function close(bin = false) {
    // Rien à interrompre au milieu d'un déplacement vers la corbeille.
    if (step === "work" || step === "search") return;
    if (step === "wait" || step === "ask") void api.forgetUninstall();
    // L'application est partie : le rapport doit le savoir, même sans toucher aux restes.
    if (step === "choose") return void attempt(() => finish([]), "choose");
    alive = false;
    dialog?.close();
    onclose(bin);
  }
</script>

{#snippet rows(items: Leftover[])}
  {#each items as l (l.id)}
    <label class="item">
      <input type="checkbox" checked={picked[l.id]} onchange={(e) => (picked[l.id] = e.currentTarget.checked)} />
      <span class="path">{l.path}<span class="small">{l.why}{l.admin ? ", autorisation demandée" : ""}</span></span>
      <span class="num muted">{l.bytes ? size(l.bytes) : ""}</span>
    </label>
  {/each}
{/snippet}

<dialog bind:this={dialog} aria-labelledby="titre" oncancel={(e) => { e.preventDefault(); close(); }}>
  {#if step === "ask"}
    {#if app}
      <h2 id="titre">Désinstaller {name} ?</h2>
      {#if app.way === "store"}
        <p class="muted">Windows retire l’application et ses données : réglages, et sauvegardes qui ne sont pas en ligne. Elles ne passent pas par la corbeille.</p>
      {:else}
        <p class="muted">GoAway ouvre le programme de désinstallation de l’application, puis cherche ce qu’il a laissé. Vous choisirez ensuite quoi supprimer.</p>
      {/if}
    {:else}
      <h2 id="titre">Mettre « {name} » à la corbeille ?</h2>
      <p class="muted">Ce dossier peut contenir des réglages ou des sauvegardes. Vous pourrez le récupérer tant que la corbeille n’est pas vidée. La place sera libérée quand vous la viderez.</p>
    {/if}
    {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
    <div class="buttons">
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn" autofocus onclick={() => close()}>Annuler</button>
      <button class="btn danger" onclick={start}>{app ? "Désinstaller" : "Mettre à la corbeille"}</button>
    </div>
  {:else if step === "wait"}
    <h2 id="titre">Désinstallation de {name}</h2>
    <p>{guide}</p>
    <p class="muted" role="status">{stuck ? `${name} est toujours sur ce PC. Si le programme de désinstallation est toujours ouvert, terminez-le. Sinon, relancez-le.` : "GoAway continue tout seul dès que c’est fini."}</p>
    <div class="wait" class:still={stuck} aria-hidden="true"><span></span></div>
    <div class="buttons">
      <button class="btn" onclick={() => close()}>Arrêter là</button>
      {#if stuck}<button class="btn primary" onclick={() => { step = "ask"; void start(); }}>Relancer</button>{/if}
    </div>
  {:else if step === "search" || step === "work"}
    <h2 id="titre">{step === "search" ? "Recherche des restes" : "Suppression des restes"}</h2>
    <div class="wait" role="status" aria-label="En cours"><span></span></div>
  {:else if step === "choose"}
    <h2 id="titre">Ce que {name} a laissé</h2>
    <div class="list">
      {#if sure.length}{@render rows(sure)}{/if}
      {#if check.length}
        <p class="group">À vérifier avant de cocher</p>
        {@render rows(check)}
      {/if}
    </div>
    <p class="muted small">Les dossiers et les fichiers vont à la corbeille. Le reste est d’abord copié dans le dossier de GoAway.</p>
    {#if admin}<p class="small">Windows vous demandera l’autorisation, une seule fois, pour {admin > 1 ? `${admin} éléments` : "un élément"}.</p>{/if}
    {#if failed}<p class="failed" role="alert">{failed}</p>{/if}
    <div class="buttons">
      <button class="btn" onclick={() => close()}>Tout garder</button>
      <button class="btn danger" disabled={!chosen.length} onclick={() => attempt(() => finish(chosen.map((l) => l.id)), "choose")}>{weight > 0 ? `Supprimer, dont ${size(weight)} à la corbeille` : "Supprimer"}</button>
    </div>
  {:else if result}
    <h2 id="titre">{app ? "Désinstallation terminée" : "Dossier mis à la corbeille"}</h2>
    {#if app && result.freed > 0}<p class="hero freed">{size(result.freed)}</p><p>libérés sur le disque.</p>{/if}
    {#if result.binned.count > 0}<p class="muted">{result.binned.bytes > 0 ? `${size(result.binned.bytes)} sont dans la corbeille : la place sera libérée quand vous la viderez.` : "Les restes choisis sont supprimés."}</p>
    {:else if app && !list.length}<p class="muted">{name} n’a rien laissé.</p>{/if}
    {#if result.binned.failed.length}
      <p class="failed">{result.binned.note ?? "Windows a refusé."} Toujours là :</p>
      <ul>{#each result.binned.failed as f (f)}<li class="path">{f}</li>{/each}</ul>
    {/if}
    <div class="buttons">
      {#if result.binned.bytes > 0}<button class="btn" onclick={() => close(true)}>Vider la corbeille</button>{/if}
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn primary" autofocus onclick={() => close()}>Fermer</button>
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(560px, calc(100vw - 48px)); }
  .list { margin: 12px 0; max-height: min(340px, 45vh); overflow: auto; border-top: 1px solid var(--line); border-bottom: 1px solid var(--line); }
  .item { display: flex; align-items: flex-start; gap: 12px; padding: 8px 4px 8px 0; cursor: pointer; }
  .item + .item { border-top: 1px solid var(--line); }
  .item input { width: 16px; height: 16px; margin: 2px 0; flex: none; accent-color: var(--accent); }
  .path { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .group { margin-top: 8px; padding: 10px 0 2px; border-top: 1px solid var(--rule); font-weight: 600; }
  .freed { margin: 8px 0 0; }
  .failed { margin-top: 12px; color: var(--alert); }
  ul { margin-top: 4px; padding-left: 18px; }
  p + p { margin-top: 8px; }
  .wait { height: 4px; margin-top: 20px; border-radius: 2px; background: var(--soft); overflow: hidden; }
  .wait span { display: block; width: 30%; height: 100%; background: var(--accent); animation: go 1.4s ease-in-out infinite alternate; }
  .still { visibility: hidden; }
  @keyframes go { from { transform: translateX(0); } to { transform: translateX(233%); } }
</style>
