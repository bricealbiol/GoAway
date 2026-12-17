//! Contenu d'un dossier, avec la place que chaque fichier prend vraiment.

use std::ffi::OsString;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    /// Lien ou jonction : le contenu est compté là où il se trouve vraiment.
    Link,
}

#[derive(Debug)]
pub struct Entry {
    pub name: OsString,
    pub kind: Kind,
    /// Place prise sur le disque. Un fichier compressé prend moins que sa taille, un
    /// fichier OneDrive resté dans le cloud ne prend rien.
    pub size: u64,
    /// Création ou dernière modification, la plus récente, en secondes depuis 1970.
    pub newest: Option<i64>,
}

#[cfg(not(windows))]
pub fn list(path: &Path) -> io::Result<Vec<Entry>> {
    portable(path)
}

/// Une seule demande à Windows rapporte des centaines de fichiers avec leur taille,
/// sans en ouvrir aucun.
#[cfg(windows)]
pub fn list(path: &Path) -> io::Result<Vec<Entry>> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES};
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FileFullDirectoryInfo, GetFileInformationByHandleEx};

    let dir = std::fs::OpenOptions::new().access_mode(FILE_LIST_DIRECTORY).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path)?;
    // En u64, car Windows aligne chaque fiche sur 8 octets.
    let mut buffer = vec![0u64; 8 * 1024];
    let size = size_of_val(buffer.as_slice());
    let mut out = Vec::new();
    for turn in 0.. {
        // SAFETY: le dossier est ouvert et le tampon fait bien `size` octets.
        let ok = unsafe { GetFileInformationByHandleEx(dir.as_raw_handle(), FileFullDirectoryInfo, buffer.as_mut_ptr().cast(), size as u32) };
        if ok == 0 {
            let error = io::Error::last_os_error();
            let end = [ERROR_NO_MORE_FILES, ERROR_FILE_NOT_FOUND].map(|e| Some(e as i32)).contains(&error.raw_os_error());
            // Quelques formats de disque ne connaissent pas cette demande.
            if turn == 0 && !end {
                return portable(path);
            }
            break;
        }
        // SAFETY: Windows vient de remplir le tampon.
        unsafe { decode(buffer.as_ptr().cast(), size, &mut out) };
    }
    Ok(out)
}

/// # Safety
/// `base` pointe sur `size` octets remplis par `FileFullDirectoryInfo`.
#[cfg(windows)]
unsafe fn decode(base: *const u8, size: usize, out: &mut Vec<Entry>) {
    use std::mem::offset_of;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FULL_DIR_INFO};

    /// Liens et jonctions, par opposition à OneDrive ou aux fichiers compressés.
    const NAME_SURROGATE: u32 = 0x2000_0000;
    const NAME: usize = offset_of!(FILE_FULL_DIR_INFO, FileName);
    let mut at = 0;
    while at + size_of::<FILE_FULL_DIR_INFO>() <= size {
        // SAFETY: la fiche tient dans le tampon, vérifié juste au-dessus ; le nom, juste après.
        let (info, name) = unsafe {
            let info: FILE_FULL_DIR_INFO = base.add(at).cast::<FILE_FULL_DIR_INFO>().read_unaligned();
            let len = (info.FileNameLength as usize).min(size - at - NAME) / 2;
            (info, std::slice::from_raw_parts(base.add(at + NAME).cast::<u16>(), len))
        };
        if name != [b'.' as u16] && name != [b'.' as u16; 2] {
            let has = |flag| info.FileAttributes & flag != 0;
            // Pour un point d'analyse, Windows met son type dans « EaSize ».
            let kind = if has(FILE_ATTRIBUTE_REPARSE_POINT) && info.EaSize & NAME_SURROGATE != 0 {
                Kind::Link
            } else if has(FILE_ATTRIBUTE_DIRECTORY) {
                Kind::Dir
            } else {
                Kind::File
            };
            let date = |t: i64| crate::launches::filetime_to_unix(t as u64);
            out.push(Entry {
                name: OsString::from_wide(name),
                kind,
                size: if kind == Kind::File { on_disk(info.FileAttributes, info.EndOfFile as u64, info.AllocationSize as u64) } else { 0 },
                newest: date(info.CreationTime).max(date(info.LastWriteTime)),
            });
        }
        if info.NextEntryOffset == 0 {
            break;
        }
        at += info.NextEntryOffset as usize;
    }
}

#[cfg(windows)]
fn on_disk(attributes: u32, length: u64, allocated: u64) -> u64 {
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    if attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0 { 0 } else { length.min(allocated) }
}

fn portable(path: &Path) -> io::Result<Vec<Entry>> {
    use std::time::UNIX_EPOCH;
    // Après une erreur, on garde ce qui a déjà été lu.
    let entries = std::fs::read_dir(path)?.map_while(Result::ok);
    Ok(entries
        .filter_map(|e| {
            let kind = e.file_type().ok()?;
            let meta = e.metadata().ok()?;
            let newest = [meta.modified().ok(), meta.created().ok()].into_iter().flatten().max();
            Some(Entry {
                name: e.file_name(),
                kind: if kind.is_symlink() {
                    Kind::Link
                } else if kind.is_dir() {
                    Kind::Dir
                } else {
                    Kind::File
                },
                size: if kind.is_file() { meta.len() } else { 0 },
                newest: newest.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn liste_tout_et_rien_d_autre() {
        let t = tempfile::tempdir().unwrap();
        // Assez de fichiers pour que Windows réponde en plusieurs fois.
        for i in 0..1500 {
            fs::write(t.path().join(format!("un fichier au nom assez long pour remplir {i:04}.bin")), vec![7u8; i]).unwrap();
        }
        fs::create_dir(t.path().join("Été à la mer")).unwrap();
        let all = list(t.path()).unwrap();
        assert_eq!(all.len(), 1501);
        assert_eq!(all.iter().filter(|e| e.kind == Kind::Dir).map(|e| e.name.to_str().unwrap()).collect::<Vec<_>>(), vec!["Été à la mer"]);
        assert_eq!(all.iter().map(|e| e.size).sum::<u64>(), (0..1500).sum::<u64>());
        assert!(all.iter().all(|e| e.newest.is_some()));
        assert!(list(&t.path().join("absent")).is_err());
        assert!(list(&t.path().join("Été à la mer")).unwrap().is_empty());
    }

    /// Les deux façons de Windows de compresser un fichier sans que cela se voie.
    #[cfg(windows)]
    #[test]
    fn un_fichier_compresse_compte_pour_ce_qu_il_prend() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;
        let t = tempfile::tempdir().unwrap();
        let text = "un texte qui se répète ".repeat(60_000);
        for name in ["normal.txt", "ntfs.txt", "lzx.txt", "petit.txt"] {
            fs::write(t.path().join(name), if name == "petit.txt" { &text[..100] } else { &text }).unwrap();
        }
        for (name, option) in [("ntfs.txt", None), ("lzx.txt", Some("/exe:lzx"))] {
            let done = std::process::Command::new("compact").args(["/c", "/q"]).args(option).arg(t.path().join(name)).output();
            println!("{name} : {:?}", done.map(|o| o.status));
        }
        for e in list(t.path()).unwrap() {
            let path: Vec<u16> = t.path().join(&e.name).as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: le chemin est terminé par zéro.
            let real = unsafe { GetCompressedFileSizeW(path.as_ptr(), std::ptr::null_mut()) };
            println!("{:?} : liste {}, réel {real}, taille {}", e.name, e.size, fs::metadata(t.path().join(&e.name)).unwrap().len());
        }
    }
}
