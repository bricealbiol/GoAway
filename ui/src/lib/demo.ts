// Données inventées, pour travailler l'interface dans un navigateur. Absent de l'application.
import { DAY, GO } from "./format";
import type { AppInfo, Cache, Category, Contents, Drive, Item, Leftover, Outcome, Progress, Removed, Report, WindowsDone, WindowsFound, WindowsStep } from "./types";

const now = Math.floor(Date.now() / 1000);
const params = new URLSearchParams(location.search);

const app = (name: string, kind: AppInfo["kind"], go: number, days: number | null, dir: string): AppInfo => ({
  id: name.toLowerCase(), name, kind, publisher: kind === "game" ? null : "Éditeur", location: dir, bytes: go * GO,
  sizeFrom: name === "Montage vidéo" ? "declared" : "measured", lastUsed: days === null ? null : now - days * DAY,
  useFrom: days === null ? "unknown" : kind === "game" ? "steam" : days === 0 ? "running" : "windows",
  way: kind === "game" ? "steam" : name === "Messagerie" ? "none" : name === "Éditeur photo" ? "store" : "windows",
});
const steam = (n: string) => `C:\\Program Files (x86)\\Steam\\steamapps\\common\\${n}`;

const apps: AppInfo[] = [
  app("Rallye Nord", "game", 48, 1, steam("Rallye Nord")),
  app("Vallée Perdue", "game", 31, 21, steam("Vallée Perdue")),
  app("Citadelle 4", "game", 22, 244, steam("Citadelle 4")),
  app("Arène Zéro", "game", 17, 5, steam("Arène Zéro")),
  app("Montage vidéo", "software", 9, null, "C:\\Program Files\\Montage"),
  app("Suite bureautique", "software", 6, 0, "C:\\Program Files\\Suite"),
  app("Éditeur photo", "software", 4, 45, "C:\\Program Files\\Photo"),
  app("Navigateur web", "software", 3, 0, "C:\\Program Files\\Navigateur"),
  app("Discord", "software", 0.9, 0, "C:\\Users\\lea\\AppData\\Local\\Discord"),
  app("Logiciel du casque", "software", 0.6, 420, "C:\\Program Files\\Casque"),
  app("Messagerie", "software", 0.3, 2, "C:\\Program Files\\Messagerie"),
];

const cache = (id: string, name: string, detail: string, safe: boolean, lines: [string, number, boolean][]): Cache => ({
  id, name, detail, safe, advice: "Recréés au prochain lancement du jeu, avec de possibles saccades pendant les premières minutes.", location: `C:\\${id}`,
  removable: lines.filter((l) => l[2]).reduce((t, l) => t + l[1] * GO, 0), kept: lines.filter((l) => !l[2]).reduce((t, l) => t + l[1] * GO, 0),
  lines: lines.map(([label, go, removable]) => ({ label, bytes: go * GO, removable })),
});

const caches: Cache[] = [
  cache("shaders-nvidia", "Caches de shaders NVIDIA", "Triés par date", true, [["Non modifiés depuis 3 mois", 5, true], ["Modifiés récemment", 2, false]]),
  cache("shaders-steam", "Caches de shaders Steam", "Triés par jeu", true, [["Citadelle 4", 1.2, true], ["Jeux désinstallés", 0.8, true], ["Rallye Nord", 0.6, false], ["Arène Zéro", 0.4, false]]),
  cache("navigateurs", "Caches des navigateurs", "Images et pages gardées en réserve", true, [["Google Chrome", 1.4, true], ["Firefox", 0.6, true]]),
  cache("caches-applis", "Caches des applications", "Images et fichiers gardés en réserve", true, [["Discord", 3, true]]),
  cache("windows-update", "Windows Update", "Fichiers d’installation téléchargés", false, [["Téléchargés depuis plus de 14 jours", 0.7, true]]),
  cache("temporaires", "Fichiers temporaires", "Laissés par des applications", true, [["Non modifiés depuis 2 jours", 7, true], ["Récents", 1, false]]),
  cache("corbeille", "Corbeille", "Fichiers déjà jetés", false, [["Contenu de la corbeille", 1.8, true]]),
];

caches.find((c) => c.id === "temporaires")!.alike = { count: 14, bytes: 2.4 * GO, sample: "moteur-video.dll" };
caches.find((c) => c.id === "temporaires")!.biggest = ([["Clips", 4.1], ["Export vidéo", 1.6], ["{3F2504E0-4F89-11D3-9A0C-0305E82C3301}", 0.4]] as const).map(([label, go]) => ({ label, bytes: go * GO, removable: true }));

const it = (id: string, label: string, category: Category, go: number, detail: string | null = null): Item => ({ id, label, category, bytes: go * GO, detail, location: null });
const folder = (path: string, go: number, category: Category = "apps"): Item => ({ ...it(`sous:${path.toLowerCase()}`, path.split("\\").at(-1)!, category, go, path), location: `C:\\${path}` });
const items: Item[] = [
  ...apps.map((a) => it(`app:${a.id}`, a.name, a.name === "Citadelle 4" ? "review" : a.kind === "game" ? "games" : "apps", a.bytes / GO)),
  ...caches.map((c) => it(`cache:${c.id}`, c.name, c.safe ? "removable" : "review", c.removable / GO, c.detail)),
  it("windows-systeme", "Système", "windows", 14, "Le dossier C:\\Windows, sans ce qui a son propre bloc"),
  it("windows-pilotes", "Pilotes", "windows", 3, "Pilotes de votre matériel, parfois en plusieurs versions"),
  it("protege", "Protégé par Windows", "windows", 5, "Points de restauration, index du disque et dossiers que Windows ne laisse pas lire"),
  it("veille", "Veille prolongée", "windows", 6.4), it("memoire-virtuelle", "Mémoire virtuelle", "windows", 4.5),
  it("dossier:videos", "Vidéos", "files", 15), it("dossier:images", "Images", "files", 9), it("dossier:documents", "Documents", "files", 4), it("compte", "Autres fichiers du compte", "files", 2.3),
  ...[folder("AppData\\Local\\Vieux jeu", 2.9, "review"), folder("AppData\\Roaming\\Ancien lecteur", 0.6, "review")].map((i) => ({ ...i, orphan: true, group: "Restes d’applications" })),
  ...[folder("AppData\\Local\\Nacre", 2.4), folder("ProgramData\\Nacre Corporation", 1.6), folder("Program Files\\Nacre", 0.7)].map((i) => ({ ...i, group: "Nacre" })),
  { ...folder("AppData\\Roaming\\Discord", 1.8), app: "discord", group: "Discord" },
  it("donnees-applis", "Données des applications", "apps", 0.8), it("autres-programmes", "Autres programmes", "apps", 2.1), it("donnees-communes", "Données communes", "apps", 1.1),
];
Object.assign(items.find((i) => i.id === "app:discord")!, { group: "Discord" });
apps.find((a) => a.id === "discord")!.data = 1.8 * GO;
const used = items.reduce((t, i) => t + i.bytes, 0);
const free = Number(params.get("libre") ?? 2) * GO;
const first = params.has("premiere");

const report: Report = {
  drive: "C:", at: now, durationMs: 14_200, total: used + free, free, files: 612_408, denied: 41, items, apps, caches,
  trend: first
    ? { points: [{ at: now, free }], since: null, freeDelta: 0, changes: [] }
    : {
        points: [19, 18, 18, 17, 15, 14, 13, 13, 9, 5].map((g, i) => ({ at: now - (13 - i * 1.3) * DAY, free: g * GO })).concat({ at: now, free }),
        since: now - 7 * DAY, freeDelta: -11 * GO,
        changes: [
          { id: "app:rallye nord", label: "Rallye Nord", category: "games", delta: 4 * GO },
          { id: "cache:temporaires", label: "Fichiers temporaires", category: "removable", delta: 4 * GO },
          { id: "cache:caches-applis", label: "Caches des applications", category: "removable", delta: 3 * GO },
        ],
      },
};

const leftovers: Leftover[] = [
  { id: 0, path: "C:\\Users\\lea\\AppData\\Roaming\\Discord\\app", bytes: 1.4 * GO, sure: true, admin: false, why: "Données de l’application" },
  { id: 1, path: "C:\\Users\\lea\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Discord.lnk", bytes: 2000, sure: true, admin: false, why: "Raccourci" },
  { id: 2, path: "HKEY_CURRENT_USER\\Software\\Discord", bytes: 0, sure: true, admin: false, why: "Réglages dans le registre" },
  { id: 4, path: "Service : Mise à jour de Discord", bytes: 0, sure: true, admin: true, why: "Son programme n’existe plus" },
  { id: 5, path: "Pare-feu : règles pour Discord.exe et un autre", bytes: 0, sure: true, admin: true, why: "Son programme n’existe plus" },
  { id: 3, path: "C:\\Users\\lea\\AppData\\Roaming\\Discord\\UserData", bytes: 0.4 * GO, sure: false, admin: false, why: "Contient sans doute des sauvegardes ou des réglages" },
];
let removing = "";
let asked = 0;
function removed(id: string, bytes: number, ids: number[]): Removed {
  const without = (i: Item) => i.id !== id && i.id !== `app:${id}` && i.app !== id;
  const gone = items.filter((i) => !without(i)).reduce((t, i) => t + i.bytes, 0);
  return {
    report: { ...report, free: free + gone, items: items.filter(without), apps: apps.filter((a) => a.id !== id) },
    freed: bytes,
    binned: { bytes: leftovers.filter((l) => ids.includes(l.id)).reduce((t, l) => t + l.bytes, 0), count: ids.length, failed: params.has("sans-droits") ? leftovers.filter((l) => l.admin).map((l) => l.path) : [], note: params.has("sans-droits") ? "Sans votre autorisation, GoAway ne touche pas à Windows." : null },
  };
}

let listener: (p: Progress) => void = () => {};
let stopped = false;
let windowsListener: (s: WindowsStep) => void = () => {};
export function onWindowsStep(handler: (s: WindowsStep) => void) {
  windowsListener = handler;
  return () => (windowsListener = () => {});
}
const inWindows: WindowsFound[] = [
  { task: "crashes", bytes: 2.8 * GO, exact: true, count: 3, lines: [{ label: "MEMORY.DMP", bytes: 1.9 * GO, at: now - 40 * DAY }, { label: "WATCHDOG-20261104-1812.dmp", bytes: 0.6 * GO, at: now - 44 * DAY }, { label: "USBHUB3-20260902-0911.dmp", bytes: 0.3 * GO, at: now - 107 * DAY }] },
  { task: "sharing", bytes: 1.1 * GO, exact: true, count: 1, lines: [] },
  { task: "drivers", bytes: 4.6 * GO, exact: true, count: 2, lines: [{ label: "Nacre, affichage, version 31.0.15.8129 du 12/06/2026", bytes: 2.4 * GO, at: null }, { label: "Nacre, affichage, version 31.0.15.7640 du 02/03/2026", bytes: 2.2 * GO, at: null }] },
  { task: "restore", bytes: 12 * GO, exact: false, count: 2, lines: [{ label: "Windows Update", bytes: null, at: now - 9 * DAY }, { label: "Installation d’un pilote", bytes: null, at: now - 21 * DAY }] },
  { task: "components", bytes: null, exact: false, count: 3, lines: [] },
];
let updateListener: (part: number | null) => void = () => {};
export function onUpdateProgress(handler: (part: number | null) => void) {
  updateListener = handler;
  return () => (updateListener = () => {});
}

export function onProgress(handler: (p: Progress) => void) {
  listener = handler;
  return () => (listener = () => {});
}

export async function call(command: string, args?: Record<string, unknown>): Promise<unknown> {
  if (command === "drives") return [{ path: "C:\\", total: used + free, free }, { path: "D:\\", total: 931 * GO, free: 412 * GO }] satisfies Drive[];
  // « ?rapport=/x.json » : un vrai rapport, donné par le script qui prend les captures.
  if (command === "last_report") return params.has("vide") ? null : params.has("rapport") ? (await fetch(params.get("rapport")!)).json() : report;
  if (command === "contents") {
    await new Promise((r) => setTimeout(r, 200));
    const deep = (args as { trail: string[] }).trail.length;
    if (deep > 1) return { parts: [{ name: "archive.pak", bytes: 1.2 * GO, folder: false }], otherCount: 0, otherBytes: 0 } satisfies Contents;
    return { parts: [["Installateurs", 1.9, true], ["Téléchargements", 0.6, true], ["journal complet de la dernière installation.log", 0.2, false]].map(([name, go, folder]) => ({ name: name as string, bytes: (go as number) * GO, folder: folder as boolean })), otherCount: 18, otherBytes: 0.1 * GO } satisfies Contents;
  }
  if (command === "cancel") stopped = true;
  if (command === "check_update") return params.has("maj") ? { version: "0.6.0", notes: "Analyse plus rapide" } : null;
  if (command === "install_update") {
    for (let i = 1; i <= 20; i++) {
      await new Promise((r) => setTimeout(r, 60));
      updateListener(i / 20);
    }
    throw "La mise à jour n’a pas pu être installée : pas de connexion.";
  }
  if (command === "empty_bin") {
    const without = { ...report, free: free + 1.8 * GO, caches: caches.filter((c) => c.id !== "corbeille"), items: items.filter((i) => i.id !== "cache:corbeille") };
    return { report: without, freed: 1.8 * GO, binned: { bytes: 0, count: 0, failed: [], note: null } } satisfies Removed;
  }
  if (command === "look_windows" || command === "clean_windows") {
    if (params.has("refus")) throw "Sans votre autorisation, GoAway ne peut pas regarder dans Windows.";
    const tasks = command === "look_windows" ? inWindows.map((f) => f.task) : (args as { tasks: string[] }).tasks;
    const steps = Number(params.get("etapes") ?? 12);
    for (const { task, exact } of inWindows.filter((f) => tasks.includes(f.task)))
      for (let i = 0; i <= steps; i++) {
        windowsListener({ task, percent: exact ? null : (i / steps) * 100 });
        await new Promise((r) => setTimeout(r, 40));
      }
    if (command === "look_windows") return params.has("propre") ? [] : inWindows;
    const done: WindowsDone[] = inWindows.filter((f) => tasks.includes(f.task)).map((f) => ({ task: f.task, bytes: f.bytes === null ? 1.4 * GO : f.exact ? f.bytes : f.bytes * 0.6, error: f.task === "drivers" ? "1 pilote est resté : Windows s’en sert encore." : null }));
    return { report: { ...report, free: free + done.reduce((t, d) => t + d.bytes, 0) }, done };
  }
  if (command === "uninstall") {
    if (params.has("refus")) throw "Désinstallation annulée.";
    removing = (args as { id: string }).id;
    asked = 0;
  }
  if (command === "uninstall_state") return { installed: params.has("bloque") || ++asked < 2, running: !params.has("bloque") && asked < 2 };
  if (command === "find_leftovers") return params.has("propre") ? [] : leftovers;
  if (command === "finish_uninstall") return removed(removing, 0.9 * GO, (args as { ids: number[] }).ids);
  if (command === "discard_folder") return removed((args as { id: string }).id, 0, [0]);
  if (command === "prepare") return { report, open: params.has("ouverts") ? ["Google Chrome", "Discord"] : [] };
  if (command === "clean") {
    const { caches: ids, keep } = args as { caches: string[]; keep: string[] };
    stopped = false;
    const gone = (c: Cache) => (ids.includes(c.id) ? c.removable - (c.biggest ?? []).filter((b) => keep.includes(b.label)).reduce((t, b) => t + b.bytes, 0) : 0);
    const bytes = caches.reduce((t, c) => t + gone(c), 0);
    const steps = Number(params.get("etapes") ?? 30);
    let i = 0;
    for (; i < steps && !stopped; i++) {
      await new Promise((r) => setTimeout(r, 60));
      listener({ files: Math.round((48_211 * i) / steps), bytes: (bytes * i) / steps });
    }
    const left = caches.map((c) => ({ ...c, removable: c.removable - gone(c), lines: c.lines.filter((l) => !l.removable || !gone(c)), biggest: c.biggest?.filter((b) => keep.includes(b.label)) }));
    const after = { ...report, free: free + bytes, caches: left.filter((c) => c.removable + c.kept > 0), items: items.filter((x) => !ids.some((id) => x.id === `cache:${id}`)) };
    return { report: after, outcome: { files: 48_211, bytes, leftFiles: 37, leftBytes: 0.2 * GO, open: params.has("ouverts") ? ["Google Chrome", "Discord"] : [], stopped } satisfies Outcome };
  }
  if (command === "analyse") {
    if (params.has("erreur")) throw "Impossible de lire ce disque : accès refusé.";
    stopped = false;
    const steps = Number(params.get("etapes") ?? 40);
    for (let i = 1; i <= steps && !stopped; i++) {
      await new Promise((r) => setTimeout(r, 60));
      listener({ files: Math.round((612_408 * i) / steps), bytes: (used * 0.93 * i) / steps });
    }
    return stopped ? null : { ...report, at: Math.floor(Date.now() / 1000) };
  }
  return undefined;
}
