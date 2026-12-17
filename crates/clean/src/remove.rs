//! Suppression d'un seul fichier.

use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Les dates du fichier, relues à l'instant, permettent-elles encore de le supprimer ?
fn still_old(meta: &std::fs::Metadata, limit: i64) -> bool {
    let newest = [meta.modified().ok(), meta.created().ok()].into_iter().flatten().max();
    meta.is_file() && newest.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).is_some_and(|d| d.as_secs() as i64 <= limit)
}

fn changed() -> io::Error {
    io::Error::other("le fichier a changé depuis l'analyse")
}

/// Supprime `path`, sauf s'il est utilisé ou s'il a été modifié après `limit`.
///
/// Le fichier est d'abord ouvert pour nous seuls : si un programme s'en sert, Windows
/// refuse. La date est ensuite lue sur ce fichier ouvert, et c'est lui qui est supprimé :
/// rien ne peut être échangé entre la vérification et la suppression.
#[cfg(windows)]
pub fn file(path: &Path, limit: i64) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        DELETE, FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE, FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FileDispositionInfo, FileDispositionInfoEx, SetFileInformationByHandle,
    };

    let file = std::fs::OpenOptions::new().access_mode(DELETE | FILE_READ_ATTRIBUTES).share_mode(0).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    if !still_old(&file.metadata()?, limit) {
        return Err(changed());
    }
    let modern = FILE_DISPOSITION_INFO_EX { Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE };
    let classic = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: le fichier est ouvert, et chaque structure est passée avec sa propre taille.
    let ok = unsafe {
        SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfoEx, (&raw const modern).cast(), size_of_val(&modern) as u32) != 0
            // Les clés USB en FAT ne connaissent que l'ancienne demande.
            || SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfo, (&raw const classic).cast(), size_of_val(&classic) as u32) != 0
    };
    if ok { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(not(windows))]
pub fn file(path: &Path, limit: i64) -> io::Result<()> {
    if !still_old(&path.symlink_metadata()?, limit) {
        return Err(changed());
    }
    std::fs::remove_file(path)
}
