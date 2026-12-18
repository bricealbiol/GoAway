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
    /// Numéro du contenu, donné par [`list_linked`] : deux noms du même fichier ont le même.
    pub id: Option<u64>,
}

pub fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Contenu de `path`, avec la place exacte prise par chaque fichier.
pub fn list(path: &Path) -> io::Result<Vec<Entry>> {
    read(path, false)
}

/// Comme [`list`], avec en plus le numéro de chaque contenu. Dans C:\Windows, beaucoup de
/// fichiers ont plusieurs noms : sans lui, ils seraient comptés plusieurs fois.
pub fn list_linked(path: &Path) -> io::Result<Vec<Entry>> {
    read(path, true)
}

#[cfg(not(windows))]
fn read(path: &Path, _linked: bool) -> io::Result<Vec<Entry>> {
    portable(path)
}

/// Une seule demande à Windows rapporte des centaines de fichiers avec leur taille,
/// sans en ouvrir aucun.
#[cfg(windows)]
// Fausse alerte sur certaines cibles : la valeur est déjà `const`.
#[allow(clippy::missing_const_for_thread_local)]
fn read(path: &Path, linked: bool) -> io::Result<Vec<Entry>> {
    use std::cell::Cell;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES};
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FileFullDirectoryInfo, FileIdBothDirectoryInfo, GetFileInformationByHandleEx};

    thread_local! {
        /// Gardé d'un dossier à l'autre : il y en a des centaines de milliers à lire.
        /// En u64, car Windows aligne chaque fiche sur 8 octets.
        static BUFFER: Cell<Vec<u64>> = const { Cell::new(Vec::new()) };
    }
    let dir = std::fs::OpenOptions::new().access_mode(FILE_LIST_DIRECTORY).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path)?;
    let mut buffer = BUFFER.take();
    buffer.resize(8 * 1024, 0);
    let size = size_of_val(buffer.as_slice());
    let mut out = Vec::new();
    let what = if linked { FileIdBothDirectoryInfo } else { FileFullDirectoryInfo };
    for turn in 0.. {
        // SAFETY: le dossier est ouvert et le tampon fait bien `size` octets.
        let ok = unsafe { GetFileInformationByHandleEx(dir.as_raw_handle(), what, buffer.as_mut_ptr().cast(), size as u32) };
        if ok == 0 {
            let error = io::Error::last_os_error();
            let end = [ERROR_NO_MORE_FILES, ERROR_FILE_NOT_FOUND].map(|e| Some(e as i32)).contains(&error.raw_os_error());
            if turn == 0 && !end {
                // Quelques formats de disque ne connaissent pas cette demande.
                out = portable(path)?;
            }
            break;
        }
        // SAFETY: Windows vient de remplir le tampon.
        unsafe { decode(buffer.as_ptr().cast(), size, linked, &mut out, |name| compacted(&path.join(name))) };
    }
    BUFFER.set(buffer);
    Ok(out)
}

/// Taille d'un fichier compacté (« CompactOS ») : seul le fichier lui-même la connaît.
#[cfg(windows)]
fn compacted(path: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GetLastError, NO_ERROR, SetLastError};
    use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c }).chain([0]).collect();
    // Au-delà de 260 caractères, Windows demande ce préfixe.
    if wide.len() > 248 && wide.get(1) == Some(&(b':' as u16)) {
        wide.splice(0..0, r"\\?\".encode_utf16());
    }
    let mut high = 0;
    // SAFETY: le chemin est terminé par zéro et `high` est valide.
    unsafe {
        SetLastError(NO_ERROR);
        let low = GetCompressedFileSizeW(wide.as_ptr(), &mut high);
        if low == INVALID_FILE_SIZE && GetLastError() != NO_ERROR { 0 } else { (high as u64) << 32 | low as u64 }
    }
}

/// # Safety
/// `base` pointe sur `size` octets remplis par `FileFullDirectoryInfo`, ou par
/// `FileIdBothDirectoryInfo` si `linked`.
#[cfg(windows)]
unsafe fn decode(base: *const u8, size: usize, linked: bool, out: &mut Vec<Entry>, compacted: impl Fn(&OsString) -> u64) {
    use std::mem::offset_of;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FULL_DIR_INFO, FILE_ID_BOTH_DIR_INFO};

    /// Liens et jonctions, par opposition à OneDrive ou aux fichiers compressés.
    const NAME_SURROGATE: u32 = 0x2000_0000;
    /// Fichier OneDrive pas encore téléchargé : OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS.
    const CLOUD_ONLY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    // Les deux fiches commencent par les mêmes champs.
    const ID: usize = offset_of!(FILE_ID_BOTH_DIR_INFO, FileId);
    const _: () = assert!(offset_of!(FILE_FULL_DIR_INFO, EaSize) == offset_of!(FILE_ID_BOTH_DIR_INFO, EaSize));
    let (record, text) = if linked {
        (size_of::<FILE_ID_BOTH_DIR_INFO>(), offset_of!(FILE_ID_BOTH_DIR_INFO, FileName))
    } else {
        (size_of::<FILE_FULL_DIR_INFO>(), offset_of!(FILE_FULL_DIR_INFO, FileName))
    };
    let mut at = 0;
    while at + record <= size {
        // SAFETY: la fiche tient dans le tampon, vérifié juste au-dessus ; le nom, juste après.
        let (info, name, id) = unsafe {
            let info: FILE_FULL_DIR_INFO = base.add(at).cast::<FILE_FULL_DIR_INFO>().read_unaligned();
            let len = (info.FileNameLength as usize).min(size - at - text) / 2;
            let id = if linked { Some(base.add(at + ID).cast::<u64>().read_unaligned()) } else { None };
            (info, std::slice::from_raw_parts(base.add(at + text).cast::<u16>(), len), id)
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
            let name = OsString::from_wide(name);
            let size = if kind == Kind::File && !has(CLOUD_ONLY) {
                let (length, allocated) = (info.EndOfFile as u64, info.AllocationSize as u64);
                // Un contenu, mais aucune place réservée : Windows l'a rangé ailleurs.
                if length > 0 && allocated == 0 { compacted(&name) } else { length.min(allocated) }
            } else {
                0
            };
            let date = |t: i64| crate::launches::filetime_to_unix(t as u64);
            out.push(Entry { name, kind, size, newest: date(info.CreationTime).max(date(info.LastWriteTime)), id: id.filter(|i| *i != 0) });
        }
        if info.NextEntryOffset == 0 {
            break;
        }
        at += info.NextEntryOffset as usize;
    }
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
                #[cfg(unix)]
                id: Some(std::os::unix::fs::MetadataExt::ino(&meta)),
                #[cfg(not(unix))]
                id: None,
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

    #[test]
    fn reconnait_deux_noms_du_meme_fichier() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("a"), [1u8; 5000]).unwrap();
        fs::write(t.path().join("c"), [1u8; 5000]).unwrap();
        fs::hard_link(t.path().join("a"), t.path().join("b")).unwrap();
        let all = list_linked(t.path()).unwrap();
        let id = |n: &str| all.iter().find(|e| e.name == n).unwrap().id;
        assert_eq!(all.len(), 3);
        assert!(id("a").is_some() && id("a") == id("b") && id("a") != id("c"), "{all:?}");
        assert!(all.iter().all(|e| e.size == 5000 && e.newest.is_some()));
    }

    /// Les deux façons de Windows de compresser un fichier sans que cela se voie.
    #[cfg(windows)]
    #[test]
    fn un_fichier_compresse_compte_pour_ce_qu_il_prend() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;
        let t = tempfile::tempdir().unwrap();
        let text = "un texte qui se répète ".repeat(60_000);
        for (name, options) in [("ntfs.txt", &["/c", "/q"][..]), ("compact.txt", &["/c", "/q", "/exe:lzx"])] {
            let path = t.path().join(name);
            fs::write(&path, &text).unwrap();
            // Absent de Wine, où ces tests tournent aussi.
            if !std::process::Command::new("compact").args(options).arg(&path).output().is_ok_and(|o| o.status.success()) {
                return;
            }
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: le chemin est terminé par zéro.
            let real = unsafe { GetCompressedFileSizeW(wide.as_ptr(), std::ptr::null_mut()) } as u64;
            let seen = list(t.path()).unwrap().into_iter().find(|e| e.name == name).unwrap().size;
            assert_eq!(seen, real, "{name}");
            assert!(real > 0 && real < text.len() as u64 / 4, "{name} : {real}");
        }
    }
}
