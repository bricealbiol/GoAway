//! Corbeille de Windows.

use std::path::Path;

/// Met `path` à la corbeille. `window` est la fenêtre de GoAway : si l'élément est trop
/// gros pour la corbeille, ou s'il faut des droits, c'est Windows qui pose la question.
#[cfg(windows)]
pub fn send(path: &Path, window: isize) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW};

    // Deux zéros à la fin : c'est une liste d'un seul chemin.
    let from: Vec<u16> = path.as_os_str().encode_wide().map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c }).chain([0, 0]).collect();
    crate::shell::with_shell(|| {
        // SAFETY: `from` vit pendant tout l'appel et se termine par deux zéros.
        unsafe {
            let mut job: SHFILEOPSTRUCTW = std::mem::zeroed();
            job.hwnd = window as _;
            job.wFunc = FO_DELETE;
            job.pFrom = from.as_ptr();
            job.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_NOERRORUI) as u16;
            SHFileOperationW(&mut job);
        }
    });
    // Seule preuve qui compte : l'élément n'est plus là.
    path.symlink_metadata().is_err()
}

/// Vide la corbeille d'un disque (`C:\`), définitivement. À n'appeler qu'après confirmation.
#[cfg(windows)]
pub fn empty(root: &Path, window: isize) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW};

    // Sans disque, Windows viderait la corbeille de tous les disques.
    if !matches!(root.to_string_lossy().as_bytes(), [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\']) {
        return false;
    }
    let drive: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: le chemin se termine par zéro et vit pendant tout l'appel.
    crate::shell::with_shell(|| unsafe { SHEmptyRecycleBinW(window as _, drive.as_ptr(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) } >= 0) == Some(true)
}

/// Hors de Windows, seulement pour les tests.
#[cfg(not(windows))]
pub fn send(path: &Path, _window: isize) -> bool {
    if path.is_dir() { std::fs::remove_dir_all(path).is_ok() } else { std::fs::remove_file(path).is_ok() }
}
