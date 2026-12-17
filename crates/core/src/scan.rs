//! Parcours du disque, en parallèle.

use std::ffi::OsString;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

use rayon::prelude::*;

use crate::key::{inside, path_key};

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
    pub fn scan(root: &Path, progress: &Progress) -> Tree {
        // On attend surtout le disque : plus de threads que de cœurs permet de lui
        // demander plusieurs dossiers à la fois.
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        // Les dossiers peuvent être très imbriqués : on prévoit de la pile.
        let pool = rayon::ThreadPoolBuilder::new().num_threads((threads * 2).clamp(16, 32)).stack_size(16 * 1024 * 1024).build().expect("création des threads d'analyse");
        let dir = pool.install(|| walk(root, OsString::new(), progress));
        let root_files = fs::read_dir(root)
            .map(|it| {
                it.flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                    .filter_map(|e| Some((e.file_name().to_string_lossy().to_lowercase(), disk_size(&e.metadata().ok()?))))
                    .collect()
            })
            .unwrap_or_default();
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

fn walk(path: &Path, name: OsString, progress: &Progress) -> Dir {
    let mut dir = Dir { name, ..Dir::default() };
    if progress.cancelled() {
        return dir;
    }
    let Ok(entries) = fs::read_dir(path) else {
        progress.denied.fetch_add(1, Relaxed);
        return dir;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        // Liens et jonctions : leur contenu est compté là où il se trouve vraiment.
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            subdirs.push(entry.file_name());
        } else if let Ok(meta) = entry.metadata() {
            dir.size += disk_size(&meta);
            dir.files += 1;
        }
    }
    progress.files.fetch_add(dir.files, Relaxed);
    progress.bytes.fetch_add(dir.size, Relaxed);
    dir.children = subdirs.into_par_iter().map(|n| walk(&path.join(&n), n, progress)).collect();
    for child in &dir.children {
        dir.size += child.size;
        dir.files += child.files;
    }
    dir
}

/// Place prise sur ce disque. Un fichier OneDrive resté dans le cloud ne prend rien.
#[cfg(windows)]
pub fn disk_size(meta: &Metadata) -> u64 {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    if meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0 { 0 } else { meta.len() }
}

#[cfg(not(windows))]
pub fn disk_size(meta: &Metadata) -> u64 {
    meta.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::key;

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
        let tree = Tree::scan(t.path(), &p);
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

    #[cfg(unix)]
    #[test]
    fn ne_suit_pas_les_liens() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "vrai/a.bin", 500);
        std::os::unix::fs::symlink(t.path().join("vrai"), t.path().join("lien")).unwrap();
        // Une boucle ne doit pas bloquer l'analyse.
        std::os::unix::fs::symlink(t.path(), t.path().join("vrai/boucle")).unwrap();
        assert_eq!(Tree::scan(t.path(), &Progress::default()).dir.size, 500);
    }

    #[test]
    fn s_arrete_si_on_annule() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "a/b.bin", 10);
        let p = Progress::default();
        p.cancel.store(true, Relaxed);
        assert_eq!(Tree::scan(t.path(), &p).dir.size, 0);
    }
}
