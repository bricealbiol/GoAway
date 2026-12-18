<script lang="ts">
  import { prepare, reveal } from "../lib/api";
  import { count, size } from "../lib/format";
  import type { Cache, Outcome, Progress, Report } from "../lib/types";
  import { working } from "../lib/windows.svelte";
  import WindowsCleanup from "./WindowsCleanup.svelte";

  interface Props {
    report: Report;
    /** Avancement du nettoyage en cours. */
    cleaning: Progress | null;
    /** Bilan du dernier nettoyage. */
    outcome: Outcome | null;
    onreport: (report: Report) => void;
    onclean: (caches: string[], keep: string[]) => Promise<void>;
    oncancel: () => void;
    onemptybin: () => void;
  }
  let { report, cleaning, outcome, onreport, onclean, oncancel, onemptybin }: Props = $props();

  let failed = $state("");
  /** Caches décochés, et gros dossiers temporaires à garder. Tout le reste est coché. */
  let off = $state<Record<string, boolean>>({});
  let keep = $state<Record<string, boolean>>({});
  let checking = $state(false);
  let open = $state.raw<string[]>([]);
  let dialog = $state<HTMLDialogElement>();

  const sum = (list: { bytes: number }[]) => list.reduce((t, l) => t + l.bytes, 0);
  const weight = (c: Cache) => c.removable + c.kept;
  const order = (a: Cache, b: Cache) => b.removable - a.removable;
  const safe = $derived(report.caches.filter((c) => c.safe).sort(order));
  const check = $derived(report.caches.filter((c) => !c.safe).sort(order));
  const biggest = $derived(Math.max(1, ...report.caches.map(weight)));
  const kept = (c: Cache) => (c.biggest ?? []).filter((b) => keep[b.label]);
  /** Ce qui partira de ce cache, selon les cases cochées. */
  const going = (c: Cache) => (off[c.id] ? 0 : Math.max(0, c.removable - sum(kept(c))));
  const chosen = $derived(safe.filter((c) => going(c) > 0));
  const total = $derived(chosen.reduce((t, c) => t + going(c), 0));
  const toCheck = $derived(check.reduce((t, c) => t + c.removable, 0));
  const ids = $derived(chosen.map((c) => c.id));
  const busy = $derived(checking || cleaning !== null || working());
  /** Seulement pour le disque où Windows est installé. */
  const hasWindows = $derived(report.items.some((i) => i.category === "windows"));
  const names = new Intl.ListFormat("fr", { type: "conjunction" });

  async function show(c: Cache) {
    failed = "";
    try {
      await reveal("cache", c.id);
    } catch (e) {
      failed = String(e);
    }
  }

  /** Remesure, puis demande confirmation avec les tailles du moment. */
  async function ask() {
    failed = "";
    checking = true;
    try {
      const now = await prepare(ids);
      onreport(now.report);
      open = now.open;
      if (!dialog?.open) dialog?.showModal();
    } catch (e) {
      failed = String(e);
    } finally {
      checking = false;
    }
  }

  async function confirm() {
    dialog?.close();
    try {
      // Tous les éléments décochés, même ceux qui ne sont plus parmi les plus gros.
      await onclean(ids, Object.keys(keep).filter((name) => keep[name]));
    } catch (e) {
      failed = String(e);
    }
  }
</script>

{#snippet group(c: Cache)}
  <section>
    <div class="title">
      <h3>
        {#if c.safe && c.removable > 0}
          <label><input type="checkbox" checked={!off[c.id]} disabled={busy} onchange={(e) => (off[c.id] = !e.currentTarget.checked)} /><span>{c.name}<span class="small">{c.detail}</span></span></label>
        {:else}
          {c.name}<span class="small">{c.detail}</span>
        {/if}
      </h3>
      <span class="bar" aria-hidden="true"><i class:pale={!c.safe} style:width="{(c.removable / biggest) * 100}%"></i><i class="kept" style:width="{(c.kept / biggest) * 100}%"></i></span>
      <span class="num amount">{size(c.removable)}</span>
    </div>
    <div class="body" class:inset={c.safe && c.removable > 0}>
      {#each c.lines as l (`${l.removable} ${l.label}`)}
        <div class="line"><span>{l.label}</span><span class="muted">{!l.removable ? "conservé" : c.safe ? "récupérable" : "à vérifier"}</span><span class="num muted amount">{size(l.bytes)}</span></div>
      {/each}
      {#if c.biggest?.length}
        <p class="pick">Les plus gros éléments. Décochez ceux que vous voulez garder.</p>
        {#each c.biggest as b (b.label)}
          <label class="line"><input type="checkbox" checked={!keep[b.label] && !off[c.id]} disabled={busy || off[c.id]} onchange={(e) => (keep[b.label] = !e.currentTarget.checked)} /><span class="file" title={b.label}>{b.label}</span><span class="num muted amount">{size(b.bytes)}</span></label>
        {/each}
      {/if}
      {#if c.alike}<p class="pick">{count(c.alike.count)} éléments d’environ {size(c.alike.bytes / c.alike.count)} chacun, soit {size(c.alike.bytes)} : un même programme en laisse sans doute un à chaque lancement, et ils reviendront.{#if c.alike.sample} Le plus gros fichier s’y appelle <b class="select-text">{c.alike.sample}</b> : son nom peut désigner le responsable.{/if}</p>{/if}
      <p class="muted advice">{c.advice}{#if c.location}&nbsp;<button class="link" onclick={() => show(c)}>Ouvrir le dossier</button>{/if}</p>
      {#if c.id === "corbeille"}<button class="btn bin" disabled={busy} onclick={onemptybin}>Vider la corbeille</button>{/if}
    </div>
  </section>
{/snippet}

<div class="screen">
  <main>
    <div class="head">
      <h1>Nettoyage</h1>
      <span class="key muted"><span><i></i>Récupérable</span>{#if check.length}<span><i class="pale"></i>À vérifier</span>{/if}<span><i class="kept"></i>Conservé</span></span>
    </div>
    {#each safe as c (c.id)}{@render group(c)}{:else}<p class="muted">Aucun cache à nettoyer sur ce disque.</p>{/each}
    {#if hasWindows}<WindowsCleanup {busy} {onreport} />{/if}
    {#if check.length}
      <h2 class="check">À vérifier vous-même</h2>
      <p class="muted under">GoAway montre leur taille et ne les supprime pas de lui-même.</p>
      {#each check as c (c.id)}{@render group(c)}{/each}
    {/if}
  </main>
  <aside>
    {#if cleaning}
      <div aria-live="polite">
        <h2>Nettoyage en cours</h2>
        <p class="hero total">{size(cleaning.bytes)}</p>
        <div class="progress" role="progressbar" aria-label="Avancement du nettoyage" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(Math.min(1, cleaning.bytes / Math.max(1, total)) * 100)}><span style:transform="scaleX({Math.min(1, cleaning.bytes / Math.max(1, total))})"></span></div>
        <p class="muted num">{count(cleaning.files)} fichiers supprimés</p>
      </div>
      <button class="btn act" onclick={oncancel}>Arrêter</button>
    {:else}
      {#if outcome}
        <div class="outcome" role="status">
          <h2>{outcome.stopped ? "Nettoyage arrêté" : "Nettoyage terminé"}</h2>
          <p class="hero total">{size(outcome.bytes)}</p>
          <p>libérés, {count(outcome.files)} fichiers supprimés.</p>
          {#if outcome.open.length}<p class="muted">{names.format(outcome.open)} {outcome.open.length > 1 ? "étaient ouverts : leurs caches sont restés" : "était ouvert : son cache est resté"}.</p>{/if}
          {#if outcome.leftFiles > 0}<p class="muted">{count(outcome.leftFiles)} {outcome.leftFiles > 1 ? "fichiers utilisés par un programme sont restés" : "fichier utilisé par un programme est resté"} ({size(outcome.leftBytes)}).</p>{/if}
        </div>
      {/if}
      <h2>{outcome ? "Encore à supprimer" : "À supprimer"}</h2>
      <p class="total" class:hero={!outcome} class:big={outcome}>{size(total)}</p>
      <div class="row"><span>Espace libre aujourd’hui</span><span class="num">{size(report.free)}</span></div>
      <div class="row"><span>Espace libre après nettoyage</span><span class="num strong">{size(report.free + total)}</span></div>
      {#if toCheck > 0}<div class="row"><span>À vérifier vous-même</span><span class="num">{size(toCheck)}</span></div>{/if}
      <button class="btn primary act" disabled={busy || total === 0} onclick={ask}>{checking ? "Vérification des tailles…" : total > 0 ? `Supprimer ${size(total)}` : "Rien à supprimer"}</button>
      <p class="muted small">Suppression définitive, sans passer par la corbeille.</p>
    {/if}
    {#if failed}<p role="alert" class="failed">{failed}</p>{/if}
    <h2 class="always">Toujours conservé</h2>
    <ul>
      <li>Comptes, messages et mots de passe</li>
      <li>Sauvegardes de jeux</li>
      <li>Caches des jeux récents</li>
      <li>Fichiers temporaires des deux derniers jours</li>
      <li>Fichiers ouverts par un programme</li>
    </ul>
  </aside>
</div>

<dialog bind:this={dialog} aria-labelledby="question">
  <h2 id="question">Supprimer définitivement {size(total)} ?</h2>
  <p class="muted">Ces fichiers ne passent pas par la corbeille : ils ne pourront pas être récupérés.</p>
  <div class="list">
    {#each chosen as c (c.id)}<div class="row"><span>{c.name}</span><span class="num">{size(going(c))}</span></div>{/each}
  </div>
  {#if open.length}
    <div class="warn">
      <p>{names.format(open)} {open.length > 1 ? "sont ouverts. Leurs caches resteront" : "est ouvert. Son cache restera"}, sauf si vous {open.length > 1 ? "les" : "le"} fermez maintenant.</p>
      <button class="link" disabled={checking} onclick={ask}>{checking ? "Vérification…" : "Vérifier de nouveau"}</button>
    </div>
  {/if}
  <div class="buttons">
    <!-- svelte-ignore a11y_autofocus -->
    <button class="btn" autofocus onclick={() => dialog?.close()}>Annuler</button>
    <button class="btn danger" disabled={checking || total === 0} onclick={confirm}>Supprimer définitivement</button>
  </div>
</dialog>

<style>
  .head { display: flex; align-items: center; justify-content: space-between; gap: 20px; margin-bottom: 12px; }
  .key, .key span { display: flex; align-items: center; gap: 8px; }
  .key { gap: 20px; }
  .key i { width: 10px; height: 10px; border-radius: 2px; background: var(--accent); }
  section { border-top: 1px solid var(--rule); padding: 8px 0 12px; }
  .title { display: flex; align-items: center; gap: 12px; min-height: 44px; }
  h3 { flex: 1; min-width: 0; margin: 0; font-size: 14px; line-height: 20px; font-weight: 600; }
  .bar { flex: 0 1 240px; display: flex; gap: 2px; height: 10px; }
  .bar i { border-radius: 2px; background: var(--accent); }
  .bar .pale, .key .pale { background: var(--accent-pale); }
  .bar .kept, .key .kept { background: #b4bec3; }
  .amount { width: 76px; text-align: right; flex: none; }
  .title .amount { font-weight: 600; }
  .line { display: flex; align-items: center; gap: 12px; min-height: 26px; font-size: 13px; }
  .line > :first-child { flex: 1; min-width: 0; }
  .advice { margin-top: 4px; font-size: 13px; }
  .advice .link { padding: 0; }
  h3 label { display: flex; gap: 12px; cursor: pointer; }
  input { width: 16px; height: 16px; margin: 2px 0; flex: none; accent-color: var(--accent); cursor: pointer; }
  input:disabled { cursor: default; }
  .inset { padding-left: 28px; }
  .bin { margin-top: 8px; }
  .pick { margin: 10px 0 2px; font-size: 13px; }
  label.line { cursor: pointer; }
  label.line > :first-child { flex: none; }
  .file { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .check { margin: 24px 0 0; }
  .under { margin-bottom: 12px; }
  .act { margin: 16px 0 8px; width: 100%; }
  .progress { height: 8px; margin: 4px 0 12px; border-radius: 4px; background: #dfe4e5; overflow: hidden; }
  .progress span { display: block; height: 100%; background: var(--accent); transform-origin: left; transition: transform 150ms linear; }
  .outcome { display: flex; flex-direction: column; gap: 4px; margin-bottom: 24px; padding-bottom: 20px; border-bottom: 1px solid var(--rule); }
  .outcome .total { margin-bottom: 0; }
  .big { font-size: 22px; line-height: 28px; }
  dialog { width: min(460px, calc(100vw - 48px)); }
  .list { margin-top: 16px; max-height: 240px; overflow: auto; border-bottom: 1px solid var(--line); }
  .warn { margin-top: 16px; padding: 12px 14px; border-radius: 6px; background: var(--accent-tint); }
  .warn .link { padding: 4px 0 0; }
  .total { margin: 4px 0 16px; }
  .strong { font-weight: 600; }
  .always { margin-top: 24px; }
  ul { margin-top: 8px; list-style: none; display: flex; flex-direction: column; gap: 8px; }
  .failed { margin-top: 8px; color: var(--alert); }
</style>
