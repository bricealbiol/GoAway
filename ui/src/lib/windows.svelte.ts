// Nettoyage de Windows : gardé ici, pour continuer quand on change d'onglet.
import * as api from "./api";
import type { Report, Task, WindowsDone, WindowsFound, WindowsStep } from "./types";

export const TASKS: Record<Task, { name: string; detail: string; after: string }> = {
  crashes: {
    name: "Copies de mémoire des plantages",
    detail: "Enregistrées lors d’un écran bleu ou d’un blocage, il y a plus d’un jour",
    after: "Elles servent seulement à chercher la cause d’un plantage.",
  },
  updates: { name: "Vieilles mises à jour téléchargées", detail: "Depuis plus de 14 jours", after: "Windows télécharge de nouveau ce dont il a besoin." },
  sharing: { name: "Réserve de mises à jour", detail: "Gardées pour les envoyer à d’autres PC", after: "Windows remplira cette réserve plus tard s’il en a besoin." },
  drivers: {
    name: "Anciens pilotes",
    detail: "Remplacés par un plus récent, et aucun appareil ne s’en sert",
    after: "Pour ces appareils, Windows ne proposera plus de revenir à la version précédente.",
  },
  components: {
    name: "Composants remplacés",
    detail: "Anciennes versions gardées après les mises à jour de Windows",
    after: "Windows conseille ce nettoyage, mais ne dit pas d’avance ce qu’il rendra. Les mises à jour actuelles peuvent toujours être désinstallées.",
  },
  restore: {
    name: "Anciens points de restauration",
    detail: "Le plus récent est toujours gardé",
    after: "Vous ne pourrez plus ramener le PC à un état d’avant ce dernier point.",
  },
};

interface State {
  phase: "idle" | "looking" | "found" | "cleaning" | "done";
  step: WindowsStep | null;
  found: WindowsFound[];
  picked: Partial<Record<Task, boolean>>;
  done: WindowsDone[];
  error: string;
}
export const windows = $state<State>({ phase: "idle", step: null, found: [], picked: {}, done: [], error: "" });
export const working = () => windows.phase === "looking" || windows.phase === "cleaning";

/** Avance pas à pas pendant `work`, puis revient à `back` en cas d'échec. */
async function follow<T>(phase: "looking" | "cleaning", back: State["phase"], work: () => Promise<T>): Promise<T | null> {
  windows.phase = phase;
  windows.step = null;
  windows.error = "";
  const stop = await api.onWindowsStep((s) => (windows.step = s));
  try {
    return await work();
  } catch (e) {
    windows.error = typeof e === "string" ? e : "Le nettoyage de Windows a échoué. Relancez la recherche.";
    windows.phase = back;
    return null;
  } finally {
    stop();
  }
}

export async function look() {
  if (working()) return;
  const found = await follow("looking", "idle", api.lookWindows);
  if (!found) return;
  windows.found = found;
  // Les points de restauration sont un filet de sécurité : à la personne de les cocher.
  windows.picked = Object.fromEntries(found.map((f) => [f.task, f.task !== "restore"]));
  windows.phase = "found";
}

export async function clean(): Promise<Report | null> {
  const tasks = windows.found.filter((f) => windows.picked[f.task]).map((f) => f.task);
  if (working() || !tasks.length) return null;
  const result = await follow("cleaning", "idle", () => api.cleanWindows(tasks));
  if (!result) return null;
  windows.done = result.done;
  windows.phase = "done";
  return result.report;
}
