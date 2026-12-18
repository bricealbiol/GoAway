//! Nettoyage de Windows lui-même : vieux composants, anciens pilotes, plantages, mises à
//! jour et points de restauration.
//!
//! Cela demande les droits administrateur. La fenêtre de GoAway ne les a jamais : c'est un
//! second GoAway, sans fenêtre, qui les reçoit le temps du nettoyage (voir [`crate::admin`]).
//!
//! Ce qui protège Windows :
//! - le second GoAway ne comprend que les noms de [`Task`] : ni chemin, ni commande ;
//! - chaque tâche passe par l'outil prévu par Microsoft quand il existe, sans jamais le forcer ;
//! - un pilote ne part que si un plus récent du même nom est là, et si rien ne s'en sert ;
//! - le point de restauration le plus récent reste toujours.

#[cfg(windows)]
mod drivers;
#[cfg(windows)]
pub(crate) mod tools;
#[cfg(windows)]
mod work;
#[cfg(windows)]
pub use work::{clean, look};

use goaway_core::apps::{App, Kind};
use serde::{Deserialize, Serialize};

use crate::uninstall::Target;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Task {
    /// Versions remplacées des composants de Windows.
    Components,
    /// Versions remplacées des pilotes.
    Drivers,
    /// Copies de la mémoire faites lors d'un écran bleu.
    Crashes,
    /// Mises à jour téléchargées il y a longtemps.
    Updates,
    /// Mises à jour gardées pour les envoyer à d'autres PC.
    Sharing,
    /// Points de restauration, sauf le dernier.
    Restore,
}

impl Task {
    pub const ALL: [Task; 6] = [Task::Crashes, Task::Updates, Task::Sharing, Task::Drivers, Task::Restore, Task::Components];

    /// Bloc de la carte où se trouve cette place.
    pub fn item(self) -> &'static str {
        match self {
            Task::Components => "windows-reserve",
            Task::Drivers => "windows-pilotes",
            Task::Crashes => "windows-plantages",
            Task::Updates => "cache:windows-update",
            Task::Sharing | Task::Restore => "protege",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub label: String,
    pub bytes: Option<u64>,
    /// Date, en secondes depuis 1970.
    pub at: Option<i64>,
}

/// Ce qu'une tâche peut enlever.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub task: Task,
    /// `None` : Windows ne le dit pas d'avance.
    pub bytes: Option<u64>,
    /// Faux : c'est un maximum.
    pub exact: bool,
    pub count: usize,
    pub lines: Vec<Line>,
}

/// Ce qu'une tâche a enlevé.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Done {
    pub task: Task,
    pub bytes: u64,
    pub error: Option<String>,
}

/// Ce que la fenêtre demande au GoAway administrateur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ask {
    Look,
    Clean(Vec<Task>),
    /// Restes choisis d'une application désinstallée.
    Remove(Gone, Vec<Target>),
}

/// Application qui vient d'être désinstallée.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gone {
    pub name: String,
    pub publisher: Option<String>,
    pub location: Option<String>,
    pub game: bool,
}

impl Gone {
    pub fn of(app: &App) -> Gone {
        Gone { name: app.name.clone(), publisher: app.publisher.clone(), location: app.location.clone(), game: app.kind == Kind::Game }
    }

    /// De quoi refaire la recherche. Sans identifiant : si l'application est encore
    /// installée, elle protège donc ses propres dossiers.
    pub fn app(&self) -> App {
        App::gone(&self.name, self.publisher.as_deref(), self.location.as_deref(), if self.game { Kind::Game } else { Kind::Software })
    }
}

/// Ce qu'il répond : des étapes, puis une réponse finale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reply {
    Step {
        task: Task,
        percent: Option<f32>,
    },
    /// Copie d'une tâche planifiée, envoyée avant de l'enlever : chemin, contenu.
    Keep(String, String),
    Found(Vec<Found>),
    Done(Vec<Done>),
    /// Ce qui est vraiment parti.
    Removed(Vec<Target>),
}

/// Combien de paquets de composants Windows conseille-t-il d'enlever ? D'après ce que DISM
/// écrit avec `/English`.
///
/// DISM donne aussi la taille des composants « non utilisés », mais presque tout doit y
/// rester : sur un Windows d'essai, 3,8 Go annoncés en ont rendu 2 Mo. GoAway n'affiche
/// donc aucune taille, et ne propose rien si Windows ne le conseille pas. Deux paquets
/// restent souvent comptés après un nettoyage : s'il est récent, ils n'annoncent rien.
pub fn read_components(text: &str, now: i64) -> Option<usize> {
    let field = |name: &str| text.lines().find_map(|l| l.trim().strip_prefix(name)?.trim().strip_prefix(':').map(str::trim));
    let packages: usize = field("Number of Reclaimable Packages")?.parse().ok()?;
    // « 2026-11-02 10:11:12 »
    let last = field("Date of Last Cleanup").and_then(|d| read_wmi_date(&d.replace(['-', ':', ' '], "")));
    let fresh = last.is_some_and(|t| now - t < 7 * 86_400);
    (field("Component Store Cleanup Recommended")?.eq_ignore_ascii_case("yes") && !(fresh && packages <= 2)).then_some(packages)
}

/// Dernier pourcentage écrit : « [=====  20.4%  ] ».
pub fn read_percent(text: &str) -> Option<f32> {
    let before = &text[..text.rfind('%')?];
    let number = before.rsplit(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').next()?;
    number.replace(',', ".").parse().ok().filter(|p| (0.0..=100.0).contains(p))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Driver {
    /// Nom donné par Windows : « oem12.inf ».
    pub inf: String,
    /// Nom donné par le fabricant : « carte_son.inf ».
    pub original: String,
    pub provider: String,
    pub class: String,
    /// Année, mois, jour.
    pub date: (u16, u8, u8),
    pub version: [u16; 4],
    pub bytes: u64,
    /// Un appareil, même débranché, un service ou un programme s'en sert.
    pub used: bool,
}

/// Matériel courant. Le stockage, les cartes mères ou les imprimantes n'y sont pas exprès :
/// le gain serait faible et une erreur, gênante.
pub const DRIVER_CLASSES: &[&str] = &[
    "{4d36e968-e325-11ce-bfc1-08002be10318}", // affichage
    "{4d36e96c-e325-11ce-bfc1-08002be10318}", // son
    "{4d36e972-e325-11ce-bfc1-08002be10318}", // réseau
    "{4d36e96b-e325-11ce-bfc1-08002be10318}", // claviers
    "{4d36e96f-e325-11ce-bfc1-08002be10318}", // souris
    "{4d36e96e-e325-11ce-bfc1-08002be10318}", // écrans
    "{745a17a0-74d3-11d0-b6fe-00a0c90f57da}", // manettes et périphériques d'entrée
    "{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}", // Bluetooth
    "{ca3e7ab9-b4c3-4ae6-8251-579ef933890f}", // caméras
];

/// Pilotes remplacés par un plus récent du même nom, et dont rien ne se sert.
pub fn old_drivers(all: &[Driver]) -> Vec<&Driver> {
    let same = |a: &Driver, b: &Driver| a.original.eq_ignore_ascii_case(&b.original) && a.provider == b.provider && a.class.eq_ignore_ascii_case(&b.class);
    let newer = |a: &Driver, b: &Driver| a.date >= b.date && a.version > b.version;
    let mut old: Vec<&Driver> =
        all.iter().filter(|d| !d.used && DRIVER_CLASSES.iter().any(|c| c.eq_ignore_ascii_case(&d.class)) && all.iter().any(|n| same(n, d) && newer(n, d))).collect();
    old.sort_by_key(|d| std::cmp::Reverse(d.bytes));
    old
}

/// « 11/03/2026 » à l'américaine, et « 32.0.15.9144 ».
pub fn read_driver_version(date: &str, version: &str) -> Option<((u16, u8, u8), [u16; 4])> {
    let mut d = date.trim().split(['/', '-']);
    let (month, day, year) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    let mut v = [0; 4];
    for (i, part) in version.trim().split('.').enumerate() {
        *v.get_mut(i)? = part.trim().parse().ok()?;
    }
    Some(((year, month, day), v))
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestorePoint {
    pub number: u32,
    pub at: Option<i64>,
    pub name: String,
}

/// Points de restauration et place qu'ils occupent, d'après les lignes de `tools::restore`.
pub fn read_restore(text: &str) -> (Vec<RestorePoint>, u64) {
    let (mut points, mut bytes) = (Vec::new(), 0);
    for line in text.lines() {
        match line.trim_end().splitn(4, '\t').collect::<Vec<_>>()[..] {
            ["P", number, at, name] => points.extend(number.parse().ok().map(|number| RestorePoint { number, at: read_wmi_date(at), name: name.to_string() })),
            ["U", used] => bytes += used.parse::<u64>().unwrap_or(0),
            _ => {}
        }
    }
    points.sort_by_key(|p| p.number);
    (points, bytes)
}

/// « 20261217184512.123456-000 », en temps universel.
fn read_wmi_date(text: &str) -> Option<i64> {
    let n = |a: usize, b: usize| text.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Nombre de jours depuis 1970, en commençant l'année en mars.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d - 1 - 719_468;
    Some(days * 86_400 + n(8, 10)? * 3600 + n(10, 12)? * 60 + n(12, 14)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISM: &str = "\r\nDeployment Image Servicing and Management tool\r\nVersion: 10.0.26100.1\r\n\r\n[===========================98.6%========================= ] \r\n[==========================100.0%==========================] \r\n\r\nComponent Store (WinSxS) information:\r\n\r\nWindows Explorer Reported Size of Component Store : 13.36 GB\r\n\r\nActual Size of Component Store : 12.27 GB\r\n\r\n    Shared with Windows : 6.51 GB\r\n    Backups and Disabled Features : 5.75 GB\r\n    Cache and Temporary Data :  512.00 KB\r\n\r\nDate of Last Cleanup : 2026-11-02 10:11:12\r\n\r\nNumber of Reclaimable Packages : 3\r\nComponent Store Cleanup Recommended : Yes\r\n\r\nThe operation completed successfully.\r\n";

    #[test]
    fn lit_le_bilan_des_composants() {
        // Le lendemain du dernier nettoyage, puis un mois après.
        let (soon, later) = (1_793_700_000, 1_796_300_000);
        assert_eq!((read_components(DISM, soon), read_components(DISM, later)), (Some(3), Some(3)));
        let two = DISM.replace("Packages : 3", "Packages : 2");
        assert_eq!((read_components(&two, soon), read_components(&two, later)), (None, Some(2)));
        // Sans le conseil de Windows, on ne propose rien.
        assert_eq!(read_components(&DISM.replace("Recommended : Yes", "Recommended : No"), later), None);
        assert_eq!(read_components("Error: 740\r\nElevated permissions are required", later), None);
    }

    #[test]
    fn lit_l_avancement() {
        assert_eq!(read_percent("[===   7.1%   ]\r[=====  20.4%   ]"), Some(20.4));
        assert_eq!(read_percent("[====100.0%====]"), Some(100.0));
        assert_eq!(read_percent("rien"), None);
        assert_eq!(read_percent("%"), None);
        assert_eq!(read_percent("é%"), None);
    }

    fn driver(inf: &str, version: [u16; 4], year: u16) -> Driver {
        Driver {
            inf: inf.into(),
            original: "ecran.inf".into(),
            provider: "Nacre".into(),
            class: DRIVER_CLASSES[0].to_uppercase(),
            date: (year, 1, 1),
            version,
            bytes: 1000,
            used: false,
        }
    }

    #[test]
    fn seuls_les_pilotes_remplaces_partent() {
        let used = |d: Driver| Driver { used: true, ..d };
        let names = |all: &[Driver]| old_drivers(all).iter().map(|d| d.inf.clone()).collect::<Vec<_>>();
        let (a, b, c) = (driver("oem1.inf", [1, 0, 0, 0], 2024), driver("oem2.inf", [2, 0, 0, 0], 2025), driver("oem3.inf", [3, 0, 0, 0], 2026));
        assert_eq!(names(&[a.clone(), b.clone(), used(c.clone())]), vec!["oem1.inf", "oem2.inf"]);
        // Le plus récent reste, même si rien ne s'en sert : l'appareil peut revenir.
        assert_eq!(names(&[a.clone(), c.clone()]), vec!["oem1.inf"]);
        // Un ancien encore utilisé reste.
        assert_eq!(names(&[used(a.clone()), b.clone(), c.clone()]), vec!["oem2.inf"]);
        // Seul de son nom, d'un autre éditeur, ou d'une autre catégorie : on n'y touche pas.
        assert!(names(std::slice::from_ref(&a)).is_empty());
        assert!(names(&[a.clone(), Driver { provider: "Autre".into(), ..c.clone() }]).is_empty());
        assert!(names(&[a.clone(), Driver { original: "son.inf".into(), ..c.clone() }]).is_empty());
        // Le stockage et les extensions ne sont jamais proposés.
        for class in ["{4d36e97b-e325-11ce-bfc1-08002be10318}", "{e2f84ce7-8efa-411c-aa69-97454ca4cb57}", ""] {
            let of = |d: &Driver| Driver { class: class.into(), ..d.clone() };
            assert!(names(&[of(&a), of(&c)]).is_empty(), "{class}");
        }
        // Une version plus haute mais plus ancienne, ou la même version : dans le doute, on garde.
        assert!(names(&[driver("oem1.inf", [1, 0, 0, 0], 2026), driver("oem2.inf", [2, 0, 0, 0], 2025)]).is_empty());
        assert!(names(&[a.clone(), a.clone()]).is_empty());
    }

    #[test]
    fn lit_la_version_d_un_pilote() {
        assert_eq!(read_driver_version("11/03/2026", "32.0.15.9144"), Some(((2026, 11, 3), [32, 0, 15, 9144])));
        assert_eq!(read_driver_version("6/21/2006", " 10.0"), Some(((2006, 6, 21), [10, 0, 0, 0])));
        for (date, version) in [("", ""), ("11/03/2026", ""), ("x", "1.0"), ("11/03/2026", "1.2.3.4.5")] {
            assert_eq!(read_driver_version(date, version), None, "{date} {version}");
        }
    }

    #[test]
    fn lit_les_points_de_restauration() {
        let (points, bytes) =
            read_restore("P\t12\t20261217184512.123456-000\tInstallation : pilote\r\nP\t9\t20261201000000.000000-000\tMise\tà jour\r\nP\tx\t\t\r\nU\t5000\r\nU\t\r\nbruit\r\n");
        assert_eq!(bytes, 5000);
        assert_eq!(points.iter().map(|p| (p.number, p.name.as_str())).collect::<Vec<_>>(), vec![(9, "Mise\tà jour"), (12, "Installation : pilote")]);
        assert_eq!(points[0].at, Some(1_796_083_200));
        assert_eq!(read_wmi_date("19700101000000.000000-000"), Some(0));
        assert_eq!(read_wmi_date("20240229120000"), Some(1_709_208_000));
        assert_eq!(read_wmi_date("20241301000000"), None);
        assert_eq!(read_wmi_date("court"), None);
    }

    #[test]
    fn la_fenetre_ne_peut_demander_que_des_taches_connues() {
        let read = |s: &str| serde_json::from_str::<Ask>(s).ok();
        assert_eq!(read(r#""look""#), Some(Ask::Look));
        assert_eq!(read(r#"{"clean":["drivers","restore"]}"#), Some(Ask::Clean(vec![Task::Drivers, Task::Restore])));
        let gone = Gone { name: "Jeu".into(), publisher: None, location: None, game: true };
        let ask = Ask::Remove(gone, vec![Target::Service("jeu".into()), Target::MachineValue("a".into(), "b".into())]);
        assert_eq!(read(&serde_json::to_string(&ask).unwrap()), Some(ask));
        for bad in [r#"{"clean":["C:\\Windows"]}"#, r#"{"run":"cmd.exe"}"#, r#"{"clean":"drivers"}"#, ""] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }
}
