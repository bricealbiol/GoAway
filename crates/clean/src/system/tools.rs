//! Outils de Windows, lancés sans fenêtre et sans rien hériter du compte.
//!
//! Ces programmes ont les droits administrateur : leur chemin vient de Windows lui-même, et
//! leurs variables d'environnement sont réécrites. Un programme malveillant du compte ne
//! peut donc pas leur faire charger autre chose.

use std::ffi::OsString;
use std::io::{self, Read};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::System::SystemInformation::{GetSystemDirectoryW, GetSystemWindowsDirectoryW};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

fn folder(ask: unsafe extern "system" fn(*mut u16, u32) -> u32) -> PathBuf {
    let mut buffer = [0u16; 300];
    // SAFETY: Windows reçoit la taille exacte du tampon.
    let len = unsafe { ask(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    PathBuf::from(OsString::from_wide(&buffer[..len.min(buffer.len())]))
}

/// « C:\Windows »
pub fn windows() -> PathBuf {
    folder(GetSystemWindowsDirectoryW)
}

/// « C:\Windows\System32 »
fn system() -> PathBuf {
    folder(GetSystemDirectoryW)
}

pub fn command(program: &str) -> Command {
    let (windows, system) = (windows(), system());
    let shell = system.join("WindowsPowerShell").join("v1.0");
    let mut c = Command::new(system.join(program));
    c.env_clear()
        .env("SystemRoot", &windows)
        .env("windir", &windows)
        .env("SystemDrive", windows.components().next().map(|d| d.as_os_str().to_owned()).unwrap_or_default())
        .env("TEMP", windows.join("Temp"))
        .env("TMP", windows.join("Temp"))
        .env("PATH", std::env::join_paths([&system, &windows, &system.join("Wbem"), &shell]).unwrap_or_default())
        .env("PATHEXT", ".COM;.EXE;.BAT;.CMD")
        .env("PSModulePath", shell.join("Modules"))
        .current_dir(&system)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    c
}

/// Lance le programme et attend sa fin. `seen` reçoit tout ce qu'il a déjà écrit.
pub fn run(command: &mut Command, mut seen: impl FnMut(&str)) -> io::Result<(i32, String)> {
    let mut child = command.spawn()?;
    let (mut all, mut buffer) = (Vec::new(), [0u8; 4096]);
    if let Some(out) = child.stdout.as_mut() {
        loop {
            match out.read(&mut buffer)? {
                0 => break,
                n => all.extend_from_slice(&buffer[..n]),
            }
            seen(&String::from_utf8_lossy(&all));
        }
    }
    Ok((child.wait()?.code().unwrap_or(-1), String::from_utf8_lossy(&all).into_owned()))
}

fn powershell(script: &str) -> io::Result<(i32, String)> {
    run(command(r"WindowsPowerShell\v1.0\powershell.exe").args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]), |_| {})
}

/// Une ligne « P » par point de restauration, une ligne « U » pour la place réservée sur le
/// disque de Windows.
pub fn restore() -> String {
    const SCRIPT: &str = r#"
        [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
        Get-CimInstance -Namespace root/default -ClassName SystemRestore -ErrorAction SilentlyContinue |
            ForEach-Object { "P`t$($_.SequenceNumber)`t$($_.CreationTime)`t$($_.Description)" }
        $disk = (Get-CimInstance Win32_Volume -Filter "DriveLetter='$env:SystemDrive'" -ErrorAction SilentlyContinue).DeviceID
        Get-CimInstance Win32_ShadowStorage -ErrorAction SilentlyContinue |
            Where-Object { $_.DiffVolume.DeviceID -eq $disk } |
            ForEach-Object { "U`t$($_.AllocatedSpace)" }"#;
    powershell(SCRIPT).map(|(_, text)| text).unwrap_or_default()
}

/// Vide la réserve de mises à jour partagées, par la commande prévue pour cela.
pub fn empty_sharing() -> bool {
    powershell("try { Delete-DeliveryOptimizationCache -Force -ErrorAction Stop; exit 0 } catch { exit 1 }").is_ok_and(|(code, _)| code == 0)
}

/// Supprime un point de restauration. Microsoft demande de charger cette bibliothèque à la
/// main : elle n'existe pas sur tous les Windows.
pub fn remove_restore_point(number: u32) -> bool {
    let name: Vec<u16> = "srclient.dll\0".encode_utf16().collect();
    // SAFETY: la bibliothèque vient de System32, et la fonction a la signature documentée.
    unsafe {
        let library = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if library.is_null() {
            return false;
        }
        let Some(f) = GetProcAddress(library, c"SRRemoveRestorePoint".as_ptr().cast()) else { return false };
        let f: unsafe extern "system" fn(u32) -> u32 = std::mem::transmute(f);
        f(number) == 0
    }
}
