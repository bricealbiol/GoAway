//! Fichiers que les programmes savent recréer, et ce qui mérite un coup d'œil.
//!
//! Rien n'est supprimé ici : on mesure, et on dit ce qui pourrait partir.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rayon::prelude::*;
use serde::Serialize;

use crate::apps::Steam;
use crate::key::{inside, path_key};
use crate::machine::{Machine, UserFolder};
use crate::scan::disk_size;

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
    /// Place récupérable, dossier par dossier. Sert à ne rien compter deux fois.
    #[serde(skip)]
    pub places: Vec<(String, u64)>,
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
    let Ok(entries) = fs::read_dir(path) else { return Aged::default() };
    let (mut sum, mut dirs) = (Aged::default(), Vec::new());
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            dirs.push(e.path());
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        // Une archive extraite garde des dates anciennes : la création compte aussi.
        let newest = [meta.modified().ok(), meta.created().ok()].into_iter().flatten().max();
        let secs = newest.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
        // Sans date lisible, on considère le fichier comme récent : on le garde.
        if secs.is_some_and(|s| s <= limit) { sum.old += disk_size(&meta) } else { sum.recent += disk_size(&meta) }
    }
    dirs.par_iter().map(|d| aged(d, limit)).reduce(Aged::default, Aged::add).add(sum)
}

fn everything(path: &Path) -> u64 {
    aged(path, i64::MAX).old
}

struct Builder {
    cache: Cache,
    root: String,
}

impl Builder {
    fn new(m: &Machine, id: &'static str, name: &'static str, detail: &'static str, advice: &'static str) -> Self {
        Builder { cache: Cache { id, name, detail, advice, safe: true, location: None, removable: 0, kept: 0, lines: vec![], places: vec![] }, root: path_key(&m.root) }
    }

    fn needs_check(mut self) -> Self {
        self.cache.safe = false;
        self
    }

    fn on_drive(&self, p: &Path) -> bool {
        inside(&path_key(p), &self.root)
    }

    fn line(&mut self, label: impl Into<String>, bytes: u64, removable: bool) {
        if bytes > 0 {
            self.cache.lines.push(Line { label: label.into(), bytes, removable });
            *(if removable { &mut self.cache.removable } else { &mut self.cache.kept }) += bytes;
        }
    }

    fn place(&mut self, p: &Path, bytes: u64) {
        if bytes > 0 {
            self.cache.location.get_or_insert_with(|| p.to_string_lossy().into_owned());
            self.cache.places.push((path_key(p), bytes));
        }
    }

    /// Une ligne par élément : tout est récupérable.
    fn whole(mut self, items: Vec<(String, Vec<PathBuf>)>) -> Self {
        for (label, dirs) in items {
            let mut sum = 0;
            for d in dirs.iter().filter(|d| self.on_drive(d)).collect::<Vec<_>>() {
                let b = everything(d);
                self.place(d, b);
                sum += b;
            }
            self.line(label, sum, true);
        }
        self
    }

    /// Deux lignes : ce qui est assez vieux, et ce qu'on garde.
    fn by_age(mut self, dirs: &[PathBuf], now: i64, days: i64, old: &str, recent: &str) -> Self {
        let mut sum = Aged::default();
        for d in dirs.iter().filter(|d| self.on_drive(d)).collect::<Vec<_>>() {
            let a = aged(d, now - days * DAY);
            self.place(d, a.old);
            sum = sum.add(a);
        }
        self.line(old, sum.old, true);
        self.line(recent, sum.recent, false);
        self
    }

    fn done(self) -> Option<Cache> {
        (self.cache.removable > 0 || self.cache.kept > 0).then_some(self.cache)
    }
}

fn subdirs(p: &Path) -> Vec<PathBuf> {
    fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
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

fn browsers(m: &Machine) -> Vec<(String, Vec<PathBuf>)> {
    let mut out: Vec<(String, Vec<PathBuf>)> = [
        ("Google Chrome", "Google/Chrome/User Data"),
        ("Microsoft Edge", "Microsoft/Edge/User Data"),
        ("Brave", "BraveSoftware/Brave-Browser/User Data"),
        ("Vivaldi", "Vivaldi/User Data"),
    ]
    .iter()
    .map(|(n, p)| (n.to_string(), chromium(&m.local.join(p))))
    .collect();
    out.push(("Firefox".into(), subdirs(&m.local.join("Mozilla/Firefox/Profiles")).iter().map(|p| p.join("cache2")).collect()));
    out.push(("Opera".into(), ["Opera Stable", "Opera GX Stable"].iter().map(|p| m.local.join("Opera Software").join(p).join("Cache")).collect()));
    out
}

fn app_caches(m: &Machine) -> Vec<(String, Vec<PathBuf>)> {
    [("Discord", "discord"), ("Slack", "Slack"), ("Visual Studio Code", "Code")]
        .iter()
        .map(|(n, dir)| (n.to_string(), ["Cache", "Code Cache", "GPUCache", "CachedData"].iter().map(|c| m.roaming.join(dir).join(c)).collect()))
        .collect()
}

fn steam_shaders(m: &Machine, steam: &Steam, mut b: Builder) -> Builder {
    let games: HashMap<u32, _> = steam.games.iter().map(|g| (g.id, g)).collect();
    let mut gone = 0;
    let (mut old, mut kept) = (Vec::new(), Vec::new());
    for lib in &steam.libraries {
        for dir in subdirs(&Path::new(lib).join("shadercache")) {
            if !b.on_drive(&dir) {
                continue;
            }
            let Some(id) = dir.file_name().and_then(|n| n.to_str()?.parse::<u32>().ok()) else { continue };
            let bytes = everything(&dir);
            match games.get(&id) {
                // Jeu désinstallé : son cache ne sert plus à rien.
                None => {
                    b.place(&dir, bytes);
                    gone += bytes;
                }
                Some(g) if g.last_played.is_some_and(|t| t < m.now - SHADER_DAYS * DAY) => {
                    b.place(&dir, bytes);
                    old.push((g.name.clone(), bytes));
                }
                Some(g) => kept.push((g.name.clone(), bytes)),
            }
        }
    }
    for list in [&mut old, &mut kept] {
        list.sort_by_key(|(_, b)| std::cmp::Reverse(*b));
    }
    for (n, v) in old {
        b.line(n, v, true);
    }
    b.line("Jeux désinstallés", gone, true);
    for (n, v) in kept {
        b.line(n, v, false);
    }
    b
}

pub fn measure(m: &Machine, steam: &Steam) -> Vec<Cache> {
    let shader_advice = "Recréés au prochain lancement du jeu, avec de possibles saccades pendant les premières minutes.";
    let nvidia = [m.local.join("NVIDIA/DXCache"), m.local.join("NVIDIA/GLCache"), m.local_low.join("NVIDIA/PerDriverVersion/DXCache")];
    let other = [
        m.local.join("D3DSCache"),
        m.local.join("AMD/DxCache"),
        m.local.join("AMD/DxcCache"),
        m.local.join("AMD/GLCache"),
        m.local.join("AMD/VkCache"),
        m.local_low.join("Intel/ShaderCache"),
    ];
    let downloads: Vec<PathBuf> = m.folders.iter().filter(|(k, _)| *k == UserFolder::Downloads).map(|(_, p)| p.clone()).collect();
    let (old_shader, new_shader) = ("Non modifiés depuis 3 mois", "Modifiés récemment");

    vec![
        Builder::new(
            m,
            "shaders-nvidia",
            "Caches de shaders NVIDIA",
            "Triés par date",
            "Le nom des fichiers n’indique pas le jeu concerné : seuls les plus anciens sont proposés. Ils sont recréés si le jeu est relancé.",
        )
        .by_age(&nvidia, m.now, SHADER_DAYS, old_shader, new_shader)
        .done(),
        steam_shaders(m, steam, Builder::new(m, "shaders-steam", "Caches de shaders Steam", "Triés par jeu", shader_advice)).done(),
        Builder::new(m, "shaders-autres", "Autres caches de shaders", "Windows, AMD et Intel", shader_advice).by_age(&other, m.now, SHADER_DAYS, old_shader, new_shader).done(),
        Builder::new(m, "navigateurs", "Caches des navigateurs", "Images et pages gardées en réserve", "Les mots de passe, l’historique et les onglets ne sont pas concernés.")
            .whole(browsers(m))
            .done(),
        Builder::new(m, "caches-applis", "Caches des applications", "Images et fichiers gardés en réserve", "Les comptes et les messages ne sont pas concernés.")
            .whole(app_caches(m))
            .done(),
        Builder::new(
            m,
            "windows-update",
            "Windows Update",
            "Fichiers d’installation téléchargés",
            "Windows les télécharge de nouveau s’il en a besoin. Ceux des 14 derniers jours sont conservés.",
        )
        .by_age(&[m.windows.join("SoftwareDistribution/Download")], m.now, UPDATE_DAYS, "Téléchargés depuis plus de 14 jours", "Récents")
        .done(),
        Builder::new(
            m,
            "temporaires",
            "Fichiers temporaires",
            "Laissés par des applications",
            "Ceux des deux derniers jours sont conservés, car une installation peut encore s’en servir.",
        )
        .by_age(&[m.temp.clone(), m.windows.join("Temp")], m.now, TEMP_DAYS, "Non modifiés depuis 2 jours", "Récents")
        .done(),
        Builder::new(m, "plantages", "Rapports de plantage", "Enregistrés quand une application se ferme mal", "Utiles seulement pour chercher la cause d’un plantage.")
            .whole(vec![("Rapports de plantage".into(), vec![m.local.join("CrashDumps")])])
            .done(),
        Builder::new(m, "corbeille", "Corbeille", "Fichiers déjà jetés", "À vérifier : une fois la corbeille vidée, ces fichiers ne sont plus récupérables.")
            .needs_check()
            .whole(vec![("Contenu de la corbeille".into(), vec![m.root.join("$Recycle.Bin")])])
            .done(),
        Builder::new(
            m,
            "windows-old",
            "Ancienne version de Windows",
            "Dossier Windows.old",
            "Permet de revenir à la version précédente de Windows. À garder si la dernière mise à jour pose problème.",
        )
        .needs_check()
        .whole(vec![("Windows.old".into(), vec![m.root.join("Windows.old")])])
        .done(),
        Builder::new(m, "telechargements", "Vieux téléchargements", "Dossier Téléchargements", "Ce sont des fichiers personnels : à trier à la main.")
            .needs_check()
            .by_age(&downloads, m.now, DOWNLOAD_DAYS, "Plus de 6 mois", "Moins de 6 mois")
            .done(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::SteamGame;
    use std::time::{Duration, SystemTime};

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
            vec![("Abandonné", true), ("Jeux désinstallés", true), ("Jamais lancé", false), ("En cours", false)]
        );
    }

    #[test]
    fn la_corbeille_est_a_verifier() {
        let t = tempfile::tempdir().unwrap();
        let m = machine(t.path());
        file(&t.path().join("$Recycle.Bin/S-1-5/x"), 5);
        let c = measure(&m, &Steam::default());
        assert_eq!((c[0].id, c[0].safe), ("corbeille", false));
    }
}
