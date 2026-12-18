import { describe, expect, it } from "vitest";
import { blocks, layout, leaves, mergeSmall, readable, squarify, type Tile } from "./treemap";
import type { Category, Item } from "./types";

const item = (id: string, bytes: number, category: Category = "apps"): Item => ({ id, label: id, bytes, category, detail: null, location: null });

const overlap = (a: Tile, b: Tile) => {
  const w = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
  const h = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
  return w > 0.01 && h > 0.01 ? w * h : 0;
};

function check(items: Item[], free: number, W: number, H: number) {
  const tiles = layout(items, free, W, H);
  const total = items.reduce((t, i) => t + i.bytes, 0) + free;
  for (const t of tiles) {
    // Surface exacte, et rien ne dépasse du cadre.
    expect(t.w * t.h).toBeCloseTo((t.bytes / total) * W * H, 2);
    expect(Math.min(t.x, t.y)).toBeGreaterThanOrEqual(-0.01);
    expect(t.x + t.w).toBeLessThanOrEqual(W + 0.01);
    expect(t.y + t.h).toBeLessThanOrEqual(H + 0.01);
  }
  expect(tiles.reduce((s, t) => s + t.w * t.h, 0)).toBeCloseTo(W * H, 1);
  for (let i = 0; i < tiles.length; i++) for (let j = i + 1; j < tiles.length; j++) expect(overlap(tiles[i]!, tiles[j]!)).toBe(0);
  return tiles;
}

describe("carte du disque", () => {
  it("découpe sans trou ni chevauchement", () => {
    const r = squarify([item("a", 6), item("b", 6), item("c", 4), item("d", 3), item("e", 1)], { x: 0, y: 0, w: 600, h: 400 });
    expect(r.reduce((s, t) => s + t.w * t.h, 0)).toBeCloseTo(240_000, 3);
  });

  it("garde des surfaces exactes sur un disque ordinaire", () => {
    const items = [item("jeu1", 48, "games"), item("jeu2", 31, "games"), item("w", 38, "windows"), item("v", 18, "files"), item("m", 9), item("s", 6), item("u", 4, "removable"), item("n", 7, "removable"), item("c", 22, "review")];
    const tiles = check(items, 2, 862, 480);
    // Tous les noms se lisent en entier.
    expect(tiles.filter((t) => !readable(t)).map((t) => t.label)).toEqual([]);
  });

  it("reste lisible quand presque rien n'est récupérable", () => {
    const items = [item("w", 200, "windows"), item("g", 500, "games"), item("a", 100), item("b", 60), item("r", 3, "removable")];
    check(items, 2, 862, 480);
  });

  it("une catégorie minuscule reste un bloc, pas un trait", () => {
    // Le premier vrai PC : 263 Mo de jeux et 1,1 Go à examiner sur 465 Go.
    const items = [
      item("donnees", 92), item("programmes", 34), item("communes", 30), item("appli", 5.7), item("autre appli", 4.9),
      item("windows", 59, "windows"), item("memoire", 6.3, "windows"), item("documents", 36, "files"), item("compte", 14, "files"), item("bureau", 1.7, "files"),
      item("jeu", 0.263, "games"), item("temporaires", 35, "removable"), item("navigateurs", 1.9, "removable"), item("corbeille", 1.1, "review"),
    ];
    for (const t of check(items, 96, 1538, 794)) expect(Math.min(t.w, t.h), t.label).toBeGreaterThan(8);
  });

  it("une miette d'une autre catégorie ne devient pas un trait", () => {
    const files = [36.3, 3.38, 3.35, 2.46, 1.68, 1.67, 1.4, 1.14, 0.96, 0.69, 0.44, 0.29, 0.24, 0.19, 0.16, 0.11, 0.06].map((b, i) => item(["Documents", "maquettes3", "Archives2025", "Photos", "Bureau", "Téléchargements"][i] ?? `f${i}`, b, "files"));
    const big = [25.7, 16, 12.8, 12.6, 10.3, 9.8, 9.3, 7.5, 6.4, 5.7, 5.3, 4.9, 4.2, 4.2, 3.8, 3.7, 3.3, 3.1, 2.8, 2.8, 2.6, 2.4, 2.2, 2.1, 2.1, 2, 1.9, 1.9, 1.9, 1.7];
    const apps = [...big, ...Array.from({ length: 140 }, () => 0.26)].map((b, i) => item(`a${i}`, b));
    const items = [...files, ...apps, item("w", 65, "windows"), item("m", 6.3, "windows"), item("Citadelle Lanceur", 2.79, "games"), item("petit", 0.25, "games"), ...[35.22, 1.94, 1.01, 0.48, 0.23, 0.2].map((b, i) => item(`r${i}`, b, "removable")), item("restes", 9.78, "review"), item("vieux", 0.59, "review")];
    for (const t of check(items, 75, 1538, 756)) expect(Math.min(t.w, t.h), t.label).toBeGreaterThan(8);
  });

  it("trois jeux, dont un minuscule, ne laissent pas de trait", () => {
    const list = (bytes: number[], category: Category, name: string) => bytes.map((b, i) => item(`${name}${i}`, b, category));
    const items = [
      ...list([5.31, 3.43, 0.25], "games", "Citadelle Nord "), ...list([21.2, 17.1, 14.5, 9.1, 6.3, 2.8, 2.5, 0.1, 0.05], "windows", "Composants "),
      ...list([35, 3.4, 3.3, 2.5, 1.7, 1.7, 1.4, 1, 0.9, 0.7, 0.4, 0.3, 0.2], "files", "Dossier "),
      ...list([27.7, 16, 12.6, 11, 10.3, 9.8, 9.3, 7.5, 5.7, 5.3, 5.2, 4.2, 4.1, 3.8, 3.7, 3.3, 3.1, 2.8, 2.8, 2.8, 2.6, 2.4, 2.4, 2.3, 2.2, 2.1, 2, 1.9, 1.8, 1.8, ...Array.from({ length: 150 }, () => 0.24)], "apps", "Logiciel "),
      ...list([35.2, 1.94, 1, 0.5, 0.2, 0.2], "removable", "Cache "), ...list([4.5, 0.9, 0.6], "review", "Reste "),
    ];
    for (let w = 500; w <= 2400; w += 95) for (const t of check(items, 70, w, Math.round(w * 0.51))) if (t.category === "games") expect(Math.min(t.w, t.h), `${t.label} à ${w}`).toBeGreaterThan(9);
  });

  it("tient avec un disque presque vide, plein, ou minuscule", () => {
    check([item("w", 20, "windows")], 900, 862, 480);
    check([item("w", 20, "windows"), item("a", 1)], 0, 300, 200);
    expect(layout([], 0, 800, 400)).toEqual([]);
    expect(layout([item("a", 1)], 1, 0, 0)).toEqual([]);
  });

  it("tient sur 500 disques tirés au hasard", () => {
    let seed = 7;
    const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
    const cats: Category[] = ["windows", "games", "apps", "files", "review", "removable"];
    for (let n = 0; n < 500; n++) {
      const items = Array.from({ length: 1 + Math.floor(rnd() * 40) }, (_, i) => item(`i${i}`, 1 + rnd() ** 5 * 1000, cats[Math.floor(rnd() * 6)]!));
      check(items, rnd() ** 3 * 2000, 400 + rnd() * 1200, 250 + rnd() * 700);
    }
  });

  it("regroupe les miettes sans en perdre", () => {
    const m = mergeSmall([item("a", 100), item("b", 3), item("c", 2), item("d", 1)], 10);
    expect(m.map((b) => [b.label, b.bytes])).toEqual([["a", 100], ["3 autres", 6]]);
    expect(mergeSmall([item("a", 100), item("b", 50), item("c", 6), item("d", 6)], 10).map((b) => b.label)).toEqual(["a", "b", "2 autres"]);
    expect(mergeSmall([item("a", 100), item("b", 3)], 10).map((b) => b.label)).toEqual(["a", "b"]);
  });

  it("réunit les éléments d'une même marque", () => {
    const brand = (id: string, bytes: number, category: Category = "apps") => ({ ...item(id, bytes, category), group: "Nacre" });
    const all = [brand("n1", 4), item("a", 10), brand("n2", 7), brand("jeu", 3, "games"), item("b", 1), item("c", 1), brand("n3", 1)];
    const b = blocks(all);
    // Seul dans sa catégorie, un élément garde son nom.
    expect(b.map((x) => [x.label, x.bytes, x.merged.length])).toEqual([["Nacre", 12, 3], ["a", 10, 0], ["jeu", 3, 0], ["b", 1, 0], ["c", 1, 0]]);
    expect(leaves(b[0]!)).toEqual(["n2", "n1", "n3"]);
    // Une petite marque rejoint les autres petits blocs, sans perdre ses éléments.
    const small = mergeSmall(all.filter((i) => i.category === "apps"), 13);
    expect(small.flatMap(leaves).sort()).toEqual(["a", "b", "c", "n1", "n2", "n3"]);
  });
});
