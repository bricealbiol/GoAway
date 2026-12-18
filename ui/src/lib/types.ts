// Miroir des types Rust de `goaway-core`.

export type Category = "windows" | "games" | "apps" | "files" | "review" | "removable";

export interface Item {
  id: string;
  label: string;
  category: Category;
  bytes: number;
  detail: string | null;
  location: string | null;
  /** Application installée à qui ce dossier semble appartenir. */
  app?: string | null;
  /** Dossier de données sans application connue. */
  orphan?: boolean;
  /** Nom commun aux blocs d'un même programme ou d'un même éditeur. */
  group?: string | null;
}

export interface AppInfo {
  id: string;
  name: string;
  kind: "game" | "software";
  publisher: string | null;
  location: string | null;
  bytes: number;
  /** Place prise par ses dossiers de données, en plus de `bytes`. Absent des anciens rapports. */
  data?: number;
  sizeFrom: "measured" | "declared" | "unknown";
  lastUsed: number | null;
  useFrom: "running" | "steam" | "windows" | "unknown";
  /** Qui la désinstalle. Absent des anciens rapports. */
  way?: "windows" | "steam" | "epic" | "xbox" | "store" | "none";
}

/** Ce qu'une application désinstallée a laissé. */
export interface Leftover {
  id: number;
  path: string;
  bytes: number;
  sure: boolean;
  /** Windows demandera l'autorisation pour l'enlever. */
  admin: boolean;
  why: string;
}

export interface Removed {
  report: Report;
  freed: number;
  binned: { bytes: number; count: number; failed: string[]; note: string | null };
}

export interface Line {
  label: string;
  bytes: number;
  removable: boolean;
}

export interface Cache {
  id: string;
  name: string;
  detail: string;
  advice: string;
  safe: boolean;
  location: string | null;
  removable: number;
  kept: number;
  lines: Line[];
  /** Plus gros éléments, quand leur nom aide à décider. Absent des anciens rapports. */
  biggest?: Line[];
  /** Beaucoup de gros éléments de la même taille, et le plus gros fichier de l'un d'eux. */
  alike?: { count: number; bytes: number; sample?: string | null } | null;
}

/** Tâches du nettoyage de Windows. */
export type Task = "components" | "drivers" | "crashes" | "updates" | "sharing" | "restore";
export interface WindowsFound {
  task: Task;
  /** `null` : Windows ne le dit pas d'avance. */
  bytes: number | null;
  /** Faux : c'est un maximum. */
  exact: boolean;
  count: number;
  lines: { label: string; bytes: number | null; at: number | null }[];
}
export interface WindowsDone {
  task: Task;
  bytes: number;
  error: string | null;
}
export interface WindowsStep {
  task: Task;
  percent: number | null;
}

/** Ce que contient un dossier. */
export interface Contents {
  parts: { name: string; bytes: number; folder: boolean }[];
  otherCount: number;
  otherBytes: number;
}

export interface Outcome {
  files: number;
  bytes: number;
  leftFiles: number;
  leftBytes: number;
  open: string[];
  stopped: boolean;
}

export interface Change {
  id: string;
  label: string;
  category: Category;
  delta: number;
}

export interface Report {
  drive: string;
  at: number;
  durationMs: number;
  total: number;
  free: number;
  files: number;
  denied: number;
  items: Item[];
  apps: AppInfo[];
  caches: Cache[];
  trend: { points: { at: number; free: number }[]; since: number | null; freeDelta: number; detailed?: boolean; changes: Change[] };
}

export interface Drive {
  path: string;
  total: number;
  free: number;
}

export interface Progress {
  files: number;
  bytes: number;
}
