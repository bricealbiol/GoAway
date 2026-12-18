//! Ce que contient un dossier, pour comprendre un bloc de la carte sans quitter GoAway.

use std::io;
use std::path::{Component, Path, PathBuf};

use rayon::prelude::*;
use serde::Serialize;

use crate::caches::folder_size;
use crate::key::{inside_or_same, path_key};
use crate::list::{Kind, list};

/// Nombre d'éléments nommés ; les autres sont réunis.
const NAMED: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub name: String,
    pub bytes: u64,
    pub folder: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    /// Du plus gros au plus petit.
    pub parts: Vec<Part>,
    pub other_count: usize,
    pub other_bytes: u64,
}

/// Descend de dossier en dossier à partir de `base`, sans pouvoir en sortir.
pub fn descend(base: &Path, trail: &[String]) -> Option<PathBuf> {
    let mut path = base.to_path_buf();
    for name in trail {
        let mut parts = Path::new(name).components();
        if !matches!((parts.next(), parts.next()), (Some(Component::Normal(n)), None) if n == name.as_str()) || name.contains(['/', '\\', ':']) {
            return None;
        }
        path.push(name);
        // Un lien mènerait ailleurs.
        if path.symlink_metadata().ok()?.file_type().is_symlink() {
            return None;
        }
    }
    path.is_dir().then_some(path)
}

/// Mesure ce que contient `dir`. `counted` : dossiers qui ont déjà leur propre bloc, avec
/// leur taille. On les retire, pour que la somme corresponde à la carte.
pub fn contents(dir: &Path, counted: &[(String, u64)]) -> io::Result<Contents> {
    let entries = list(dir)?;
    let mut parts: Vec<Part> = entries
        .into_par_iter()
        .filter(|e| e.kind != Kind::Link)
        .map(|e| {
            let folder = e.kind == Kind::Dir;
            let bytes = if folder {
                let path = dir.join(&e.name);
                let k = path_key(&path);
                let apart = counted.iter().filter(|(c, _)| inside_or_same(c, &k)).map(|(_, b)| b).sum();
                folder_size(&path).saturating_sub(apart)
            } else {
                e.size
            };
            Part { name: e.name.to_string_lossy().into_owned(), bytes, folder }
        })
        .filter(|p| p.bytes > 0)
        .collect();
    parts.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    // Un seul de plus : autant donner son nom.
    let rest = if parts.len() > NAMED + 1 { parts.split_off(NAMED) } else { vec![] };
    Ok(Contents { parts, other_count: rest.len(), other_bytes: rest.iter().map(|p| p.bytes).sum() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn file(p: &Path, size: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![1u8; size]).unwrap();
    }

    #[test]
    fn du_plus_gros_au_plus_petit_sans_compter_deux_fois() {
        let t = tempfile::tempdir().unwrap();
        file(&t.path().join("Vidéos/a"), 5000);
        file(&t.path().join("Vidéos/b/c"), 1000);
        file(&t.path().join("Jeu/x"), 9000);
        file(&t.path().join("Jeu/Autre/x"), 700);
        file(&t.path().join("seul.bin"), 3000);
        fs::create_dir(t.path().join("Vide")).unwrap();
        let shown = |c: Contents| c.parts.into_iter().map(|p| (p.name, p.bytes, p.folder)).collect::<Vec<_>>();
        let own = |n: &str, b, f| (n.to_string(), b, f);
        assert_eq!(shown(contents(t.path(), &[]).unwrap()), vec![own("Jeu", 9700, true), own("Vidéos", 6000, true), own("seul.bin", 3000, false)]);
        // « Jeu\Autre » a déjà son bloc.
        let counted = [(path_key(&t.path().join("Jeu/Autre")), 700)];
        assert_eq!(shown(contents(t.path(), &counted).unwrap())[0], own("Jeu", 9000, true));
        assert!(contents(&t.path().join("absent"), &[]).is_err());
    }

    #[test]
    fn reunit_les_petits() {
        let t = tempfile::tempdir().unwrap();
        for i in 0..20 {
            file(&t.path().join(format!("f{i:02}")), 1000 + i);
        }
        let c = contents(t.path(), &[]).unwrap();
        assert_eq!((c.parts.len(), c.other_count, c.other_bytes), (12, 8, (1000..1008).sum()));
    }

    #[test]
    fn on_ne_sort_pas_du_dossier() {
        let t = tempfile::tempdir().unwrap();
        file(&t.path().join("Bloc/Dedans/a"), 10);
        file(&t.path().join("Secret/a"), 10);
        let base = t.path().join("Bloc");
        let go = |trail: &[&str]| descend(&base, &trail.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(go(&[]), Some(base.clone()));
        assert_eq!(go(&["Dedans"]), Some(base.join("Dedans")));
        for bad in ["..", ".", "", "../Secret", "Dedans/../../Secret", "..\\Secret", "C:", "/etc", "absent", "Dedans/"] {
            assert_eq!(go(&[bad]), None, "{bad}");
        }
        assert_eq!(go(&["Dedans", ".."]), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(t.path().join("Secret"), base.join("lien")).unwrap();
            assert_eq!(go(&["lien"]), None);
        }
    }
}
