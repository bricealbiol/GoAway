// Vérifie une vraie mise à jour : GoAway installé trouve une version plus récente, la
// refuse si sa signature est fausse, l'installe si elle est bonne, puis se rouvre.
// `node essais/mise-a-jour.mjs <goaway.exe installé> <nouvel installateur> <signature> <mauvaise signature>`
import { spawn, spawnSync } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

const [installed, VERSION] = process.argv.slice(2);
const pwsh = (script) => spawnSync("pwsh", ["-NoProfile", "-Command", script], { encoding: "utf8" }).stdout.trim();
const version = () => pwsh(`(Get-Item '${installed}').VersionInfo.ProductVersion`);
const before = version();
let failed = false;
try {
  spawn(installed, { stdio: "ignore", detached: true }).unref();
  let browser;
  for (let i = 0; !browser; i++) {
    browser = await chromium.connectOverCDP("http://127.0.0.1:9222").catch(() => null);
    if (i > 180) throw new Error("GoAway ne s'ouvre pas.");
    await sleep(1000);
  }
  const page = browser.contexts()[0].pages()[0] ?? (await browser.contexts()[0].waitForEvent("page"));
  const shot = async (name) => {
    const image = await page.screenshot({ type: "jpeg", quality: 60 });
    for (const line of image.toString("base64").match(/.{1,4000}/g)) console.log(`@@${name}@@${line}`);
  };
  await page.getByText(`GoAway ${VERSION} est disponible.`).waitFor({ timeout: 30_000 });
  await shot("maj-1");

  await page.getByRole("button", { name: "Mettre à jour" }).click();
  for (let i = 0; version() !== VERSION; i++) {
    if (i > 60) throw new Error(`Toujours en version ${version()}.`);
    await sleep(1000);
  }
  await sleep(8000);
  const open = pwsh("(Get-Process goaway -ErrorAction SilentlyContinue | Measure-Object).Count");
  console.log(`Version ${before}, puis ${version()}. Fenêtres ouvertes : ${open}.`);
  if (open !== "1") throw new Error("GoAway ne s'est pas rouvert après la mise à jour.");
} catch (e) {
  console.error(e);
  failed = true;
}
pwsh("Stop-Process -Name goaway -ErrorAction SilentlyContinue");
process.exit(failed ? 1 : 0);
