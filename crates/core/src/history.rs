//! Historique des analyses, pour répondre à « qu'est-ce qui a grossi ? ».

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::accounting::{Category, Item};
use crate::key::inside;

/// En dessous, une variation n'explique pas un disque plein.
const MIN_GROWTH: i64 = 100 * 1024 * 1024;
const DAY: i64 = 86_400;
/// Les analyses plus anciennes ne servent plus : le fichier reste petit.
const KEEP_DAYS: i64 = 400;
/// À augmenter quand la répartition du disque change de découpage.
const LAYOUT: i64 = 4;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub at: i64,
    pub free: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: String,
    pub label: String,
    pub category: Category,
    pub delta: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trend {
    pub points: Vec<Point>,
    /// Date de l'analyse de comparaison. Absente à la première analyse.
    pub since: Option<i64>,
    pub free_delta: i64,
    /// Faux si l'on sait combien de place a disparu, mais pas où : l'analyse de comparaison
    /// découpait le disque autrement.
    pub detailed: bool,
    pub changes: Vec<Change>,
}

pub struct History {
    db: Connection,
}

impl History {
    pub fn open(path: &Path) -> rusqlite::Result<History> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<History> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> rusqlite::Result<History> {
        let layout: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        db.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS scans (id INTEGER PRIMARY KEY, drive TEXT NOT NULL, at INTEGER NOT NULL, free INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS items (
                 scan INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
                 item TEXT NOT NULL, bytes INTEGER NOT NULL, PRIMARY KEY (scan, item)) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS scans_by_date ON scans (drive, at);",
        )?;
        // Un dossier qui vient de recevoir son propre nom aurait l'air d'avoir grossi d'un
        // coup : quand le découpage change, on ne garde que la place libre.
        if layout != LAYOUT {
            db.execute("DELETE FROM items", [])?;
            db.pragma_update(None, "user_version", LAYOUT)?;
        }
        Ok(History { db })
    }

    /// Compare avec le passé, puis enregistre l'analyse.
    pub fn record(&mut self, drive: &str, at: i64, free: u64, items: &[Item]) -> rusqlite::Result<Trend> {
        // Une analyse détaillée si possible, d'il y a une semaine, sinon la plus ancienne d'au
        // moins une heure.
        let base: Option<(i64, i64, i64)> = self
            .db
            .query_row(
                "SELECT id, at, free FROM scans WHERE drive = ?1 AND at <= ?3
                 ORDER BY EXISTS (SELECT 1 FROM items WHERE scan = scans.id) DESC, (at <= ?2) DESC, CASE WHEN at <= ?2 THEN -at ELSE at END LIMIT 1",
                params![drive, at - 6 * DAY, at - 3600],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map(Some)
            .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })?;

        let mut trend = Trend::default();
        if let Some((id, since, old_free)) = base {
            trend.since = Some(since);
            trend.free_delta = free as i64 - old_free;
            trend.detailed = self.db.query_row("SELECT EXISTS (SELECT 1 FROM items WHERE scan = ?1)", [id], |r| r.get(0))?;
            let mut q = self.db.prepare("SELECT item, bytes FROM items WHERE scan = ?1")?;
            let old: HashMap<String, i64> = q.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            for i in items.iter().filter(|_| trend.detailed) {
                let before = old.get(&i.id).copied();
                let delta = i.bytes as i64 - before.unwrap_or(0);
                // Un dossier qui a maintenant son propre bloc n'est pas apparu : la dernière
                // fois, il était compté avec le dossier qui le contient.
                let counted = || i.id.strip_prefix("sous:").is_some_and(|k| old.iter().any(|(o, b)| *b >= i.bytes as i64 && o.strip_prefix("sous:").is_some_and(|o| inside(k, o))));
                if delta >= MIN_GROWTH && (before.is_some() || !counted()) {
                    trend.changes.push(Change { id: i.id.clone(), label: i.label.clone(), category: i.category, delta });
                }
            }
            trend.changes.sort_by_key(|c| std::cmp::Reverse(c.delta));
        }

        let tx = self.db.transaction()?;
        tx.execute("INSERT INTO scans (drive, at, free) VALUES (?1, ?2, ?3)", params![drive, at, free as i64])?;
        let scan = tx.last_insert_rowid();
        for i in items {
            tx.execute("INSERT OR REPLACE INTO items (scan, item, bytes) VALUES (?1, ?2, ?3)", params![scan, i.id, i.bytes as i64])?;
        }
        tx.execute("DELETE FROM scans WHERE at < ?1", params![at - KEEP_DAYS * DAY])?;
        tx.commit()?;

        let mut q = self.db.prepare("SELECT at, free FROM scans WHERE drive = ?1 AND at >= ?2 ORDER BY at")?;
        trend.points = q.query_map(params![drive, at - 30 * DAY], |r| Ok(Point { at: r.get(0)?, free: r.get::<_, i64>(1)? as u64 }))?.collect::<Result<_, _>>()?;
        Ok(trend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GO: u64 = 1024 * 1024 * 1024;

    fn item(id: &str, go: u64) -> Item {
        Item { id: id.into(), label: id.into(), category: Category::Apps, bytes: go * GO, detail: None, location: None, app: None, orphan: false, group: None }
    }

    #[test]
    fn premiere_analyse_sans_comparaison() {
        let mut h = History::in_memory().unwrap();
        let t = h.record("C:", 1_000_000, 50 * GO, &[item("a", 1)]).unwrap();
        assert_eq!((t.since, t.changes.len(), t.points.len()), (None, 0, 1));
        // Relancer tout de suite ne compare pas à soi-même.
        assert_eq!(h.record("C:", 1_000_060, 50 * GO, &[]).unwrap().since, None);
    }

    #[test]
    fn compare_a_environ_une_semaine() {
        let mut h = History::in_memory().unwrap();
        let t0 = 100 * DAY;
        for (day, a) in [(0, 1), (5, 2), (12, 3), (13, 4)] {
            h.record("C:", t0 + day * DAY, (100 - day as u64) * GO, &[item("a", a), item("b", 5)]).unwrap();
        }
        // Le jour 14 se compare au jour 5 : le plus récent d'au moins 6 jours.
        let t = h.record("C:", t0 + 14 * DAY, 80 * GO, &[item("a", 9), item("b", 5), item("neuf", 3)]).unwrap();
        assert_eq!(t.since, Some(t0 + 5 * DAY));
        assert_eq!(t.free_delta, -15 * GO as i64);
        assert_eq!(t.changes.iter().map(|c| (c.id.as_str(), c.delta / GO as i64)).collect::<Vec<_>>(), vec![("a", 7), ("neuf", 3)]);
        // Sur un autre disque, aucune comparaison.
        assert_eq!(h.record("D:", t0 + 15 * DAY, GO, &[]).unwrap().since, None);
    }

    #[test]
    fn un_dossier_detaille_n_est_pas_apparu() {
        let mut h = History::in_memory().unwrap();
        h.record("C:", 10 * DAY, GO, &[item("sous:c:/modules", 6)]).unwrap();
        let t =
            h.record("C:", 11 * DAY, GO, &[item("sous:c:/modules", 1), item("sous:c:/modules/reverbe", 5), item("sous:c:/modules/neuf", 9), item("sous:c:/ailleurs", 2)]).unwrap();
        assert_eq!(t.changes.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), vec!["sous:c:/modules/neuf", "sous:c:/ailleurs"]);
    }

    #[test]
    fn debut_d_utilisation() {
        let mut h = History::in_memory().unwrap();
        h.record("C:", 10 * DAY, GO, &[]).unwrap();
        h.record("C:", 11 * DAY, GO, &[]).unwrap();
        assert_eq!(h.record("C:", 12 * DAY, GO, &[]).unwrap().since, Some(10 * DAY));
    }

    #[test]
    fn l_historique_survit_a_la_fermeture() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("h.db");
        let record = |day: i64, free: u64, a: u64| History::open(&f).unwrap().record("C:", day * DAY, free * GO, &[item("a", a)]).unwrap();
        record(10, 90, 1);
        let t = record(20, 80, 5);
        assert_eq!((t.points.len(), t.detailed, t.changes.len()), (2, true, 1));
        // Une version précédente découpait le disque autrement : on sait combien de place a
        // disparu, mais pas où.
        Connection::open(&f).unwrap().pragma_update(None, "user_version", 0).unwrap();
        let t = record(30, 70, 9);
        assert_eq!((t.since, t.free_delta, t.detailed, t.changes.len()), (Some(20 * DAY), -10 * GO as i64, false, 0));
        // Dès la suivante, le détail revient.
        let t = record(31, 60, 12);
        assert_eq!((t.since, t.detailed, t.changes[0].delta), (Some(30 * DAY), true, 3 * GO as i64));
    }
}
