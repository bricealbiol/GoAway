<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "./lib/api";
  import type { Drive, Progress, Report } from "./lib/types";
  import Apps from "./components/Apps.svelte";
  import Cleanup from "./components/Cleanup.svelte";
  import Overview from "./components/Overview.svelte";
  import TopBar, { type Tab } from "./components/TopBar.svelte";
  import Welcome from "./components/Welcome.svelte";

  let tab = $state<Tab>("overview");
  let ready = $state(false);
  let report = $state.raw<Report | null>(null);
  let drives = $state.raw<Drive[]>([]);
  let drive = $state("C:\\");
  let progress = $state.raw<Progress | null>(null);
  let error = $state("");
  let selectedApp = $state("");

  const message = (e: unknown) => (typeof e === "string" ? e : "L’analyse a échoué. Relancez-la ; si le problème revient, redémarrez GoAway.");

  onMount(() => {
    let stop = () => {};
    (async () => {
      // Abonné avant toute analyse, pour ne manquer aucun avancement.
      stop = await api.onProgress((p) => { if (progress) progress = p; });
      const [list, last] = await Promise.all([api.drives(), api.lastReport()]);
      drives = list;
      report = last;
      const wanted = last ? `${last.drive}\\` : "C:\\";
      drive = (list.find((d) => d.path === wanted) ?? list[0])?.path ?? "C:\\";
    })()
      .catch((e) => (error = message(e)))
      .finally(() => (ready = true));
    return () => stop();
  });

  async function analyse() {
    if (progress) return;
    error = "";
    progress = { files: 0, bytes: 0 };
    try {
      const r = await api.analyse(drive);
      if (r) report = r;
      drives = await api.drives();
    } catch (e) {
      error = message(e);
    } finally {
      progress = null;
    }
  }

  function showApp(id: string) {
    selectedApp = id;
    tab = "apps";
  }

  // Changer de disque affiche l'écran d'analyse, pas les chiffres de l'autre disque.
  const current = $derived(report && `${report.drive}\\` === drive ? report : null);
  const info = $derived(drives.find((d) => d.path === drive));
</script>

<TopBar bind:tab bind:drive {drives} report={current} busy={progress !== null} onanalyse={analyse} />
{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if ready}
  {#if !current || progress}
    <Welcome {drive} {info} {progress} first={!report} onanalyse={analyse} oncancel={api.cancel} />
  {:else if tab === "overview"}
    <Overview report={current} onapp={showApp} oncleanup={() => (tab = "cleanup")} />
  {:else if tab === "apps"}
    <Apps report={current} bind:selected={selectedApp} />
  {:else}
    <Cleanup report={current} />
  {/if}
{/if}

<style>
  :global(#app) { display: flex; flex-direction: column; }
  .error { padding: 10px 32px; background: #fbeceb; color: #8c1d18; }
</style>
