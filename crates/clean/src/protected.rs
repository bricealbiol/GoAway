//! Suppression des restes communs à tout le PC, par le GoAway administrateur.
//!
//! Il ne croit pas la fenêtre sur parole. Elle lui dit quelle application est partie et ce
//! que la personne a choisi ; il refait toute la recherche, et n'enlève que ce qu'il
//! retrouve lui-même.

use std::path::{Component, Path, PathBuf};

use goaway_core::apps::read_steam;
use goaway_core::key::{inside, path_key};
use goaway_core::machine::Machine;
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DELETE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Services::{CloseServiceHandle, DeleteService, OpenSCManagerW, OpenServiceW, SC_MANAGER_CONNECT};
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};

use crate::system::{Gone, tools};
use crate::uninstall::{Target, disposable, leftovers};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Ce compte n'a-t-il pas le droit de supprimer cet élément ?
pub fn refused(path: &Path) -> bool {
    let path = wide(&path.to_string_lossy().replace('/', "\\"));
    // SAFETY: le chemin se termine par zéro. On demande le droit de supprimer, sans s'en
    // servir : l'élément est refermé aussitôt.
    unsafe {
        let h = CreateFileW(
            path.as_ptr(),
            DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        windows_sys::Win32::Foundation::CloseHandle(h);
    }
    false
}

/// Enlève ce qui a été choisi et se retrouve dans une nouvelle recherche. Rend ce qui est
/// vraiment parti. `keep` reçoit une copie des tâches planifiées : nom, contenu.
pub fn remove(gone: &Gone, wanted: &[Target], keep: &mut dyn FnMut(String, String)) -> Vec<Target> {
    let windows = tools::windows();
    let Ok(m) = Machine::read(windows.ancestors().last().unwrap_or(&windows)) else { return vec![] };
    let steam = m.steam.as_deref().map(read_steam).unwrap_or_default();
    let profile = path_key(&m.profile);
    let found = leftovers(&m, &steam, &gone.app()).into_iter().map(|l| l.target);
    // Ce qui est dans le profil n'a pas besoin de nous.
    let ours = |t: &Target| match t {
        Target::Path(p) => !inside(&path_key(p), &profile),
        t => t.machine(),
    };
    found.filter(|t| ours(t) && wanted.contains(t)).filter(|t| remove_one(&m, t, keep)).collect()
}

fn remove_one(m: &Machine, target: &Target, keep: &mut dyn FnMut(String, String)) -> bool {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    match target {
        Target::Path(p) => disposable(m, p) && crate::bin::send(p, 0),
        Target::MachineKey(k) => k.split('\\').count() >= 2 && k.split('\\').all(|p| !p.is_empty()) && hklm.delete_subkey_all(k).is_ok(),
        Target::MachineValue(k, name) => hklm.open_subkey_with_flags(k, KEY_READ | KEY_SET_VALUE).and_then(|k| k.delete_value(name)).is_ok(),
        Target::Service(name) => remove_service(name),
        Target::Task(path) => remove_task(path, keep),
        Target::Firewall(programs) => programs.iter().filter(|p| !remove_rules(p)).count() == 0,
        Target::Key(_) | Target::Startup(_) => false,
    }
}

fn remove_service(name: &str) -> bool {
    // SAFETY: les noms se terminent par zéro, et chaque accès ouvert est refermé.
    unsafe {
        let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return false;
        }
        let service = OpenServiceW(manager, wide(name).as_ptr(), DELETE);
        let done = !service.is_null() && DeleteService(service) != 0;
        if !service.is_null() {
            CloseServiceHandle(service);
        }
        CloseServiceHandle(manager);
        done
    }
}

/// Fichier où Windows range une tâche : « \Studio\Mise à jour ».
fn task_file(path: &str) -> Option<PathBuf> {
    let relative = Path::new(path.trim_start_matches('\\'));
    let simple = relative.components().all(|c| matches!(c, Component::Normal(_))) && relative.components().count() > 0;
    simple.then(|| tools::windows().join(r"System32\Tasks").join(relative))
}

fn remove_task(path: &str, keep: &mut dyn FnMut(String, String)) -> bool {
    let Some(file) = task_file(path) else { return false };
    // Sans copie, on n'enlève rien.
    let Ok(data) = std::fs::read(&file) else { return false };
    let text = String::from_utf16_lossy(&data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>());
    keep(path.to_string(), text);
    let _ = tools::run(tools::command("schtasks.exe").args(["/Delete", "/F", "/TN", path]), |_| {});
    !file.exists()
}

fn remove_rules(program: &str) -> bool {
    tools::run(tools::command("netsh.exe").args(["advfirewall", "firewall", "delete", "rule", "name=all", &format!("program={program}")]), |_| {}).is_ok_and(|(code, _)| code == 0)
}
