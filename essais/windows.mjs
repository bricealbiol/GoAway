// Ouvre la vraie application et nettoie Windows comme une personne le ferait, sur la
// machine préparée par essais/windows.ps1. Les composants restent décochés : ce serait trop
// long, et leur outil est celui de Microsoft.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

const exe = process.argv[2];
const W = process.env.SystemRoot;
const DATA = `${process.env.LOCALAPPDATA}\\fr.goaway.desktop`;
const GO = 1024 ** 3;

// Analyser tout C: prendrait ici une demi-heure : on donne à GoAway un rapport déjà prêt.
const [total, free] = spawnSync("pwsh", ["-NoProfile", "-Command", "$d = [IO.DriveInfo]'C'; \"$($d.TotalSize) $($d.TotalFreeSpace)\""], { encoding: "utf8" }).stdout.trim().split(" ").map(Number);
const item = (id, label, category, bytes) => ({ id, label, category, bytes, detail: null, location: null, app: null, orphan: false, group: null });
const parts = [item("windows-pilotes", "Pilotes", "windows", 2 * GO), item("windows-plantages", "Plantages du système", "windows", GO)];
mkdirSync(DATA, { recursive: true });
writeFileSync(
  `${DATA}\\rapport.json`,
  JSON.stringify({
    drive: "C:", at: Math.floor(Date.now() / 1000), durationMs: 1000, total, free, files: 1, denied: 0, apps: [], caches: [],
    items: [item("protege", "Protégé par Windows", "windows", total - free - 3 * GO), ...parts],
    trend: { points: [], since: null, freeDelta: 0, detailed: false, changes: [] },
  }),
);

const app = spawn(exe, { stdio: "inherit" });
let exited = null;
app.on("exit", (code) => (exited = code));

async function connect() {
  for (let i = 0; i < 120; i++) {
    if (exited !== null) throw new Error(`GoAway s'est fermé tout seul (${exited})`);
    try {
      return await chromium.connectOverCDP("http://127.0.0.1:9222");
    } catch {
      await sleep(1000);
    }
  }
  throw new Error("La fenêtre de GoAway ne s'est pas ouverte.");
}
const helpers = () => Number(spawnSync("pwsh", ["-NoProfile", "-Command", "@(Get-CimInstance Win32_Process -Filter \"Name='goaway.exe'\" | Where-Object CommandLine -match 'nettoyer-windows').Count"], { encoding: "utf8" }).stdout.trim());
const drivers = () => readdirSync(`${W}\\System32\\DriverStore\\FileRepository`).filter((n) => n.startsWith("ecran-essai.inf_") && !n.endsWith(".ini")).length;

let failed = false;
try {
  const browser = await connect();
  const page = browser.contexts()[0].pages()[0] ?? (await browser.contexts()[0].waitForEvent("page"));
  const shot = async (name) => {
    const image = await page.screenshot({ type: "jpeg", quality: 60, path: `captures/${name}.jpg` });
    console.log(`\n=== ${name}\n${(await page.locator("#windows").innerText()).slice(0, 2500)}`);
    for (const line of image.toString("base64").match(/.{1,4000}/g)) console.log(`@@${name}@@${line}`);
  };
  mkdirSync("captures", { recursive: true });

  await page.getByRole("navigation").getByRole("button", { name: "Nettoyage" }).click({ timeout: 60_000 });
  await page.getByRole("button", { name: "Chercher dans Windows" }).click();
  await sleep(2500);
  await shot("w1-recherche");
  if (helpers() !== 1) throw new Error("Le second GoAway ne tourne pas.");
  const start = Date.now();
  await page.getByText("Cochez ce que vous voulez supprimer").waitFor({ timeout: 12 * 60_000 });
  console.log(`Recherche : ${Math.round((Date.now() - start) / 1000)} s`);
  await page.locator("#windows").scrollIntoViewIfNeeded();
  await shot("w2-trouve");
  if (drivers() !== 2 || !existsSync(`${W}\\Minidump\\essai-vieux.dmp`)) throw new Error("La recherche a supprimé quelque chose.");

  const components = page.getByRole("checkbox", { name: /^Composants remplacés/ });
  if (await components.count()) await components.uncheck();
  await page.locator("#windows").getByRole("button", { name: /^Supprimer/ }).click();
  await shot("w3-confirmation");
  await page.getByRole("dialog").getByRole("button", { name: "Supprimer définitivement" }).click();
  await page.getByText("libérés dans Windows").waitFor({ timeout: 10 * 60_000 });
  await shot("w4-bilan");
  if (await page.locator("#windows").getByRole("alert").count()) throw new Error(await page.locator("#windows").getByRole("alert").innerText());

  const there = {
    "vieux plantages partis": !existsSync(`${W}\\Minidump\\essai-vieux.dmp`) && !existsSync(`${W}\\LiveKernelReports\\WATCHDOG\\essai-direct.dmp`),
    "plantage récent gardé": existsSync(`${W}\\Minidump\\essai-recent.dmp`),
    "autre fichier gardé": existsSync(`${W}\\Minidump\\essai-notes.txt`),
    "vieille mise à jour partie": !existsSync(`${W}\\SoftwareDistribution\\Download\\essai-vieux\\paquet.cab`),
    "mise à jour récente gardée": existsSync(`${W}\\SoftwareDistribution\\Download\\essai-recent.cab`),
    "un seul pilote reste": drivers() === 1,
  };
  console.log("\nAprès le nettoyage :", there);
  if (Object.values(there).includes(false)) throw new Error("Le nettoyage n'a pas laissé Windows comme prévu.");
  await sleep(1500);
  if (helpers() !== 0) throw new Error("Le second GoAway tourne encore, avec ses droits.");
} catch (e) {
  console.error(e);
  failed = true;
} finally {
  app.kill();
}
process.exit(failed ? 1 : 0);
