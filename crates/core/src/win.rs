//! Lecture des informations de Windows : dossiers, registre, programmes ouverts.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::Shell as shell;
use windows_sys::core::GUID;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
use winreg::{HKEY, RegKey};

use crate::key::key;
use crate::launches::{self, Launch};
use crate::machine::{Machine, RawApp, UserFolder};

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: `raw` reçoit une chaîne terminée par zéro, libérée juste après, même en cas d'échec.
    unsafe {
        let ok = shell::SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut raw) == 0;
        let path = (ok && !raw.is_null()).then(|| {
            let len = (0..).take_while(|&i| *raw.add(i) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(raw, len)))
        });
        CoTaskMemFree(raw.cast());
        path
    }
}

/// Taille totale et place libre d'un disque.
pub fn space(root: &Path) -> io::Result<(u64, u64)> {
    let (mut total, mut free) = (0u64, 0u64);
    // SAFETY: le chemin est terminé par zéro et les deux sorties sont valides.
    let ok = unsafe { GetDiskFreeSpaceExW(wide(root).as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok((total, free)) }
}

/// Disques internes et amovibles (`C:\`, `D:\`…), sans les lecteurs réseau.
pub fn drives() -> Vec<PathBuf> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    // SAFETY: appels sans pointeur partagé, chaînes terminées par zéro.
    // Sans ce réglage, un lecteur de cartes vide ferait apparaître une fenêtre d'erreur.
    let mask = unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS);
        GetLogicalDrives()
    };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|d| [REMOVABLE, FIXED].contains(&unsafe { GetDriveTypeW(wide(d).as_ptr()) }))
        .map(PathBuf::from)
        .collect()
}

pub fn running() -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: chaque identifiant ouvert est fermé ; les tampons portent leur taille.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut entry);
        while more != 0 {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
            if !process.is_null() {
                let mut buf = [0u16; 1024];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0 {
                    out.push(key(&String::from_utf16_lossy(&buf[..len as usize])));
                }
                CloseHandle(process);
            }
            more = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    out.sort();
    out.dedup();
    out
}

fn installed() -> Vec<RawApp> {
    const PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let hives: [(HKEY, u32); 3] = [(HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY), (HKEY_CURRENT_USER, 0)];
    let mut out = Vec::new();
    for (hive, view) in hives {
        let Ok(list) = RegKey::predef(hive).open_subkey_with_flags(PATH, KEY_READ | view) else { continue };
        for id in list.enum_keys().flatten() {
            let Ok(k) = list.open_subkey_with_flags(&id, KEY_READ | view) else { continue };
            let text = |n: &str| k.get_value::<String, _>(n).ok().map(|s| s.trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string()).filter(|s| !s.is_empty());
            let number = |n: &str| k.get_value::<u32, _>(n).ok();
            let Some(name) = text("DisplayName") else { continue };
            let update = text("ReleaseType").is_some_and(|r| r.to_lowercase().contains("update") || r.to_lowercase().contains("hotfix"));
            out.push(RawApp {
                hidden: number("SystemComponent") == Some(1) || text("ParentKeyName").is_some() || update,
                id,
                name,
                publisher: text("Publisher"),
                install_location: text("InstallLocation"),
                display_icon: text("DisplayIcon"),
                uninstall: text("UninstallString"),
                declared_size: number("EstimatedSize").filter(|s| *s > 0).map(|kb| kb as u64 * 1024),
            });
        }
    }
    out
}

/// Remplace les `%VARIABLES%` par leur valeur.
fn expand(template: &str) -> Option<String> {
    let (_, rest) = template.split_once('%')?;
    let (name, tail) = rest.split_once('%')?;
    Some(format!("{}{tail}", std::env::var(name).ok()?))
}

fn launch_history() -> Vec<Launch> {
    const PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";
    let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(PATH) else { return vec![] };
    root.enum_keys()
        .flatten()
        .filter_map(|guid| root.open_subkey(format!(r"{guid}\Count")).ok())
        .flat_map(|k| k.enum_values().flatten().collect::<Vec<_>>())
        .filter_map(|(name, value)| launches::decode(&name, &value.bytes, expand))
        .collect()
}

fn steam() -> Option<PathBuf> {
    let path: String = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam").ok()?.get_value("SteamPath").ok()?;
    // Steam écrit ce chemin avec des « / » ; on garde l'écriture habituelle de Windows.
    Some(PathBuf::from(path.replace('/', r"\")))
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

impl Machine {
    /// Décrit ce PC, pour analyser le disque `root` (`C:\`).
    pub fn read(root: &Path) -> io::Result<Machine> {
        let (total, free) = space(root)?;
        let missing = |what: &str| io::Error::new(io::ErrorKind::NotFound, format!("dossier introuvable : {what}"));
        let profile = known_folder(&shell::FOLDERID_Profile).ok_or_else(|| missing("profil"))?;
        let local = known_folder(&shell::FOLDERID_LocalAppData).unwrap_or_else(|| profile.join(r"AppData\Local"));
        let windows = known_folder(&shell::FOLDERID_Windows).ok_or_else(|| missing("Windows"))?;
        // Demandés à Windows, et non aux variables du compte, que n'importe quel programme modifie.
        let mut program_files: Vec<PathBuf> = [&shell::FOLDERID_ProgramFiles, &shell::FOLDERID_ProgramFilesX86].into_iter().filter_map(known_folder).collect();
        program_files.dedup();
        let folders = [
            (UserFolder::Desktop, &shell::FOLDERID_Desktop),
            (UserFolder::Documents, &shell::FOLDERID_Documents),
            (UserFolder::Downloads, &shell::FOLDERID_Downloads),
            (UserFolder::Music, &shell::FOLDERID_Music),
            (UserFolder::Pictures, &shell::FOLDERID_Pictures),
            (UserFolder::Videos, &shell::FOLDERID_Videos),
        ]
        .into_iter()
        .filter_map(|(f, id)| Some((f, known_folder(id)?)))
        .chain(env_path("OneDrive").map(|p| (UserFolder::OneDrive, p)))
        // Un dossier déplacé sur tout le profil masquerait le reste.
        .filter(|(_, p)| *p != profile)
        .collect();
        Ok(Machine {
            root: root.to_path_buf(),
            total,
            free,
            program_data: known_folder(&shell::FOLDERID_ProgramData).unwrap_or_else(|| root.join("ProgramData")),
            users: profile.parent().map(Path::to_path_buf).unwrap_or_else(|| root.join("Users")),
            local_low: known_folder(&shell::FOLDERID_LocalAppDataLow).unwrap_or_else(|| profile.join(r"AppData\LocalLow")),
            roaming: known_folder(&shell::FOLDERID_RoamingAppData).unwrap_or_else(|| profile.join(r"AppData\Roaming")),
            temp: std::fs::canonicalize(std::env::temp_dir()).map(|p| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or_else(|_| local.join("Temp")),
            windows,
            program_files,
            profile,
            local,
            folders,
            steam: steam(),
            apps: installed(),
            store: crate::store::installed(),
            launches: launch_history(),
            running: running(),
            now: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
        })
    }
}
