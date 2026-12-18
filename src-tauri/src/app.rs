//! Pont entre l'interface et le moteur. Seule la commande `clean` supprime des fichiers.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use goaway_clean::admin::Admin;
use goaway_clean::launch::Process;
use goaway_clean::system::{Ask, Done, Found, Reply, Task};
use goaway_clean::uninstall::{self as removal, Binned, Leftover};
use goaway_clean::{Outcome, Request};
use goaway_core::apps::{App, Steam, collect, read_steam};
use goaway_core::history::History;
use goaway_core::inside::{self, Contents};
use goaway_core::key::key;
use goaway_core::machine::Machine;
use goaway_core::scan::Progress;
use goaway_core::{Report, win};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Session {
    running: Mutex<Option<Arc<Progress>>>,
    /// Dernier rapport, tel qu'envoyé à l'interface.
    report: Mutex<Option<Value>>,
    /// Désinstallation en cours.
    removal: Mutex<Option<Removal>>,
    /// GoAway administrateur, ouvert entre la recherche dans Windows et son nettoyage.
    admin: Mutex<Option<Admin>>,
}

impl Session {
    /// Analyse, nettoyage ou désinstallation en cours.
    pub fn busy(&self) -> bool {
        lock(&self.running).is_some() || lock(&self.removal).is_some()
    }
}

struct Removal {
    app: App,
    process: Option<Process>,
    free_before: u64,
    leftovers: Vec<Leftover>,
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

fn window(app: &AppHandle) -> isize {
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize)
}

/// Ouvre le programme de désinstallation. La commande est relue dans Windows à cet
/// instant : elle ne vient ni de l'interface, ni du rapport enregistré.
#[tauri::command(async)]
fn uninstall(app: AppHandle, session: State<'_, Session>, id: String) -> Result<(), String> {
    let (machine, steam) = current_machine(&session)?;
    let found = collect(&machine, &steam).into_iter().find(|a| a.id == id).ok_or("Cette application n’est plus installée. Relancez l’analyse.")?;
    let what = removal::launch(&found, removal::exists).ok_or("Cette application n’a pas de programme de désinstallation.")?;
    let process = goaway_clean::launch::open(&what, window(&app))?;
    *lock(&session.removal) = Some(Removal { app: found, process, free_before: machine.free, leftovers: vec![] });
    Ok(())
}

#[derive(Serialize)]
struct RemovalState {
    /// Windows, Steam ou Epic Games la comptent encore parmi les applications installées.
    installed: bool,
    /// Le programme de désinstallation est encore ouvert.
    running: bool,
}

#[tauri::command(async)]
fn uninstall_state(session: State<'_, Session>) -> Result<RemovalState, String> {
    let (machine, steam) = current_machine(&session)?;
    let removal = lock(&session.removal);
    let r = removal.as_ref().ok_or("Aucune désinstallation en cours.")?;
    Ok(RemovalState { installed: collect(&machine, &steam).iter().any(|a| a.id == r.app.id), running: r.process.as_ref().is_some_and(Process::running) })
}

/// Cherche ce que l'application a laissé, une fois qu'elle est bien désinstallée.
#[tauri::command(async)]
fn find_leftovers(session: State<'_, Session>) -> Result<Vec<Leftover>, String> {
    let (machine, steam) = current_machine(&session)?;
    let others = collect(&machine, &steam);
    let gone = lock(&session.removal).as_ref().map(|r| r.app.clone()).ok_or("Aucune désinstallation en cours.")?;
    if others.iter().any(|a| a.id == gone.id) {
        return Err("Cette application est encore installée.".into());
    }
    let found = removal::leftovers(&machine, &steam, &gone);
    if let Some(r) = lock(&session.removal).as_mut() {
        r.leftovers = found.clone();
    }
    Ok(found)
}

#[derive(Serialize)]
struct Removed {
    report: Value,
    /// Place gagnée sur le disque depuis le début.
    freed: u64,
    binned: Binned,
}

/// Jette les restes choisis et met le rapport à jour.
fn finish(app: &AppHandle, session: &Session, gone: Option<&App>, chosen: &[Leftover], free_before: u64) -> Result<Removed, String> {
    let _work = Running::start(app, session)?;
    let (machine, steam) = current_machine(session)?;
    let backup = data_dir(app).ok_or("Dossier de GoAway introuvable.")?.join("registre").join(machine.now.to_string());
    let (protected, own): (Vec<Leftover>, Vec<Leftover>) = chosen.iter().cloned().partition(|l| l.admin);
    let mut binned = removal::discard(&machine, &own, &backup, window(app));
    if let (Some(gone), false) = (gone, protected.is_empty()) {
        goaway_clean::admin::discard(gone, &protected, &backup, window(app), &mut binned);
    }
    let touched: Vec<PathBuf> = chosen
        .iter()
        .filter_map(|l| if let removal::Target::Path(p) = &l.target { Some(p.clone()) } else { None })
        .chain(gone.and_then(|a| a.location.as_ref()).map(PathBuf::from))
        .collect();
    if let Some(report) = lock(&session.report).as_mut() {
        goaway_core::after_uninstall(report, gone.map(|a| a.id.as_str()), &touched);
    }
    let report = refresh(app, session, &machine, &steam)?;
    let freed = report["free"].as_u64().unwrap_or(0).saturating_sub(free_before);
    Ok(Removed { report, freed, binned })
}

/// Termine une désinstallation. L'interface donne des numéros de la liste montrée.
#[tauri::command(async)]
fn finish_uninstall(app: AppHandle, session: State<'_, Session>, ids: Vec<usize>) -> Result<Removed, String> {
    let r = lock(&session.removal).take().ok_or("Aucune désinstallation en cours.")?;
    let chosen: Vec<Leftover> = r.leftovers.into_iter().filter(|l| ids.contains(&l.id)).collect();
    finish(&app, &session, Some(&r.app), &chosen, r.free_before)
}

#[tauri::command(async)]
fn forget_uninstall(session: State<'_, Session>) {
    *lock(&session.removal) = None;
}

/// Vide la corbeille du disque analysé, en entier et définitivement.
#[tauri::command(async)]
fn empty_bin(app: AppHandle, session: State<'_, Session>) -> Result<Removed, String> {
    let _work = Running::start(&app, &session)?;
    let (machine, steam) = current_machine(&session)?;
    if !goaway_clean::bin::empty(&machine.root, window(&app)) {
        return Err("Windows n’a pas pu vider la corbeille.".into());
    }
    let report = refresh(&app, &session, &machine, &steam)?;
    let freed = report["free"].as_u64().unwrap_or(0).saturating_sub(machine.free);
    Ok(Removed { report, freed, binned: Binned::default() })
}

#[derive(Clone, Serialize)]
struct WindowsStep {
    task: Task,
    percent: Option<f32>,
}

/// Pose une question au GoAway administrateur. Le lance s'il ne tourne pas : Windows
/// demande alors l'autorisation à la personne.
fn ask_admin(app: &AppHandle, session: &Session, what: &Ask) -> Result<Reply, String> {
    let running = lock(&session.admin).take();
    let mut admin = match running {
        Some(a) => a,
        None => Admin::start(window(app))?,
    };
    let reply = admin.ask(what, |early| {
        if let Reply::Step { task, percent } = early {
            let _ = app.emit("windows", WindowsStep { task, percent });
        }
    })?;
    // Après un nettoyage, il n'a plus rien à faire : il s'arrête et rend ses droits.
    if *what == Ask::Look {
        *lock(&session.admin) = Some(admin);
    }
    Ok(reply)
}

const UNEXPECTED: &str = "Réponse inattendue. Relancez la recherche.";

/// Cherche ce qui peut partir de Windows, sans rien modifier.
#[tauri::command(async)]
fn look_windows(app: AppHandle, session: State<'_, Session>) -> Result<Vec<Found>, String> {
    let _work = Running::start(&app, &session)?;
    match ask_admin(&app, &session, &Ask::Look)? {
        Reply::Found(found) => Ok(found),
        _ => Err(UNEXPECTED.into()),
    }
}

#[derive(Serialize)]
struct WindowsCleaned {
    report: Value,
    done: Vec<Done>,
}

/// Nettoie Windows. L'interface donne des noms de tâches, jamais de chemin.
#[tauri::command(async)]
fn clean_windows(app: AppHandle, session: State<'_, Session>, tasks: Vec<Task>) -> Result<WindowsCleaned, String> {
    let _work = Running::start(&app, &session)?;
    let Reply::Done(done) = ask_admin(&app, &session, &Ask::Clean(tasks))? else { return Err(UNEXPECTED.into()) };
    let (machine, steam) = current_machine(&session)?;
    if let Some(report) = lock(&session.report).as_mut() {
        let gone: Vec<(&str, u64)> = done.iter().map(|d| (d.task.item(), d.bytes)).collect();
        goaway_core::after_windows(report, &gone);
    }
    Ok(WindowsCleaned { report: refresh(&app, &session, &machine, &steam)?, done })
}

/// Met à la corbeille un dossier du rapport qui n'appartient à aucune application.
#[tauri::command(async)]
fn discard_folder(app: AppHandle, session: State<'_, Session>, id: String) -> Result<Removed, String> {
    let path = location(&session, "items", &id).ok_or("Cet élément n’a pas d’emplacement connu.")?;
    let (machine, steam) = current_machine(&session)?;
    if !removal::orphan(&machine, &steam, &path) {
        return Err("Ce dossier sert peut-être encore à un programme. GoAway n’y touche pas.".into());
    }
    let bytes = goaway_core::caches::folder_size(&path);
    let one = Leftover { id: 0, path: path.to_string_lossy().into_owned(), bytes, sure: false, admin: false, why: "", target: removal::Target::Path(path) };
    finish(&app, &session, None, &[one], machine.free)
}

fn location(session: &Session, list: &str, id: &str) -> Option<PathBuf> {
    lock(&session.report).as_ref()?.get(list)?.as_array()?.iter().find(|x| x["id"] == id)?.get("location")?.as_str().map(PathBuf::from)
}

#[tauri::command(async)]
fn cancel(session: State<'_, Session>) {
    if let Some(p) = lock(&session.running).as_ref() {
        p.cancel.store(true, Relaxed);
    }
}

/// Ce que contient un bloc de la carte. `trail` : les sous-dossiers où l'on est entré.
#[tauri::command(async)]
fn contents(session: State<'_, Session>, kind: String, id: String, trail: Vec<String>) -> Result<Contents, String> {
    let list = if kind == "app" { "apps" } else { "items" };
    let base = location(&session, list, &id).ok_or("Cet élément n’a pas d’emplacement connu.")?;
    let own = if kind == "app" { format!("app:{id}") } else { id };
    // Les dossiers qui ont leur propre bloc sont déjà comptés ailleurs sur la carte.
    let counted: Vec<(String, u64)> = lock(&session.report)
        .as_ref()
        .and_then(|r| r["items"].as_array())
        .into_iter()
        .flatten()
        .filter(|i| i["id"] != own.as_str() && !i["id"].as_str().is_some_and(|id| id.starts_with("cache:")))
        .filter_map(|i| Some((key(i["location"].as_str()?), i["bytes"].as_u64()?)))
        .collect();
    let dir = inside::descend(&base, &trail).ok_or("Ce dossier n’existe plus. Relancez l’analyse.")?;
    inside::contents(&dir, &counted).map_err(|_| "Windows ne laisse pas lire ce dossier.".into())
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
    let path = location(&session, list, &id).ok_or("Cet élément n’a pas d’emplacement connu.")?;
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
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            taskbar_icon(app.handle())?;
            Ok(fit(app.handle())?)
        })
        .manage(Session::default())
        .invoke_handler(tauri::generate_handler![
            drives,
            last_report,
            analyse,
            cancel,
            reveal,
            contents,
            prepare,
            clean,
            uninstall,
            uninstall_state,
            find_leftovers,
            finish_uninstall,
            forget_uninstall,
            discard_folder,
            empty_bin,
            look_windows,
            clean_windows,
            crate::update::check_update,
            crate::update::install_update
        ])
        .run(tauri::generate_context!())
        .expect("démarrage de GoAway");
}
