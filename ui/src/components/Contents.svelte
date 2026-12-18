<script lang="ts">
  import { contents } from "../lib/api";
  import { size } from "../lib/format";
  import type { Contents } from "../lib/types";

  let { kind, id }: { kind: "app" | "item"; id: string } = $props();

  /** Sous-dossiers où l'on est entré. */
  let trail = $state.raw<string[]>([]);
  let found = $state.raw<Contents | null>(null);
  let failed = $state("");
  let shown = "";
  const biggest = $derived(Math.max(1, ...(found?.parts ?? []).map((p) => p.bytes), found?.otherBytes ?? 0));

  async function load(to: string[]) {
    trail = to;
    found = null;
    failed = "";
    const asked = (shown = JSON.stringify([kind, id, to]));
    try {
      const now = await contents(kind, id, to);
      // Une réponse lente ne doit pas remplacer celle du dossier ouvert depuis.
      if (asked === shown) found = now;
    } catch (e) {
      if (asked === shown) failed = String(e);
    }
  }
  $effect(() => {
    void [kind, id];
    load([]);
  });
</script>

<h2>Ce qu’il y a dedans</h2>
{#if trail.length}
  <p class="where"><button class="link" onclick={() => load(trail.slice(0, -1))}>Remonter</button><span class="muted" title={trail.join("\\")}>{trail.at(-1)}</span></p>
{/if}
{#if failed}
  <p class="muted">{failed}</p>
{:else if !found}
  <p class="muted" aria-live="polite">Mesure en cours…</p>
{:else if !found.parts.length}
  <p class="muted">Rien qui prenne de la place.</p>
{:else}
  {#each found.parts as p (p.name)}
    <div class="part">
      {#if p.folder}<button title="Entrer dans {p.name}" onclick={() => load([...trail, p.name])}>{p.name}</button>{:else}<span title={p.name}>{p.name}</span>{/if}
      <span class="num">{size(p.bytes)}</span>
      <i aria-hidden="true"><b style:width="{(p.bytes / biggest) * 100}%"></b></i>
    </div>
  {/each}
  {#if found.otherCount}
    <div class="part"><span class="muted">{found.otherCount} autres</span><span class="num muted">{size(found.otherBytes)}</span><i aria-hidden="true"><b style:width="{(found.otherBytes / biggest) * 100}%"></b></i></div>
  {/if}
{/if}

<style>
  h2 { margin: 24px 0 4px; }
  .where { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .where span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .part { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 2px 12px; padding: 6px 0; }
  .part > :first-child { padding: 0; border: 0; background: none; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .part > button:hover { color: var(--accent); text-decoration: underline; text-underline-offset: 2px; }
  i { grid-column: 1 / -1; height: 3px; border-radius: 2px; background: var(--soft); overflow: hidden; }
  b { display: block; height: 100%; border-radius: 2px; background: var(--accent); }
</style>
