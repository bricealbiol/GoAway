//! Parcours du disque, en parallèle.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

use rayon::prelude::*;

use crate::key::{inside, path_key};
use crate::list::{Kind, list, list_linked};

/// Avancement, lisible depuis un autre thread pendant l'analyse.
#[derive(Default, Debug)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    /// Dossiers que Windows a refusé d'ouvrir.
    pub denied: AtomicU64,
    /// Étape en cours, voir [`Progress::STEPS`].
    pub step: AtomicU8,
    pub cancel: AtomicBool,
}

impl Progress {
    pub const STEPS: [&str; 4] = ["lecture du disque", "applications", "caches", "répartition"];

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
    }
}

#[derive(Debug, Default)]
pub struct Dir {
    pub name: OsString,
    /// Taille totale, sous-dossiers compris.
    pub size: u64,
    pub files: u64,
    pub children: Vec<Dir>,
}

#[derive(Debug)]
pub struct Tree {
    pub root: PathBuf,
    root_key: String,
    pub dir: Dir,
    /// Fichiers posés à la racine (pagefile.sys, hiberfil.sys…).
    pub root_files: Vec<(String, u64)>,
}

impl Tree {
    /// Dans `windows`, chaque contenu est compté une fois, même s'il a plusieurs noms.
    pub fn scan(root: &Path, windows: &Path, progress: &Progress) -> Tree {
        // On attend surtout le disque : plus de threads que de cœurs permet de lui
        // demander plusieurs dossiers à la fois.
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        // Les dossiers peuvent être très imbriqués : on prévoit de la pile.
        let pool = rayon::ThreadPoolBuilder::new().num_threads((threads * 2).clamp(16, 32)).stack_size(16 * 1024 * 1024).build().expect("création des threads d'analyse");
        let dir = pool.install(|| Walk { windows, progress, seen: Seen::default() }.dir(root, OsString::new(), false));
        let root_files = list(root).unwrap_or_default().into_iter().filter(|e| e.kind == Kind::File).map(|e| (e.name.to_string_lossy().to_lowercase(), e.size)).collect();
        Tree { root: root.to_path_buf(), root_key: path_key(root), dir, root_files }
    }

    pub fn root_key(&self) -> &str {
        &self.root_key
    }

    /// Dossier correspondant à une clé (voir [`crate::key`]).
    pub fn get(&self, key: &str) -> Option<&Dir> {
        if key == self.root_key {
            return Some(&self.dir);
        }
        if !inside(key, &self.root_key) {
            return None;
        }
        let mut dir = &self.dir;
        for part in key[self.root_key.len() + 1..].split('/') {
            dir = dir.children.iter().find(|d| d.name.to_string_lossy().to_lowercase() == part)?;
        }
        Some(dir)
    }

    pub fn size(&self, key: &str) -> Option<u64> {
        self.get(key).map(|d| d.size)
    }
}

/// Numéros des contenus déjà comptés. Plusieurs listes, pour que les threads ne
/// s'attendent pas.
struct Seen([Mutex<HashSet<u64>>; 64]);

impl Default for Seen {
    fn default() -> Seen {
        Seen(std::array::from_fn(|_| Mutex::default()))
    }
}

impl Seen {
    fn first(&self, id: u64) -> bool {
        self.0[(id % 64) as usize].lock().is_ok_and(|mut s| s.insert(id))
    }
}

struct Walk<'a> {
    windows: &'a Path,
    progress: &'a Progress,
    seen: Seen,
}

impl Walk<'_> {
    /// `linked` : est-on dans C:\Windows, où un fichier a souvent plusieurs noms ?
    fn dir(&self, path: &Path, name: OsString, linked: bool) -> Dir {
        let mut dir = Dir { name, ..Dir::default() };
        if self.progress.cancelled() {
            return dir;
        }
        let top = path.as_os_str().eq_ignore_ascii_case(self.windows);
        let linked = linked || top;
        let Ok(entries) = (if linked { list_linked(path) } else { list(path) }) else {
            self.progress.denied.fetch_add(1, Relaxed);
            return dir;
        };
        let mut subdirs = Vec::new();
        for entry in entries {
            match entry.kind {
                Kind::Dir => subdirs.push(entry.name),
                Kind::File => {
                    if !linked || entry.id.is_none_or(|id| self.seen.first(id)) {
                        dir.size += entry.size;
                    }
                    dir.files += 1;
                }
                Kind::Link => {}
            }
        }
        self.progress.files.fetch_add(dir.files, Relaxed);
        self.progress.bytes.fetch_add(dir.size, Relaxed);
        // WinSxS garde un second nom pour presque chaque fichier de Windows. Lu en dernier, il
        // ne compte que ce qu'il est seul à garder.
        let store = subdirs.iter().position(|n| top && n.eq_ignore_ascii_case("winsxs")).map(|i| subdirs.swap_remove(i));
        dir.children = subdirs.into_par_iter().map(|n| self.dir(&path.join(&n), n, linked)).collect();
        dir.children.extend(store.map(|n| self.dir(&path.join(&n), n, linked)));
        for child in &dir.children {
            dir.size += child.size;
            dir.files += child.files;
        }
        dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::key;
    use std::fs;

    fn write(root: &Path, rel: &str, size: usize) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![0u8; size]).unwrap();
    }

    #[test]
    fn additionne_et_retrouve() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "Jeux/Alpha/data.bin", 1000);
        write(t.path(), "Jeux/Alpha/sous/b.bin", 200);
        write(t.path(), "Jeux/Beta/c.bin", 30);
        write(t.path(), "racine.sys", 4);
        let p = Progress::default();
        let tree = Tree::scan(t.path(), Path::new(""), &p);
        assert_eq!(tree.dir.size, 1234);
        assert_eq!(tree.dir.files, 4);
        let root = tree.root_key().to_string();
        assert_eq!(tree.size(&format!("{root}/{}", key(r"JEUX\alpha"))), Some(1200));
        assert_eq!(tree.size(&format!("{root}/jeux/absent")), None);
        assert_eq!(tree.size("z:/ailleurs"), None);
        assert_eq!(tree.root_files, vec![("racine.sys".to_string(), 4)]);
        assert_eq!(p.files.load(Relaxed), 4);
        assert_eq!(p.bytes.load(Relaxed), 1234);
    }

    #[test]
    fn dans_windows_un_contenu_compte_une_fois() {
        let t = tempfile::tempdir().unwrap();
        let w = t.path().join("Windows");
        write(&w, "WinSxS/actuel/a.dll", 1000);
        write(&w, "WinSxS/ancien/a.dll", 300);
        fs::create_dir_all(w.join("System32")).unwrap();
        fs::hard_link(w.join("WinSxS/actuel/a.dll"), w.join("System32/a.dll")).unwrap();
        let tree = Tree::scan(t.path(), &w, &Progress::default());
        let size = |k: &str| tree.size(&format!("{}/windows{k}", tree.root_key()));
        assert_eq!((size(""), size("/system32"), size("/winsxs")), (Some(1300), Some(1000), Some(300)));
    }

    #[cfg(unix)]
    #[test]
    fn ne_suit_pas_les_liens() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "vrai/a.bin", 500);
        std::os::unix::fs::symlink(t.path().join("vrai"), t.path().join("lien")).unwrap();
        // Une boucle ne doit pas bloquer l'analyse.
        std::os::unix::fs::symlink(t.path(), t.path().join("vrai/boucle")).unwrap();
        assert_eq!(Tree::scan(t.path(), Path::new(""), &Progress::default()).dir.size, 500);
    }

    #[test]
    fn s_arrete_si_on_annule() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "a/b.bin", 10);
        let p = Progress::default();
        p.cancel.store(true, Relaxed);
        assert_eq!(Tree::scan(t.path(), Path::new(""), &p).dir.size, 0);
    }
}
