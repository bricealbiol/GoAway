import type { Category, Item } from "./types";

export interface Block {
  id: string;
  label: string;
  /** Nom court, pour tenir dans le bloc. */
  short: string;
  bytes: number;
  category: Category | "free";
  detail: string | null;
  /** Ce que ce bloc réunit : une marque, ou des éléments trop petits. */
  merged: Block[];
}
interface Rect { x: number; y: number; w: number; h: number }
export type Tile = Block & Rect;

/** En dessous, un bloc ne peut pas porter son nom. */
const MIN_AREA = 3600;
/** Largeur minimale de la colonne récupérable, pour que ses noms se lisent. */
const MIN_COLUMN = 156;
/** Hauteur minimale pour une ligne de texte, puis pour le nom et la taille l'un sous l'autre. */
export const ONE_LINE = 20;
export const TWO_LINES = 40;

const SHORT: Record<string, string> = {
  "donnees-applis": "Données d’applis",
  "donnees-communes": "Données communes",
  compte: "Autres fichiers",
  "cache:shaders-nvidia": "Shaders NVIDIA",
  "cache:shaders-steam": "Shaders Steam",
  "cache:shaders-autres": "Autres shaders",
  "cache:navigateurs": "Navigateurs",
  "cache:caches-applis": "Caches d’applis",
  "cache:temporaires": "Temporaires",
  "cache:plantages": "Plantages",
  "cache:windows-old": "Ancien Windows",
  "cache:telechargements": "Téléchargements",
};

const sum = (blocks: { bytes: number }[]) => blocks.reduce((t, b) => t + b.bytes, 0);

/** Découpage en rectangles aussi carrés que possible, de surface proportionnelle. */
export function squarify<T extends { bytes: number }>(items: T[], r: Rect): (T & Rect)[] {
  const left = items.filter((i) => i.bytes > 0).sort((a, b) => b.bytes - a.bytes);
  const total = sum(left);
  if (!total || r.w <= 0 || r.h <= 0) return [];
  const k = (r.w * r.h) / total;
  const out: (T & Rect)[] = [];
  let { x, y, w, h } = r;
  while (left.length) {
    const side = Math.min(w, h);
    let row: T[] = [];
    let worst = Infinity;
    while (left.length) {
      const next = [...row, left[0]!];
      const depth = (sum(next) * k) / side;
      const ratio = Math.max(...next.map((i) => Math.max(depth ** 2 / (i.bytes * k), (i.bytes * k) / depth ** 2)));
      if (ratio > worst) break;
      worst = ratio;
      row = next;
      left.shift();
    }
    const depth = (sum(row) * k) / side;
    let at = 0;
    for (const i of row) {
      const len = (i.bytes * k) / depth;
      out.push(w >= h ? { ...i, x, y: y + at, w: depth, h: len } : { ...i, x: x + at, y, w: len, h: depth });
      at += len;
    }
    if (w >= h) { x += depth; w -= depth; } else { y += depth; h -= depth; }
  }
  return out;
}

const byWeight = (a: { bytes: number }, b: { bytes: number }) => b.bytes - a.bytes;
/** « Montage version 2.1.4 » : la version prend la place du nom. */
const shorten = (label: string) => label.replace(/\s+(version\s+)?v?\d+(\.\d+)+.*$/i, "") || label;
export const block = (i: Item): Block => ({ id: i.id, label: i.label, short: SHORT[i.id] ?? shorten(i.label), bytes: i.bytes, category: i.category, detail: i.detail, merged: [] });

/** Un bloc par élément, ou par marque quand plusieurs éléments vont ensemble. */
export function blocks(items: Item[]): Block[] {
  const groups = new Map<string, Item[]>();
  for (const i of items) {
    const key = i.group ? `groupe:${i.category}:${i.group}` : i.id;
    groups.set(key, [...(groups.get(key) ?? []), i]);
  }
  return [...groups]
    .map(([id, of]): Block => {
      const first = of[0]!;
      if (of.length === 1) return block(first);
      return { id, label: first.group!, short: first.group!, bytes: sum(of), category: first.category, detail: null, merged: of.map(block).sort(byWeight) };
    })
    .sort(byWeight);
}

/** Identifiants des éléments du rapport que réunit un bloc. */
export const leaves = (b: Block): string[] => (b.merged.length ? b.merged.flatMap(leaves) : [b.id]);

/**
 * Regroupe les petits éléments d'une catégorie, jusqu'à ce que chaque bloc soit lisible.
 * `atLeast` : nombre d'éléments à réunir même s'ils sont assez gros.
 */
export function mergeSmall(items: Item[], minBytes: number, atLeast = 0): Block[] {
  const sorted = blocks(items);
  let cut = sorted.findIndex((i) => i.bytes < minBytes);
  if (cut === -1) cut = sorted.length;
  cut = Math.max(0, Math.min(cut, sorted.length - atLeast));
  if (sorted.length - cut < 2) return sorted;
  // Le groupe « autres » doit lui-même être assez grand pour se lire.
  while (cut > 1 && sum(sorted.slice(cut)) < minBytes) cut--;
  const rest = sorted.slice(cut);
  return [
    ...sorted.slice(0, cut),
    { id: `autres:${rest[0]!.category}`, label: `${rest.length} autres`, short: `${rest.length} autres`, bytes: sum(rest), category: rest[0]!.category, detail: null, merged: rest },
  ];
}

/**
 * Une catégorie presque vide donnerait un trait invisible sur toute la hauteur : on
 * range ses blocs avec ceux de la plus petite catégorie voisine.
 */
export function gather(groups: Block[][], minBytes: number): Block[][] {
  const out = [...groups].sort((a, b) => sum(a) - sum(b));
  while (out.length > 1 && sum(out[0]!) < minBytes) {
    const [tiny, next] = out.splice(0, 2);
    out.push([...next!, ...tiny!]);
    out.sort((a, b) => sum(a) - sum(b));
  }
  return out;
}

/** Bandes côte à côte, de haut en bas ou de gauche à droite. */
function strips<T extends { bytes: number }>(items: T[], r: Rect, down: boolean): (T & Rect)[] {
  const k = (down ? r.h : r.w) / (sum(items) || 1);
  let at = 0;
  return items.map((i) => {
    const len = i.bytes * k;
    const rect = down ? { x: r.x, y: r.y + at, w: r.w, h: len } : { x: r.x + at, y: r.y, w: len, h: r.h };
    at += len;
    return { ...i, ...rect };
  });
}

const place = ({ x, y, w, h }: Rect): Rect => ({ x, y, w, h });

/** Largeur approximative d'un texte, marges comprises. */
const textWidth = (s: string) => s.length * 7.4 + 22;

/** Le nom du bloc se lit-il en entier ? */
export function readable(t: Tile): boolean {
  if (t.h >= TWO_LINES + 2) return t.w >= textWidth(t.short);
  return t.h >= ONE_LINE && t.w >= textWidth(`${t.short}, 9,9 Go`);
}

/** En dessous, un bloc a l'air d'un trait oublié là. */
const THIN = 10;
const thin = (b: Rect) => Math.min(b.w, b.h) < THIN;

/** Noms lisibles d'abord, puis formes proches du carré. `all` : poids de l'ensemble. */
const score = (tiles: Tile[], all: number) =>
  tiles.reduce((t, b) => {
    const ratio = Math.max(b.w / b.h, b.h / b.w);
    return t + (readable(b) ? 1 + b.bytes / all : 0) - Math.max(0, ratio - 4) * 0.05 - (thin(b) ? 3 : 0);
  }, 0);

/** Parmi plusieurs découpages, garde celui où le plus de noms se lisent. */
function arrange(list: Block[], r: Rect): Tile[] {
  const sorted = [...list].sort((a, b) => b.bytes - a.bytes);
  const all = sum(sorted);
  const tries: Tile[][] = [squarify(sorted, r), strips(sorted, r, true), strips(sorted, r, false)];
  // Les plus gros d'un côté, le reste empilé à côté ou dessous.
  for (let n = 1; n < Math.min(4, sorted.length); n++) {
    const big = sorted.slice(0, n);
    const rest = sorted.slice(n);
    for (const side of [true, false]) {
      const halves = strips([{ bytes: sum(big) }, { bytes: sum(rest) }], r, side);
      for (const d of [true, false]) tries.push([...strips(big, halves[0]!, d), ...squarify(rest, halves[1]!)]);
      for (const d1 of [true, false]) for (const d2 of [true, false]) tries.push([...strips(big, halves[0]!, d1), ...strips(rest, halves[1]!, d2)]);
    }
  }
  // « 140 autres » n'explique rien : même gros, ce bloc va au bout, jamais en premier.
  const others = sorted.find((b) => b.id.startsWith("autres:"));
  const named = sorted.filter((b) => b !== others);
  if (others && named.length > 2) {
    if (others.bytes > named[0]!.bytes) tries.length = 0;
    for (const down of [true, false]) {
      const halves = strips([{ bytes: sum(named) }, { bytes: others.bytes }], r, down);
      tries.push([...squarify(named, halves[0]!), { ...others, ...place(halves[1]!) }]);
    }
  }
  return top(tries, all);
}

/** Le meilleur des découpages. À égalité, le premier l'emporte. */
function top(tries: Tile[][], all: number): Tile[] {
  let best = tries[0]!;
  let most = score(best, all);
  for (const t of tries.slice(1)) {
    const s = score(t, all);
    if (s > most + 1e-6) [best, most] = [t, s];
  }
  return best;
}

type Group = { blocks: Block[]; bytes: number };
/** Toutes les façons de couper un rectangle en deux, encore et encore, entre quelques groupes. */
function cuts(groups: Group[], r: Rect): (Group & Rect)[][] {
  if (groups.length === 1) return [[{ ...groups[0]!, ...place(r) }]];
  const out: (Group & Rect)[][] = [];
  // Le premier groupe reste du premier côté : l'ordre miroir n'apporte rien.
  for (let mask = 0; mask < 1 << (groups.length - 1); mask++) {
    const a = groups.filter((_, i) => i === 0 || mask & (1 << (i - 1)));
    const b = groups.filter((g) => !a.includes(g));
    if (!b.length) continue;
    for (const down of [true, false]) {
      const [x, y] = strips([{ bytes: sum(a) }, { bytes: sum(b) }], r, down);
      for (const p of cuts(a, x!)) for (const q of cuts(b, y!)) out.push([...p, ...q]);
    }
  }
  return out;
}

/** Place les catégories, puis leurs blocs, en essayant les découpages aux formes les plus régulières. */
function arrangeGroups(groups: Group[], r: Rect): Tile[] {
  if (!groups.length || r.w <= 0 || r.h <= 0) return [];
  const stretch = (c: Rect[]) => c.reduce((t, g) => t + Math.max(g.w / g.h, g.h / g.w), 0);
  const tries = [squarify(groups, r), ...cuts(groups, r).map((c) => ({ c, s: stretch(c) })).sort((a, b) => a.s - b.s).slice(0, 8).map((x) => x.c)];
  return top(tries.map((c) => c.flatMap((g) => arrange(g.blocks, g))), sum(groups));
}

/**
 * Carte du disque : à droite, la place libre puis ce qui est récupérable ;
 * à gauche, le reste, regroupé par catégorie. Les surfaces sont exactes.
 */
export function layout(items: Item[], free: number, width: number, height: number): Tile[] {
  /** Nombre de petits blocs à réunir de force, par catégorie. */
  const forced: Partial<Record<Category | "free", number>> = {};
  for (let turn = 0; ; turn++) {
    const tiles = attempt(items, free, width, height, forced);
    // Un trait reste : mieux vaut le réunir avec le bloc voisin de sa catégorie.
    const lines = tiles.filter((t) => thin(t) && t.category !== "free" && tiles.filter((o) => o.category === t.category).length > 1);
    if (!lines.length || turn === 3) return tiles;
    for (const c of new Set(lines.map((t) => t.category))) {
      const before = tiles.find((t) => t.id === `autres:${c}`)?.merged.length ?? 1;
      forced[c] = before + 1;
    }
  }
}

function attempt(items: Item[], free: number, width: number, height: number, forced: Partial<Record<Category | "free", number>>): Tile[] {
  const total = sum(items) + free;
  if (!total || width <= 0 || height <= 0) return [];
  const perByte = (width * height) / total;
  const minBytes = MIN_AREA / perByte;
  const of = (c: Category) => items.filter((i) => i.category === c);

  const cleanable = gather([mergeSmall(of("removable"), minBytes, forced.removable), mergeSmall(of("review"), minBytes, forced.review)].filter((g) => g.length), minBytes);
  const right: Block[][] = [
    free > 0 ? [{ id: "free", label: "Libre", short: "Libre", bytes: free, category: "free" as const, detail: null, merged: [] }] : [],
    ...cleanable.sort((a, b) => sum(b) - sum(a)),
  ].filter((g) => g.length);
  const rightBytes = sum(right.flat());
  const kept = (["games", "windows", "files", "apps"] as const).map((c) => mergeSmall(of(c), minBytes, forced[c])).filter((g) => g.length);

  // Colonne trop étroite : on lui ajoute des petits blocs voisins plutôt que de tricher sur les surfaces.
  const filler: Block[] = [];
  const widthOf = () => ((rightBytes + sum(filler)) * perByte) / height;
  const pool = kept.flat().sort((a, b) => a.bytes - b.bytes);
  while (right.length && widthOf() < MIN_COLUMN && pool.length > 1) filler.push(pool.shift()!);

  const cw = Math.min(width, widthOf());
  const rightHeight = cw > 0 ? (rightBytes * perByte) / cw : 0;
  const tiles: Tile[] = [];
  const column: Rect = { x: width - cw, y: 0, w: cw, h: rightHeight };
  const groupsOf = (list: Block[][]) => list.map((blocks) => ({ blocks, bytes: sum(blocks) }));
  // Une bande par groupe : libre, récupérable, à examiner.
  let bands = strips(groupsOf(right), column, true);
  if (bands.some((b) => b.h < ONE_LINE)) bands = squarify(groupsOf(right), column);
  for (const b of bands) tiles.push(...arrange(b.blocks, b));
  if (filler.length) tiles.push(...arrange(filler, { x: width - cw, y: rightHeight, w: cw, h: height - rightHeight }));

  const groups = groupsOf(gather(kept.map((g) => g.filter((b) => !filler.includes(b))).filter((g) => g.length), 6 * minBytes));
  return [...tiles, ...arrangeGroups(groups, { x: 0, y: 0, w: width - cw, h: height })];
}
