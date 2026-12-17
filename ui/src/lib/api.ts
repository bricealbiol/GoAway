import type { Drive, Progress, Report } from "./types";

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
/** Ouvre l'Explorateur sur une application ou un cache du dernier rapport. */
export const reveal = (kind: "app" | "cache", id: string) => call<void>("reveal", { kind, id });

export async function onProgress(handler: (p: Progress) => void): Promise<() => void> {
  if (!inApp) return import.meta.env.DEV ? (await import("./demo")).onProgress(handler) : () => {};
  return (await import("@tauri-apps/api/event")).listen<Progress>("progress", (e) => handler(e.payload));
}

export async function windowAction(action: "minimize" | "toggleMaximize" | "close") {
  if (inApp) await (await import("@tauri-apps/api/window")).getCurrentWindow()[action]();
}
