//! Répartition du disque : chaque octet occupé est compté une fois, et une seule.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::apps::{App, Kind, SizeFrom};
use crate::caches::{Cache, folder_size};
use crate::key::{inside, inside_or_same, last, parent, path_key};
use crate::machine::{Machine, UserFolder};
use crate::names::{self, Names};
use crate::scan::{Dir, Tree};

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
    /// Dossier à ouvrir dans l'Explorateur, s'il y en a un seul.
    pub location: Option<String>,
    /// Application installée à qui ce dossier semble appartenir.
    pub app: Option<String>,
    /// Dossier de données sans application connue : sans doute un reste.
    pub orphan: bool,
}

/// Une application inutilisée depuis 6 mois mérite un coup d'œil…
pub const IDLE_SECS: i64 = 182 * 86_400;
/// … à condition de prendre assez de place.
const REVIEW_BYTES: u64 = 500 * 1024 * 1024;

/// Un dossier plus gros que cela mérite son propre nom sur la carte.
const DETAIL_BYTES: u64 = 100 * 1024 * 1024;

struct Claim {
    key: String,
    id: String,
    label: String,
    category: Category,
    detail: Option<String>,
    location: Option<String>,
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

/// Nom lisible d'un dossier rangé dans un dossier qui en regroupe d'autres.
/// `None` si `parent` contient directement les données d'une application.
fn name_inside(parent: &str, name: &str) -> Option<String> {
    match parent {
        "programs" | "common files" => Some(name.to_string()),
        "microsoft" => Some(format!("Microsoft {name}")),
        // Applications du Store : « Éditeur.Nom_8wekyb3d8bbwe ».
        "packages" => Some(name.split('_').next().unwrap_or(name).rsplit('.').next().unwrap_or(name).to_string()),
        _ => None,
    }
}

/// Détaille un dossier partagé par beaucoup d'applications : un nom par gros sous-dossier.
/// Sans cela, la carte montre un seul bloc énorme qui n'explique rien.
fn detail(out: &mut Vec<Claim>, dir: &Dir, path: &Path, shown: &str, category: Category, skip: &[String]) {
    let group = last(&path_key(path)).to_string();
    for d in dir.children.iter().filter(|d| d.size >= DETAIL_BYTES) {
        let (name, path) = (d.name.to_string_lossy(), path.join(&d.name));
        let (key, shown) = (path_key(&path), format!(r"{shown}\{name}"));
        if skip.contains(&key) {
            continue;
        }
        if name_inside(last(&key), "").is_some() {
            detail(out, d, &path, &shown, category, skip);
            continue;
        }
        let label = name_inside(&group, &name).unwrap_or_else(|| name.to_string());
        out.push(Claim { id: format!("sous:{key}"), key, label, category, detail: Some(shown), location: Some(path.to_string_lossy().into_owned()) });
    }
}

/// Tous les dossiers qui ont un nom sur la carte, du plus précis au plus général : le
/// premier à réclamer un dossier l'obtient.
fn claims(tree: &Tree, m: &Machine, apps: &[App]) -> Vec<Claim> {
    let folder = |path: &Path, id: String, label: &str, category, detail: Option<&str>| Claim {
        key: path_key(path),
        id,
        label: label.to_string(),
        category,
        detail: detail.map(str::to_string),
        location: Some(path.to_string_lossy().into_owned()),
    };
    let mut out: Vec<Claim> = Vec::new();
    for a in apps {
        if let Some(k) = &a.key {
            let category = if a.kind == Kind::Game { Category::Games } else { Category::Apps };
            out.push(Claim { key: k.clone(), id: format!("app:{}", a.id), label: a.name.clone(), category, detail: None, location: a.location.clone() });
        }
    }
    for (f, p) in &m.folders {
        let (id, label) = folder_label(*f);
        out.push(folder(p, format!("dossier:{id}"), label, Category::Files, None));
    }

    let shared = [(&m.local, r"AppData\Local"), (&m.local_low, r"AppData\LocalLow"), (&m.roaming, r"AppData\Roaming"), (&m.program_data, "ProgramData")];
    let shared = shared.map(|(p, shown)| (p, shown.to_string(), Category::Apps)).into_iter();
    let programs = m.program_files.iter().map(|p| (p, p.file_name().unwrap_or_default().to_string_lossy().into_owned(), Category::Apps));
    // Les fichiers temporaires ont déjà leur ligne dans le nettoyage.
    let skip = [path_key(&m.temp), path_key(m.local.parent().unwrap_or(&m.local))];
    for (path, shown, category) in shared.chain(programs).chain([(&m.profile, "Dossier du compte".to_string(), Category::Files)]) {
        if let Some(dir) = tree.get(&path_key(path)) {
            detail(&mut out, dir, path, &shown, category, &skip);
        }
    }

    for p in [&m.local, &m.local_low, &m.roaming] {
        out.push(folder(p, "donnees-applis".into(), "Données des applications", Category::Apps, Some("Réglages et données enregistrés par les applications du compte")));
    }
    out.push(folder(&m.profile, "compte".into(), "Autres fichiers du compte", Category::Files, None));
    out.push(folder(&m.users, "autres-comptes".into(), "Autres comptes", Category::Files, Some("Autres utilisateurs de ce PC et dossier Public")));
    for p in &m.program_files {
        out.push(folder(p, "autres-programmes".into(), "Autres programmes", Category::Apps, Some("Programmes sans entrée dans la liste de Windows, applications du Store")));
    }
    out.push(folder(&m.program_data, "donnees-communes".into(), "Données communes", Category::Apps, Some("Données partagées entre les comptes du PC")));
    for d in &tree.dir.children {
        let name = d.name.to_string_lossy();
        let low = name.to_lowercase();
        if !SYSTEM_ROOT.contains(&low.as_str()) {
            out.push(folder(&tree.root.join(&d.name), format!("racine:{low}"), &name, Category::Files, Some("Dossier à la racine du disque")));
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

/// Ce qu'un cache ajoute à la carte : seulement ce qui peut partir.
pub fn cache_item(c: &Cache) -> Item {
    Item {
        id: format!("cache:{}", c.id),
        label: c.name.to_string(),
        category: if c.safe { Category::Removable } else { Category::Review },
        bytes: c.removable,
        detail: Some(c.detail.to_string()),
        location: c.location.clone(),
        app: None,
        orphan: false,
    }
}

/// Un dossier de données dont aucune application installée n'est propriétaire peut être
/// jeté. Seulement dans les dossiers faits pour cela, et jamais un dossier partagé.
fn find_owners(items: &mut BTreeMap<String, Item>, m: &Machine, apps: &[App]) {
    let data = [&m.local, &m.local_low, &m.roaming, &m.program_data, &m.local.join("Programs")].map(|p| path_key(p));
    for (id, item) in items.iter_mut() {
        let Some(key) = id.strip_prefix("sous:") else { continue };
        let Some(name) = item.location.as_deref().map(|l| l.rsplit(['\\', '/']).next().unwrap_or(l).to_string()) else { continue };
        // Les données d'une appli du Store portent son nom exact.
        let store = apps.iter().find(|a| a.store.as_ref().is_some_and(|s| s.family.eq_ignore_ascii_case(&name)));
        item.app = store.or_else(|| names::owner(apps, key, &name)).map(|a| a.id.clone());
        let place = parent(key).is_some_and(|p| data.iter().any(|d| d == p));
        let publisher = apps.iter().any(|a| Names::of(a).is_publisher(&name));
        let busy = m.running.iter().any(|r| inside(r, key));
        item.orphan = place && item.app.is_none() && !publisher && !busy && !names::shared(&name);
    }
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
    // Windows interdit de parcourir « WindowsApps », mais laisse lire chaque application.
    let mut hidden: Vec<(usize, u64)> = Vec::new();
    for (i, a) in apps.iter_mut().enumerate() {
        if let (Some(_), Some(dir), SizeFrom::Unknown) = (&a.store, &a.location, a.size_from) {
            a.bytes = folder_size(Path::new(dir));
            if a.bytes > 0 {
                a.size_from = SizeFrom::Measured;
                hidden.push((i, a.bytes));
            }
        }
    }
    for (k, bytes) in caches.iter().flat_map(|c| &c.places) {
        if let Some(i) = owner(&claims, k, true) {
            own[i] = own[i].saturating_sub(*bytes);
        }
    }

    let mut items: BTreeMap<String, Item> = BTreeMap::new();
    let mut add = |id: String, label: String, category, bytes: u64, detail: Option<String>, location: Option<String>| {
        if bytes > 0 {
            items.entry(id.clone()).and_modify(|i| i.bytes += bytes).or_insert(Item { id, label, category, bytes, detail, location, app: None, orphan: false });
        }
    };
    for (c, bytes) in claims.into_iter().zip(own) {
        let idle = apps.iter().any(|a| a.key.as_ref() == Some(&c.key) && a.last_used.is_some_and(|t| m.now - t > IDLE_SECS));
        let category = if idle && bytes >= REVIEW_BYTES { Category::Review } else { c.category };
        add(c.id, c.label, category, bytes, c.detail, c.location);
    }
    for (i, bytes) in hidden {
        let a = &apps[i];
        add(format!("app:{}", a.id), a.name.clone(), if a.kind == Kind::Game { Category::Games } else { Category::Apps }, bytes, None, a.location.clone());
    }
    for (name, bytes) in &tree.root_files {
        match name.as_str() {
            "hiberfil.sys" => {
                add("veille".into(), "Veille prolongée".into(), Category::Windows, *bytes, Some("Fichier hiberfil.sys, utilisé par le démarrage rapide".into()), None)
            }
            "pagefile.sys" | "swapfile.sys" => {
                add("memoire-virtuelle".into(), "Mémoire virtuelle".into(), Category::Windows, *bytes, Some("Fichier d’échange géré par Windows".into()), None)
            }
            n if [".sys", ".mui"].iter().any(|x| n.ends_with(x)) || ["bootmgr", "bootnxt"].contains(&last(n)) => {}
            _ => add("racine".into(), "Fichiers à la racine".into(), Category::Files, *bytes, None, None),
        }
    }

    items.extend(caches.iter().filter(|c| c.removable > 0).map(cache_item).map(|i| (i.id.clone(), i)));

    find_owners(&mut items, m, apps);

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
        items.insert(id.into(), Item { id: id.into(), label: label.into(), category, bytes: rest, detail: Some(detail.into()), location: None, app: None, orphan: false });
    }
    let mut list: Vec<Item> = items.into_values().collect();
    list.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.id.cmp(&b.id)));
    list
}
