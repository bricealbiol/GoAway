<script lang="ts">
  import { reveal } from "../lib/api";
  import { ago, count, date, DAY, isIdle, size } from "../lib/format";
  import type { AppInfo, Report } from "../lib/types";

  let { report, selected = $bindable() }: { report: Report; selected: string } = $props();

  type Sort = "name" | "used" | "size";
  let sort = $state<Sort>("used");
  let reverse = $state(false);
  let search = $state("");
  let idleOnly = $state(false);
  let failed = $state("");

  const idle = (a: AppInfo) => isIdle(a.lastUsed, report.at);
  // Sans date connue : à la fin, jamais parmi les oubliées.
  const age = (a: AppInfo) => (a.lastUsed === null ? -1 : report.at - a.lastUsed);
  const compare: Record<Sort, (a: AppInfo, b: AppInfo) => number> = {
    name: (a, b) => a.name.localeCompare(b.name, "fr"),
    used: (a, b) => age(b) - age(a) || b.bytes - a.bytes,
    size: (a, b) => b.bytes - a.bytes,
  };
  const plain = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const list = $derived.by(() => {
    const q = plain(search.trim());
    const l = report.apps.filter((a) => (!idleOnly || idle(a)) && plain(a.name).includes(q)).sort(compare[sort]);
    return reverse ? l.reverse() : l;
  });
  const total = $derived(list.reduce((t, a) => t + a.bytes, 0));
  const biggest = $derived(Math.max(1, ...report.apps.map((a) => a.bytes)));
  const app = $derived(report.apps.find((a) => a.id === selected) ?? list[0]);

  // Frise : les douze derniers mois.
  const SPAN = 365 * DAY;
  const at = (t: number) => Math.max(0, Math.min(100, 100 - ((report.at - t) / SPAN) * 100));
  const ticks = $derived(
    [9, 6, 3].map((n) => {
      const d = new Date(report.at * 1000);
      const m = new Date(d.getFullYear(), d.getMonth() - n, 1);
      return { x: at(m.getTime() / 1000), label: m.toLocaleDateString("fr-FR", { month: "short" }) };
    }),
  );

  function by(s: Sort) {
    reverse = s === sort ? !reverse : false;
    sort = s;
  }

  const source = (a: AppInfo) =>
    ({
      running: "Ouverte pendant l’analyse.",
      steam: "Date donnée par Steam.",
      windows: "Date donnée par l’historique de Windows.",
      unknown: "Windows n’a gardé aucune trace de lancement. Cela ne veut pas dire que l’application est inutilisée.",
    })[a.useFrom];

  async function open(a: AppInfo) {
    failed = "";
    try {
      await reveal("app", a.id);
    } catch (e) {
      failed = String(e);
    }
  }
</script>

{#snippet head(key: Sort, label: string)}
  <button class="sort" class:on={sort === key} onclick={() => by(key)}>
    {label}<svg width="8" height="8" viewBox="0 0 8 8" aria-hidden="true" class:up={reverse}><path d="M1 2.5l3 3 3-3" /></svg>
  </button>
{/snippet}

<div class="screen">
  <main>
    <div class="tools">
      <h1>Applications</h1>
      <span class="muted num">{count(list.length)} {list.length > 1 ? "installées" : "installée"}, {size(total)}</span>
      <label><input type="checkbox" bind:checked={idleOnly} />Inutilisées depuis 6 mois</label>
      <input type="search" placeholder="Rechercher" aria-label="Rechercher une application" bind:value={search} />
    </div>
    {#if list.length}
      <table>
        <colgroup><col style="width: 29%" /><col style="width: 29%" /><col style="width: 20%" /><col style="width: 22%" /></colgroup>
        <thead>
          <tr>
            <th scope="col" aria-sort={sort === "name" ? (reverse ? "descending" : "ascending") : "none"}>{@render head("name", "Nom")}</th>
            <th scope="col"><span class="axis">{#each ticks as t (t.label)}<i style:left="{t.x}%">{t.label}</i>{/each}<i class="today">auj.</i></span></th>
            <th scope="col" aria-sort={sort === "used" ? (reverse ? "descending" : "ascending") : "none"}>{@render head("used", "Dernière utilisation")}</th>
            <th scope="col" aria-sort={sort === "size" ? (reverse ? "ascending" : "descending") : "none"}>{@render head("size", "Taille")}</th>
          </tr>
        </thead>
        <tbody>
          {#each list as a (a.id)}
            <tr class:selected={a.id === app?.id} class:idle={idle(a)} onclick={() => (selected = a.id)}>
              <th scope="row"><button class="name" aria-pressed={a.id === app?.id}>{a.name}<span class="small">{a.kind === "game" ? "Jeu" : "Logiciel"}</span></button></th>
              <td>
                <span class="line" aria-hidden="true">
                  {#each ticks as t (t.label)}<i class="tick" style:left="{t.x}%"></i>{/each}
                  {#if a.lastUsed !== null}<i class="span" style:left="{at(a.lastUsed)}%"></i><i class="dot" style:left="{at(a.lastUsed)}%"></i>{/if}
                </span>
              </td>
              <td class="num">{#if a.lastUsed !== null}{date(a.lastUsed)}<span class="small">{ago(a.lastUsed, report.at)}</span>{:else}Inconnue<span class="small">Aucune trace</span>{/if}</td>
              <td><span class="size"><span class="num">{size(a.bytes)}</span><i><b style:width="{(a.bytes / biggest) * 100}%"></b></i></span></td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="muted empty">{search ? `Aucune application ne contient « ${search} ».` : idleOnly ? "Aucune application inutilisée depuis 6 mois." : "Aucune application trouvée sur ce disque."}</p>
    {/if}
  </main>
  <aside>
    {#if app}
      <h2>{app.name}</h2>
      <p class="hero total">{size(app.bytes)}</p>
      <div class="row"><span>Type</span><span>{app.kind === "game" ? "Jeu" : "Logiciel"}</span></div>
      {#if app.publisher}<div class="row"><span>Éditeur</span><span class="value">{app.publisher}</span></div>{/if}
      <div class="row"><span>Dernière utilisation</span><span class="num">{app.lastUsed === null ? "Inconnue" : date(app.lastUsed)}</span></div>
      <p class="muted note">{source(app)}</p>
      {#if app.sizeFrom === "declared"}<p class="muted note">Taille annoncée par l’installateur : le dossier n’a pas été trouvé.</p>{/if}
      {#if app.location}
        <h2 class="place">Emplacement</h2>
        <p class="select-text">{#each app.location.split("\\") as part, i (i)}{#if i}\<wbr />{/if}{part}{/each}</p>
      {/if}
      <div class="end">
        {#if failed}<p role="alert" class="failed">{failed}</p>{/if}
        {#if app.location}<button class="btn" onclick={() => open(app)}>Ouvrir l’emplacement</button>{/if}
        <p class="muted small">Cette version analyse seulement. La désinstallation arrivera ensuite.</p>
      </div>
    {/if}
  </aside>
</div>

<style>
  .tools { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 20px; margin-bottom: 16px; }
  label { margin-left: auto; display: flex; align-items: center; gap: 8px; min-height: 36px; cursor: pointer; }
  input[type="checkbox"] { width: 16px; height: 16px; margin: 0; accent-color: var(--accent); }
  input[type="search"] { width: 200px; height: 36px; padding: 0 12px; border: 1px solid var(--rule); border-radius: 6px; background: #fff; user-select: text; -webkit-user-select: text; }
  table { width: 100%; min-width: 560px; border-collapse: separate; border-spacing: 0; table-layout: fixed; }
  th, td { padding: 2px 12px; text-align: left; font-weight: 400; border-bottom: 1px solid var(--soft); }
  thead th { position: sticky; top: -28px; z-index: 1; height: 30px; background: #fff; border-color: var(--rule); font-size: 13px; color: var(--muted); }
  tbody tr { height: 46px; cursor: pointer; }
  tbody tr:hover > * { background: #f6f8f8; }
  tbody .selected > * { background: var(--accent-tint) !important; }
  .sort { display: inline-flex; align-items: center; gap: 6px; padding: 4px 0; border: 0; background: none; white-space: nowrap; }
  .sort.on { color: var(--ink); }
  .sort svg { fill: none; stroke: currentColor; stroke-width: 1.4; opacity: 0; }
  .sort.on svg { opacity: 1; }
  .up { transform: rotate(180deg); }
  .name { display: block; width: 100%; padding: 2px 0; border: 0; background: none; text-align: left; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .axis, .line { position: relative; display: block; height: 18px; }
  .axis i { position: absolute; font-style: normal; transform: translateX(-50%); }
  .axis .today { right: 0; transform: none; }
  .line { height: 38px; }
  .line i { position: absolute; }
  .tick { top: 0; bottom: 0; width: 1px; background: var(--soft); }
  .span { top: 18px; right: 0; height: 3px; background: #8a979e; }
  .dot { top: 14px; width: 11px; height: 11px; margin-left: -6px; border-radius: 50%; background: #8a979e; }
  .idle .span, .idle .dot, .idle .size b { background: var(--accent); }
  .size { display: flex; align-items: center; gap: 10px; }
  .size > span { width: 56px; text-align: right; flex: none; }
  .size i { flex: 1; height: 8px; }
  .size b { display: block; height: 100%; min-width: 2px; border-radius: 0 2px 2px 0; background: #8a979e; }
  .empty { padding: 24px 0; }
  .total { margin: 4px 0 16px; }
  .value { text-align: right; overflow-wrap: anywhere; }
  .note { margin-top: 8px; }
  .place { margin-top: 24px; }
  .failed { color: var(--alert); }
</style>
