//! Pont entre l'interface et le moteur. Seule la commande `clean` supprime des fichiers.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use goaway_clean::{Outcome, Request};
use goaway_core::apps::{Steam, read_steam};
use goaway_core::history::History;
use goaway_core::machine::Machine;
use goaway_core::scan::Progress;
use goaway_core::{Report, win};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct Session {
    running: Mutex<Option<Arc<Progress>>>,
    /// Dernier rapport, tel qu'envoyé à l'interface.
    report: Mutex<Option<Value>>,
}

/// Une analyse qui a planté ne doit pas bloquer les suivantes.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Serialize)]
struct Drive {
    path: String,
    total: u64,
    free: u64,
}

#[derive(Clone, Serialize)]
struct Step {
    files: u64,
    bytes: u64,
}

fn data_dir(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_local_data_dir().ok()?;
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

#[tauri::command(async)]
fn drives() -> Vec<Drive> {
    win::drives()
        .into_iter()
        // Un lecteur de cartes vide n'a pas de taille : on l'ignore.
        .filter_map(|p| win::space(&p).ok().map(|(total, free)| Drive { path: p.to_string_lossy().into_owned(), total, free }))
        .collect()
}

#[tauri::command(async)]
fn last_report(app: AppHandle, session: State<'_, Session>) -> Option<Value> {
    let mut saved = lock(&session.report);
    if saved.is_none() {
        let text = fs::read_to_string(data_dir(&app)?.join("rapport.json")).ok()?;
        *saved = serde_json::from_str(&text).ok();
    }
    saved.clone()
}

/// Travail en cours, analyse ou nettoyage : un seul à la fois. Rend la main à la fin,
/// même en cas d'échec.
struct Running<'a>(&'a Session, Arc<Progress>);

impl<'a> Running<'a> {
    fn start(app: &AppHandle, session: &'a Session) -> Result<Self, String> {
        let progress = Arc::new(Progress::default());
        {
            let mut running = lock(&session.running);
            if running.is_some() {
                return Err("GoAway est déjà en train de travailler.".into());
            }
            *running = Some(progress.clone());
        }
        let (handle, watched) = (app.clone(), progress.clone());
        std::thread::spawn(move || {
            while !watched.cancelled() {
                let _ = handle.emit("progress", Step { files: watched.files.load(Relaxed), bytes: watched.bytes.load(Relaxed) });
                std::thread::sleep(Duration::from_millis(120));
            }
        });
        Ok(Running(session, progress))
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        // Arrête aussi l'envoi de l'avancement.
        self.1.cancel.store(true, Relaxed);
        *lock(&self.0.running) = None;
    }
}

#[tauri::command(async)]
fn analyse(app: AppHandle, session: State<'_, Session>, drive: String) -> Result<Option<Value>, String> {
    // Seulement un disque de ce PC, jamais un chemin quelconque.
    let root = win::drives().into_iter().find(|d| d.to_string_lossy() == drive).ok_or("Ce disque n’est plus accessible.")?;
    let work = Running::start(&app, &session)?;
    let machine = Machine::read(&root).map_err(|e| format!("Impossible de lire ce disque : {e}"))?;
    let dir = data_dir(&app);
    let mut history = dir.as_ref().and_then(|d| History::open(&d.join("historique.db")).ok());
    let Some(report) = goaway_core::analyse(&machine, &work.1, history.as_mut()) else { return Ok(None) };
    let value = to_value(&report)?;
    if let Some(d) = dir {
        save(&d, &value);
    }
    *lock(&session.report) = Some(value.clone());
    Ok(Some(value))
}

fn to_value(report: &Report) -> Result<Value, String> {
    serde_json::to_value(report).map_err(|e| format!("Rapport illisible : {e}"))
}

/// Écrit à côté puis renomme : une coupure ne laisse pas un rapport à moitié écrit.
fn save(dir: &Path, value: &Value) {
    let (temp, file) = (dir.join("rapport.json.tmp"), dir.join("rapport.json"));
    if fs::write(&temp, value.to_string()).is_ok() {
        let _ = fs::rename(temp, file);
    }
}

/// Le PC tel qu'il est maintenant, pour le disque du dernier rapport.
fn current_machine(session: &Session) -> Result<(Machine, Steam), String> {
    let drive = lock(&session.report).as_ref().and_then(|r| r["drive"].as_str().map(|d| format!("{d}\\"))).ok_or("Analysez d’abord le disque.")?;
    let root = win::drives().into_iter().find(|d| d.to_string_lossy() == drive).ok_or("Ce disque n’est plus accessible.")?;
    let machine = Machine::read(&root).map_err(|e| format!("Impossible de lire ce disque : {e}"))?;
    let steam = machine.steam.as_deref().map(read_steam).unwrap_or_default();
    Ok((machine, steam))
}

/// Mesure de nouveau les caches et met à jour le rapport.
fn refresh(app: &AppHandle, session: &Session, machine: &Machine, steam: &Steam) -> Result<Value, String> {
    let caches = goaway_core::caches::measure(machine, steam);
    let (_, free) = win::space(&machine.root).map_err(|e| format!("Impossible de lire ce disque : {e}"))?;
    let mut saved = lock(&session.report);
    let report = saved.as_mut().ok_or("Analysez d’abord le disque.")?;
    goaway_core::after_cleaning(report, &caches, free).ok_or("Rapport illisible. Relancez l’analyse.")?;
    if let Some(d) = data_dir(app) {
        save(&d, report);
    }
    Ok(report.clone())
}

#[derive(Serialize)]
struct Prepared {
    report: Value,
    /// Programmes à fermer pour que leur cache parte aussi.
    open: Vec<String>,
}

/// À appeler juste avant de demander confirmation : le rapport peut dater de plusieurs
/// jours, et la personne doit valider des tailles exactes.
#[tauri::command(async)]
fn prepare(app: AppHandle, session: State<'_, Session>, caches: Vec<String>) -> Result<Prepared, String> {
    let _work = Running::start(&app, &session)?;
    let (machine, steam) = current_machine(&session)?;
    let open = goaway_clean::open_apps(&machine, &steam, &Request { caches: &caches, keep: &[] });
    Ok(Prepared { report: refresh(&app, &session, &machine, &steam)?, open })
}

#[derive(Serialize)]
struct Cleaned {
    report: Value,
    outcome: Outcome,
}

/// Supprime définitivement les caches choisis. L'interface donne des noms de caches,
/// jamais de chemin : voir `goaway-clean`.
#[tauri::command(async)]
fn clean(app: AppHandle, session: State<'_, Session>, caches: Vec<String>, keep: Vec<String>) -> Result<Cleaned, String> {
    let work = Running::start(&app, &session)?;
    let (machine, steam) = current_machine(&session)?;
    let outcome = goaway_clean::clean(&machine, &steam, &Request { caches: &caches, keep: &keep }, &work.1);
    Ok(Cleaned { report: refresh(&app, &session, &machine, &steam)?, outcome })
}

#[tauri::command(async)]
fn cancel(session: State<'_, Session>) {
    if let Some(p) = lock(&session.running).as_ref() {
        p.cancel.store(true, Relaxed);
    }
}

/// Ouvre l'Explorateur sur un dossier du dernier rapport.
///
/// L'interface donne un identifiant, pas un chemin : elle ne peut donc pas faire
/// ouvrir autre chose que ce que l'analyse a trouvé.
#[tauri::command(async)]
fn reveal(session: State<'_, Session>, kind: String, id: String) -> Result<(), String> {
    let list = match kind.as_str() {
        "app" => "apps",
        "cache" => "caches",
        "item" => "items",
        _ => return Err("Demande inconnue.".into()),
    };
    let path = lock(&session.report)
        .as_ref()
        .and_then(|r| r.get(list)?.as_array()?.iter().find(|x| x["id"] == id.as_str())?.get("location")?.as_str().map(PathBuf::from))
        .ok_or("Cet élément n’a pas d’emplacement connu.")?;
    if !path.is_dir() {
        return Err("Ce dossier n’existe plus. Relancez l’analyse.".into());
    }
    // L'Explorateur ne comprend que les « \ ».
    Command::new("explorer.exe").arg(path.to_string_lossy().replace('/', r"\")).spawn().map(drop).map_err(|e| format!("Impossible d’ouvrir l’Explorateur : {e}"))
}

/// Sur un petit écran, la fenêtre prévue dépasserait : on prend tout l'écran.
fn fit(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else { return Ok(()) };
    if let Some(monitor) = window.current_monitor()? {
        let (room, size) = (monitor.work_area().size, window.outer_size()?);
        if size.width > room.width || size.height > room.height {
            window.maximize()?;
        }
    }
    Ok(())
}

/// Donne à la barre des tâches l'icône de l'exécutable. Tauri ne fournit que la petite,
/// celle de la barre de titre, que GoAway n'affiche pas.
fn taskbar_icon(app: &AppHandle) -> tauri::Result<()> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, ICON_BIG, IDI_APPLICATION, IMAGE_ICON, LR_SHARED, LoadImageW, SM_CXICON, SM_CYICON, SendMessageW, WM_SETICON,
    };

    let Some(window) = app.get_webview_window("main") else { return Ok(()) };
    let hwnd = window.hwnd()?.0;
    // SAFETY: la fenêtre existe, et une icône partagée n'a pas à être libérée.
    // Tauri range l'icône de l'appli dans l'exécutable sous le numéro de IDI_APPLICATION.
    unsafe {
        let icon = LoadImageW(GetModuleHandleW(std::ptr::null()), IDI_APPLICATION, IMAGE_ICON, GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON), LR_SHARED);
        if !icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
        }
    }
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            taskbar_icon(app.handle())?;
            Ok(fit(app.handle())?)
        })
        .manage(Session::default())
        .invoke_handler(tauri::generate_handler![drives, last_report, analyse, cancel, reveal, prepare, clean])
        .run(tauri::generate_context!())
        .expect("démarrage de GoAway");
}
