//! **Le seul code de GoAway qui supprime des fichiers.** Les caches partent
//! définitivement ; les restes d'une application ([`uninstall`]) vont à la corbeille.
//!
//! Ce qui protège le nettoyage :
//! - il ne reçoit jamais de chemin, seulement des noms de caches. Les dossiers viennent de
//!   [`goaway_core::caches::list`], la même liste que celle affichée ;
//! - chaque dossier passe en plus par [`allowed`], écrit à part exprès ;
//! - la date de chaque fichier est revérifiée au moment de le supprimer ;
//! - un fichier ouvert par un programme est laissé, et un lien n'est jamais suivi.

#[cfg(windows)]
pub mod admin;
pub mod bin;
#[cfg(windows)]
pub mod launch;
#[cfg(windows)]
mod protected;
#[cfg(windows)]
mod registry;
mod remove;
#[cfg(windows)]
mod shell;
pub mod system;
#[cfg(windows)]
mod tasks;
pub mod traces;
pub mod uninstall;

use std::ffi::OsStr;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use goaway_core::apps::Steam;
use goaway_core::caches::{self, Part};
use goaway_core::key::{inside, inside_or_same, last, path_key};
use goaway_core::list::{Kind, list};
use goaway_core::machine::Machine;
use goaway_core::scan::Progress;
use rayon::prelude::*;
use serde::Serialize;

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub files: u64,
    pub bytes: u64,
    /// Fichiers qu'un programme utilisait, ou que Windows a refusé de supprimer.
    pub left_files: u64,
    pub left_bytes: u64,
    /// Programmes ouverts, dont le cache a été laissé.
    pub open: Vec<String>,
    pub stopped: bool,
}

/// Demande de nettoyage : des noms de caches, et ce qu'il faut garder quand même dans le
/// dossier temporaire. Cette seconde liste ne peut que réduire ce qui part.
pub struct Request<'a> {
    pub caches: &'a [String],
    pub keep: &'a [String],
}

fn parts(m: &Machine, steam: &Steam, ask: &Request) -> Vec<Part> {
    let keep: Vec<String> = ask.keep.iter().map(|k| k.to_lowercase()).collect();
    caches::list(m, steam)
        .into_iter()
        .filter(|s| s.safe && ask.caches.iter().any(|c| c == s.id))
        .flat_map(|s| {
            let named = s.named;
            s.parts.into_iter().map(move |p| (named, p))
        })
        .filter(|(_, p)| !p.kept)
        .map(|(named, mut p)| {
            if named {
                p.skip.extend(keep.iter().cloned());
            }
            p.dirs.retain(|d| allowed(m, d));
            p
        })
        .filter(|p| !p.dirs.is_empty())
        .collect()
}

fn is_open(m: &Machine, part: &Part) -> bool {
    part.exe.is_some_and(|exe| m.running.iter().any(|r| last(r) == exe))
}

/// Programmes à fermer pour que leur cache parte aussi.
pub fn open_apps(m: &Machine, steam: &Steam, ask: &Request) -> Vec<String> {
    parts(m, steam, ask).into_iter().filter(|p| is_open(m, p)).map(|p| p.label).collect()
}

/// Deuxième avis, indépendant de la liste des caches : ce dossier peut-il être vidé ?
pub fn allowed(m: &Machine, dir: &Path) -> bool {
    let k = path_key(dir);
    let keys = |list: &[&std::path::PathBuf]| list.iter().map(|p| path_key(p)).collect::<Vec<_>>();
    let mine: Vec<String> = m.folders.iter().map(|(_, p)| path_key(p)).collect();
    let data = keys(&[&m.local, &m.local_low, &m.roaming]);
    let mut never = keys(&[&m.root, &m.windows, &m.users, &m.profile, &m.program_data]);
    never.extend(data.iter().chain(&mine).cloned());
    never.extend(m.program_files.iter().chain(&m.steam).map(|p| path_key(p)));

    // Rien qui contienne un dossier important, ni qui se trouve dans Windows ou dans les
    // dossiers personnels.
    if never.iter().any(|n| inside_or_same(n, &k)) || inside(&k, &path_key(&m.windows)) || mine.iter().any(|p| inside(&k, p)) {
        return false;
    }
    let parts: Vec<&str> = k.split('/').collect();
    let temp = k == path_key(&m.temp) && parts.iter().skip(1).any(|p| ["temp", "tmp"].contains(p));
    let cache = data.iter().any(|d| inside(&k, d)) && (last(&k).contains("cache") || last(&k) == "crashdumps");
    let steam = matches!(parts[..], [.., "steamapps", "shadercache", id] if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
    temp || cache || steam
}

#[derive(Default)]
struct Left {
    files: AtomicU64,
    bytes: AtomicU64,
}

struct Sweep<'a> {
    limit: i64,
    progress: &'a Progress,
    left: &'a Left,
}

impl Sweep<'_> {
    /// Vide `dir` de ses vieux fichiers. `skips` désigne ce qu'il faut laisser au premier niveau.
    fn empty(&self, dir: &Path, skips: &(dyn Fn(&OsStr) -> bool + Sync)) {
        let old = |newest: Option<i64>| newest.is_some_and(|t| t <= self.limit);
        let mut dirs = Vec::new();
        for e in list(dir).unwrap_or_default() {
            if self.progress.cancelled() {
                return;
            }
            let path = dir.join(&e.name);
            match e.kind {
                // Un lien peut mener n'importe où : on n'y touche pas.
                Kind::Link => {}
                _ if skips(&e.name) => {}
                Kind::Dir => dirs.push((path, old(e.newest))),
                Kind::File if old(e.newest) => match remove::file(&path, self.limit) {
                    Ok(()) => {
                        self.progress.files.fetch_add(1, Relaxed);
                        self.progress.bytes.fetch_add(e.size, Relaxed);
                    }
                    Err(_) => {
                        self.left.files.fetch_add(1, Relaxed);
                        self.left.bytes.fetch_add(e.size, Relaxed);
                    }
                },
                Kind::File => {}
            }
        }
        dirs.par_iter().for_each(|(path, old)| {
            self.empty(path, &|_| false);
            // Échoue sans conséquence s'il reste quelque chose dedans.
            if *old && !self.progress.cancelled() {
                let _ = std::fs::remove_dir(path);
            }
        });
    }
}

/// Supprime définitivement les caches demandés. Les dossiers eux-mêmes restent, vides.
pub fn clean(m: &Machine, steam: &Steam, ask: &Request, progress: &Progress) -> Outcome {
    let left = Left::default();
    let mut open = Vec::new();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(8).stack_size(16 * 1024 * 1024).build().expect("création des threads de nettoyage");
    for part in parts(m, steam, ask) {
        if is_open(m, &part) {
            open.push(part.label);
            continue;
        }
        let sweep = Sweep { limit: part.limit, progress, left: &left };
        pool.install(|| part.dirs.par_iter().for_each(|d| sweep.empty(d, &|name| part.skips(name))));
    }
    Outcome {
        files: progress.files.load(Relaxed),
        bytes: progress.bytes.load(Relaxed),
        left_files: left.files.load(Relaxed),
        left_bytes: left.bytes.load(Relaxed),
        open,
        stopped: progress.cancelled(),
    }
}
