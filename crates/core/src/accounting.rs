//! Répartition du disque : chaque octet occupé est compté une fois, et une seule.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::apps::{App, Kind, SizeFrom};
use crate::caches::Cache;
use crate::key::{inside, inside_or_same, last, path_key};
use crate::machine::{Machine, UserFolder};
use crate::scan::Tree;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Windows,
    Games,
    Apps,
    Files,
    /// Gros et inutilisé, ou à vérifier à la main.
    Review,
    /// Peut partir sans risque.
    Removable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Identifiant stable d'une analyse à l'autre.
    pub id: String,
    pub label: String,
    pub category: Category,
    pub bytes: u64,
    pub detail: Option<String>,
}

/// Une application inutilisée depuis 6 mois mérite un coup d'œil…
pub const IDLE_SECS: i64 = 182 * 86_400;
/// … à condition de prendre assez de place.
const REVIEW_BYTES: u64 = 500 * 1024 * 1024;

struct Claim {
    key: String,
    id: String,
    label: String,
    category: Category,
    detail: Option<String>,
}

/// Dossiers de la racine qui appartiennent à Windows.
const SYSTEM_ROOT: &[&str] = &[
    "windows",
    "windows.old",
    "$recycle.bin",
    "system volume information",
    "recovery",
    "perflogs",
    "$winreagent",
    "$windows.~bt",
    "$windows.~ws",
    "$sysreset",
    "$getcurrent",
    "documents and settings",
    "config.msi",
    "boot",
    "efi",
    "msocache",
    "onedrivetemp",
    "inetpub",
];

fn folder_label(f: UserFolder) -> (&'static str, &'static str) {
    match f {
        UserFolder::Desktop => ("bureau", "Bureau"),
        UserFolder::Documents => ("documents", "Documents"),
        UserFolder::Downloads => ("telechargements", "Téléchargements"),
        UserFolder::Music => ("musique", "Musique"),
        UserFolder::Pictures => ("images", "Images"),
        UserFolder::Videos => ("videos", "Vidéos"),
        UserFolder::OneDrive => ("onedrive", "OneDrive"),
    }
}

fn claims(tree: &Tree, m: &Machine, apps: &[App]) -> Vec<Claim> {
    let mut out: Vec<Claim> = Vec::new();
    let mut add = |key: String, id: String, label: &str, category, detail: Option<&str>| {
        out.push(Claim { key, id, label: label.to_string(), category, detail: detail.map(str::to_string) });
    };
    // Du plus précis au plus général : le premier à réclamer un dossier l'obtient.
    for a in apps {
        if let Some(k) = &a.key {
            add(k.clone(), format!("app:{}", a.id), &a.name, if a.kind == Kind::Game { Category::Games } else { Category::Apps }, None);
        }
    }
    for (f, p) in &m.folders {
        let (id, label) = folder_label(*f);
        add(path_key(p), format!("dossier:{id}"), label, Category::Files, None);
    }
    for p in [&m.local, &m.local_low, &m.roaming] {
        add(path_key(p), "donnees-applis".into(), "Données des applications", Category::Apps, Some("Réglages et données enregistrés par les applications du compte"));
    }
    add(path_key(&m.profile), "compte".into(), "Autres fichiers du compte", Category::Files, None);
    add(path_key(&m.users), "autres-comptes".into(), "Autres comptes", Category::Files, Some("Autres utilisateurs de ce PC et dossier Public"));
    for p in &m.program_files {
        add(path_key(p), "autres-programmes".into(), "Autres programmes", Category::Apps, Some("Programmes sans entrée dans la liste de Windows, applications du Store"));
    }
    add(path_key(&m.program_data), "donnees-communes".into(), "Données communes", Category::Apps, Some("Données partagées entre les comptes du PC"));
    for d in &tree.dir.children {
        let name = d.name.to_string_lossy();
        if !SYSTEM_ROOT.contains(&name.to_lowercase().as_str()) {
            add(format!("{}/{}", tree.root_key(), name.to_lowercase()), format!("racine:{}", name.to_lowercase()), &name, Category::Files, Some("Dossier à la racine du disque"));
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert(c.key.clone()));
    out
}

/// Indice de la réclamation la plus précise qui contient `key`.
fn owner(claims: &[Claim], key: &str, or_same: bool) -> Option<usize> {
    claims.iter().enumerate().filter(|(_, c)| if or_same { inside_or_same(key, &c.key) } else { inside(key, &c.key) }).max_by_key(|(_, c)| c.key.len()).map(|(i, _)| i)
}

/// Remplit la taille des applications et renvoie la répartition du disque.
pub fn account(tree: &Tree, m: &Machine, apps: &mut [App], caches: &[Cache]) -> Vec<Item> {
    let claims: Vec<Claim> = claims(tree, m, apps).into_iter().filter(|c| tree.get(&c.key).is_some()).collect();
    let totals: Vec<u64> = claims.iter().map(|c| tree.size(&c.key).unwrap_or(0)).collect();
    // Steam contient ses jeux : on retire à chaque dossier ce que d'autres réclament dedans.
    let mut own = totals.clone();
    for (i, c) in claims.iter().enumerate() {
        if let Some(p) = owner(&claims, &c.key, false) {
            own[p] = own[p].saturating_sub(totals[i]);
        }
    }
    for a in apps.iter_mut() {
        if let Some(i) = a.key.as_ref().and_then(|k| claims.iter().position(|c| c.key == *k)) {
            a.bytes = own[i];
            a.size_from = SizeFrom::Measured;
        }
    }
    for (k, bytes) in caches.iter().flat_map(|c| &c.places) {
        if let Some(i) = owner(&claims, k, true) {
            own[i] = own[i].saturating_sub(*bytes);
        }
    }

    let mut items: BTreeMap<String, Item> = BTreeMap::new();
    let mut add = |id: String, label: String, category, bytes: u64, detail: Option<String>| {
        if bytes > 0 {
            items.entry(id.clone()).and_modify(|i| i.bytes += bytes).or_insert(Item { id, label, category, bytes, detail });
        }
    };
    for (c, bytes) in claims.into_iter().zip(own) {
        let idle = apps.iter().any(|a| a.key.as_ref() == Some(&c.key) && a.last_used.is_some_and(|t| m.now - t > IDLE_SECS));
        let category = if idle && bytes >= REVIEW_BYTES { Category::Review } else { c.category };
        add(c.id, c.label, category, bytes, c.detail);
    }
    for c in caches {
        add(format!("cache:{}", c.id), c.name.to_string(), if c.safe { Category::Removable } else { Category::Review }, c.removable, Some(c.detail.to_string()));
    }
    for (name, bytes) in &tree.root_files {
        match name.as_str() {
            "hiberfil.sys" => add("veille".into(), "Veille prolongée".into(), Category::Windows, *bytes, Some("Fichier hiberfil.sys, utilisé par le démarrage rapide".into())),
            "pagefile.sys" | "swapfile.sys" => {
                add("memoire-virtuelle".into(), "Mémoire virtuelle".into(), Category::Windows, *bytes, Some("Fichier d’échange géré par Windows".into()))
            }
            n if [".sys", ".mui"].iter().any(|x| n.ends_with(x)) || ["bootmgr", "bootnxt"].contains(&last(n)) => {}
            _ => add("racine".into(), "Fichiers à la racine".into(), Category::Files, *bytes, None),
        }
    }

    // Windows est ce qui reste. Mesurer C:\Windows le compterait en double, car
    // beaucoup de ses fichiers ont plusieurs noms pour un seul contenu. Ce reste
    // comprend aussi ce qu'on n'a pas le droit de lire (points de restauration…).
    let used = m.total.saturating_sub(m.free);
    let known: u64 = items.values().map(|i| i.bytes).sum();
    let rest = used.saturating_sub(known);
    let system = inside(&path_key(&m.windows), tree.root_key());
    if rest > 0 {
        let (id, label, category, detail) = if system {
            ("windows", "Windows", Category::Windows, "Système, points de restauration et dossiers protégés")
        } else {
            // Sur un autre disque, il n'y a pas de Windows : seulement ce qu'on ne peut pas lire.
            ("protege", "Dossiers protégés", Category::Files, "Corbeille, points de restauration et dossiers illisibles")
        };
        items.insert(id.into(), Item { id: id.into(), label: label.into(), category, bytes: rest, detail: Some(detail.into()) });
    }
    let mut list: Vec<Item> = items.into_values().collect();
    list.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.id.cmp(&b.id)));
    list
}
