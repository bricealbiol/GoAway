<script lang="ts">
  import { onMount, tick } from "svelte";
  import * as api from "./lib/api";
  import { working } from "./lib/windows.svelte";
  import type { AppInfo, Drive, Item, Outcome, Progress, Report } from "./lib/types";
  import Apps from "./components/Apps.svelte";
  import Cleanup from "./components/Cleanup.svelte";
  import Removal from "./components/Removal.svelte";
  import EmptyBin from "./components/EmptyBin.svelte";
  import UpdateNotice from "./components/UpdateNotice.svelte";
  import Overview from "./components/Overview.svelte";
  import TopBar, { type Tab } from "./components/TopBar.svelte";
  import Welcome from "./components/Welcome.svelte";

  let tab = $state<Tab>("overview");
  let ready = $state(false);
  let report = $state.raw<Report | null>(null);
  let drives = $state.raw<Drive[]>([]);
  let drive = $state("C:\\");
  let progress = $state.raw<Progress | null>(null);
  let cleaning = $state.raw<Progress | null>(null);
  let outcome = $state.raw<Outcome | null>(null);
  let removing = $state.raw<{ app: AppInfo } | { folder: Item } | null>(null);
  let emptying = $state(false);
  let error = $state("");
  let selectedApp = $state("");

  const message = (e: unknown) => (typeof e === "string" ? e : "L’analyse a échoué. Relancez-la ; si le problème revient, redémarrez GoAway.");

  onMount(() => {
    let stop = () => {};
    (async () => {
      // Abonné avant toute analyse, pour ne manquer aucun avancement.
      stop = await api.onProgress((p) => {
        if (progress) progress = p;
        else if (cleaning) cleaning = p;
      });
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
    if (progress || cleaning || working()) return;
    error = "";
    outcome = null;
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

  async function clean(caches: string[], keep: string[]) {
    if (progress || cleaning) return;
    outcome = null;
    cleaning = { files: 0, bytes: 0 };
    try {
      const done = await api.clean(caches, keep);
      report = done.report;
      outcome = done.outcome;
      drives = await api.drives();
    } finally {
      cleaning = null;
    }
  }

  function showApp(id: string) {
    selectedApp = id;
    tab = "apps";
  }

  async function showWindows() {
    tab = "cleanup";
    await tick();
    document.getElementById("windows")?.scrollIntoView({ block: "center" });
  }

  // Changer de disque affiche l'écran d'analyse, pas les chiffres de l'autre disque.
  const current = $derived(report && `${report.drive}\\` === drive ? report : null);
  const info = $derived(drives.find((d) => d.path === drive));
</script>

<TopBar bind:tab bind:drive {drives} report={current} busy={progress !== null || cleaning !== null || working()} onanalyse={analyse} />
<UpdateNotice />
{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if ready}
  {#if !current || progress}
    <Welcome {drive} {info} {progress} first={!report} onanalyse={analyse} oncancel={api.cancel} />
  {:else if tab === "overview"}
    <Overview report={current} onapp={showApp} oncleanup={() => (tab = "cleanup")} onwindows={showWindows} onuninstall={(app) => (removing = { app })} ondiscard={(folder) => (removing = { folder })} />
  {:else if tab === "apps"}
    <Apps report={current} bind:selected={selectedApp} onuninstall={(app) => (removing = { app })} />
  {:else}
    <Cleanup report={current} {cleaning} {outcome} onreport={(r) => (report = r)} onclean={clean} oncancel={api.cancel} onemptybin={() => (emptying = true)} />
  {/if}
{/if}
{#if removing}
  <Removal
    target={removing}
    onreport={(r) => (report = r)}
    onclose={async (bin) => {
      removing = null;
      emptying = bin;
      drives = await api.drives();
    }}
  />
{/if}
{#if emptying && current}
  <EmptyBin
    report={current}
    onreport={(r) => (report = r)}
    onclose={async () => {
      emptying = false;
      drives = await api.drives();
    }}
  />
{/if}

<style>
  :global(#app) { display: flex; flex-direction: column; }
  .error { padding: 10px 32px; background: #fbeceb; color: #8c1d18; }
</style>
