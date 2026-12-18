<script lang="ts">
  import { date, size } from "../lib/format";
  import type { Report, WindowsFound } from "../lib/types";
  import { clean, look, TASKS, windows, working } from "../lib/windows.svelte";

  let { busy, onreport }: { busy: boolean; onreport: (report: Report) => void } = $props();

  let dialog = $state<HTMLDialogElement>();
  const chosen = $derived(windows.found.filter((f) => windows.picked[f.task]));
  const total = $derived(chosen.reduce((t, f) => t + (f.bytes ?? 0), 0));
  const exact = $derived(chosen.every((f) => f.exact || f.bytes === null));
  /** Seulement ce dont on ignore la taille. */
  const blind = $derived(chosen.length > 0 && total === 0);
  const freed = $derived(windows.done.reduce((t, d) => t + d.bytes, 0));
  const upTo = (exact: boolean, bytes: number) => (exact ? size(bytes) : `jusqu’à ${size(bytes)}`);
  const amount = (f: WindowsFound) => (f.bytes === null ? "Taille inconnue" : upTo(f.exact, f.bytes));

  async function confirm() {
    dialog?.close();
    const report = await clean();
    if (report) onreport(report);
  }
</script>

<section id="windows" class="windows" aria-labelledby="windows-title">
  <h2 id="windows-title">Windows</h2>
  {#if working()}
    <div aria-live="polite">
      <p>{windows.phase === "looking" ? "Recherche" : "Nettoyage"} en cours{windows.step ? ` : ${TASKS[windows.step.task].name.toLowerCase()}` : ". Windows peut vous demander l’autorisation"}.</p>
      <div class="progress" class:unknown={windows.step?.percent == null} role="progressbar" aria-label="Avancement" aria-valuemin="0" aria-valuemax="100" aria-valuenow={windows.step?.percent ?? undefined}><span style:transform="scaleX({(windows.step?.percent ?? 0) / 100})"></span></div>
      <p class="muted">{windows.phase === "looking" ? "Cela peut durer quelques minutes. Rien n’est modifié pour l’instant." : "Cela peut durer plus de dix minutes. Vous pouvez continuer à utiliser le PC, mais ne l’éteignez pas."}</p>
    </div>
  {:else if windows.phase === "found" && windows.found.length}
    <p class="muted">Cochez ce que vous voulez supprimer.</p>
    {#each windows.found as f (f.task)}
      <div class="task">
        <label>
          <input type="checkbox" bind:checked={windows.picked[f.task]} disabled={busy} />
          <span>{TASKS[f.task].name}<span class="small">{TASKS[f.task].detail}</span></span>
        </label>
        <span class="num amount">{amount(f)}</span>
        {#if f.lines.length}
          <details>
            <summary>Voir {f.lines.length > 1 ? `les ${f.lines.length} éléments` : "l’élément"}</summary>
            {#each f.lines as l, i (i)}<div class="line"><span class="file" title={l.label}>{l.label}</span>{#if l.at !== null}<span class="num muted">{date(l.at)}</span>{/if}{#if l.bytes !== null}<span class="num muted amount">{size(l.bytes)}</span>{/if}</div>{/each}
          </details>
        {/if}
        <p class="muted after">{TASKS[f.task].after}</p>
      </div>
    {/each}
    <button class="btn primary" disabled={busy || !chosen.length} onclick={() => dialog?.showModal()}>{!chosen.length ? "Rien de coché" : blind ? "Nettoyer les composants" : `Supprimer ${upTo(exact, total)}`}</button>
  {:else if windows.phase === "found"}
    <p>Rien d’utile à supprimer dans Windows pour l’instant.</p>
  {:else if windows.phase === "done"}
    <div role="status">
      <p><b>{size(freed)}</b> libérés dans Windows.</p>
      {#each windows.done as d (d.task)}
        <div class="line"><span class="file">{TASKS[d.task].name}{#if d.error}<span class="small">{d.error}</span>{/if}</span><span class="num muted amount">{size(d.bytes)}</span></div>
      {/each}
    </div>
    <button class="btn" disabled={busy} onclick={look}>Chercher de nouveau</button>
  {:else}
    <p class="muted">Anciens pilotes, vieilles mises à jour, copies de mémoire des plantages, points de restauration. Windows vous demandera l’autorisation, et rien ne part sans votre accord.</p>
    <button class="btn" disabled={busy} onclick={look}>Chercher dans Windows</button>
  {/if}
  {#if windows.error}<p role="alert" class="failed">{windows.error}</p>{/if}
</section>

<dialog bind:this={dialog} aria-labelledby="windows-question">
  <h2 id="windows-question">{blind ? "Nettoyer les composants de Windows ?" : `Supprimer ${upTo(exact, total)} de Windows ?`}</h2>
  <p class="muted">Rien ne passe par la corbeille : vous ne pourrez pas revenir en arrière.</p>
  <div class="list">
    {#each chosen as f (f.task)}<div class="row"><span>{TASKS[f.task].name}<span class="small">{TASKS[f.task].after}</span></span><span class="num">{amount(f)}</span></div>{/each}
  </div>
  <div class="buttons">
    <!-- svelte-ignore a11y_autofocus -->
    <button class="btn" autofocus onclick={() => dialog?.close()}>Annuler</button>
    <button class="btn danger" onclick={confirm}>Supprimer définitivement</button>
  </div>
</dialog>

<style>
  .windows { border-top: 1px solid var(--rule); padding: 12px 0 20px; }
  .windows > h2 { margin-bottom: 4px; }
  .windows > p, .after { max-width: 68ch; }
  .windows > .btn { margin-top: 12px; }
  .task { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 0 16px; padding: 12px 0; border-top: 1px solid var(--line); }
  .task:first-of-type { margin-top: 8px; }
  .task > details, .after { grid-column: 1 / -1; margin-left: 28px; }
  label { display: flex; gap: 12px; font-weight: 600; cursor: pointer; }
  input { width: 16px; height: 16px; margin: 2px 0 0; flex: none; accent-color: var(--accent); }
  .amount { min-width: 72px; text-align: right; }
  .task > .amount { font-weight: 600; }
  .after { margin-top: 4px; }
  summary { padding: 4px 0; color: var(--accent); cursor: pointer; width: fit-content; }
  .line { display: flex; gap: 16px; min-height: 26px; padding: 3px 0; }
  .file { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .failed { margin-top: 12px; color: var(--alert); }
  .progress { height: 6px; margin: 12px 0; border-radius: 3px; background: #dcd3ee; overflow: hidden; }
  .progress span { display: block; height: 100%; background: var(--accent); transform-origin: left; transition: transform 200ms var(--ease); }
  .unknown span { transform: scaleX(0.3) !important; animation: slide 1.6s ease-in-out infinite alternate; }
  @keyframes slide { to { translate: 70% 0; } }
  dialog { width: 520px; }
  .list { margin-top: 16px; }
  .list .row { align-items: flex-start; padding: 10px 0; }
</style>
