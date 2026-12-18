//! Moteur d'analyse de GoAway.
//!
//! **Lecture seule.** Ce crate mesure et explique, il ne supprime ni ne modifie
//! aucun fichier du disque analysé. La suppression est dans le crate `goaway-clean`.

pub mod accounting;
pub mod apps;
pub mod caches;
pub mod history;
pub mod inside;
pub mod key;
pub mod launches;
pub mod list;
pub mod machine;
pub mod names;
pub mod scan;
#[cfg(windows)]
mod store;
pub mod vdf;
#[cfg(windows)]
pub mod win;

use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

use serde::Serialize;

use accounting::Item;
use apps::App;
use caches::Cache;
use history::{History, Trend};
use machine::Machine;
use scan::{Progress, Tree};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub drive: String,
    pub at: i64,
    pub duration_ms: u64,
    pub total: u64,
    pub free: u64,
    pub files: u64,
    /// Dossiers que Windows a refusé d'ouvrir.
    pub denied: u64,
    pub items: Vec<Item>,
    pub apps: Vec<App>,
    pub caches: Vec<Cache>,
    pub trend: Trend,
}

/// Analyse un disque. `None` si l'analyse a été annulée.
pub fn analyse(m: &Machine, progress: &Progress, history: Option<&mut History>) -> Option<Report> {
    let start = Instant::now();
    let drive = m.root.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
    let tree = Tree::scan(&m.root, &m.windows, progress);
    if progress.cancelled() {
        return None;
    }
    progress.step.store(1, Relaxed);
    let steam = m.steam.as_deref().map(apps::read_steam).unwrap_or_default();
    let mut apps = apps::collect(m, &steam);
    progress.step.store(2, Relaxed);
    let caches = caches::measure(m, &steam);
    if progress.cancelled() {
        return None;
    }
    progress.step.store(3, Relaxed);
    let known = names::Known::of(m, &steam);
    let items = accounting::account(&tree, m, &mut apps, &caches, &known);
    // Sans taille connue ni mesurée, une entrée n'aide pas à faire de la place.
    apps.retain(|a| a.bytes > 0);
    apps.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    // Un historique illisible ne doit pas faire perdre l'analyse.
    let trend = history.and_then(|h| h.record(&drive, m.now, m.free, &items).ok()).unwrap_or_default();
    Some(Report {
        drive,
        at: m.now,
        duration_ms: start.elapsed().as_millis() as u64,
        total: m.total,
        free: m.free,
        files: progress.files.load(Relaxed),
        denied: progress.denied.load(Relaxed),
        items,
        apps,
        caches,
        trend,
    })
}

/// Met à jour un rapport après un nettoyage, sans relire tout le disque.
pub fn after_cleaning(report: &mut serde_json::Value, caches: &[Cache], free: u64) -> Option<()> {
    let bytes = |i: &serde_json::Value| i["bytes"].as_u64().unwrap_or(0);
    let used = report["total"].as_u64()?.saturating_sub(free);
    let items = report["items"].as_array_mut()?;
    items.retain(|i| !i["id"].as_str().is_some_and(|id| id.starts_with("cache:")));
    for c in caches.iter().filter(|c| c.removable > 0) {
        items.push(serde_json::to_value(accounting::cache_item(c)).ok()?);
    }
    // Comme dans l'analyse, l'illisible est ce qui reste : la somme reste juste. Avant la
    // 0.5.0, il était compté avec « windows ».
    let rest = |i: &serde_json::Value| i["id"] == "protege" || i["id"] == "windows";
    let others: u64 = items.iter().filter(|i| !rest(i)).map(bytes).sum();
    if let Some(rest) = items.iter_mut().find(|i| rest(i)) {
        rest["bytes"] = used.saturating_sub(others).into();
    }
    items.sort_by_key(|i| std::cmp::Reverse(bytes(i)));
    report["free"] = free.into();
    report["caches"] = serde_json::to_value(caches).ok()?;
    Some(())
}

/// Retire de chaque bloc de Windows ce qu'un nettoyage vient d'enlever : (bloc, octets).
/// À faire suivre de [`after_cleaning`], qui remet la somme en accord avec le disque.
pub fn after_windows(report: &mut serde_json::Value, gone: &[(&str, u64)]) -> Option<()> {
    let items = report["items"].as_array_mut()?;
    for (id, bytes) in gone {
        if let Some(i) = items.iter_mut().find(|i| i["id"] == *id) {
            i["bytes"] = i["bytes"].as_u64()?.saturating_sub(*bytes).into();
        }
    }
    items.retain(|i| i["bytes"] != 0 || i["id"] == "protege");
    Some(())
}

/// Met à jour un rapport après une désinstallation : l'application `id` disparaît, et les
/// blocs liés aux dossiers `touched` sont mesurés de nouveau.
pub fn after_uninstall(report: &mut serde_json::Value, id: Option<&str>, touched: &[std::path::PathBuf]) -> Option<()> {
    if let Some(id) = id {
        report["apps"].as_array_mut()?.retain(|a| a["id"] != id);
    }
    let touched: Vec<String> = touched.iter().map(|p| key::path_key(p)).collect();
    let items = report["items"].as_array_mut()?;
    let place = |i: &serde_json::Value| i["location"].as_str().map(str::to_string);
    // Seulement les blocs qui ont un dossier à eux seuls.
    let own = |i: &serde_json::Value| i["id"].as_str().is_some_and(|id| id.starts_with("app:") || id.starts_with("sous:"));
    let places: Vec<Option<(String, String)>> = items.iter().map(|i| place(i).filter(|_| own(i)).map(|p| (key::key(&p), p))).collect();
    // Du plus profond au plus haut : un dossier retire ce que comptent ceux qu'il contient.
    let mut order: Vec<usize> = (0..items.len()).filter(|i| places[*i].is_some()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(places[*i].as_ref().map_or(0, |p| p.0.len())));
    for i in order {
        let Some((k, path)) = &places[i] else { continue };
        if !touched.iter().any(|t| key::inside_or_same(t, k) || key::inside(k, t)) {
            continue;
        }
        let inner: u64 = (0..items.len()).filter(|j| places[*j].as_ref().is_some_and(|p| key::inside(&p.0, k))).map(|j| items[j]["bytes"].as_u64().unwrap_or(0)).sum();
        items[i]["bytes"] = caches::folder_size(std::path::Path::new(path)).saturating_sub(inner).into();
    }
    items.retain(|i| i["bytes"].as_u64() != Some(0));
    Some(())
}
