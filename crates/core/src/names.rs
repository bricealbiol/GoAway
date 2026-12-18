//! Reconnaître le dossier d'une application à son nom.
//!
//! Une erreur ici ferait proposer la suppression des données d'un autre programme. On
//! préfère donc rater un reste que se tromper de dossier.

use crate::apps::App;
use crate::key::{inside, inside_or_same, last};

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

/// Lettres et chiffres seulement, en minuscules.
pub fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

pub fn shared(folder: &str) -> bool {
    let f = plain(folder);
    f.is_empty() || SHARED.contains(&f.as_str())
}

/// « Montage 2.1 (x64) » devient « Montage ».
fn without_version(name: &str) -> String {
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

/// « Hypixel Studios Canada Inc. » devient « hypixelstudioscanada ».
fn publisher_folder(publisher: &str) -> String {
    let words = publisher
        .split([' ', ','])
        .filter(|w| !["inc", "llc", "ltd", "limited", "gmbh", "corp", "corporation", "co", "sa", "sas", "sarl", "ab", "bv", "srl"].contains(&plain(w).as_str()));
    plain(&words.collect::<String>())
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
        // « C:\…\common\Rallye » : le nom du dossier d'installation compte aussi.
        if let Some(dir) = app.key.as_deref().map(last) {
            exact.push(plain(dir));
        }
        exact.retain(|n| n.chars().count() >= 3 && !SHARED.contains(&n.as_str()));
        exact.sort();
        exact.dedup();
        Names { exact, publisher }
    }

    pub fn matches(&self, folder: &str) -> Option<Match> {
        let f = plain(folder);
        if shared(folder) {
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
        self.exact.iter().any(|n| close(n, &f) || close(&f, n)).then_some(Match::Close)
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
    if let Some(a) = apps.iter().find(|a| a.key.as_deref().is_some_and(|k| inside_or_same(folder_key, k) || inside(k, folder_key))) {
        return Some(a);
    }
    let named = apps.iter().filter_map(|a| Some((Names::of(a).matches(name)?, a)));
    // Le plus long nom gagne : « Studio Pro » avant « Studio ».
    named.max_by_key(|(m, a)| (*m, std::cmp::Reverse(a.name.len()))).map(|(_, a)| a)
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
    fn trouve_le_proprietaire() {
        let apps = [app("Studio", None, None), app("Studio Pro", None, None), app("Autre", None, Some("c:/users/lea/appdata/local/zzz/app"))];
        assert_eq!(owner(&apps, "c:/x/studio pro", "Studio Pro").map(|a| a.id.as_str()), Some("studio pro"));
        assert_eq!(owner(&apps, "c:/users/lea/appdata/local/zzz", "zzz").map(|a| a.id.as_str()), Some("autre"));
        assert!(owner(&apps, "c:/x/inconnu", "Inconnu").is_none());
    }
}
