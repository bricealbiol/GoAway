//! Applications et jeux installés.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::key::{inside, inside_or_same, key, last, path_key};
use crate::launches::last_use;
use crate::machine::{Machine, RawApp};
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
    pub size_from: SizeFrom,
    pub last_used: Option<i64>,
    pub use_from: UseFrom,
    #[serde(skip)]
    pub steam_id: Option<u32>,
    pub way: Way,
    /// Commande de désinstallation, telle que Windows l'a enregistrée.
    #[serde(skip)]
    pub uninstall: Option<String>,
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

fn looks_like_game(k: &str, raw: &RawApp) -> bool {
    let publisher = raw.publisher.as_deref().unwrap_or("").to_lowercase();
    ["/steamapps/common/", "/epic games/", "/riot games/", "/ubisoft game launcher/games/", "/ea games/", "/gog games/", "/gog galaxy/games/", "/xboxgames/", "/rockstar games/"]
        .iter()
        .any(|p| k.contains(p) && !k.ends_with("/launcher"))
        || publisher.contains("gog.com") && !raw.name.to_lowercase().contains("galaxy")
        || raw.id.starts_with("Uplay Install")
}

/// Liste des applications présentes sur le disque analysé, sans leur taille.
pub fn collect(m: &Machine, steam: &Steam) -> Vec<App> {
    let root = path_key(&m.root);
    // Une appli dont on ignore le dossier est presque toujours sur le disque de Windows :
    // ailleurs, l'afficher ferait croire qu'elle y prend de la place.
    let system = inside(&path_key(&m.windows), &root);
    let mut apps: Vec<App> = Vec::new();
    let mut places: HashSet<String> = HashSet::new();
    let mut push = |id: String,
                    name: String,
                    kind: Kind,
                    publisher: Option<String>,
                    dir: Option<String>,
                    declared: Option<u64>,
                    steam: Option<(u32, Option<i64>)>,
                    uninstall: Option<String>| {
        let k = dir.as_deref().map(key);
        match &k {
            Some(k) if !inside(k, &root) || !places.insert(k.clone()) => return,
            None if !system => return,
            _ => {}
        }
        // Lancé en ce moment, sinon la date la plus récente entre Steam et Windows.
        let running = k.as_deref().is_some_and(|k| m.running.iter().any(|r| inside(r, k)));
        let from_windows = last_use(&name, k.as_deref(), &m.launches);
        let from_steam = steam.and_then(|s| s.1);
        let (last_used, use_from) = if running {
            (Some(m.now), UseFrom::Running)
        } else {
            match (from_steam, from_windows) {
                (Some(s), w) if w.is_none_or(|w| s >= w) => (Some(s), UseFrom::Steam),
                (_, Some(w)) => (Some(w), UseFrom::Windows),
                _ => (None, UseFrom::Unknown),
            }
        };
        let way = match id.split(':').next() {
            Some("steam") => Way::Steam,
            Some("epic") => Way::Epic,
            Some("xbox") => Way::Xbox,
            _ if uninstall.is_some() => Way::Windows,
            _ => Way::None,
        };
        apps.push(App {
            id,
            name,
            kind,
            publisher,
            location: dir,
            key: k,
            bytes: declared.unwrap_or(0),
            size_from: if declared.is_some() { SizeFrom::Declared } else { SizeFrom::Unknown },
            last_used: last_used.map(|t| t.min(m.now)),
            use_from,
            steam_id: steam.map(|s| s.0),
            way,
            uninstall,
        });
    };

    // Steam et Epic d'abord : leurs informations sont plus sûres que le registre.
    for g in &steam.games {
        push(format!("steam:{}", g.id), g.name.clone(), Kind::Game, None, Some(g.dir.clone()), None, Some((g.id, g.last_played)), None);
    }
    for (id, name, dir) in read_epic(&m.program_data) {
        push(format!("epic:{id}"), name, Kind::Game, None, Some(dir), None, None, None);
    }
    for raw in &m.apps {
        if raw.hidden || raw.name.trim().is_empty() || is_runtime(&raw.name) {
            continue;
        }
        if let Some(id) = raw.id.strip_prefix("Steam App ").and_then(|i| i.parse::<u32>().ok())
            && steam.games.iter().any(|g| g.id == id)
        {
            continue;
        }
        let dir = locate(raw, m);
        let game = dir.as_deref().is_some_and(|d| looks_like_game(&key(d), raw));
        push(
            format!("reg:{}", raw.id.to_lowercase()),
            raw.name.trim().to_string(),
            if game { Kind::Game } else { Kind::Software },
            raw.publisher.clone(),
            dir,
            raw.declared_size,
            None,
            raw.uninstall.clone(),
        );
    }
    // Jeux Xbox : un dossier par jeu, absents du registre.
    let xbox = m.root.join("XboxGames");
    for e in fs::read_dir(&xbox).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type().is_ok_and(|t| t.is_dir()) && name != "GameSave" {
            push(format!("xbox:{}", name.to_lowercase()), name, Kind::Game, None, Some(e.path().to_string_lossy().into_owned()), None, None, None);
        }
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
