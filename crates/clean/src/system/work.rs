//! Les tâches elles-mêmes, faites par le GoAway administrateur.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use goaway_core::caches::{UPDATE_DAYS, aged, folder_size};
use goaway_core::list::{Kind, list};
use goaway_core::scan::Progress;

use super::{DRIVER_CLASSES, Done, Driver, Found, Line, Task, drivers, old_drivers, read_components, read_percent, read_restore, tools};
use crate::{Left, Sweep, remove};

const DAY: i64 = 86_400;
/// En dessous, une ligne n'aide pas à faire de la place.
const WORTH: u64 = 5 * 1024 * 1024;

/// Appelée à chaque étape, avec l'avancement quand Windows le donne.
pub type Step<'a> = &'a mut dyn FnMut(Task, Option<f32>);

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn free() -> u64 {
    let windows = tools::windows();
    goaway_core::win::space(windows.ancestors().last().unwrap_or(&windows)).map_or(0, |(_, free)| free)
}

/// Cherche ce qui peut partir, sans rien modifier.
pub fn look(step: Step) -> Vec<Found> {
    Task::ALL.into_iter().filter_map(|t| look_for(t, step)).filter(|f| f.bytes.is_none_or(|b| b >= WORTH)).collect()
}

fn look_for(task: Task, step: Step) -> Option<Found> {
    step(task, None);
    let found = |bytes, count, lines| Some(Found { task, bytes: Some(bytes), exact: true, count, lines });
    match task {
        Task::Crashes => {
            let files = crashes();
            let lines =
                files.iter().map(|(p, bytes, at)| Line { label: p.file_name().unwrap_or_default().to_string_lossy().into_owned(), bytes: Some(*bytes), at: Some(*at) }).collect();
            found(files.iter().map(|f| f.1).sum(), files.len(), lines)
        }
        Task::Updates => found(aged(&downloads(), now() - UPDATE_DAYS * DAY).old, 1, vec![]),
        Task::Sharing => found(folder_size(&sharing()), 1, vec![]),
        Task::Drivers => {
            let all: Vec<Driver> = drivers::all().into_iter().map(|d| d.0).collect();
            let old = old_drivers(&all);
            found(old.iter().map(|d| d.bytes).sum(), old.len(), old.iter().map(|d| line(d)).collect())
        }
        Task::Restore => {
            let (points, bytes) = read_restore(&tools::restore());
            let (_, old) = points.split_last()?;
            let lines = old.iter().rev().map(|p| Line { label: p.name.clone(), bytes: None, at: p.at }).collect();
            // Windows ne dit pas ce que prend chaque point.
            if old.is_empty() { None } else { Some(Found { task, bytes: Some(bytes), exact: false, count: old.len(), lines }) }
        }
        Task::Components => {
            let (_, text) = dism("/AnalyzeComponentStore", task, step).ok()?;
            Some(Found { task, bytes: None, exact: false, count: read_components(&text, now())?, lines: vec![] })
        }
    }
}

fn line(d: &Driver) -> Line {
    const NAMES: [&str; 9] = ["affichage", "son", "réseau", "clavier", "souris", "écran", "périphérique d’entrée", "Bluetooth", "caméra"];
    let kind = DRIVER_CLASSES.iter().position(|c| c.eq_ignore_ascii_case(&d.class)).map_or("pilote", |i| NAMES[i]);
    let [a, b, c, e] = d.version;
    Line { label: format!("{}, {kind}, version {a}.{b}.{c}.{e} du {:02}/{:02}/{}", d.provider, d.date.2, d.date.1, d.date.0), bytes: Some(d.bytes), at: None }
}

/// Fait les tâches demandées, l'une après l'autre. Tout est cherché de nouveau : ce qui a
/// changé depuis la confirmation n'est pas supprimé par erreur.
pub fn clean(tasks: &[Task], step: Step) -> Vec<Done> {
    Task::ALL
        .into_iter()
        .filter(|t| tasks.contains(t))
        .map(|task| {
            step(task, None);
            let before = free();
            let (bytes, error) = match task {
                Task::Crashes => remove_crashes(),
                Task::Updates => remove_updates(),
                Task::Drivers => remove_drivers(task, step),
                Task::Sharing => {
                    let size = folder_size(&sharing());
                    let done = tools::empty_sharing();
                    (Some(size.saturating_sub(folder_size(&sharing()))), (!done).then(|| "Windows n’a pas pu vider cette réserve.".to_string()))
                }
                Task::Restore => remove_restore_points(task, step),
                Task::Components => (None, remove_components(task, step)),
            };
            // L'outil des composants ne dit pas ce qu'il a enlevé : la place libre le dit.
            Done { task, bytes: bytes.unwrap_or_else(|| free().saturating_sub(before)), error }
        })
        .collect()
}

type Result = (Option<u64>, Option<String>);

/// Copies de la mémoire de plus d'un jour : fichier, taille, date.
fn crashes() -> Vec<(PathBuf, u64, i64)> {
    fn find(dir: &Path, deep: bool, out: &mut Vec<(PathBuf, u64, i64)>) {
        for e in list(dir).unwrap_or_default() {
            let path = dir.join(&e.name);
            match (e.kind, e.newest) {
                (Kind::Dir, _) if deep => find(&path, true, out),
                (Kind::File, Some(at)) if at <= now() - DAY && path.extension().is_some_and(|x| x.eq_ignore_ascii_case("dmp")) => out.push((path, e.size, at)),
                _ => {}
            }
        }
    }
    let (windows, mut out) = (tools::windows(), Vec::new());
    find(&windows, false, &mut out);
    find(&windows.join("Minidump"), false, &mut out);
    find(&windows.join("LiveKernelReports"), true, &mut out);
    out.sort_by_key(|f| std::cmp::Reverse(f.1));
    out
}

fn remove_crashes() -> Result {
    let files = crashes();
    let gone: Vec<u64> = files.iter().filter(|(p, ..)| remove::file(p, now() - DAY).is_ok()).map(|f| f.1).collect();
    (Some(gone.iter().sum()), left(files.len() - gone.len(), "fichier est resté", "fichiers sont restés"))
}

fn left(n: usize, one: &str, many: &str) -> Option<String> {
    (n > 0).then(|| format!("{n} {} : Windows s’en sert encore.", if n > 1 { many } else { one }))
}

fn downloads() -> PathBuf {
    tools::windows().join("SoftwareDistribution").join("Download")
}

fn remove_updates() -> Result {
    let (progress, left) = (Progress::default(), Left::default());
    Sweep { limit: now() - UPDATE_DAYS * DAY, progress: &progress, left: &left }.empty(&downloads(), &|_| false);
    (Some(progress.bytes.into_inner()), self::left(left.files.into_inner() as usize, "fichier est resté", "fichiers sont restés"))
}

fn sharing() -> PathBuf {
    tools::windows().join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache")
}

fn remove_drivers(task: Task, step: Step) -> Result {
    let all = drivers::all();
    let list: Vec<Driver> = all.iter().map(|d| d.0.clone()).collect();
    let old = old_drivers(&list);
    let mut bytes = 0;
    let mut kept = 0;
    for (i, d) in old.iter().enumerate() {
        step(task, Some(i as f32 * 100.0 / old.len() as f32));
        // Sans « /force » ni « /uninstall » : Windows refuse si un appareil s'en sert.
        let _ = tools::run(tools::command("pnputil.exe").args(["/delete-driver", &d.inf]), |_| {});
        let dir = all.iter().find(|(x, _)| x.inf == d.inf).map(|(_, dir)| dir);
        if dir.is_some_and(|d| !d.exists()) {
            bytes += d.bytes;
        } else {
            kept += 1;
        }
    }
    (Some(bytes), left(kept, "pilote est resté", "pilotes sont restés"))
}

fn remove_restore_points(task: Task, step: Step) -> Result {
    let (points, before) = read_restore(&tools::restore());
    let old = points.split_last().map(|(_, old)| old).unwrap_or_default();
    let mut kept = 0;
    for (i, p) in old.iter().enumerate() {
        step(task, Some(i as f32 * 100.0 / old.len() as f32));
        kept += usize::from(!tools::remove_restore_point(p.number));
    }
    let (_, after) = read_restore(&tools::restore());
    (Some(before.saturating_sub(after)), (kept > 0).then(|| format!("{kept} points de restauration n’ont pas pu être supprimés.")))
}

fn dism(what: &str, task: Task, step: Step) -> io::Result<(i32, String)> {
    tools::run(tools::command("Dism.exe").args(["/English", "/Online", "/Cleanup-Image", what]), |text| step(task, read_percent(text)))
}

/// Sans « /ResetBase » : les mises à jour en place peuvent toujours être désinstallées.
fn remove_components(task: Task, step: Step) -> Option<String> {
    const RESTART_NEEDED: i32 = 3010;
    /// Une mise à jour attend un redémarrage.
    const PENDING: u32 = 0x800F_0806;
    match dism("/StartComponentCleanup", task, step) {
        Ok((0 | RESTART_NEEDED, _)) => None,
        Ok((code, _)) if code as u32 == PENDING => Some("Une mise à jour attend un redémarrage. Redémarrez, puis recommencez.".into()),
        Ok((code, _)) => Some(format!("Windows a refusé (erreur 0x{:08X}).", code as u32)),
        Err(_) => Some("L’outil de Windows ne s’ouvre pas.".into()),
    }
}
