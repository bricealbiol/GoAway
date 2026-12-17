import { describe, expect, it } from "vitest";
import { ago, DAY, GO, isIdle, isLow, signed, size } from "./format";

const clean = (s: string) => s.replace(/[\u00a0\u202f]/g, " ");

describe("format", () => {
  it("écrit les tailles comme Windows", () => {
    expect(clean(size(48.4 * GO))).toBe("48 Go");
    expect(clean(size(2.1 * GO))).toBe("2,1 Go");
    expect(clean(size(0.5 * GO))).toBe("512 Mo");
    expect(clean(size(GO - 1))).toBe("1 Go");
    expect(clean(size(10))).toBe("< 1 Mo");
    expect(clean(signed(-11 * GO))).toBe("−11 Go");
  });

  it("dit depuis quand", () => {
    const now = new Date(2026, 11, 17, 14, 0).getTime() / 1000;
    expect(ago(now - 60, now)).toBe("Aujourd’hui");
    // Hier soir, c'est hier, même si ça fait moins de 24 heures.
    expect(ago(new Date(2026, 11, 16, 23, 0).getTime() / 1000, now)).toBe("Hier");
    expect(ago(now - 45 * DAY, now)).toBe("6 semaines");
    expect(ago(now - 244 * DAY, now)).toBe("8 mois");
  });

  it("une date inconnue n'est pas une appli inutilisée", () => {
    expect(isIdle(null, 10 * 365 * DAY)).toBe(false);
    expect(isIdle(0, 183 * DAY)).toBe(true);
  });

  it("alerte seulement quand il reste vraiment peu de place", () => {
    expect(isLow(2 * GO, 237 * GO)).toBe(true);
    expect(isLow(90 * GO, 2000 * GO)).toBe(false);
  });
});
