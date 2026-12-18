// Utilise l'application installée comme le ferait quelqu'un : ouvrir, analyser, parcourir.
// Lancé par GitHub sur un vrai Windows : `node essais/appli.mjs <goaway.exe> <disque> <minutes>`
// Le pilotage de la fenêtre (port 9222) est ouvert par un réglage de la machine d'essai, dans
// .github/workflows/windows.yml. L'application livrée ne l'ouvre jamais d'elle-même.
import { spawn, spawnSync } from "node:child_process";
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

const [exe, letter = "C", minutes = "10"] = process.argv.slice(2);
const LIMIT = Number(minutes) * 60_000;
mkdirSync("captures", { recursive: true });

// Un faux dossier temporaire sur le disque analysé, pour essayer un vrai nettoyage.
const TRIAL = `${letter}:\\essai`;
const TEMP = `${TRIAL}\\Temp`;
const files = {
  old: `${TEMP}\\Vieux dossier\\sous-dossier\\a.bin`,
  oldAlone: `${TEMP}\\vieux.tmp`,
  recent: `${TEMP}\\neuf.tmp`,
  open: `${TEMP}\\Ouvert\\b.bin`,
  kept: `${TEMP}\\À garder\\c.bin`,
  linked: `${TRIAL}\\Documents\\important.txt`,
};
function powershell(script) {
  const run = spawnSync("pwsh", ["-NoProfile", "-Command", script], { encoding: "utf8" });
  if (run.status !== 0) throw new Error(`Commande impossible : ${run.stderr}`);
  return run.stdout.trim();
}
for (const [name, path] of Object.entries(files)) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, Buffer.alloc(name === "recent" || name === "linked" ? 1000 : 60 * 1024 * 1024, 1));
}
powershell(`
  New-Item -ItemType Junction -Path '${TEMP}\\lien' -Target '${TRIAL}\\Documents' | Out-Null
  $old = (Get-Date).AddDays(-30)
  Get-ChildItem '${TRIAL}' -Recurse | Where-Object Name -notin 'neuf.tmp', 'lien' | ForEach-Object { $_.CreationTime = $old; $_.LastWriteTime = $old }`);
const held = openSync(files.open, "r");

// Un vrai petit programme, à désinstaller depuis GoAway.
const GAME = `${TRIAL}\\Programmes\\Jeu Essai`;
const ROAMING = `${process.env.APPDATA}\\Jeu Essai`;
powershell(`
  $places = "$env:LOCALAPPDATA\\tauri", 'target\\.tauri', "\${env:ProgramFiles(x86)}\\NSIS", "$env:ProgramFiles\\NSIS"
  $nsis = Get-ChildItem $places -Recurse -Filter makensis.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
  if (-not $nsis) { throw 'makensis introuvable' }
  & $nsis /V2 essais\\programme.nsi | Out-Null
  if ($LASTEXITCODE -ne 0) { throw 'makensis a échoué' }
  Start-Process essais\\jeu-essai-setup.exe -Wait`);
powershell(`./essais/traces.ps1 -Dir '${GAME}'`);
writeFileSync(`${GAME}\\data.pak`, Buffer.alloc(300 * 1024 * 1024, 1));
writeFileSync(`${GAME}\\reste.log`, Buffer.alloc(5 * 1024 * 1024, 1));

// Une application du Store. Windows n'accepte une application non signée qu'en mode développeur.
const STORE = `${TRIAL}\\Boutique`;
mkdirSync(STORE, { recursive: true });
powershell(`
  reg add 'HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AppModelUnlock' /v AllowDevelopmentWithoutDevLicense /t REG_DWORD /d 1 /f | Out-Null
  Copy-Item essais\\boutique\\AppxManifest.xml '${STORE}'
  Copy-Item src-tauri\\icons\\128x128.png '${STORE}\\logo.png'
  Copy-Item "$env:SystemRoot\\System32\\whoami.exe" '${STORE}\\app.exe'
  powershell.exe -NoProfile -Command "Add-AppxPackage -Register '${STORE}\\AppxManifest.xml' -ErrorAction Stop"
  if ($LASTEXITCODE -ne 0) { throw 'enregistrement refusé' }`);
writeFileSync(`${STORE}\\images.dat`, Buffer.alloc(200 * 1024 * 1024, 1));

const app = spawn(exe, { stdio: "inherit", env: { ...process.env, TEMP, TMP: TEMP } });
let exited = null;
app.on("exit", (code) => (exited = code));
app.on("error", (e) => (exited = e.message));

// Les captures ne s'ouvrent pas depuis le journal : une copie en texte permet de les relire.
function print(name, image) {
  for (const line of image.toString("base64").match(/.{1,4000}/g)) console.log(`@@${name}@@${line}`);
}

/** Tout l'écran, barre des tâches comprise : montre l'icône et la place de la fenêtre. */
function screen() {
  const script = `
    Get-Process goaway -ErrorAction SilentlyContinue | Format-List Id, Responding, MainWindowTitle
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
  for (let i = 0; i < 180; i++) {
    if (exited !== null) throw new Error(`GoAway s'est fermé tout seul (${exited})`);
    try {
      return await chromium.connectOverCDP("http://127.0.0.1:9222");
    } catch (e) {
      last = e;
      await sleep(1000);
    }
  }
  throw new Error("La fenêtre de GoAway ne s'est pas ouverte en trois minutes.", { cause: last });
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

  await page.getByLabel("Disque à analyser").selectOption(`${letter}:\\`);
  const start = page.getByRole("button", { name: `Analyser le disque ${letter}:` });
  await start.waitFor({ timeout: 30_000 });
  await shot("1-accueil");

  await start.click();
  const launched = Date.now();
  // Un petit disque est lu avant même qu'on puisse le photographier.
  await sleep(letter === "C" ? 4000 : 0);
  await shot("2-analyse");

  const tab = (name) => page.getByRole("navigation").getByRole("button", { name });
  while (await page.getByRole("progressbar").isVisible()) {
    if (exited !== null) throw new Error(`GoAway s'est fermé pendant l'analyse (${exited})`);
    if (Date.now() - launched > LIMIT) throw new Error(`L'analyse n'est pas finie au bout de ${minutes} minutes.`);
    await sleep(1000);
  }
  console.log(`\nAnalyse terminée en ${Math.round((Date.now() - launched) / 1000)} s.`);
  if (await page.getByRole("alert").isVisible()) throw new Error(`Erreur affichée : ${await page.getByRole("alert").innerText()}`);

  await shot("3-mon-disque");
  // Chaque bloc de la carte doit rester dans sa case.
  const outside = await page.evaluate(() =>
    [...document.querySelectorAll(".map button")]
      .filter((b) => {
        const [box, fill] = [b.getBoundingClientRect(), b.firstElementChild.getBoundingClientRect()];
        return fill.right > box.right + 0.5 || fill.bottom > box.bottom + 0.5;
      })
      .map((b) => b.getAttribute("aria-label")),
  );
  if (outside.length) throw new Error(`Des blocs dépassent : ${outside.join(" ; ")}`);
  await tab("Applications").click();
  await shot("4-applis");
  await tab("Nettoyage").click();
  await shot("5-nettoyage");

  // Nettoyage : un dossier décoché, un fichier ouvert, un fichier récent et un lien doivent rester.
  await page.getByRole("checkbox", { name: "À garder" }).uncheck();
  const others = page.locator("h3 input[type=checkbox]");
  for (let i = 0; i < (await others.count()); i++) {
    const name = await others.nth(i).evaluate((e) => e.closest("label").innerText);
    if (!name.startsWith("Fichiers temporaires")) await others.nth(i).uncheck();
  }
  await page.getByRole("button", { name: /^Supprimer/ }).click();
  await page.getByRole("dialog").waitFor({ timeout: 60_000 });
  await shot("6-confirmation");
  if (!existsSync(files.old)) throw new Error("Des fichiers sont partis avant la confirmation.");
  await page.getByRole("button", { name: "Supprimer définitivement" }).click();
  await page.getByText("Nettoyage terminé").waitFor({ timeout: 60_000 });
  await shot("7-bilan");
  const state = Object.fromEntries(Object.entries(files).map(([name, path]) => [name, existsSync(path)]));
  console.log("\nAprès le nettoyage :", state, "dossier vidé retiré :", !existsSync(`${TEMP}\\Vieux dossier`));
  const wanted = { old: false, oldAlone: false, recent: true, open: true, kept: true, linked: true };
  if (JSON.stringify(state) !== JSON.stringify(wanted)) throw new Error("Le nettoyage n'a pas laissé les bons fichiers.");

  // Désinstallation, en partant de la carte comme quelqu'un qui repère un jeu.
  await tab("Vue d’ensemble").click();
  await page.getByTitle("Ne voir que : Applications").click();
  // Les deux applications de cet éditeur n'ont qu'un bloc.
  await page.getByRole("button", { name: /^Studio Essai, / }).click();
  await shot("8-marque");
  await page.locator("aside .pick", { hasText: "Jeu Essai Launcher" }).click();
  // Ce que contient le bloc, et un dossier où l'on entre.
  await page.locator("aside .part", { hasText: "data.pak" }).waitFor({ timeout: 30_000 });
  await shot("8-bloc-ouvert");
  await page.locator("aside .part button", { hasText: "Saves" }).click();
  await page.locator("aside .part", { hasText: "partie.sav" }).waitFor({ timeout: 30_000 });
  await page.getByRole("button", { name: "Désinstaller" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Désinstaller" }).click();
  await page.waitForTimeout(1000);
  await shot("9-pendant");
  await page.getByText("Ce que Jeu Essai Launcher a laissé").waitFor({ timeout: 60_000 });
  await shot("10-restes");
  await page.getByRole("button", { name: /à la corbeille$/ }).click();
  await page.getByText("Désinstallation terminée").waitFor({ timeout: 60_000 });
  await shot("11-fin");
  await page.getByRole("dialog").getByRole("button", { name: "Fermer" }).click();
  const traces = JSON.parse(powershell(`./essais/traces.ps1 -Dir '${GAME}' -Voir`));
  console.log("\nTraces dans Windows :", traces);
  const there = {
    "traces parties": !Object.values(traces.partis).includes(true),
    "traces des voisins gardées": !Object.values(traces.restes).includes(false),
    "jeu retiré": !existsSync(`${GAME}\\data.pak`) && !existsSync(`${GAME}\\uninst.exe`),
    "reste jeté": !existsSync(`${GAME}\\reste.log`) && !existsSync(`${ROAMING}\\install`),
    "sauvegardes gardées": existsSync(`${GAME}\\Saves\\partie.sav`) && existsSync(`${ROAMING}\\UserData\\Saves\\monde.sav`),
    "raccourci jeté": !existsSync(`${process.env.APPDATA}\\Microsoft\\Windows\\Start Menu\\Programs\\Jeu Essai Launcher.lnk`),
    "registre nettoyé": powershell("(Test-Path 'HKCU:\\Software\\Studio Essai\\Jeu Essai')") === "False",
    "autre jeu intact": powershell("(Test-Path 'HKCU:\\Software\\Studio Essai\\Autre Jeu')") === "True",
    "copie du registre": powershell("(Get-ChildItem \"$env:LOCALAPPDATA\\fr.goaway.desktop\\registre\" -Recurse -Filter *.reg).Count") === "7",
    "copie de la tâche": /maj\.exe/.test(powershell("Get-ChildItem \"$env:LOCALAPPDATA\\fr.goaway.desktop\\registre\" -Recurse -Filter *.xml | Get-Content -Encoding unicode")),
    "dans la corbeille": /install/.test(powershell("(New-Object -ComObject Shell.Application).Namespace(10).Items() | ForEach-Object Name")),
  };
  console.log("\nAprès la désinstallation :", there);
  if (Object.values(there).includes(false)) throw new Error("La désinstallation n'a pas laissé le PC comme prévu.");

  // Application du Store : Windows la retire sans ouvrir de fenêtre.
  await tab("Applications").click();
  await page.locator("tr", { hasText: "Dessin Essai" }).click();
  await shot("12-store");
  if (!/200 Mo/.test((await page.locator("aside").innerText()).replace(/\s/g, " "))) throw new Error("La taille de l'application du Store est fausse.");
  await page.getByRole("button", { name: "Désinstaller" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Désinstaller" }).click();
  // Enregistrée depuis un simple dossier, elle le laisse derrière elle.
  await page.getByText("Ce que Dessin Essai a laissé").waitFor({ timeout: 60_000 });
  await page.getByRole("button", { name: "Tout garder" }).click();
  await page.getByText("Désinstallation terminée").waitFor({ timeout: 60_000 });
  await page.getByRole("dialog").getByRole("button", { name: "Fermer" }).click();
  const still = powershell(`powershell.exe -NoProfile -Command "(Get-AppxPackage Studio.Dessin | Measure-Object).Count"`);
  if (still !== "0") throw new Error("L'application du Store est toujours installée.");

  // Corbeille de ce disque seulement.
  await tab("Nettoyage").click();
  await page.getByRole("button", { name: "Vider la corbeille" }).click();
  await page.getByRole("dialog").waitFor();
  await shot("13-corbeille");
  await page.getByRole("dialog").getByRole("button", { name: "Vider la corbeille" }).click();
  await page.getByText("La corbeille est vide").waitFor({ timeout: 60_000 });
  await shot("14-corbeille-vide");
  await page.getByRole("dialog").getByRole("button", { name: "Fermer" }).click();
  const bin = powershell("(New-Object -ComObject Shell.Application).Namespace(10).Items() | ForEach-Object Name");
  console.log("\nReste dans la corbeille, après celle de", letter, ":", bin.split(/\s*\n/));
  if (/reste/.test(bin)) throw new Error("La corbeille de ce disque n'est pas vide.");
  if (!/install/.test(bin)) throw new Error("La corbeille d'un autre disque a été vidée.");
  if (await page.getByRole("button", { name: "Vider la corbeille" }).isVisible()) throw new Error("La corbeille vide est encore affichée.");
  if (problems.length) throw new Error(`Erreurs dans la fenêtre :\n${problems.join("\n")}`);
} catch (e) {
  console.error(e);
  failed = true;
} finally {
  closeSync(held);
  if (process.platform === "win32") screen();
  app.kill();
}
writeFileSync("captures/resultat.txt", failed ? "échec" : "réussi");
process.exit(failed ? 1 : 0);
