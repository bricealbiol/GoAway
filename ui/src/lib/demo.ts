// Données inventées, pour travailler l'interface dans un navigateur. Absent de l'application.
import { DAY, GO } from "./format";
import type { AppInfo, Cache, Category, Drive, Item, Outcome, Progress, Report } from "./types";

const now = Math.floor(Date.now() / 1000);
const params = new URLSearchParams(location.search);

const app = (name: string, kind: AppInfo["kind"], go: number, days: number | null, dir: string): AppInfo => ({
  id: name.toLowerCase(), name, kind, publisher: kind === "game" ? null : "Éditeur", location: dir, bytes: go * GO,
  sizeFrom: name === "Montage vidéo" ? "declared" : "measured", lastUsed: days === null ? null : now - days * DAY,
  useFrom: days === null ? "unknown" : kind === "game" ? "steam" : days === 0 ? "running" : "windows",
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

caches.find((c) => c.id === "temporaires")!.biggest = ([["Clips", 4.1], ["Export vidéo", 1.6], ["{3F2504E0-4F89-11D3-9A0C-0305E82C3301}", 0.4]] as const).map(([label, go]) => ({ label, bytes: go * GO, removable: true }));

const it = (id: string, label: string, category: Category, go: number, detail: string | null = null): Item => ({ id, label, category, bytes: go * GO, detail, location: null });
const folder = (path: string, go: number, category: Category = "apps"): Item => ({ ...it(`sous:${path.toLowerCase()}`, path.split("\\").at(-1)!, category, go, path), location: `C:\\${path}` });
const items: Item[] = [
  ...apps.map((a) => it(`app:${a.id}`, a.name, a.name === "Citadelle 4" ? "review" : a.kind === "game" ? "games" : "apps", a.bytes / GO)),
  ...caches.map((c) => it(`cache:${c.id}`, c.name, c.safe ? "removable" : "review", c.removable / GO, c.detail)),
  it("windows", "Windows", "windows", 22, "Système, points de restauration et dossiers protégés"),
  it("veille", "Veille prolongée", "windows", 6.4), it("memoire-virtuelle", "Mémoire virtuelle", "windows", 4.5),
  it("dossier:videos", "Vidéos", "files", 15), it("dossier:images", "Images", "files", 9), it("dossier:documents", "Documents", "files", 4), it("compte", "Autres fichiers du compte", "files", 2.3),
  folder("AppData\\Local\\Clips", 2.9), folder("AppData\\Roaming\\Studio", 1.8), folder("ProgramData\\Pilotes", 0.7),
  it("donnees-applis", "Données des applications", "apps", 0.8), it("autres-programmes", "Autres programmes", "apps", 2.1), it("donnees-communes", "Données communes", "apps", 1.1),
];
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

let listener: (p: Progress) => void = () => {};
let stopped = false;
export function onProgress(handler: (p: Progress) => void) {
  listener = handler;
  return () => (listener = () => {});
}

export async function call(command: string, args?: Record<string, unknown>): Promise<unknown> {
  if (command === "drives") return [{ path: "C:\\", total: used + free, free }, { path: "D:\\", total: 931 * GO, free: 412 * GO }] satisfies Drive[];
  if (command === "last_report") return params.has("vide") ? null : report;
  if (command === "cancel") stopped = true;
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
