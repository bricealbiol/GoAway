//! Chemins normalisés.
//!
//! Windows ne distingue pas les majuscules et accepte `\` comme `/`. On compare
//! donc toujours des clés : minuscules, séparateur `/`, pas de `/` final.

use std::path::Path;

pub fn key(path: &str) -> String {
    let p = path.trim().trim_matches('"');
    let p = p.strip_prefix(r"\\?\").unwrap_or(p);
    let mut out = String::with_capacity(p.len());
    for c in p.chars() {
        let c = if c == '\\' { '/' } else { c };
        // Les doublons de séparateur ne portent aucune information.
        if c == '/' && out.ends_with('/') {
            continue;
        }
        out.extend(c.to_lowercase());
    }
    while out.ends_with('/') {
        out.pop();
    }
    out
}

pub fn path_key(path: &Path) -> String {
    key(&path.to_string_lossy())
}

/// `child` est-il strictement à l'intérieur de `parent` ?
pub fn inside(child: &str, parent: &str) -> bool {
    child.len() > parent.len() && child.starts_with(parent) && child.as_bytes()[parent.len()] == b'/'
}

pub fn inside_or_same(child: &str, parent: &str) -> bool {
    child == parent || inside(child, parent)
}

/// Dossier parent d'une clé.
pub fn parent(k: &str) -> Option<&str> {
    k.rfind('/').map(|i| &k[..i])
}

pub fn last(k: &str) -> &str {
    k.rsplit('/').next().unwrap_or(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalise() {
        assert_eq!(key(r"C:\Program Files\\Jeu\"), "c:/program files/jeu");
        assert_eq!(key(r#""C:\Été""#), "c:/été");
        assert_eq!(key(r"\\?\C:\A"), "c:/a");
        assert_eq!(key(r"C:\"), "c:");
    }

    #[test]
    fn un_nom_voisin_n_est_pas_dedans() {
        // « Jeu 2 » commence par « Jeu » mais n'est pas dans « Jeu ».
        assert!(!inside("c:/jeux/jeu 2", "c:/jeux/jeu"));
        assert!(inside("c:/jeux/jeu/data", "c:/jeux/jeu"));
        assert!(!inside("c:/jeux/jeu", "c:/jeux/jeu"));
        assert!(inside_or_same("c:/jeux/jeu", "c:/jeux/jeu"));
    }
}
