//! Applications et jeux installés.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::key::{inside, inside_or_same, key, last, path_key};
use crate::launches::{last_store_use, last_use};
use crate::machine::{Machine, RawApp, StoreApp};
use crate::names;
use crate::vdf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Game,
    Software,
}

/// D'où vient la taille affichée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SizeFrom {
    /// Dossier mesuré sur le disque.
    Measured,
    /// Annoncée par l'installateur : parfois fausse.
    Declared,
    Unknown,
}

/// D'où vient la date de dernière utilisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UseFrom {
    Running,
    Steam,
    Windows,
    Unknown,
}

/// Qui sait désinstaller cette application ?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Way {
    /// Son propre programme de désinstallation, enregistré dans Windows.
    Windows,
    Steam,
    Epic,
    /// Les paramètres de Windows.
    Xbox,
    /// Windows, sans ouvrir de programme.
    Store,
    None,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub publisher: Option<String>,
    /// Chemin tel que Windows l'écrit, pour l'affichage.
    pub location: Option<String>,
    #[serde(skip)]
    pub key: Option<String>,
    pub bytes: u64,
    /// Place prise par ses dossiers de données, en plus de `bytes`.
    pub data: u64,
    pub size_from: SizeFrom,
    pub last_used: Option<i64>,
    pub use_from: UseFrom,
    #[serde(skip)]
    pub steam_id: Option<u32>,
    pub way: Way,
    /// Commande de désinstallation, telle que Windows l'a enregistrée.
    #[serde(skip)]
    pub uninstall: Option<String>,
    #[serde(skip)]
    pub store: Option<StoreApp>,
}

/// Un jeu trouvé dans une bibliothèque Steam.
#[derive(Debug, Clone)]
pub struct SteamGame {
    pub id: u32,
    pub name: String,
    pub dir: String,
    pub last_played: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Steam {
    /// Dossiers `steamapps` de toutes les bibliothèques.
    pub libraries: Vec<String>,
    pub games: Vec<SteamGame>,
}

/// Composants partagés de Steam : ce n'est pas un jeu.
const STEAMWORKS_SHARED: u32 = 228_980;

pub fn read_steam(root: &Path) -> Steam {
    let mut libraries = vec![root.join("steamapps")];
    if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
        for (_, lib) in vdf::parse(&text).get("libraryfolders").map(|v| v.entries()).unwrap_or(&[]) {
            if let Some(p) = lib.text("path") {
                libraries.push(Path::new(p).join("steamapps"));
            }
        }
    }
    let mut seen = HashSet::new();
    libraries.retain(|l| seen.insert(path_key(l)));
    let mut steam = Steam::default();
    for lib in &libraries {
        steam.libraries.push(lib.to_string_lossy().into_owned());
        for entry in fs::read_dir(lib).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().to_lowercase();
            if !(file.starts_with("appmanifest_") && file.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else { continue };
            if let Some(game) = steam_game(&text, lib) {
                steam.games.push(game);
            }
        }
    }
    steam
}

fn steam_game(text: &str, library: &Path) -> Option<SteamGame> {
    let doc = vdf::parse(text);
    let app = doc.get("AppState")?;
    let id = app.text("appid")?.parse().ok()?;
    let installdir = app.text("installdir")?;
    // Le nom du dossier vient d'un fichier : il ne doit pas pouvoir en sortir.
    if id == STEAMWORKS_SHARED || installdir.is_empty() || installdir.contains(['/', '\\']) || installdir == ".." {
        return None;
    }
    Some(SteamGame {
        id,
        name: app.text("name").unwrap_or(installdir).to_string(),
        dir: library.join("common").join(installdir).to_string_lossy().into_owned(),
        last_played: app.text("LastPlayed").and_then(|t| t.parse().ok()).filter(|t| *t > 0),
    })
}

/// Jeux Epic, d'après les manifestes du lanceur.
fn read_epic(program_data: &Path) -> Vec<(String, String, String)> {
    let dir = program_data.join("Epic/EpicGamesLauncher/Data/Manifests");
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "item"))
        .filter_map(|e| {
            let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(e.path()).ok()?).ok()?;
            let text = |k: &str| json.get(k)?.as_str().map(str::to_string);
            Some((text("AppName")?, text("DisplayName")?, text("InstallLocation")?))
        })
        .collect()
}

/// Briques techniques : les désinstaller casse d'autres logiciels.
fn is_runtime(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "microsoft visual c++ 20",
        "microsoft .net",
        "microsoft windows desktop runtime",
        "microsoft asp.net core",
        "microsoft edge webview2",
        "vulkan run time",
        "windows sdk",
        "windows software development kit",
        "microsoft update health tools",
        "steamworks common",
    ]
    .iter()
    .any(|p| n.starts_with(p))
}

/// Chemin du programme dans une ligne de commande ou une icône (`"C:\A\b.exe" /x`, `C:\A\b.ico,0`).
fn program_path(command: &str) -> Option<String> {
    let c = command.trim();
    let path = match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?.to_string(),
        None => {
            let low = c.to_ascii_lowercase();
            let end = [".exe", ".ico", ".dll"].iter().filter_map(|x| low.find(x).map(|i| i + 4)).min()?;
            c.get(..end)?.to_string()
        }
    };
    path.contains(['\\', '/']).then_some(path)
}

/// Un dossier partagé (Program Files, Windows…) n'appartient à aucune application.
fn plausible(k: &str, m: &Machine) -> bool {
    let win = path_key(&m.windows);
    let shared: Vec<String> =
        m.program_files.iter().chain([&m.program_data, &m.users, &m.profile, &m.local, &m.local_low, &m.roaming, &m.temp, &m.root]).map(|p| path_key(p)).collect();
    let blocked = ["common files", "package cache", "installshield installation information", "programs", "microsoft", "steamapps", "common"];
    !k.is_empty()
        && !inside_or_same(k, &win)
        && !inside(k, &path_key(&m.temp))
        && !shared.iter().any(|s| k == s || inside(s, k))
        && !blocked.contains(&last(k))
        && !names::plugin_folder(last(k))
        && !k.contains("/package cache/")
        && !k.contains("/installshield installation information/")
        && (k.contains(":/") || k.starts_with('/'))
}

fn locate(raw: &RawApp, m: &Machine) -> Option<String> {
    let declared = raw.install_location.as_deref().map(|s| s.trim().trim_matches('"').trim_end_matches(['\\', '/']).to_string());
    if let Some(d) = declared.filter(|d| plausible(&key(d), m)) {
        return Some(d);
    }
    [&raw.display_icon, &raw.uninstall].into_iter().flatten().find_map(|c| {
        let exe = program_path(c)?;
        let mut dir = &exe[..exe.rfind(['\\', '/'])?];
        // « Appli\bin\app.exe » : le dossier de l'appli est au-dessus.
        if ["bin", "uninstall", "uninst", "x64", "win64"].contains(&last(&key(dir))) {
            dir = &dir[..dir.rfind(['\\', '/'])?];
        }
        plausible(&key(dir), m).then(|| dir.to_string())
    })
}

/// Éditeurs dont les applications sont des jeux, où qu'ils soient installés.
const GAME_MAKERS: &[&str] =
    &["blizzard entertainment", "cloud imperium", "cognosphere", "gaijin", "grinding gear games", "hoyoverse", "hypixel studios", "mihoyo", "mojang", "roblox", "wargaming"];

/// Un jeu, d'après son nom et son éditeur.
fn known_game(name: &str, publisher: Option<&str>) -> bool {
    let (name, publisher) = (name.to_lowercase(), publisher.unwrap_or("").to_lowercase());
    name.starts_with("minecraft") || GAME_MAKERS.iter().any(|g| publisher.starts_with(g)) && !name.contains("battle.net") && !name.contains("studio")
}

fn looks_like_game(k: &str, raw: &RawApp) -> bool {
    let publisher = raw.publisher.as_deref().unwrap_or("").to_lowercase();
    ["/steamapps/common/", "/epic games/", "/riot games/", "/ubisoft game launcher/games/", "/ea games/", "/gog games/", "/gog galaxy/games/", "/xboxgames/", "/rockstar games/"]
        .iter()
        .any(|p| k.contains(p) && !k.ends_with("/launcher"))
        || publisher.contains("gog.com") && !raw.name.to_lowercase().contains("galaxy")
        || raw.id.starts_with("Uplay Install")
}

/// Applications du Store qui font partie de Windows : les retirer casse autre chose.
fn part_of_windows(id: &str) -> bool {
    let n = id.to_lowercase();
    let essential = [
        "microsoft.windowsstore",
        "microsoft.storepurchaseapp",
        "microsoft.desktopappinstaller",
        "microsoft.sechealthui",
        "microsoft.gamingservices",
        "microsoft.xboxidentityprovider",
        // WSL : la retirer emporterait les systèmes Linux installés dedans.
        "microsoftcorporationii.windowssubsystemforlinux",
    ];
    essential.contains(&n.as_str())
        || ["microsoftwindows.", "microsoft.microsoftedge", "microsoft.languageexperiencepack", "microsoft.winget.", "microsoft.windowsappruntime"].iter().any(|p| n.starts_with(p))
        // Lecture des formats HEIF, AV1, WebP…
        || n.starts_with("microsoft.") && (n.ends_with("extension") || n.ends_with("extensions"))
}

/// « Jeu for lea » : certains programmes ajoutent le nom du compte au leur.
fn own_name<'a>(name: &'a str, m: &Machine) -> &'a str {
    let account = m.profile.file_name().unwrap_or_default().to_string_lossy();
    name.strip_suffix(&*account).and_then(|n| n.strip_suffix(" for ")).unwrap_or(name)
}

impl App {
    /// Application déjà désinstallée : juste de quoi reconnaître ce qu'elle a laissé.
    pub fn gone(name: &str, publisher: Option<&str>, location: Option<&str>, kind: Kind) -> App {
        App {
            id: String::new(),
            name: name.into(),
            kind,
            publisher: publisher.map(str::to_string),
            location: location.map(str::to_string),
            key: location.map(key).filter(|k| !k.is_empty()),
            bytes: 0,
            data: 0,
            size_from: SizeFrom::Unknown,
            last_used: None,
            use_from: UseFrom::Unknown,
            steam_id: None,
            way: Way::None,
            uninstall: None,
            store: None,
        }
    }
}

/// Ce que l'on sait d'une application au moment où on la trouve.
struct Found {
    id: String,
    name: String,
    kind: Kind,
    way: Way,
    publisher: Option<String>,
    dir: Option<String>,
    declared: Option<u64>,
    steam: Option<(u32, Option<i64>)>,
    uninstall: Option<String>,
    store: Option<StoreApp>,
}

impl Found {
    fn new(id: String, name: &str, kind: Kind, way: Way, dir: Option<String>) -> Found {
        Found { id, name: name.to_string(), kind, way, dir, publisher: None, declared: None, steam: None, uninstall: None, store: None }
    }
}

/// Liste des applications présentes sur le disque analysé, sans leur taille.
pub fn collect(m: &Machine, steam: &Steam) -> Vec<App> {
    let mut apps = gather(m, steam, false);
    // Quelques installateurs déclarent un dossier commun comme le leur : s'il contient les
    // applications de plusieurs autres éditeurs, il n'est à personne.
    let inner = |a: &App| {
        let others = apps.iter().filter(|b| b.way == Way::Windows && b.kind == Kind::Software && b.publisher.is_some() && b.publisher != a.publisher);
        others.filter(|b| b.key.as_deref().zip(a.key.as_deref()).is_some_and(|(b, a)| inside(b, a))).count()
    };
    let common: Vec<bool> = apps.iter().map(|a| a.way == Way::Windows && inner(a) >= 2).collect();
    for (a, _) in apps.iter_mut().zip(common).filter(|(_, c)| *c) {
        (a.location, a.key) = (None, None);
    }
    apps
}

/// Toutes les applications du PC, sur tous les disques, même celles que l'on ne montre
/// pas. À utiliser pour savoir si un dossier sert encore.
pub fn everywhere(m: &Machine, steam: &Steam) -> Vec<App> {
    gather(m, steam, true)
}

fn gather(m: &Machine, steam: &Steam, everything: bool) -> Vec<App> {
    let root = path_key(&m.root);
    // Une appli dont on ignore le dossier est presque toujours sur le disque de Windows :
    // ailleurs, l'afficher ferait croire qu'elle y prend de la place.
    let system = inside(&path_key(&m.windows), &root);
    let mut apps: Vec<App> = Vec::new();
    let mut places: HashSet<String> = HashSet::new();
    let mut push = |f: Found| {
        let k = f.dir.as_deref().map(key);
        match &k {
            Some(k) if !everything && (!inside(k, &root) || !places.insert(k.clone())) => return,
            None if !everything && !system => return,
            _ => {}
        }
        // Lancé en ce moment, sinon la date la plus récente entre Steam et Windows.
        let running = k.as_deref().is_some_and(|k| m.running.iter().any(|r| inside(r, k)));
        let from_windows = match &f.store {
            Some(s) => last_store_use(&s.family, &m.launches),
            None => last_use(&f.name, k.as_deref(), &m.launches),
        };
        let from_steam = f.steam.and_then(|s| s.1);
        let (last_used, use_from) = if running {
            (Some(m.now), UseFrom::Running)
        } else {
            match (from_steam, from_windows) {
                (Some(s), w) if w.is_none_or(|w| s >= w) => (Some(s), UseFrom::Steam),
                (_, Some(w)) => (Some(w), UseFrom::Windows),
                _ => (None, UseFrom::Unknown),
            }
        };
        apps.push(App {
            id: f.id,
            name: f.name,
            kind: f.kind,
            publisher: f.publisher,
            location: f.dir,
            key: k,
            bytes: f.declared.unwrap_or(0),
            data: 0,
            size_from: if f.declared.is_some() { SizeFrom::Declared } else { SizeFrom::Unknown },
            last_used: last_used.map(|t| t.min(m.now)),
            use_from,
            steam_id: f.steam.map(|s| s.0),
            way: f.way,
            uninstall: f.uninstall,
            store: f.store,
        });
    };

    // Steam, Epic et le Store d'abord : leurs informations sont plus sûres que le registre.
    for g in &steam.games {
        push(Found { steam: Some((g.id, g.last_played)), ..Found::new(format!("steam:{}", g.id), &g.name, Kind::Game, Way::Steam, Some(g.dir.clone())) });
    }
    for (id, name, dir) in read_epic(&m.program_data) {
        push(Found::new(format!("epic:{id}"), &name, Kind::Game, Way::Epic, Some(dir)));
    }
    let xbox = m.root.join("XboxGames");
    for s in m.store.iter().filter(|s| everything || !part_of_windows(&s.id) && !inside(&key(&s.path), &path_key(&m.windows))) {
        // « XboxGames\Jeu\Content » : le dossier du jeu est au-dessus.
        let game = inside(&key(&s.path), &path_key(&xbox));
        let depth = path_key(&xbox).split('/').count() + 1;
        let end = s.path.match_indices(['\\', '/']).nth(depth - 1).map(|(i, _)| i).filter(|_| game);
        let dir = s.path[..end.unwrap_or(s.path.len())].to_string();
        let name = s.name.as_deref().unwrap_or_else(|| s.id.rsplit('.').next().unwrap_or(&s.id));
        let kind = if game || known_game(name, s.publisher.as_deref()) { Kind::Game } else { Kind::Software };
        push(Found { publisher: s.publisher.clone(), store: Some(s.clone()), ..Found::new(format!("store:{}", s.family.to_lowercase()), name, kind, Way::Store, Some(dir)) });
    }
    for raw in &m.apps {
        if raw.name.trim().is_empty() || !everything && (raw.hidden || is_runtime(&raw.name)) {
            continue;
        }
        if let Some(id) = raw.id.strip_prefix("Steam App ").and_then(|i| i.parse::<u32>().ok())
            && steam.games.iter().any(|g| g.id == id)
        {
            continue;
        }
        let dir = locate(raw, m);
        let game = known_game(&raw.name, raw.publisher.as_deref()) || dir.as_deref().is_some_and(|d| looks_like_game(&key(d), raw));
        push(Found {
            publisher: raw.publisher.clone(),
            declared: raw.declared_size,
            uninstall: raw.uninstall.clone(),
            ..Found::new(
                format!("reg:{}", raw.id.to_lowercase()),
                own_name(raw.name.trim(), m),
                if game { Kind::Game } else { Kind::Software },
                if raw.uninstall.is_some() { Way::Windows } else { Way::None },
                dir,
            )
        });
    }
    // Jeux Xbox que Windows n'a pas déjà donnés : un dossier par jeu.
    for e in fs::read_dir(&xbox).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type().is_ok_and(|t| t.is_dir()) && name != "GameSave" {
            push(Found::new(format!("xbox:{}", name.to_lowercase()), &name, Kind::Game, Way::Xbox, Some(e.path().to_string_lossy().into_owned())));
        }
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launches::Launch;
    use std::path::PathBuf;

    fn machine() -> Machine {
        Machine {
            root: PathBuf::from(r"C:\"),
            windows: PathBuf::from(r"C:\Windows"),
            program_files: vec![PathBuf::from(r"C:\Program Files"), PathBuf::from(r"C:\Program Files (x86)")],
            program_data: PathBuf::from(r"C:\ProgramData"),
            users: PathBuf::from(r"C:\Users"),
            profile: PathBuf::from(r"C:\Users\lea"),
            local: PathBuf::from(r"C:\Users\lea\AppData\Local"),
            local_low: PathBuf::from(r"C:\Users\lea\AppData\LocalLow"),
            roaming: PathBuf::from(r"C:\Users\lea\AppData\Roaming"),
            temp: PathBuf::from(r"C:\Users\lea\AppData\Local\Temp"),
            now: 2_000_000_000,
            ..Machine::default()
        }
    }

    fn raw(id: &str, name: &str) -> RawApp {
        RawApp { id: id.into(), name: name.into(), ..RawApp::default() }
    }

    #[test]
    fn refuse_les_dossiers_partages() {
        let m = machine();
        for bad in [
            r"C:\",
            r"C:\Windows",
            r"C:\Windows\Installer",
            r"C:\Program Files",
            r"C:\Program Files\Common Files",
            r"C:\Users\lea",
            r"C:\Users\lea\AppData\Local\Programs",
            r"C:\ProgramData\Package Cache\{123}",
            r"C:\Users\lea\AppData\Local\Temp\x",
            "",
            "MonAppli",
        ] {
            assert!(!plausible(&key(bad), &m), "{bad}");
        }
        assert!(plausible(&key(r"C:\Program Files\Montage"), &m));
        assert!(plausible(&key(r"C:\Users\lea\AppData\Local\Discord"), &m));
    }

    #[test]
    fn devine_le_dossier() {
        let m = machine();
        let mut a = raw("x", "X");
        a.install_location = Some(r"C:\Program Files".into());
        a.display_icon = Some(r#""C:\Program Files\X\bin\x.exe",0"#.into());
        assert_eq!(locate(&a, &m).as_deref(), Some(r"C:\Program Files\X"));
        let mut b = raw("y", "Y");
        b.uninstall = Some(r"C:\Program Files\Y App\unins000.exe /SILENT".into());
        assert_eq!(locate(&b, &m).as_deref(), Some(r"C:\Program Files\Y App"));
        let mut c = raw("z", "Z");
        c.uninstall = Some("MsiExec.exe /X{AAAA}".into());
        assert_eq!(locate(&c, &m), None);
    }

    #[test]
    fn retire_le_nom_du_compte() {
        let m = Machine { profile: PathBuf::from("/Users/lea"), ..machine() };
        assert_eq!(own_name("Jeu for lea", &m), "Jeu");
        assert_eq!(own_name("Outils for lea2", &m), "Outils for lea2");
        assert_eq!(own_name("Outils for teams", &m), "Outils for teams");
        assert_eq!(own_name("lea", &m), "lea");
        assert_eq!(own_name("Jeu for ", &Machine::default()), "Jeu");
    }

    #[test]
    fn trie_et_dedoublonne() {
        let mut m = machine();
        let mut game = raw("Steam App 10", "Alpha");
        game.install_location = Some(r"C:\Steam\steamapps\common\Alpha".into());
        let mut same = raw("autre", "Alpha bis");
        same.install_location = Some(r"c:\steam\steamapps\common\alpha\".into());
        let mut elsewhere = raw("d", "Sur D");
        elsewhere.install_location = Some(r"D:\Trucs\Sur D".into());
        let mut hidden = raw("h", "Cachée");
        hidden.hidden = true;
        m.apps = vec![game, same, elsewhere, hidden, raw("vc", "Microsoft Visual C++ 2022 X64"), raw("seul", "Sans dossier")];
        let steam = Steam { libraries: vec![], games: vec![SteamGame { id: 10, name: "Alpha".into(), dir: r"C:\Steam\steamapps\common\Alpha".into(), last_played: Some(5) }] };
        let apps = collect(&m, &steam);
        let names: Vec<_> = apps.iter().map(|a| (a.name.as_str(), a.kind, a.last_used)).collect();
        assert_eq!(names, vec![("Alpha", Kind::Game, Some(5)), ("Sans dossier", Kind::Software, None)]);
    }

    #[test]
    fn un_autre_disque_ne_montre_que_ses_applis() {
        let mut m = machine();
        m.root = PathBuf::from(r"D:\");
        let mut ici = raw("d", "Sur D");
        ici.install_location = Some(r"D:\Trucs\Sur D".into());
        m.apps = vec![ici, raw("seul", "Sans dossier")];
        let names: Vec<_> = collect(&m, &Steam::default()).into_iter().map(|a| a.name).collect();
        assert_eq!(names, vec!["Sur D"]);
    }

    #[test]
    fn une_appli_ouverte_est_utilisee_aujourd_hui() {
        let mut m = machine();
        let mut a = raw("d", "Discord");
        a.install_location = Some(r"C:\Users\lea\AppData\Local\Discord".into());
        m.apps = vec![a];
        m.running = vec!["c:/users/lea/appdata/local/discord/app-1/discord.exe".into()];
        let apps = collect(&m, &Steam::default());
        assert_eq!((apps[0].last_used, apps[0].use_from), (Some(m.now), UseFrom::Running));
    }

    #[test]
    fn manifeste_steam_malveillant() {
        let t = |dir: &str| steam_game(&format!("\"AppState\" {{ \"appid\" \"1\" \"installdir\" \"{dir}\" }}"), Path::new("/lib"));
        assert!(t("..").is_none());
        assert!(t("../../Windows").is_none());
        assert!(t("Jeu").is_some());
    }

    #[test]
    fn applis_du_store() {
        let mut m = machine();
        let store = |id: &str, name: Option<&str>, path: &str| StoreApp {
            id: id.into(),
            family: format!("{id}_8wekyb3d8bbwe"),
            full: format!("{id}_1.0_x64__8wekyb3d8bbwe"),
            name: name.map(str::to_string),
            publisher: None,
            path: path.into(),
        };
        m.store = vec![
            store("Studio.Dessin", Some("Dessin"), r"C:\Program Files\WindowsApps\Studio.Dessin_1.0_x64__8wekyb3d8bbwe"),
            store("Studio.SansNom", None, r"C:\Program Files\WindowsApps\Studio.SansNom_1.0_x64__8wekyb3d8bbwe"),
            store("Studio.Rallye", Some("Rallye Été"), r"C:\XboxGames\Rallye Été\Content"),
            store("Microsoft.WindowsStore", Some("Microsoft Store"), r"C:\Program Files\WindowsApps\x"),
            store("Microsoft.HEIFImageExtension", Some("HEIF"), r"C:\Program Files\WindowsApps\y"),
            store("Studio.Systeme", Some("Système"), r"C:\Windows\SystemApps\z"),
        ];
        m.launches = vec![Launch { target: "studio.dessin_8wekyb3d8bbwe!app".into(), at: 42 }, Launch { target: "studio.dessinateur_8wekyb3d8bbwe!app".into(), at: 99 }];
        let apps = collect(&m, &Steam::default());
        let seen: Vec<_> = apps.iter().map(|a| (a.name.as_str(), a.kind, a.last_used, a.location.as_deref().unwrap().rsplit('\\').next().unwrap())).collect();
        assert_eq!(
            seen,
            vec![
                ("Dessin", Kind::Software, Some(42), "Studio.Dessin_1.0_x64__8wekyb3d8bbwe"),
                ("SansNom", Kind::Software, None, "Studio.SansNom_1.0_x64__8wekyb3d8bbwe"),
                ("Rallye Été", Kind::Game, None, "Rallye Été"),
            ]
        );
        assert!(apps.iter().all(|a| a.way == Way::Store));
    }
}
