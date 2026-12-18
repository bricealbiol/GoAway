//! Reconnaître le dossier d'une application à son nom.
//!
//! Une erreur ici ferait proposer la suppression des données d'un autre programme. On
//! préfère donc rater un reste que se tromper de dossier.

use std::path::Path;

use crate::apps::{self, App, Steam};
use crate::key::{inside, inside_or_same, last, path_key};
use crate::list::{Kind, list};
use crate::machine::{Machine, UserFolder};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Match {
    /// Un nom commence par l'autre : « Hytale » et « Hytale Server ».
    Close,
    /// Le même nom, au numéro de version et à la ponctuation près.
    Exact,
}

/// Dossiers que Windows ou plusieurs programmes se partagent : jamais ceux d'une seule
/// application, quel que soit son nom.
const SHARED: &[&str] = &[
    "adobe",
    "amd",
    "apple",
    "applicationdata",
    "apps",
    "cache",
    "caches",
    "comms",
    "commonfiles",
    "connecteddevicesplatform",
    "crashdumps",
    "d3dscache",
    "data",
    "desktop",
    "documents",
    "downloads",
    "epic",
    "epicgames",
    "fonts",
    "frgoawaydesktop",
    "games",
    "goaway",
    "google",
    "history",
    "intel",
    "java",
    "logs",
    "microsoft",
    "microsofthelp",
    "mozilla",
    "nvidia",
    "nvidiacorporation",
    "oem",
    "packagecache",
    "packages",
    "peerdistrepub",
    "placeholdertilelogofolder",
    "programs",
    "publishers",
    "regid",
    "roaming",
    "local",
    "locallow",
    "softwaredistribution",
    "ssh",
    "steam",
    "steamapps",
    "system",
    "system32",
    "temp",
    "templates",
    "tmp",
    "update",
    "usoprivate",
    "usoshared",
    "virtualstore",
    "windows",
    "windowsapps",
    "windowsdefender",
    "windowsnt",
    "windowspowershell",
];

/// Dossiers où tous les éditeurs rangent leurs modules audio. Un installateur les déclare
/// parfois comme le sien.
const PLUGINS: &[&str] = &["vst", "vst2", "vst3", "vstplugins", "vst2plugins", "vst3plugins", "clap", "aax", "plugins", "components", "presets", "audio"];

/// Outils et moteurs dont les données servent à plusieurs programmes.
const TOOLS: &[&str] = &[
    "battleye",
    "crashreportclient",
    "easyanticheat",
    "electron",
    "gradle",
    "inteltools",
    "maven",
    "node",
    "nodegyp",
    "npm",
    "npmcache",
    "nuget",
    "openvr",
    "pip",
    "pnpm",
    "pnpmcache",
    "pnpmstore",
    "squirreltemp",
    "unity",
    "unrealengine",
    "uv",
    "yarn",
];

/// Noms trop courants pour désigner une application.
const GENERIC: &[&str] =
    &["app", "application", "bin", "client", "common", "current", "game", "install", "installer", "launcher", "log", "program", "shared", "tools", "user", "userdata", "users"];

/// Lettres et chiffres seulement, en minuscules.
pub fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

pub fn shared(folder: &str) -> bool {
    let f = plain(folder);
    f.is_empty() || [SHARED, PLUGINS, TOOLS].iter().any(|l| l.contains(&f.as_str()))
}

/// Un dossier commun, mais pas le nom d'un éditeur : « Adobe » est les deux.
pub fn shared_place(folder: &str) -> bool {
    const MAKERS: &[&str] = &["adobe", "amd", "apple", "epic", "epicgames", "intel", "java", "mozilla", "nvidia", "nvidiacorporation", "steam", "unity"];
    shared(folder) && !MAKERS.contains(&plain(folder).as_str())
}

/// « VST3 », « Plug-Ins »… : le dossier de personne en particulier.
pub fn plugin_folder(folder: &str) -> bool {
    PLUGINS.contains(&plain(folder).as_str())
}

/// Peut-on reconnaître une application à ce nom ?
fn telling(name: &str) -> bool {
    !shared(name) && !GENERIC.contains(&plain(name).as_str())
}

/// « Montage 2.1 (x64) » devient « Montage ».
pub fn without_version(name: &str) -> String {
    let name = name.split(['(', '[']).next().unwrap_or(name);
    let mut words: Vec<&str> = name.split_whitespace().collect();
    while words.len() > 1 {
        let w = words[words.len() - 1].trim_start_matches(['v', 'V']);
        let number = w.starts_with(|c: char| c.is_ascii_digit()) && w.chars().all(|c| c.is_ascii_digit() || ".-_".contains(c));
        // Un chiffre seul fait partie du nom d'un jeu : « Citadelle 4 ».
        let version = number && w.contains('.');
        if version || ["version", "x64", "x86", "64-bit", "32-bit", "-"].contains(&words[words.len() - 1].to_lowercase().as_str()) {
            words.pop();
        } else {
            break;
        }
    }
    words.join(" ")
}

/// « Hypixel Studios Canada Inc. » devient « Hypixel Studios Canada ».
pub fn brand(publisher: &str) -> String {
    const LEGAL: &[&str] = &[
        "inc",
        "llc",
        "llp",
        "ltd",
        "limited",
        "gmbh",
        "corp",
        "corporation",
        "co",
        "sa",
        "sas",
        "sarl",
        "ab",
        "bv",
        "srl",
        "pbc",
        "coltd",
        "aps",
        "ag",
        "oy",
        "kk",
        "pty",
        "plc",
        "usa",
    ];
    let words = publisher.split([' ', ',']).filter(|w| !plain(w).is_empty() && !LEGAL.contains(&plain(w).as_str()));
    words.collect::<Vec<_>>().join(" ")
}

/// « Hypixel Studios Canada Inc. » devient « hypixelstudioscanada ».
fn publisher_folder(publisher: &str) -> String {
    plain(&brand(publisher))
}

#[derive(Debug, Clone)]
pub struct Names {
    exact: Vec<String>,
    publisher: Option<String>,
}

impl Names {
    pub fn of(app: &App) -> Names {
        let publisher = app.publisher.as_deref().map(publisher_folder).filter(|p| p.chars().count() >= 3);
        let short = without_version(&app.name);
        let mut exact = vec![plain(&app.name), plain(&short)];
        // « Hytale Launcher » installe « Hytale ». Mais « Éditeur Launcher » ne possède pas
        // tout ce que fait cet éditeur.
        if let Some((name, tail)) = short.rsplit_once(' ')
            && ["launcher", "client", "app", "desktop"].contains(&tail.to_lowercase().as_str())
            && publisher.as_deref() != Some(plain(name).as_str())
        {
            exact.push(plain(name));
        }
        // Le nom du dossier d'installation compte aussi, s'il ressemble à celui de
        // l'application. Steam donne un dossier à chaque jeu, même sous un autre nom.
        if let Some(dir) = app.key.as_deref().map(|k| plain(last(k))) {
            let name = plain(&short);
            if app.steam_id.is_some() || dir.chars().count() >= 4 && (name.contains(&dir) || dir.contains(&name)) {
                exact.push(dir);
            }
        }
        exact.retain(|n| n.chars().count() >= 3 && telling(n));
        exact.sort();
        exact.dedup();
        Names { exact, publisher }
    }

    pub fn matches(&self, folder: &str) -> Option<Match> {
        let f = plain(folder);
        if !telling(folder) {
            return None;
        }
        if self.exact.contains(&f) {
            return Some(Match::Exact);
        }
        // Le dossier d'un éditeur contient aussi ses autres programmes.
        if self.is_publisher(folder) {
            return None;
        }
        let close = |a: &str, b: &str| b.chars().count() >= 5 && a.starts_with(b);
        // « app.auteur.montage » : l'identifiant que certains programmes donnent à leurs données.
        let parts: Vec<String> = folder.split('.').map(plain).collect();
        let identifier = parts.len() >= 3 && parts.iter().any(|p| self.exact.contains(p));
        (identifier || self.exact.iter().any(|n| close(n, &f) || close(&f, n))).then_some(Match::Close)
    }

    /// Comme [`Names::matches`], pour dire à qui est un dossier. « Studio » ressemble à
    /// « Studio Pro », mais peut être à n'importe qui : il faut au moins le nom entier.
    pub fn owns(&self, folder: &str) -> Option<Match> {
        let f = plain(folder);
        let whole = folder.split('.').count() >= 3 || self.exact.iter().any(|n| f.starts_with(n.as_str()));
        self.matches(folder).filter(|m| *m == Match::Exact || whole)
    }

    /// « Éditeur\Appli » : dans le dossier de l'éditeur, « Éditeur Appli » s'écrit souvent « Appli ».
    pub fn matches_inside(&self, publisher: &str, folder: &str) -> Option<Match> {
        let joined = plain(publisher) + &plain(folder);
        if self.exact.contains(&joined) { Some(Match::Exact) } else { self.matches(folder) }
    }

    pub fn is_publisher(&self, folder: &str) -> bool {
        self.publisher.as_deref() == Some(plain(folder).as_str())
    }
}

/// À quelle application installée appartient ce dossier ? `None` si aucune ne lui ressemble.
pub fn owner<'a>(apps: &'a [App], folder_key: &str, name: &str) -> Option<&'a App> {
    if let Some(a) = apps.iter().find(|a| a.key.as_deref().is_some_and(|k| inside_or_same(folder_key, k))) {
        return Some(a);
    }
    // Une application est rangée dedans : le dossier est à elle, sauf s'il est commun ou si
    // d'autres y sont aussi.
    let mut within = apps.iter().filter(|a| a.key.as_deref().is_some_and(|k| inside(k, folder_key)));
    match (within.next(), within.next()) {
        (Some(a), None) if !shared(name) => return Some(a),
        (Some(_), _) => return None,
        _ => {}
    }
    named(apps, name)
}

/// L'application dont le nom ressemble le plus à celui-ci.
pub fn named<'a>(apps: &'a [App], name: &str) -> Option<&'a App> {
    let named = apps.iter().filter_map(|a| Some((Names::of(a).owns(name)?, a)));
    // Le plus long nom gagne : « Studio Pro » avant « Studio ».
    named.max_by_key(|(m, a)| (*m, a.name.len())).map(|(_, a)| a)
}

/// « Nacre » et « Nacre Europe » : le second nom commence par tous les mots du premier.
pub fn same_start(short: &str, long: &str) -> bool {
    let (s, l) = (words(short), words(long));
    !s.is_empty() && l.starts_with(&s)
}

/// Découpe un nom en mots : « CitadelleGame », « Grand Tournoi 25 ».
fn words(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    let mut before = ' ';
    for c in s.chars() {
        if !c.is_alphanumeric() || before.is_lowercase() && c.is_uppercase() {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut().expect("jamais vide").extend(c.to_lowercase());
        }
        before = c;
    }
    out.retain(|w| !w.is_empty());
    out
}

/// Tout ce qui prouve qu'un programme est encore là : applications de tous les disques,
/// même celles que Windows cache, raccourcis du menu Démarrer, dossiers de Program Files
/// et modules audio.
///
/// Sert à dire « ce dossier n'est à personne ». On y voit donc des ressemblances
/// partout : se tromper dans ce sens ne fait que cacher un bouton.
pub struct Known(Vec<(String, Vec<String>)>);

impl Known {
    pub fn of(m: &Machine, steam: &Steam) -> Known {
        let all = apps::everywhere(m, steam);
        let mut names: Vec<String> = all.iter().map(|a| without_version(&a.name)).collect();
        names.extend(all.iter().filter_map(|a| a.publisher.clone()));
        names.extend(all.iter().filter_map(|a| a.key.as_deref().map(last).map(str::to_string)));
        names.extend(m.store.iter().map(|s| s.id.clone()));
        // Les programmes ouverts, même sans installation.
        names.extend(m.running.iter().map(|r| last(r).trim_end_matches(".exe").to_string()));
        let menu = |base: &Path| base.join("Microsoft").join("Windows").join("Start Menu").join("Programs");
        let desktops = m.folders.iter().filter(|(k, _)| *k == UserFolder::Desktop).map(|(_, p)| p.clone());
        for place in [menu(&m.roaming), menu(&m.program_data), m.users.join("Public").join("Desktop")].into_iter().chain(desktops) {
            names.extend(titles(&place, 2));
        }
        for p in &m.program_files {
            names.extend(titles(p, 1));
            names.extend(titles(&p.join("Common Files"), 1));
            names.extend(titles(&p.join("Common Files").join("VST3"), 1));
        }
        names.extend(titles(&m.local.join("Programs"), 1));
        Known::from_names(names)
    }

    pub fn from_names(names: impl IntoIterator<Item = String>) -> Known {
        let mut all: Vec<_> = names.into_iter().filter(|n| telling(n)).map(|n| (plain(&n), words(&n))).collect();
        all.sort();
        all.dedup();
        Known(all)
    }

    /// Un programme présent ressemble-t-il, même de loin, au nom de ce dossier ?
    pub fn uses(&self, folder: &str) -> bool {
        const COMMON: &[&str] = &["the", "my", "new", "le", "la", "les", "un", "une", "pro", "app", "game", "games", "microsoft", "windows"];
        let (f, parts) = (plain(folder), words(folder));
        let long = |s: &str, n: usize| s.chars().count() >= n;
        // « app.auteur.montage »
        let domain: Vec<String> = if folder.split('.').count() >= 3 {
            folder.split('.').map(plain).filter(|s| long(s, 3) && !["com", "org", "net", "app", "dev"].contains(&s.as_str())).collect()
        } else {
            vec![]
        };
        self.0.iter().any(|(name, named)| {
            let first = parts.first().zip(named.first()).is_some_and(|(a, b)| a == b && long(a, 2) && !COMMON.contains(&a.as_str()));
            let start = (1..=named.len()).any(|n| named[..n].concat() == f);
            let word = long(&f, 3) && named.contains(&f);
            let close = long(&f, 5) && name.starts_with(&f) || long(name, 5) && f.starts_with(name.as_str());
            first
                || start
                || word
                || close
                || domain.iter().any(|d| d == name || named.contains(d) || long(name, 5) && (d.starts_with(name.as_str()) || name.starts_with(d.as_str())))
        })
    }
}

/// Noms des dossiers et des raccourcis d'un dossier, sans leur extension.
fn titles(place: &Path, depth: u8) -> Vec<String> {
    let mut out = Vec::new();
    for e in list(place).unwrap_or_default() {
        let name = e.name.to_string_lossy().into_owned();
        if e.kind == Kind::Dir && depth > 1 {
            out.extend(titles(&place.join(&e.name), depth - 1));
        }
        out.push(match name.rsplit_once('.') {
            Some((stem, ext)) if ["lnk", "url", "vst3", "exe", "ini"].contains(&ext.to_lowercase().as_str()) => stem.to_string(),
            _ => name,
        });
    }
    out
}

/// Sans trace d'activité pendant ce temps, un dossier ne sert sans doute plus.
const QUIET_DAYS: i64 = 30;

/// Dossier de données dont aucun programme présent n'est propriétaire, et qui n'a pas
/// bougé depuis un mois : sans doute un reste.
pub fn orphan(m: &Machine, known: &Known, path: &Path) -> bool {
    let k = path_key(path);
    let places = [&m.local, &m.local_low, &m.roaming, &m.program_data, &m.local.join("Programs")].map(|p| path_key(p));
    crate::key::parent(&k).is_some_and(|p| places.iter().any(|d| d == p))
        && !shared(last(&k))
        && !m.running.iter().any(|r| inside(r, &k))
        && !path.file_name().is_some_and(|n| known.uses(&n.to_string_lossy()))
        && crate::caches::aged(path, m.now - QUIET_DAYS * 86_400).recent == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{Kind, SizeFrom, UseFrom, Way};

    pub fn app(name: &str, publisher: Option<&str>, key: Option<&str>) -> App {
        App {
            id: name.to_lowercase(),
            name: name.into(),
            kind: Kind::Software,
            publisher: publisher.map(str::to_string),
            location: None,
            key: key.map(str::to_string),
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

    #[test]
    fn reconnait_le_nom_malgre_la_version() {
        let n = Names::of(&app("Montage Pro 2.1.4 (x64)", Some("Studio Lune SAS"), Some("c:/program files/montagepro")));
        assert_eq!(n.matches("Montage Pro"), Some(Match::Exact));
        assert_eq!(n.matches("montage-pro"), Some(Match::Exact));
        assert_eq!(n.matches("MontagePro2"), Some(Match::Close));
        assert_eq!(n.matches("Montagne"), None);
        // Le chiffre d'une suite n'est pas une version.
        assert_eq!(Names::of(&app("Citadelle 4", None, None)).matches("Citadelle 3"), None);
        assert_eq!(Names::of(&app("Citadelle 4", None, None)).matches("Citadelle 4"), Some(Match::Exact));
    }

    #[test]
    fn jeu_et_lanceur() {
        let n = Names::of(&app("Hytale Launcher", Some("Hypixel Studios Canada Inc."), None));
        assert_eq!(n.matches("Hytale"), Some(Match::Exact));
        assert_eq!(n.matches("Hytale Server"), Some(Match::Close));
        // L'éditeur a d'autres jeux : son dossier n'est pas celui du lanceur.
        assert_eq!(Names::of(&app("Grand Studio Launcher", Some("Grand Studio"), None)).matches("Grand Studio"), None);
        assert!(n.is_publisher("Hypixel Studios Canada"));
    }

    #[test]
    fn jamais_un_dossier_partage() {
        for (name, publisher, folder) in [
            ("Microsoft Edge", "Microsoft Corporation", "Microsoft"),
            ("Google Chrome", "Google LLC", "Google"),
            ("NVIDIA App", "NVIDIA Corporation", "NVIDIA Corporation"),
            ("Steam", "Valve Corporation", "Steam"),
            ("Studio Lune Montage", "Studio Lune SAS", "Studio Lune"),
            ("Temp", "X", "Temp"),
            ("Go", "Google", "Google"),
            ("", "", ""),
        ] {
            assert_eq!(Names::of(&app(name, Some(publisher), None)).matches(folder), None, "{name} / {folder}");
        }
        // Mais un éditeur et son unique appli peuvent porter le même nom.
        assert_eq!(Names::of(&app("Messagerie", Some("Messagerie Inc."), None)).matches("messagerie"), Some(Match::Exact));
        let n = Names::of(&app("Studio Lune Montage", Some("Studio Lune SAS"), None));
        assert_eq!(n.matches_inside("Studio Lune", "Montage"), Some(Match::Exact));
        assert_eq!(n.matches_inside("Studio Lune", "Son"), None);
    }

    #[test]
    fn ni_les_dossiers_de_modules_ni_les_noms_passe_partout() {
        // L'installateur d'un module audio déclare le dossier commun comme le sien.
        let n = Names::of(&app("Reverbe version 1.1", Some("Studio Son"), Some("c:/program files/common files/vst3")));
        assert_eq!(n.matches("VST3"), None);
        assert_eq!(n.matches("Reverbe"), Some(Match::Exact));
        let n = Names::of(&app("Dessin", None, Some("c:/program files/dessin/app")));
        assert_eq!(n.matches("app"), None);
        // Un dossier au nom sans rapport n'est pas un second nom.
        assert_eq!(Names::of(&app("Peinture", None, Some("c:/program files/outils"))).matches("Outils"), None);
        for common in ["VST3", "VstPlugins", "Plug-Ins", "CLAP", "EasyAntiCheat", "npm-cache"] {
            assert!(shared(common), "{common}");
        }
    }

    #[test]
    fn identifiant_d_application() {
        let n = Names::of(&app("Montage", None, None));
        assert_eq!(n.matches("app.auteur.montage"), Some(Match::Close));
        assert_eq!(n.matches("com.montage.studio"), Some(Match::Close));
        assert_eq!(n.matches("app.auteur.peinture"), None);
        assert_eq!(n.matches("montage.bak"), Some(Match::Close));
    }

    #[test]
    fn un_programme_present_se_reconnait_de_loin() {
        let known = |names: &[&str]| Known::from_names(names.iter().map(|n| n.to_string()));
        let k = known(&["Montage", "Grand Tournoi 25", "Studio Lune", "ZX Sports", "Lanceur Nord", "Le Village"]);
        for used in ["app.auteur.montage", "MontageGame", "com.studiolune.xyz", "ZX", "Studio Lune SAS", "nord", "Lanceur-updater", "grandtournoi"] {
            assert!(k.uses(used), "{used}");
        }
        for free in ["Vieux Jeu", "le-phare", "app.auteur.peinture", "Citadelle"] {
            assert!(!k.uses(free), "{free}");
        }
    }

    #[test]
    fn trouve_le_proprietaire() {
        let apps = [app("Studio", None, None), app("Studio Pro", None, None), app("Autre", None, Some("c:/users/lea/appdata/local/zzz/app"))];
        assert_eq!(owner(&apps, "c:/x/studio pro", "Studio Pro").map(|a| a.id.as_str()), Some("studio pro"));
        assert_eq!(owner(&apps, "c:/users/lea/appdata/local/zzz", "zzz").map(|a| a.id.as_str()), Some("autre"));
        assert!(owner(&apps, "c:/x/inconnu", "Inconnu").is_none());
        // Un dossier commun, ou partagé par deux applications, n'est à aucune des deux.
        let vst = [app("Reverbe", None, Some("c:/common files/vst3/reverbe"))];
        assert!(owner(&vst, "c:/common files/vst3", "VST3").is_none());
        let two = [app("Son", None, Some("c:/nacre/son")), app("Image", None, Some("c:/nacre/image"))];
        assert!(owner(&two, "c:/nacre", "Nacre").is_none());
        // « Studio » tout court peut être à un autre programme du même genre.
        assert_eq!(owner(&apps, "c:/x/studio pro 2", "Studio Pro 2").map(|a| a.id.as_str()), Some("studio pro"));
        assert!(owner(&apps[1..], "c:/x/studio", "Studio").is_none());
    }
}
