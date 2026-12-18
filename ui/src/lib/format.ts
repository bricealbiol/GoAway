const KO = 1024;
const MO = KO * 1024;
export const GO = MO * 1024;
export const DAY = 86_400;

const nombre = (n: number, decimales: number) => n.toLocaleString("fr-FR", { minimumFractionDigits: 0, maximumFractionDigits: decimales });

/** « 48 Go », « 2,1 Go », « 340 Mo ». */
export function size(bytes: number): string {
  const b = Math.abs(bytes);
  // 1023,6 Mo s'arrondirait à « 1 024 Mo » : on passe aux Go juste avant.
  if (b >= GO * 0.9995) return `${nombre(b / GO, b < 10 * GO ? 1 : 0)}\u00a0Go`;
  if (b >= MO) return `${nombre(b / MO, 0)}\u00a0Mo`;
  return b === 0 ? "0\u00a0Go" : "<\u00a01\u00a0Mo";
}

export function signed(bytes: number): string {
  return `${bytes < 0 ? "−" : "+"}${size(bytes)}`;
}

export function count(n: number): string {
  return nombre(n, 0);
}

export function date(unix: number): string {
  return new Date(unix * 1000).toLocaleDateString("fr-FR");
}

export function shortDate(unix: number): string {
  return new Date(unix * 1000).toLocaleDateString("fr-FR", { day: "numeric", month: "short" });
}

export function time(unix: number): string {
  return new Date(unix * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
}

const jourLocal = (unix: number) => {
  const d = new Date(unix * 1000);
  return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / (DAY * 1000);
};

export const sameDay = (a: number, b: number) => jourLocal(a) === jourLocal(b);

/** « Aujourd’hui », « Hier », « 6 semaines », « 8 mois ». */
export function ago(unix: number, now: number): string {
  const jours = Math.max(0, jourLocal(now) - jourLocal(unix));
  if (jours === 0) return "Aujourd’hui";
  if (jours === 1) return "Hier";
  if (jours < 14) return `${jours} jours`;
  if (jours < 60) return `${Math.floor(jours / 7)} semaines`;
  if (jours < 730) return `${Math.floor(jours / 30.44)} mois`;
  return `${Math.floor(jours / 365.25)} ans`;
}

/** Au-delà, une application est considérée comme inutilisée. Même seuil que côté Rust. */
export const IDLE = 182 * DAY;
export const isIdle = (lastUsed: number | null, now: number) => lastUsed !== null && now - lastUsed > IDLE;

/** Disque presque plein : moins de 10 % et moins de 20 Go. */
export const isLow = (free: number, total: number) => free < total * 0.1 && free < 20 * GO;
