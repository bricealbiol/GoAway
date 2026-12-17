// Utilise l'application installée comme le ferait quelqu'un : ouvrir, analyser, parcourir.
// Lancé par GitHub sur un vrai Windows : `node essais/appli.mjs target\release\goaway.exe`
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

const LIMIT = 25 * 60_000;
mkdirSync("captures", { recursive: true });

const app = spawn(process.argv[2], { env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9222" }, stdio: "inherit" });
let exited = null;
app.on("exit", (code) => (exited = code));
app.on("error", (e) => (exited = e.message));

// Les captures ne s'ouvrent pas depuis le journal : une copie en texte permet de les relire.
function print(name, image) {
  for (const line of image.toString("base64").match(/.{1,4000}/g)) console.log(`@@${name}@@${line}`);
}

/** Ce que Windows voit quand l'essai échoue : fenêtre, moteur d'affichage, écran. */
function diagnose() {
  const script = `
    Get-Process goaway -ErrorAction SilentlyContinue | Format-List Id, Responding, MainWindowHandle, MainWindowTitle
    Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | ForEach-Object { $_.CommandLine }
    netstat -ano | Select-String ':9222'
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $image.Save("$PWD\\captures\\ecran.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg)`;
  spawnSync("pwsh", ["-NoProfile", "-Command", script], { stdio: "inherit" });
  print("ecran", readFileSync("captures/ecran.jpg"));
}

async function connect() {
  let last;
  for (let i = 0; i < 60; i++) {
    if (exited !== null) throw new Error(`GoAway s'est fermé tout seul (${exited})`);
    try {
      return await chromium.connectOverCDP("http://127.0.0.1:9222");
    } catch (e) {
      last = e;
      await sleep(1000);
    }
  }
  throw new Error("La fenêtre de GoAway ne s'est pas ouverte en une minute.", { cause: last });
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
    print(name, image);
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
  if (process.platform === "win32") diagnose();
} finally {
  app.kill();
}
writeFileSync("captures/resultat.txt", failed ? "échec" : "réussi");
process.exit(failed ? 1 : 0);
