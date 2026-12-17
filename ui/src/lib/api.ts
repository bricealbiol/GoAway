import type { Drive, Leftover, Outcome, Progress, Removed, Report } from "./types";

/** Vrai dans l'application, faux dans un navigateur ordinaire. */
export const inApp = "__TAURI_INTERNALS__" in window;

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!inApp && import.meta.env.DEV) return (await import("./demo")).call(command, args) as Promise<T>;
  return (await import("@tauri-apps/api/core")).invoke<T>(command, args);
}

export const drives = () => call<Drive[]>("drives");
export const lastReport = () => call<Report | null>("last_report");
/** `null` si l'analyse a été annulée. */
export const analyse = (drive: string) => call<Report | null>("analyse", { drive });
export const cancel = () => call<void>("cancel");
/** Remesure les caches avant de demander confirmation, et dit quels programmes fermer. */
export const prepare = (caches: string[]) => call<{ report: Report; open: string[] }>("prepare", { caches });
/** Supprime définitivement ces caches, sauf les éléments nommés dans `keep`. */
export const clean = (caches: string[], keep: string[]) => call<{ report: Report; outcome: Outcome }>("clean", { caches, keep });
/** Ouvre le programme de désinstallation de cette application. */
export const uninstall = (id: string) => call<void>("uninstall", { id });
export const uninstallState = () => call<{ installed: boolean; running: boolean }>("uninstall_state");
export const findLeftovers = () => call<Leftover[]>("find_leftovers");
/** Met ces restes à la corbeille et termine la désinstallation. */
export const finishUninstall = (ids: number[]) => call<Removed>("finish_uninstall", { ids });
export const forgetUninstall = () => call<void>("forget_uninstall");
/** Met à la corbeille un dossier du rapport qui n'appartient à aucune application. */
export const discardFolder = (id: string) => call<Removed>("discard_folder", { id });
/** Ouvre l'Explorateur sur un dossier du dernier rapport. */
export const reveal = (kind: "app" | "cache" | "item", id: string) => call<void>("reveal", { kind, id });

export async function onProgress(handler: (p: Progress) => void): Promise<() => void> {
  if (!inApp) return import.meta.env.DEV ? (await import("./demo")).onProgress(handler) : () => {};
  return (await import("@tauri-apps/api/event")).listen<Progress>("progress", (e) => handler(e.payload));
}

export async function windowAction(action: "minimize" | "toggleMaximize" | "close") {
  if (inApp) await (await import("@tauri-apps/api/window")).getCurrentWindow()[action]();
}
