//! Désinstallation : GoAway lance le programme prévu par l'application, puis cherche ce
//! qu'il a laissé. Rien n'est choisi à la place de la personne, et tout va à la corbeille.

use std::path::{Path, PathBuf};

use goaway_core::apps::{App, Steam, Way, everywhere};
use goaway_core::caches::folder_size;
use goaway_core::key::{inside, inside_or_same, last, parent, path_key};
use goaway_core::list::{self, Kind as Entry, list};
use goaway_core::machine::{Machine, UserFolder};
use goaway_core::names::{self, Known, Match, Names};
use serde::{Deserialize, Serialize};

/// Ce qu'il faut ouvrir pour désinstaller.
#[derive(Debug, Clone, PartialEq)]
pub enum Launch {
    /// Adresse ouverte par Steam, Epic Games ou les paramètres de Windows.
    Link(String),
    Program {
        path: String,
        args: String,
    },
    /// Application du Store, retirée par Windows sans ouvrir de fenêtre.
    Package(String),
}

/// Comment désinstaller cette application. `exists` dit si un fichier existe.
pub fn launch(app: &App, exists: impl Fn(&str) -> bool) -> Option<Launch> {
    match app.way {
        Way::Steam => Some(Launch::Link(format!("steam://uninstall/{}", app.steam_id?))),
        Way::Epic => Some(Launch::Link("com.epicgames.launcher://".into())),
        Way::Xbox => Some(Launch::Link("ms-settings:appsfeatures".into())),
        Way::Store => Some(Launch::Package(app.store.as_ref()?.full.clone())),
        Way::Windows => split_command(app.uninstall.as_deref()?, exists),
        Way::None => None,
    }
}

/// Sépare « C:\Mon appli\uninst.exe /S » en programme et options. Beaucoup
/// d'installateurs oublient les guillemets autour d'un chemin avec des espaces.
pub fn split_command(command: &str, exists: impl Fn(&str) -> bool) -> Option<Launch> {
    let c = command.trim();
    let (path, args) = if let Some(rest) = c.strip_prefix('"') {
        rest.split_once('"')?
    } else {
        let low = c.to_ascii_lowercase();
        let ends = low.match_indices(".exe").map(|(i, _)| i + 4).filter(|i| low[*i..].is_empty() || low[*i..].starts_with([' ', '"', ','])).collect::<Vec<_>>();
        let end = ends.iter().copied().find(|i| exists(&c[..*i])).or(ends.first().copied()).or(c.find(' ')).unwrap_or(c.len());
        c.split_at(end)
    };
    let (path, mut args) = (path.trim().to_string(), args.trim().to_string());
    if path.is_empty() {
        return None;
    }
    // « /I » ouvre la modification de l'application, « /X » la désinstalle.
    if ["msiexec.exe", "msiexec"].contains(&last(&path_key(Path::new(&path)))) && args.len() > 2 && args.is_char_boundary(2) && args[..2].eq_ignore_ascii_case("/i") {
        args.replace_range(..2, "/X");
    }
    Some(Launch::Program { path, args })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leftover {
    /// Position dans la liste : l'interface ne renvoie que ce numéro, jamais un chemin.
    pub id: usize,
    /// Chemin affiché.
    pub path: String,
    pub bytes: u64,
    /// Vrai : proposé d'office. Faux : à cocher soi-même.
    pub sure: bool,
    /// Windows demandera l'autorisation pour l'enlever.
    pub admin: bool,
    pub why: &'static str,
    #[serde(skip)]
    pub target: Target,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Path(PathBuf),
    /// Clé de `HKEY_CURRENT_USER\Software`.
    Key(String),
    /// Démarrage avec Windows : nom de la valeur dans la clé « Run ».
    Startup(String),
    /// Clé de `HKEY_LOCAL_MACHINE`.
    MachineKey(String),
    /// Valeur d'une clé de `HKEY_LOCAL_MACHINE` : clé, puis nom.
    MachineValue(String, String),
    /// Nom d'un service de Windows.
    Service(String),
    /// Chemin d'une tâche planifiée : « \Studio\Mise à jour ».
    Task(String),
    /// Tâches planifiées que ce compte ne peut pas voir.
    HiddenTasks,
    /// Programmes dont les règles du pare-feu ne servent plus.
    Firewall(Vec<String>),
}

impl Target {
    /// Commun à tout le PC, donc réservé aux administrateurs ?
    pub fn machine(&self) -> bool {
        !matches!(self, Target::Path(_) | Target::Key(_) | Target::Startup(_))
    }
}

/// Ce compte a-t-il besoin d'une autorisation pour supprimer cet élément ?
fn needs_admin(_path: &Path) -> bool {
    #[cfg(windows)]
    return crate::protected::refused(_path);
    #[cfg(not(windows))]
    false
}

const DATA: &str = "Données de l’application";
const SAVES: &str = "Contient sans doute des sauvegardes ou des réglages";
const PERSONAL: &str = "Fichiers personnels ou sauvegardes";
const CLOSE: &str = "Nom proche : vérifiez que c’est bien cette application";
const SHORTCUT: &str = "Raccourci";
const FOLDER: &str = "Dossier d’installation";
const FOLDER_OTHER_NAME: &str = "Dossier d’installation, sous un autre nom : vérifiez qu’il ne sert qu’à cette application";

/// Un dossier qui contient l'un de ces noms mérite d'être regardé avant d'être jeté.
fn precious(name: &str) -> bool {
    let n = names::plain(name);
    ["save", "sauvegarde", "profil", "backup", "screenshot", "capture", "recording", "enregistrement", "project", "projet", "preset", "userdata", "userlibrary"]
        .iter()
        .any(|p| n.contains(p))
        || ["world", "worlds", "mods", "characters", "players", "user", "users", "logindata", "documents"].contains(&n.as_str())
}

/// Cherche un nom précieux dans les premiers niveaux d'un dossier.
fn holds_precious(dir: &Path, depth: u8) -> bool {
    list(dir).unwrap_or_default().iter().any(|e| precious(&e.name.to_string_lossy()) || depth > 1 && e.kind == Entry::Dir && holds_precious(&dir.join(&e.name), depth - 1))
}

struct Search<'a> {
    m: &'a Machine,
    /// Applications encore installées.
    others: &'a [App],
    names: Names,
    found: Vec<(PathBuf, bool, &'static str)>,
}

impl Search<'_> {
    /// Ajoute un dossier, sauf s'il sert encore à autre chose.
    fn add(&mut self, path: PathBuf, sure: bool, why: &'static str) {
        let k = path_key(&path);
        if self.used(&k) || !disposable(self.m, &path) || self.found.iter().any(|(p, ..)| inside_or_same(&k, &path_key(p))) {
            return;
        }
        self.found.push((path, sure, why));
    }

    /// Une autre application est installée dedans, ou autour, ou un programme y tourne.
    fn used(&self, k: &str) -> bool {
        self.others.iter().any(|o| o.key.as_deref().is_some_and(|ok| inside_or_same(ok, k) || inside(k, ok))) || self.m.running.iter().any(|r| inside(r, k))
    }

    /// Propose un dossier en mettant à part ce qui ressemble à des sauvegardes.
    fn add_split(&mut self, path: PathBuf, sure: bool, why: &'static str) {
        // Un dossier partagé : pas même un morceau.
        if self.used(&path_key(&path)) {
            return;
        }
        if !holds_precious(&path, 3) {
            return self.add(path, sure, why);
        }
        for e in list(&path).unwrap_or_default() {
            let child = path.join(&e.name);
            let keep = precious(&e.name.to_string_lossy()) || e.kind == Entry::Dir && holds_precious(&child, 3);
            if e.kind != Entry::Link {
                self.add(child, sure && !keep, if keep { SAVES } else { why });
            }
        }
    }

    fn folders(dir: &Path) -> Vec<(String, PathBuf)> {
        list(dir).unwrap_or_default().into_iter().filter(|e| e.kind == Entry::Dir).map(|e| (e.name.to_string_lossy().into_owned(), dir.join(&e.name))).collect()
    }

    fn data(&mut self, place: &Path) {
        for (name, path) in Self::folders(place) {
            match self.found_as(self.names.matches(&name), &name) {
                Some(Match::Exact) => self.add_split(path, true, DATA),
                Some(Match::Close) => self.add_split(path, false, CLOSE),
                None if self.names.is_publisher(&name) && !names::shared(&name) => {
                    for (sub, path) in Self::folders(&path) {
                        match self.found_as(self.names.matches_inside(&name, &sub), &sub) {
                            Some(Match::Exact) => self.add_split(path, true, DATA),
                            Some(Match::Close) => self.add_split(path, false, CLOSE),
                            None => {}
                        }
                    }
                }
                None => {}
            }
        }
    }

    /// Une autre application installée porte ce nom, ou un nom plus proche : on laisse.
    fn found_as(&self, found: Option<Match>, folder: &str) -> Option<Match> {
        found.filter(|_| !self.others.iter().any(|o| Names::of(o).matches(folder) >= found))
    }

    fn shortcuts(&mut self, place: &Path) {
        for e in list(place).unwrap_or_default() {
            let name = e.name.to_string_lossy().into_owned();
            let path = place.join(&e.name);
            if e.kind == Entry::Dir {
                if self.names.matches(&name) == Some(Match::Exact) {
                    self.add(path, true, SHORTCUT);
                }
            } else if let Some((stem, ext)) = name.rsplit_once('.')
                && ["lnk", "url"].contains(&ext.to_lowercase().as_str())
                && self.found_as(self.names.matches(stem), stem) == Some(Match::Exact)
            {
                self.add(path, true, SHORTCUT);
            }
        }
    }
}

fn start_menu(base: &Path) -> PathBuf {
    base.join("Microsoft").join("Windows").join("Start Menu").join("Programs")
}

/// Ce que `gone` a laissé derrière lui.
pub fn leftovers(m: &Machine, steam: &Steam, gone: &App) -> Vec<Leftover> {
    // Tous les disques, et même ce que GoAway ne montre pas.
    let others: Vec<App> = everywhere(m, steam).into_iter().filter(|a| a.id != gone.id).collect();
    let others = others.as_slice();
    let mut s = Search { m, others, names: Names::of(gone), found: vec![] };
    if let Some(dir) = gone.location.as_deref().map(PathBuf::from).filter(|d| d.is_dir()) {
        // « C:\Program Files\Montage » ou « …\Studio Lune\Montage » : le nom confirme.
        let k = path_key(&dir);
        let named = s.names.matches_inside(parent(&k).map_or("", last), last(&k)).is_some();
        s.add_split(dir, named, if named { FOLDER } else { FOLDER_OTHER_NAME });
    }
    for place in [&m.local, &m.local_low, &m.roaming, &m.program_data, &m.local.join("Programs")].into_iter().chain(&m.program_files) {
        s.data(place);
    }
    // Les jeux rangent souvent leurs parties dans les dossiers personnels.
    let documents = m.folders.iter().filter(|(k, _)| *k == UserFolder::Documents).map(|(_, p)| p);
    for place in documents.flat_map(|d| [d.clone(), d.join("My Games")]).chain([m.profile.join("Saved Games")]) {
        for (name, path) in Search::folders(&place) {
            if s.found_as(s.names.matches(&name), &name).is_some() {
                s.add(path, false, PERSONAL);
            }
        }
    }
    let desktops = m.folders.iter().filter(|(k, _)| *k == UserFolder::Desktop).map(|(_, p)| p.clone());
    for place in [start_menu(&m.roaming), start_menu(&m.program_data), m.users.join("Public").join("Desktop")].into_iter().chain(desktops) {
        s.shortcuts(&place);
    }

    let mut out: Vec<Leftover> = s
        .found
        .iter()
        .map(|(p, sure, why)| Leftover {
            id: 0,
            path: p.to_string_lossy().replace('/', "\\"),
            bytes: folder_size(p),
            sure: *sure,
            admin: needs_admin(p),
            why,
            target: Target::Path(p.clone()),
        })
        .collect();
    #[cfg(windows)]
    out.extend(crate::registry::leftovers(&s.names, others, gone));
    out.sort_by_key(|l| (!l.sure, std::cmp::Reverse(l.bytes)));
    for (i, l) in out.iter_mut().enumerate() {
        l.id = i;
    }
    out
}

/// Deuxième avis avant de jeter un dossier ou un fichier : rien d'important dedans, et
/// seulement là où une application range ses affaires.
pub fn disposable(m: &Machine, path: &Path) -> bool {
    let k = path_key(path);
    let name = last(&k);
    let mut never: Vec<&PathBuf> = vec![&m.root, &m.windows, &m.users, &m.profile, &m.program_data, &m.local, &m.local_low, &m.roaming, &m.temp];
    never.extend(m.program_files.iter().chain(&m.steam).chain(m.folders.iter().map(|(_, p)| p)));
    let contains_important = never.iter().any(|p| inside_or_same(&path_key(p), &k));
    // « C:\Jeux » tout seul est trop large ; « C:\Jeux\Citadelle » convient.
    let deep = k.split('/').count() >= 3 && k.contains('/');
    let system = inside(&k, &path_key(&m.windows));
    // Pas « AppData\Local\Microsoft » ; « …\Start Menu\Programs\Appli » convient.
    !contains_important && deep && !system && !names::shared(name) && path.symlink_metadata().is_ok_and(|d| !d.is_symlink())
}

/// Un reste déjà là avant GoAway : dossier de données sans programme connu.
pub fn orphan(m: &Machine, steam: &Steam, path: &Path) -> bool {
    disposable(m, path) && names::orphan(m, &Known::of(m, steam), path)
}

/// Le dossier d'un orphelin contient-il sans doute des sauvegardes ?
pub fn has_saves(path: &Path) -> bool {
    holds_precious(path, 3)
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Binned {
    /// Taille de ce qui est parti à la corbeille.
    pub bytes: u64,
    pub count: usize,
    /// Ce que Windows a refusé de déplacer.
    pub failed: Vec<String>,
    /// Pourquoi les restes communs à tout le PC sont restés.
    pub note: Option<String>,
}

/// Met les restes choisis à la corbeille. Les réglages du registre, qui ne peuvent pas y
/// aller, sont d'abord enregistrés dans `backup`. Ce qui demande une autorisation n'est pas
/// concerné : voir [`crate::admin`].
pub fn discard(m: &Machine, chosen: &[Leftover], backup: &Path, window: isize) -> Binned {
    let mut out = Binned::default();
    #[cfg(not(windows))]
    let _ = backup;
    for l in chosen {
        let done = match &l.target {
            Target::Path(p) => disposable(m, p) && crate::bin::send(p, window),
            #[cfg(windows)]
            Target::Key(key) => crate::registry::remove_key(key, backup),
            #[cfg(windows)]
            Target::Startup(name) => crate::registry::remove_startup(name, backup),
            _ => false,
        };
        if done {
            out.bytes += l.bytes;
            out.count += 1;
        } else {
            out.failed.push(l.path.clone());
        }
    }
    out
}

/// Le fichier ou dossier existe-t-il encore ?
pub fn exists(p: &str) -> bool {
    list::exists(Path::new(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(command: &str, files: &[&str]) -> (String, String) {
        match split_command(command, |p| files.contains(&p)) {
            Some(Launch::Program { path, args }) => (path, args),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn lit_les_commandes_mal_ecrites() {
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(split(r#""C:\Mon appli\unins000.exe" /SILENT"#, &[]), s(r"C:\Mon appli\unins000.exe", "/SILENT"));
        assert_eq!(split(r"C:\Mon appli\uninst.exe /S _?=C:\x", &[]), s(r"C:\Mon appli\uninst.exe", r"/S _?=C:\x"));
        // Un dossier qui se termine par « .exe » : le fichier qui existe départage.
        assert_eq!(split(r"C:\Mon.exe dossier\uninst.exe -u", &[r"C:\Mon.exe dossier\uninst.exe"]), s(r"C:\Mon.exe dossier\uninst.exe", "-u"));
        assert_eq!(split("MsiExec.exe /I{23170F69-40C1}", &[]), s("MsiExec.exe", "/X{23170F69-40C1}"));
        assert_eq!(split("MsiExec.exe /X{23170F69-40C1}", &[]), s("MsiExec.exe", "/X{23170F69-40C1}"));
        assert_eq!(split("rundll32.exe dfshim.dll,ShArpMaintain X", &[]), s("rundll32.exe", "dfshim.dll,ShArpMaintain X"));
        assert_eq!(split_command("", |_| false), None);
        assert_eq!(split_command("\"", |_| false), None);
    }
}
