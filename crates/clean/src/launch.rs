//! Ouvre le programme de désinstallation d'une application.

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError, HANDLE, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::uninstall::Launch;

/// Programme ouvert. Beaucoup de désinstalleurs se relancent ailleurs et se ferment tout de
/// suite : la fin de ce programme ne prouve pas que la désinstallation est finie.
#[derive(Debug)]
pub struct Process(HANDLE);

// SAFETY: un identifiant de processus s'utilise depuis n'importe quel fil d'exécution.
unsafe impl Send for Process {}

impl Process {
    pub fn running(&self) -> bool {
        // SAFETY: l'identifiant reste ouvert tant que `self` existe.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
    }

    pub fn id(&self) -> u32 {
        // SAFETY: l'identifiant reste ouvert tant que `self` existe.
        unsafe { GetProcessId(self.0) }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: fermé une seule fois.
        unsafe { CloseHandle(self.0) };
    }
}

/// Passe par Windows, comme un double-clic : c'est lui qui demande les droits
/// administrateur si le programme en a besoin. `None` si rien n'est à surveiller.
pub fn open(what: &Launch, window: isize) -> Result<Option<Process>, String> {
    if let Launch::Package(full) = what {
        return remove_package(full).map(|()| None);
    }
    crate::shell::with_shell(|| execute(what, window)).unwrap_or_else(|| Err(FAILED.into()))
}

/// Retire une application du Store de ce compte, avec ses données. Attend la fin.
fn remove_package(full: &str) -> Result<(), String> {
    use windows::Management::Deployment::PackageManager;
    use windows::core::HSTRING;
    let done = PackageManager::new().and_then(|m| m.RemovePackageAsync(&HSTRING::from(full))).and_then(|work| work.join());
    let said = |text: String| format!("Windows n’a pas pu désinstaller cette application. {text}").trim_end().to_string();
    match done {
        Ok(r) if r.ExtendedErrorCode().is_ok_and(|code| code.is_ok()) => Ok(()),
        Ok(r) => Err(said(r.ErrorText().map(|t| t.to_string_lossy()).unwrap_or_default())),
        Err(e) => Err(said(e.message())),
    }
}

const FAILED: &str = "Le programme de désinstallation ne s’ouvre pas. Il a peut-être déjà été supprimé.";

fn execute(what: &Launch, window: isize) -> Result<Option<Process>, String> {
    let (file, args) = match what {
        Launch::Link(url) => (url.as_str(), ""),
        Launch::Program { path, args } => (path.as_str(), args.as_str()),
        Launch::Package(_) => return Err(FAILED.into()),
    };
    shell_execute(file, args, None, window).map_err(|cancelled| if cancelled { "Désinstallation annulée." } else { FAILED }.into())
}

/// Lance ce programme, sans fenêtre, avec les droits administrateur. Windows demande
/// l'autorisation à la personne.
pub fn as_admin(program: &std::path::Path, args: &str, window: isize) -> Result<Process, String> {
    const CLOSED: &str = "Le GoAway administrateur n’a pas pu démarrer.";
    let program = program.to_string_lossy().into_owned();
    let done = crate::shell::with_shell(|| shell_execute(&program, args, Some("runas"), window)).ok_or(CLOSED)?;
    done.map_err(|cancelled| if cancelled { "Sans votre autorisation, GoAway ne touche pas à Windows." } else { CLOSED }.to_string())?.ok_or(CLOSED.into())
}

/// En cas d'échec, dit si c'est la personne qui a refusé.
fn shell_execute(file: &str, args: &str, verb: Option<&str>, window: isize) -> Result<Option<Process>, bool> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (file, args, verb) = (wide(file), wide(args), verb.map(wide));
    // SAFETY: les chaînes se terminent par zéro et vivent pendant tout l'appel.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.hwnd = window as _;
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        info.lpVerb = verb.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        // Le second GoAway n'a pas de fenêtre. Mais si Windows doit poser une question en son
        // nom, elle doit se voir.
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(GetLastError() == ERROR_CANCELLED);
        }
        Ok((!info.hProcess.is_null()).then(|| Process(info.hProcess)))
    }
}
