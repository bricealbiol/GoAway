//! Moteur d'analyse de GoAway.
//!
//! **Lecture seule.** Ce crate mesure et explique, il ne supprime ni ne modifie
//! aucun fichier du disque analysé. Le code de suppression vivra ailleurs.

pub mod accounting;
pub mod apps;
pub mod caches;
pub mod history;
pub mod key;
pub mod launches;
pub mod list;
pub mod machine;
pub mod scan;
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
    let items = accounting::account(&tree, m, &mut apps, &caches);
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
