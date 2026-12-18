//! Fichiers que les programmes savent recréer, et ce qui mérite un coup d'œil.
//!
//! Rien n'est supprimé ici. [`list`] dit ce qui pourrait partir, [`measure`] en donne la
//! taille. Le nettoyage (crate `goaway-clean`) part de la même liste : il ne peut donc
//! pas supprimer autre chose que ce qui est affiché.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::Serialize;

use crate::apps::Steam;
use crate::key::{inside, inside_or_same, path_key};
use crate::list::{self, Kind};
use crate::machine::{Machine, UserFolder};

const DAY: i64 = 86_400;
/// Un cache de shaders non modifié depuis 3 mois vient sans doute d'un jeu abandonné.
const SHADER_DAYS: i64 = 90;
/// Une installation en cours peut encore avoir besoin de ses fichiers temporaires.
const TEMP_DAYS: i64 = 2;
const UPDATE_DAYS: i64 = 14;
const DOWNLOAD_DAYS: i64 = 182;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub label: String,
    pub bytes: u64,
    pub removable: bool,
}

/// Des éléments qui se ressemblent trop pour être nommés un par un.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Alike {
    pub count: usize,
    pub bytes: u64,
    /// Nom du plus gros fichier de l'un d'eux : il trahit souvent le programme responsable.
    pub sample: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cache {
    pub id: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    pub advice: &'static str,
    /// Faux : à vérifier par l'utilisateur avant toute suppression.
    pub safe: bool,
    pub location: Option<String>,
    pub removable: u64,
    pub kept: u64,
    pub lines: Vec<Line>,
    /// Plus gros éléments du dossier, quand leur nom aide à décider.
    pub biggest: Vec<Line>,
    /// Beaucoup de gros éléments de la même taille : un programme en laisse un à chaque fois.
    pub alike: Option<Alike>,
    /// Place récupérable, dossier par dossier. Sert à ne rien compter deux fois.
    #[serde(skip)]
    pub places: Vec<(String, u64)>,
}

/// Description d'un cache, sans sa taille.
#[derive(Debug, Clone)]
pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    pub advice: &'static str,
    /// Faux : à vérifier par l'utilisateur, GoAway ne le supprime jamais lui-même.
    pub safe: bool,
    /// Donner les noms des plus gros éléments.
    pub named: bool,
    pub parts: Vec<Part>,
}

/// Dossiers d'un cache qui partent, ou restent, ensemble.
#[derive(Debug, Clone)]
pub struct Part {
    pub label: String,
    pub dirs: Vec<PathBuf>,
    /// Seuls partent les fichiers ni créés ni modifiés après cette date.
    pub limit: i64,
    /// Nom donné aux fichiers plus récents, qui restent.
    pub recent: &'static str,
    /// Vrai : tout reste.
    pub kept: bool,
    /// Programme à fermer avant de toucher à ces dossiers.
    pub exe: Option<&'static str>,
    /// Éléments à laisser, directement dans ces dossiers.
    pub skip: Vec<String>,
}

impl Part {
    fn whole(label: impl Into<String>, dirs: Vec<PathBuf>) -> Part {
        Part { label: label.into(), dirs, limit: i64::MAX, recent: "Récents", kept: false, exe: None, skip: vec![] }
    }

    /// Faut-il laisser cet élément, placé directement dans un des dossiers ?
    pub fn skips(&self, name: &std::ffi::OsStr) -> bool {
        self.skip.contains(&name.to_string_lossy().to_lowercase())
    }
}

/// Taille d'un dossier, séparée entre vieux fichiers et fichiers récents.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Aged {
    pub old: u64,
    pub recent: u64,
}

impl Aged {
    fn add(self, o: Aged) -> Aged {
        Aged { old: self.old + o.old, recent: self.recent + o.recent }
    }
}

/// Mesure `path`. Sont « vieux » les fichiers ni créés ni modifiés après `limit`.
pub fn aged(path: &Path, limit: i64) -> Aged {
    let (mut sum, mut dirs) = (Aged::default(), Vec::new());
    for e in list::list(path).unwrap_or_default() {
        match e.kind {
            Kind::Link => {}
            Kind::Dir => dirs.push(path.join(e.name)),
            // Une archive extraite garde des dates anciennes : la création compte aussi.
            // Sans date lisible, on considère le fichier comme récent : on le garde.
            Kind::File if e.newest.is_some_and(|s| s <= limit) => sum.old += e.size,
            Kind::File => sum.recent += e.size,
        }
    }
    dirs.par_iter().map(|d| aged(d, limit)).reduce(Aged::default, Aged::add).add(sum)
}

/// Place prise par un fichier ou un dossier entier.
pub fn folder_size(path: &Path) -> u64 {
    match path.symlink_metadata() {
        Ok(d) if d.is_dir() => {
            let a = aged(path, i64::MAX);
            a.old + a.recent
        }
        Ok(d) if d.is_file() => d.len(),
        _ => 0,
    }
}

fn subdirs(p: &Path) -> Vec<PathBuf> {
    list::list(p).unwrap_or_default().into_iter().filter(|e| e.kind == Kind::Dir).map(|e| p.join(e.name)).collect()
}

/// Dossiers de cache d'un navigateur fondé sur Chromium, pour tous ses profils.
fn chromium(user_data: &Path) -> Vec<PathBuf> {
    subdirs(user_data)
        .into_iter()
        .flat_map(|profile| {
            let name = profile.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if name == "default" || name.starts_with("profile ") {
                ["Cache", "Code Cache", "GPUCache"].iter().map(|c| profile.join(c)).collect()
            } else if ["shadercache", "grshadercache", "graphitedawncache"].contains(&name.as_str()) {
                vec![profile]
            } else {
                vec![]
            }
        })
        .collect()
}

/// Navigateurs : nom, programme, dossiers de cache.
fn browsers(m: &Machine) -> Vec<Part> {
    let chromium = [
        ("Google Chrome", "chrome.exe", "Google/Chrome/User Data"),
        ("Microsoft Edge", "msedge.exe", "Microsoft/Edge/User Data"),
        ("Brave", "brave.exe", "BraveSoftware/Brave-Browser/User Data"),
        ("Vivaldi", "vivaldi.exe", "Vivaldi/User Data"),
    ]
    .map(|(name, exe, dir)| (name, exe, chromium(&m.local.join(dir))));
    let firefox = subdirs(&m.local.join("Mozilla/Firefox/Profiles")).iter().map(|p| p.join("cache2")).collect();
    let opera = ["Opera Stable", "Opera GX Stable"].iter().map(|p| m.local.join("Opera Software").join(p).join("Cache")).collect();
    chromium
        .into_iter()
        .chain([("Firefox", "firefox.exe", firefox), ("Opera", "opera.exe", opera)])
        .map(|(name, exe, dirs)| Part { exe: Some(exe), ..Part::whole(name, dirs) })
        .collect()
}

fn app_caches(m: &Machine) -> Vec<Part> {
    [("Discord", "discord.exe", "discord"), ("Slack", "slack.exe", "Slack"), ("Visual Studio Code", "code.exe", "Code")]
        .map(|(name, exe, dir)| {
            let dirs = ["Cache", "Code Cache", "GPUCache", "CachedData"].iter().map(|c| m.roaming.join(dir).join(c)).collect();
            Part { exe: Some(exe), ..Part::whole(name, dirs) }
        })
        .into()
}

fn steam_shaders(m: &Machine, steam: &Steam) -> Vec<Part> {
    let games: HashMap<u32, _> = steam.games.iter().map(|g| (g.id, g)).collect();
    let (mut parts, mut gone) = (Vec::new(), Vec::new());
    for dir in steam.libraries.iter().flat_map(|lib| subdirs(&Path::new(lib).join("shadercache"))) {
        let Some(id) = dir.file_name().and_then(|n| n.to_str()?.parse::<u32>().ok()) else { continue };
        match games.get(&id) {
            // Jeu désinstallé : son cache ne sert plus à rien.
            None => gone.push(dir),
            Some(g) => {
                let abandoned = g.last_played.is_some_and(|t| t < m.now - SHADER_DAYS * DAY);
                parts.push(Part { kept: !abandoned, ..Part::whole(&g.name, vec![dir]) });
            }
        }
    }
    parts.push(Part::whole("Jeux désinstallés", gone));
    parts
}

/// Le dossier temporaire se règle dans Windows, et rien n'empêche d'y mettre « C:\ ». On
/// n'y touche que s'il porte un nom de dossier temporaire et ne contient rien d'important.
fn plain_temp(m: &Machine) -> bool {
    let temp = path_key(&m.temp);
    let precious = [&m.root, &m.windows, &m.users, &m.profile, &m.local, &m.local_low, &m.roaming, &m.program_data];
    let precious = precious.into_iter().chain(&m.program_files).chain(m.folders.iter().map(|(_, p)| p));
    temp.split('/').skip(1).any(|part| part == "temp" || part == "tmp") && !precious.map(|p| path_key(p)).any(|p| inside_or_same(&p, &temp))
}

/// Ce que GoAway sait nettoyer sur ce PC.
pub fn list(m: &Machine, steam: &Steam) -> Vec<Spec> {
    let spec = |id, name, detail, advice, parts| Spec { id, name, detail, advice, safe: true, named: false, parts };
    let by_age = |dirs: Vec<PathBuf>, days: i64, old: &str, recent| Part { limit: m.now - days * DAY, recent, ..Part::whole(old, dirs) };
    let shader_advice = "Recréés au prochain lancement du jeu, avec de possibles saccades pendant les premières minutes.";
    let (old_shader, new_shader) = ("Non modifiés depuis 3 mois", "Modifiés récemment");
    let nvidia = vec![m.local.join("NVIDIA/DXCache"), m.local.join("NVIDIA/GLCache"), m.local_low.join("NVIDIA/PerDriverVersion/DXCache")];
    let other = vec![
        m.local.join("D3DSCache"),
        m.local.join("AMD/DxCache"),
        m.local.join("AMD/DxcCache"),
        m.local.join("AMD/GLCache"),
        m.local.join("AMD/VkCache"),
        m.local_low.join("Intel/ShaderCache"),
    ];
    let downloads: Vec<PathBuf> = m.folders.iter().filter(|(k, _)| *k == UserFolder::Downloads).map(|(_, p)| p.clone()).collect();
    let temp_key = path_key(&m.temp);
    // Un programme lancé depuis le dossier temporaire : on laisse tout son dossier.
    let busy = m.running.iter().filter(|r| inside(r, &temp_key)).filter_map(|r| r[temp_key.len() + 1..].split('/').next()).map(str::to_string).collect();

    let mut all = vec![
        spec(
            "shaders-nvidia",
            "Caches de shaders NVIDIA",
            "Triés par date",
            "Le nom des fichiers n’indique pas le jeu concerné : seuls les plus anciens sont proposés. Ils sont recréés si le jeu est relancé.",
            vec![by_age(nvidia, SHADER_DAYS, old_shader, new_shader)],
        ),
        spec("shaders-steam", "Caches de shaders Steam", "Triés par jeu", shader_advice, steam_shaders(m, steam)),
        spec("shaders-autres", "Autres caches de shaders", "Windows, AMD et Intel", shader_advice, vec![by_age(other, SHADER_DAYS, old_shader, new_shader)]),
        spec("navigateurs", "Caches des navigateurs", "Images et pages gardées en réserve", "Les mots de passe, l’historique et les onglets ne sont pas concernés.", browsers(m)),
        spec("caches-applis", "Caches des applications", "Images et fichiers gardés en réserve", "Les comptes et les messages ne sont pas concernés.", app_caches(m)),
        Spec {
            named: true,
            ..spec(
                "temporaires",
                "Fichiers temporaires",
                "Laissés par des applications",
                "Ceux des deux derniers jours sont conservés, car une installation peut encore s’en servir.",
                vec![Part { skip: busy, ..by_age(if plain_temp(m) { vec![m.temp.clone()] } else { vec![] }, TEMP_DAYS, "Non modifiés depuis 2 jours", "Récents") }],
            )
        },
        spec(
            "plantages",
            "Rapports de plantage",
            "Enregistrés quand une application se ferme mal",
            "Utiles seulement pour chercher la cause d’un plantage.",
            vec![Part::whole("Rapports de plantage", vec![m.local.join("CrashDumps")])],
        ),
    ];
    // À vérifier : GoAway montre leur taille, mais ne les supprime pas.
    all.extend(
        [
            spec(
                "windows-update",
                "Windows Update",
                "Fichiers d’installation téléchargés",
                "Windows demande les droits administrateur pour ce dossier. Pour le vider : Paramètres, Système, Stockage, Fichiers temporaires.",
                vec![by_age(vec![m.windows.join("SoftwareDistribution/Download")], UPDATE_DAYS, "Téléchargés depuis plus de 14 jours", "Récents")],
            ),
            spec(
                "corbeille",
                "Corbeille",
                "Fichiers déjà jetés",
                "À vérifier : une fois la corbeille vidée, ces fichiers ne sont plus récupérables.",
                vec![Part::whole("Contenu de la corbeille", vec![m.root.join("$Recycle.Bin")])],
            ),
            spec(
                "windows-old",
                "Ancienne version de Windows",
                "Dossier Windows.old",
                "Permet de revenir à la version précédente de Windows. À garder si la dernière mise à jour pose problème.",
                vec![Part::whole("Windows.old", vec![m.root.join("Windows.old")])],
            ),
            spec(
                "telechargements",
                "Vieux téléchargements",
                "Dossier Téléchargements",
                "Ce sont des fichiers personnels : à trier à la main.",
                vec![by_age(downloads, DOWNLOAD_DAYS, "Plus de 6 mois", "Moins de 6 mois")],
            ),
        ]
        .map(|s| Spec { safe: false, ..s }),
    );

    // Seulement ce qui existe sur le disque analysé. Un dossier déplacé ailleurs par une
    // jonction n'y est plus.
    let root = path_key(&m.root);
    let here = |p: &PathBuf| inside(&path_key(p), &root) && p.symlink_metadata().is_ok_and(|d| d.is_dir());
    for part in all.iter_mut().flat_map(|s| &mut s.parts) {
        part.dirs.retain(here);
    }
    all
}

/// Taille de chaque cache présent sur le disque.
pub fn measure(m: &Machine, steam: &Steam) -> Vec<Cache> {
    let empty = |c: &Cache| c.removable + c.kept == 0 || c.id == "corbeille" && c.removable <= EMPTY_BIN;
    list(m, steam).into_iter().map(size_of).filter(|c| !empty(c)).collect()
}

/// Une corbeille vide garde un petit fichier « desktop.ini » par compte.
const EMPTY_BIN: u64 = 600;

/// Nombre de gros éléments nommés, et taille à partir de laquelle ils comptent.
const NAMED: usize = 8;
/// Nombre de fichiers semblables à partir duquel ce n'est plus un hasard.
const ALIKE: usize = 5;
const NAMED_BYTES: u64 = 50 * 1024 * 1024;

fn size_of(s: Spec) -> Cache {
    let mut c = Cache {
        id: s.id,
        name: s.name,
        detail: s.detail,
        advice: s.advice,
        safe: s.safe,
        location: None,
        removable: 0,
        kept: 0,
        lines: vec![],
        biggest: vec![],
        alike: None,
        places: vec![],
    };
    for part in &s.parts {
        let mut sum = Aged::default();
        for dir in &part.dirs {
            let mut here = Aged::default();
            for e in list::list(dir).unwrap_or_default() {
                let all = match e.kind {
                    Kind::Link => continue,
                    Kind::Dir => aged(&dir.join(&e.name), part.limit),
                    Kind::File if e.newest.is_some_and(|t| t <= part.limit) => Aged { old: e.size, recent: 0 },
                    Kind::File => Aged { old: 0, recent: e.size },
                };
                let stays = part.kept || part.skips(&e.name);
                let a = if stays { Aged { old: 0, recent: all.old + all.recent } } else { all };
                if s.named && a.old >= NAMED_BYTES {
                    c.biggest.push(Line { label: e.name.to_string_lossy().into_owned(), bytes: a.old, removable: true });
                }
                here = here.add(a);
            }
            if here.old > 0 {
                c.places.push((path_key(dir), here.old));
            }
            if here.old + here.recent > 0 {
                c.location.get_or_insert_with(|| dir.to_string_lossy().into_owned());
            }
            sum = sum.add(here);
        }
        for (label, bytes, removable) in [(part.label.as_str(), sum.old, true), (if part.kept { &part.label } else { part.recent }, sum.recent, false)] {
            if bytes > 0 {
                c.lines.push(Line { label: label.to_string(), bytes, removable });
                *(if removable { &mut c.removable } else { &mut c.kept }) += bytes;
            }
        }
    }
    if let Some((mut alike, one)) = take_alike(&mut c.biggest) {
        alike.sample = s.parts.iter().flat_map(|p| &p.dirs).map(|d| d.join(&one)).find(|p| p.is_dir()).and_then(|p| biggest_file(&p)).map(|f| f.1);
        c.alike = Some(alike);
    }
    // Ce qui part d'abord, puis du plus gros au plus petit.
    c.lines.sort_by_key(|l| (!l.removable, std::cmp::Reverse(l.bytes)));
    c.biggest.sort_by_key(|l| std::cmp::Reverse(l.bytes));
    c.biggest.truncate(NAMED);
    c
}

/// Taille et nom du plus gros fichier d'un dossier, à toute profondeur.
fn biggest_file(dir: &Path) -> Option<(u64, String)> {
    let one = |e: list::Entry| match e.kind {
        Kind::Dir => biggest_file(&dir.join(e.name)),
        Kind::File => Some((e.size, e.name.to_string_lossy().into_owned())),
        Kind::Link => None,
    };
    list::list(dir).ok()?.into_iter().filter_map(one).max()
}

/// Retire de `files` la plus grosse série d'éléments de même taille, à 3 % près. Donne
/// aussi le nom de l'un d'eux.
fn take_alike(files: &mut Vec<Line>) -> Option<(Alike, String)> {
    files.sort_by_key(|l| l.bytes);
    let end = |i: usize| files.partition_point(|l| l.bytes <= files[i].bytes / 100 * 103);
    let weight = |i: usize| files[i..end(i)].iter().map(|l| l.bytes).sum::<u64>();
    let start = (0..files.len()).filter(|i| end(*i) - i >= ALIKE).max_by_key(|i| weight(*i))?;
    let end = end(start);
    let series: Vec<Line> = files.drain(start..end).collect();
    Some((Alike { count: series.len(), bytes: series.iter().map(|l| l.bytes).sum(), sample: None }, series[0].label.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::SteamGame;
    use std::fs;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn file(p: &Path, size: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![1u8; size]).unwrap();
    }

    fn now() -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
    }

    fn machine(root: &Path) -> Machine {
        let u = root.join("Users/lea");
        Machine {
            root: root.into(),
            windows: root.join("Windows"),
            local: u.join("AppData/Local"),
            local_low: u.join("AppData/LocalLow"),
            roaming: u.join("AppData/Roaming"),
            temp: u.join("AppData/Local/Temp"),
            now: now(),
            ..Machine::default()
        }
    }

    #[test]
    fn un_fichier_recent_est_garde() {
        let t = tempfile::tempdir().unwrap();
        file(&t.path().join("a/neuf.bin"), 100);
        // Date de modification ancienne, mais créé à l'instant (archive extraite).
        let vieux = t.path().join("extrait.bin");
        file(&vieux, 40);
        fs::File::options().write(true).open(&vieux).unwrap().set_modified(SystemTime::now() - Duration::from_secs(400 * 86_400)).unwrap();
        assert_eq!(aged(t.path(), now() - 2 * DAY), Aged { old: 0, recent: 140 });
        assert_eq!(aged(t.path(), now() + 60), Aged { old: 140, recent: 0 });
    }

    #[test]
    fn caches_par_profil_sans_toucher_au_reste() {
        let t = tempfile::tempdir().unwrap();
        let m = machine(t.path());
        let chrome = m.local.join("Google/Chrome/User Data");
        file(&chrome.join("Default/Cache/Cache_Data/f1"), 100);
        file(&chrome.join("Profile 2/Code Cache/js/f2"), 20);
        file(&chrome.join("Default/Login Data"), 999);
        file(&chrome.join("Default/Extensions/x"), 999);
        file(&m.roaming.join("discord/Cache/Cache_Data/d"), 7);
        file(&m.roaming.join("discord/Local Storage/leveldb/compte"), 999);
        let all = measure(&m, &Steam::default());
        let get = |id: &str| all.iter().find(|c| c.id == id).unwrap();
        assert_eq!(get("navigateurs").removable, 120);
        assert_eq!(get("caches-applis").removable, 7);
        assert!(get("navigateurs").safe);
        assert_eq!(all.iter().map(|c| c.places.iter().map(|p| p.1).sum::<u64>()).sum::<u64>(), 127);
    }

    #[test]
    fn shaders_steam_par_jeu() {
        let t = tempfile::tempdir().unwrap();
        let m = machine(t.path());
        let lib = t.path().join("Steam/steamapps");
        for (id, size) in [(1, 10), (2, 20), (3, 40), (9, 80)] {
            file(&lib.join(format!("shadercache/{id}/fozpipelinesv6/x")), size);
        }
        let g = |id, name: &str, last_played| SteamGame { id, name: name.into(), dir: String::new(), last_played };
        let steam = Steam {
            libraries: vec![lib.to_string_lossy().into_owned()],
            games: vec![g(1, "Abandonné", Some(m.now - 200 * DAY)), g(2, "En cours", Some(m.now - DAY)), g(3, "Jamais lancé", None)],
        };
        let c = measure(&m, &steam).into_iter().find(|c| c.id == "shaders-steam").unwrap();
        // Abandonné (10) et désinstallé (80) partent ; sans date, on garde.
        assert_eq!((c.removable, c.kept), (90, 60));
        assert_eq!(
            c.lines.iter().map(|l| (l.label.as_str(), l.removable)).collect::<Vec<_>>(),
            vec![("Jeux désinstallés", true), ("Abandonné", true), ("Jamais lancé", false), ("En cours", false)]
        );
    }

    #[test]
    fn la_corbeille_est_a_verifier() {
        let t = tempfile::tempdir().unwrap();
        let m = machine(t.path());
        file(&t.path().join("$Recycle.Bin/S-1-5/desktop.ini"), 129);
        assert!(measure(&m, &Steam::default()).is_empty(), "une corbeille vide ne doit pas apparaître");
        file(&t.path().join("$Recycle.Bin/S-1-5/x"), 5000);
        let c = measure(&m, &Steam::default());
        assert_eq!((c[0].id, c[0].safe), ("corbeille", false));
    }

    #[test]
    fn un_programme_lance_depuis_le_dossier_temporaire_est_laisse() {
        let t = tempfile::tempdir().unwrap();
        let mut m = machine(t.path());
        let size = 60 * 1024 * 1024;
        for p in ["Portable/appli.exe", "Export vidéo/a.mov", "petit.tmp"] {
            file(&m.temp.join(p), if p == "petit.tmp" { 10 } else { size });
        }
        m.now += 10 * DAY;
        m.running = vec![path_key(&m.temp.join("Portable/appli.exe"))];
        let c = measure(&m, &Steam::default()).into_iter().find(|c| c.id == "temporaires").unwrap();
        assert_eq!((c.removable, c.kept), (size as u64 + 10, size as u64));
        assert_eq!(c.biggest.iter().map(|l| l.label.as_str()).collect::<Vec<_>>(), vec!["Export vidéo"]);
    }

    #[test]
    fn reconnait_une_serie_d_elements_semblables() {
        let line = |label: &str, mo: u64| Line { label: label.into(), bytes: mo * 1024 * 1024, removable: true };
        let mut files = vec![line("gros", 900), line("a", 170), line("b", 171), line("c", 172), line("d", 170), line("e", 173), line("moyen", 120), line("pareil", 120)];
        let (alike, one) = take_alike(&mut files).unwrap();
        assert_eq!((alike.count, alike.bytes, one.as_str()), (5, 856 * 1024 * 1024, "a"));
        assert_eq!(files.iter().map(|l| l.label.as_str()).collect::<Vec<_>>(), vec!["moyen", "pareil", "gros"]);
        assert_eq!(take_alike(&mut files), None);
        assert_eq!(take_alike(&mut vec![]), None);
    }

    /// Le cas du premier vrai PC : des dossiers au nom tiré au hasard, un par lancement.
    #[test]
    fn une_serie_de_dossiers_dit_ce_qu_elle_contient() {
        let t = tempfile::tempdir().unwrap();
        let mut m = machine(t.path());
        for i in 0..6 {
            file(&m.temp.join(format!("x{i}q.z{i}k/lib/moteur-essai.dll")), 60 * 1024 * 1024);
            file(&m.temp.join(format!("x{i}q.z{i}k/lisezmoi.txt")), 10);
        }
        file(&m.temp.join("Export/a.mov"), 90 * 1024 * 1024);
        m.now += 10 * DAY;
        let c = measure(&m, &Steam::default()).into_iter().find(|c| c.id == "temporaires").unwrap();
        let a = c.alike.unwrap();
        assert_eq!((a.count, a.sample.as_deref()), (6, Some("moteur-essai.dll")));
        assert_eq!(c.biggest.iter().map(|l| l.label.as_str()).collect::<Vec<_>>(), vec!["Export"]);
    }

    #[test]
    fn un_dossier_temporaire_mal_regle_est_ignore() {
        // Les tests tournent eux-mêmes dans un dossier temporaire : on décrit un PC inventé.
        let mut m = machine(Path::new("C:/"));
        m.users = "C:/Users".into();
        m.profile = "C:/Users/lea".into();
        m.folders = vec![(UserFolder::Documents, "D:/Temp/Documents".into())];
        for (temp, ok) in
            [("C:/Users/lea/AppData/Local/Temp", true), ("C:/Temp", true), ("D:/tmp/2", true), ("C:/", false), ("C:/Users/lea", false), ("C:/Travail", false), ("D:/Temp", false)]
        {
            m.temp = temp.into();
            assert_eq!(plain_temp(&m), ok, "{temp}");
        }
    }
}
