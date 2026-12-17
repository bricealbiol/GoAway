<script lang="ts">
  import { reveal } from "../lib/api";
  import { size } from "../lib/format";
  import type { Cache, Report } from "../lib/types";

  let { report }: { report: Report } = $props();

  let failed = $state("");
  const weight = (c: Cache) => c.removable + c.kept;
  const order = (a: Cache, b: Cache) => b.removable - a.removable;
  const safe = $derived(report.caches.filter((c) => c.safe).sort(order));
  const check = $derived(report.caches.filter((c) => !c.safe).sort(order));
  const biggest = $derived(Math.max(1, ...report.caches.map(weight)));
  const total = $derived(safe.reduce((t, c) => t + c.removable, 0));
  const toCheck = $derived(check.reduce((t, c) => t + c.removable, 0));

  async function open(c: Cache) {
    failed = "";
    try {
      await reveal("cache", c.id);
    } catch (e) {
      failed = String(e);
    }
  }
</script>

{#snippet group(c: Cache)}
  <section>
    <div class="title">
      <h3>{c.name}<span class="small">{c.detail}</span></h3>
      <span class="bar" aria-hidden="true"><i class:pale={!c.safe} style:width="{(c.removable / biggest) * 100}%"></i><i class="kept" style:width="{(c.kept / biggest) * 100}%"></i></span>
      <span class="num amount">{size(c.removable)}</span>
    </div>
    {#each c.lines as l (l.label)}
      <div class="line"><span>{l.label}</span><span class="muted">{!l.removable ? "conservé" : c.safe ? "récupérable" : "à vérifier"}</span><span class="num muted amount">{size(l.bytes)}</span></div>
    {/each}
    <p class="muted advice">{c.advice}{#if c.location}&nbsp;<button class="link" onclick={() => open(c)}>Ouvrir le dossier</button>{/if}</p>
  </section>
{/snippet}

<div class="screen">
  <main>
    <div class="head">
      <h1>Nettoyage</h1>
      <span class="key muted"><span><i></i>Récupérable</span>{#if check.length}<span><i class="pale"></i>À vérifier</span>{/if}<span><i class="kept"></i>Conservé</span></span>
    </div>
    {#each safe as c (c.id)}{@render group(c)}{:else}<p class="muted">Aucun cache à nettoyer sur ce disque.</p>{/each}
    {#if check.length}
      <h2 class="check">À vérifier avant de supprimer</h2>
      {#each check as c (c.id)}{@render group(c)}{/each}
    {/if}
  </main>
  <aside>
    <h2>Récupérable sans risque</h2>
    <p class="hero total">{size(total)}</p>
    <div class="row"><span>Espace libre aujourd’hui</span><span class="num">{size(report.free)}</span></div>
    <div class="row"><span>Espace libre après nettoyage</span><span class="num strong">{size(report.free + total)}</span></div>
    {#if toCheck > 0}<div class="row"><span>À vérifier en plus</span><span class="num">{size(toCheck)}</span></div>{/if}
    <h2 class="always">Toujours conservé</h2>
    <ul>
      <li>Comptes, messages et mots de passe</li>
      <li>Sauvegardes de jeux</li>
      <li>Caches des jeux récents</li>
      <li>Fichiers temporaires des deux derniers jours</li>
    </ul>
    <div class="end">
      {#if failed}<p role="alert" class="failed">{failed}</p>{/if}
      <p class="muted small">Cette version analyse seulement : rien n’est supprimé. Le nettoyage arrivera ensuite.</p>
    </div>
  </aside>
</div>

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
  .check { margin: 24px 0 12px; }
  .total { margin: 4px 0 16px; }
  .strong { font-weight: 600; }
  .always { margin-top: 24px; }
  ul { margin-top: 8px; list-style: none; display: flex; flex-direction: column; gap: 8px; }
  .failed { color: var(--alert); }
</style>
