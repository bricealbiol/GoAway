// Utilise l'application installée comme le ferait quelqu'un : ouvrir, analyser, parcourir.
// Lancé par GitHub sur un vrai Windows : `node essais/appli.mjs target\release\goaway.exe`
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

const LIMIT = 25 * 60_000;
mkdirSync("captures", { recursive: true });

const app = spawn(process.argv[2], { env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9222" }, stdio: "inherit" });
let exited = null;
app.on("exit", (code) => (exited = code));
app.on("error", (e) => (exited = e.message));

async function connect() {
  for (let i = 0; i < 60; i++) {
    if (exited !== null) throw new Error(`GoAway s'est fermé tout seul (${exited})`);
    try {
      return await chromium.connectOverCDP("http://127.0.0.1:9222");
    } catch {
      await sleep(1000);
    }
  }
  throw new Error("La fenêtre de GoAway ne s'est pas ouverte en une minute.");
}

const started = Date.now();
const since = () => `${Math.round((Date.now() - started) / 1000)} s`;
let failed = false;
try {
  const browser = await connect();
  const page = browser.contexts()[0].pages()[0] ?? (await browser.contexts()[0].waitForEvent("page"));
  const problems = [];
  page.on("pageerror", (e) => problems.push(String(e)));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));

  const shot = async (name) => {
    const image = await page.screenshot({ type: "jpeg", quality: 60, path: `captures/${name}.jpg` });
    console.log(`\n=== ${name} (${since()}), ${image.length} octets\n${(await page.innerText("body")).slice(0, 3000)}`);
    // Les captures ne s'ouvrent pas depuis le journal : une copie en texte permet de les relire.
    for (const line of image.toString("base64").match(/.{1,4000}/g)) console.log(`@@${name}@@${line}`);
  };

  const start = page.getByRole("button", { name: /Analyser le disque/ });
  await start.waitFor({ timeout: 30_000 });
  await shot("1-accueil");

  await start.click();
  const launched = Date.now();
  await sleep(4000);
  await shot("2-analyse");

  const tab = (name) => page.getByRole("navigation").getByRole("button", { name });
  while (await page.getByRole("progressbar").isVisible()) {
    if (exited !== null) throw new Error(`GoAway s'est fermé pendant l'analyse (${exited})`);
    if (Date.now() - launched > LIMIT) throw new Error("L'analyse n'est pas finie au bout de 25 minutes.");
    await sleep(1000);
  }
  console.log(`\nAnalyse terminée en ${Math.round((Date.now() - launched) / 1000)} s.`);
  if (await page.getByRole("alert").isVisible()) throw new Error(`Erreur affichée : ${await page.getByRole("alert").innerText()}`);

  await shot("3-mon-disque");
  await tab("Applications").click();
  await shot("4-applis");
  await tab("Nettoyage").click();
  await shot("5-nettoyage");
  if (problems.length) throw new Error(`Erreurs dans la fenêtre :\n${problems.join("\n")}`);
} catch (e) {
  console.error(e);
  failed = true;
} finally {
  app.kill();
}
writeFileSync("captures/resultat.txt", failed ? "échec" : "réussi");
process.exit(failed ? 1 : 0);
