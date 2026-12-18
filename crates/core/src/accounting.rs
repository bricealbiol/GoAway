//! Répartition du disque : chaque octet occupé est compté une fois, et une seule.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::apps::{App, Kind, SizeFrom};
use crate::caches::{Cache, folder_size};
use crate::key::{inside, inside_or_same, last, path_key};
use crate::machine::{Machine, UserFolder};
use crate::names::{self, Known};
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
    /// Nom commun aux blocs d'un même programme ou d'un même éditeur.
    pub group: Option<String>,
}

/// Nom du groupe des dossiers qui ne servent plus à personne.
pub const REMAINS: &str = "Restes d’applications";
/// Éditeurs trop vastes pour que leur nom explique quelque chose.
const BROAD: &[&str] = &["microsoft", "google", "windows"];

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

/// Ce que contient C:\Windows, en parts qui expliquent quelque chose.
const WINDOWS_PARTS: &[(&str, &str, &str, &str)] = &[
    ("windows-pilotes", "Pilotes", "System32/DriverStore", "Pilotes de votre matériel, parfois en plusieurs versions"),
    ("windows-reserve", "Composants en réserve", "WinSxS", "Anciennes versions et fonctions désactivées, gardées par Windows"),
    ("windows-installateurs", "Installateurs gardés", "Installer", "Nécessaires pour réparer ou désinstaller vos applications"),
    ("windows-maj", "Mises à jour", "SoftwareDistribution", "Téléchargements et historique de Windows Update"),
    ("windows-temp", "Temporaires de Windows", "Temp", "Fichiers temporaires du système"),
    (CRASHES, "Plantages du système", "LiveKernelReports", CRASHES_DETAIL),
    (CRASHES, "Plantages du système", "Minidump", CRASHES_DETAIL),
    (SYSTEM, "Système", "", "Le dossier C:\\Windows, sans ce qui a son propre bloc"),
];
const CRASHES: &str = "windows-plantages";
const CRASHES_DETAIL: &str = "Copies de la mémoire enregistrées lors d’un écran bleu ou d’un blocage";
const SYSTEM: &str = "windows-systeme";
/// Dossiers laissés à la racine par une mise à niveau de Windows.
const UPGRADE: &[&str] = &["$winreagent", "$windows.~bt", "$windows.~ws", "$sysreset", "$getcurrent"];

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

/// Dossiers où tous les éditeurs rangent leurs modules audio.
const AUDIO: &[&str] = &["vst", "vst2", "vst3", "vstplugins", "clap", "aax"];

/// Nom lisible d'un dossier rangé dans un dossier qui en regroupe d'autres.
/// `None` si `parent` contient directement les données d'une application.
fn name_inside(parent: &str, name: &str) -> Option<String> {
    match parent {
        "programs" | "common files" => Some(name.to_string()),
        "microsoft" => Some(format!("Microsoft {name}")),
        // « Reverbe.vst3 »
        p if AUDIO.contains(&p) => Some(name.rsplit_once('.').map_or(name, |(n, _)| n).to_string()),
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
            if !AUDIO.contains(&last(&key)) {
                continue;
            }
        }
        let label = if AUDIO.contains(&last(&key)) { "Modules audio".into() } else { name_inside(&group, &name).unwrap_or_else(|| name.to_string()) };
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
    for (id, label, dir, detail) in WINDOWS_PARTS {
        let path = dir.split('/').filter(|p| !p.is_empty()).fold(m.windows.clone(), |p, d| p.join(d));
        out.push(Claim { location: None, ..folder(&path, id.to_string(), label, Category::Windows, Some(detail)) });
    }
    for d in &tree.dir.children {
        let name = d.name.to_string_lossy();
        let low = name.to_lowercase();
        if UPGRADE.contains(&low.as_str()) {
            let detail = Some("Dossiers laissés par une mise à niveau de Windows");
            out.push(Claim { location: None, ..folder(&tree.root.join(&d.name), "windows-niveau".into(), "Mise à niveau de Windows", Category::Windows, detail) });
        } else if !SYSTEM_ROOT.contains(&low.as_str()) {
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
        group: None,
    }
}

/// Un dossier de données dont aucune application installée n'est propriétaire peut être
/// jeté. Seulement dans les dossiers faits pour cela, et jamais un dossier partagé.
fn find_owners(items: &mut BTreeMap<String, Item>, m: &Machine, apps: &[App], known: &Known) {
    for (id, item) in items.iter_mut() {
        let Some(key) = id.strip_prefix("sous:") else { continue };
        let Some(name) = item.location.as_deref().map(|l| l.rsplit(['\\', '/']).next().unwrap_or(l).to_string()) else { continue };
        // Les données d'une appli du Store portent son nom exact.
        let store = apps.iter().find(|a| a.store.as_ref().is_some_and(|s| s.family.eq_ignore_ascii_case(&name)));
        if let Some(a) = store {
            item.label = a.name.clone();
        }
        // « Microsoft\Edge » se lit « Microsoft Edge ».
        let owner = store.or_else(|| names::owner(apps, key, &name)).or_else(|| names::named(apps, &item.label));
        item.app = owner.map(|a| a.id.clone());
        item.orphan = item.app.is_none() && item.location.as_deref().is_some_and(|l| names::orphan(m, known, Path::new(l)));
        if item.orphan {
            item.category = Category::Review;
        } else if item.category == Category::Apps && apps.iter().any(|a| a.kind == Kind::Game && Some(&a.id) == item.app.as_ref()) {
            item.category = Category::Games;
        }
    }
}

/// Réunit les blocs d'un même programme, ou d'un même éditeur : « NVIDIA » plutôt que six
/// dossiers du même nom éparpillés sur la carte.
fn find_groups(items: &mut BTreeMap<String, Item>, apps: &[App]) {
    /// Nom d'un éditeur, en lettres et chiffres, et tel qu'on l'affiche.
    fn maker(publisher: &str) -> Option<(String, String)> {
        let label = names::brand(publisher);
        let key = names::plain(&label);
        (key.chars().count() >= 3 && !BROAD.iter().any(|b| key.starts_with(b)) && !names::shared_place(&key)).then_some((key, label))
    }
    let mut makers: Vec<(String, String)> = apps.iter().filter_map(|a| maker(a.publisher.as_deref()?)).collect();
    // Du plus court au plus long : « Nacre » réunit aussi « Nacre Europe ».
    makers.sort_by_key(|(k, _)| k.len());
    let maker = |publisher: &str| {
        let (key, label) = maker(publisher)?;
        Some(makers.iter().find(|(_, short)| names::same_start(short, &label)).cloned().unwrap_or((key, label)))
    };
    struct Member<'a> {
        id: String,
        label: String,
        app: Option<&'a App>,
    }
    let mut found: BTreeMap<(String, bool), Vec<Member>> = BTreeMap::new();
    for (id, item) in items.iter_mut() {
        if item.orphan {
            item.group = Some(REMAINS.into());
            continue;
        }
        let data = id.starts_with("sous:");
        if !matches!(item.category, Category::Apps | Category::Games) || !data && !id.starts_with("app:") {
            continue;
        }
        let app = apps
            .iter()
            .find(|a| Some(&a.id) == item.app.as_ref() || id.strip_prefix("app:") == Some(a.id.as_str()))
            .or_else(|| apps.iter().find(|a| names::plain(&a.name) == names::plain(&item.label)));
        let of_app = |a: &App| (format!("app:{}", a.id), names::without_version(&a.name));
        let (key, label) = match app {
            // Chaque jeu garde son bloc, même si l'éditeur en a fait dix.
            Some(a) if a.kind == Kind::Game => of_app(a),
            Some(a) => a.publisher.as_deref().and_then(maker).unwrap_or_else(|| of_app(a)),
            None => {
                let Some((key, label)) = maker(&item.label) else { continue };
                let same = |k: &str| k == key || key.len() >= 5 && k.starts_with(&key) || k.len() >= 5 && key.starts_with(k);
                makers.iter().filter(|(k, _)| same(k)).max_by_key(|(k, _)| k.len()).cloned().unwrap_or((key, label))
            }
        };
        found.entry((key, item.category == Category::Games)).or_default().push(Member { id: id.clone(), label, app });
    }
    for members in found.into_values().filter(|m| m.len() > 1) {
        // Tout est à une seule application : son nom dit mieux que celui de l'éditeur.
        let one = members[0].app.filter(|a| members.iter().all(|m| m.app.is_some_and(|b| b.id == a.id)));
        let label = one.map_or_else(|| members[0].label.clone(), |a| names::without_version(&a.name));
        for m in members {
            if let Some(i) = items.get_mut(&m.id) {
                i.group = Some(label.clone());
            }
        }
    }
}

/// Remplit la taille des applications et renvoie la répartition du disque.
pub fn account(tree: &Tree, m: &Machine, apps: &mut [App], caches: &[Cache], known: &Known) -> Vec<Item> {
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
    // Ce gros fichier est posé directement dans C:\Windows.
    let dump = std::fs::symlink_metadata(m.windows.join("MEMORY.DMP")).map_or(0, |d| d.len());
    let dump = claims.iter().position(|c| c.id == SYSTEM).map_or(0, |i| {
        let dump = dump.min(own[i]);
        own[i] -= dump;
        dump
    });
    for (k, bytes) in caches.iter().flat_map(|c| &c.places) {
        if let Some(i) = owner(&claims, k, true) {
            own[i] = own[i].saturating_sub(*bytes);
        }
    }

    let mut items: BTreeMap<String, Item> = BTreeMap::new();
    let mut add = |id: String, label: String, category, bytes: u64, detail: Option<String>, location: Option<String>| {
        if bytes > 0 {
            items.entry(id.clone()).and_modify(|i| i.bytes += bytes).or_insert(Item { id, label, category, bytes, detail, location, app: None, orphan: false, group: None });
        }
    };
    add(CRASHES.into(), "Plantages du système".into(), Category::Windows, dump, Some(CRASHES_DETAIL.into()), None);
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

    find_owners(&mut items, m, apps, known);

    find_groups(&mut items, apps);
    for a in apps.iter_mut() {
        a.data = items.values().filter(|i| i.app.as_ref() == Some(&a.id)).map(|i| i.bytes).sum();
    }

    // Tout le reste est occupé, mais illisible sans droits administrateur.
    let used = m.total.saturating_sub(m.free);
    let known: u64 = items.values().map(|i| i.bytes).sum();
    let rest = used.saturating_sub(known);
    let system = inside(&path_key(&m.windows), tree.root_key());
    if rest > 0 {
        let (label, category) = if system { ("Protégé par Windows", Category::Windows) } else { ("Dossiers protégés", Category::Files) };
        let detail = "Points de restauration, index du disque et dossiers que Windows ne laisse pas lire";
        items.insert(
            "protege".into(),
            Item { id: "protege".into(), label: label.into(), category, bytes: rest, detail: Some(detail.into()), location: None, app: None, orphan: false, group: None },
        );
    }
    let mut list: Vec<Item> = items.into_values().collect();
    list.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.id.cmp(&b.id)));
    list
}
