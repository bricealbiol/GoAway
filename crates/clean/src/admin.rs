//! Le second GoAway, celui qui a les droits administrateur, et la conversation entre les deux.
//!
//! La fenêtre ouvre un canal que seul le GoAway qu'elle vient de lancer peut rejoindre. Elle
//! y écrit une demande ([`Ask`]), il répond ligne par ligne ([`Reply`]). Il s'arrête dès que
//! le canal se ferme, donc au plus tard avec la fenêtre.

use std::fs::{File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::{Duration, Instant};

use goaway_core::apps::App;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId, PIPE_NOWAIT, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    SetNamedPipeHandleState,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::launch::{self, Process};
use crate::system::{self, Ask, Gone, Reply, Task};
use crate::uninstall::{Binned, Leftover, Target};
use crate::{protected, registry};

/// Premier argument du second GoAway ; le nom du canal suit.
pub const ARGUMENT: &str = "--nettoyer-windows";
const SILENT: &str = "Le GoAway administrateur s’est arrêté. Recommencez.";

/// Le GoAway administrateur, vu de la fenêtre.
pub struct Admin {
    pipe: BufReader<File>,
    _process: Process,
}

fn path(name: &str) -> String {
    format!(r"\\.\pipe\{name}")
}

impl Admin {
    /// Demande l'autorisation à la personne, puis attend que le second GoAway réponde.
    pub fn start(window: isize) -> Result<Admin, String> {
        let name = format!("goaway-{:016x}{:016x}", RandomState::new().hash_one(1), RandomState::new().hash_one(2));
        let wide: Vec<u16> = path(&name).encode_utf16().chain([0]).collect();
        // SAFETY: le nom se termine par zéro. Un seul invité, jamais depuis un autre PC.
        let pipe = unsafe {
            let h = CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64 * 1024,
                64 * 1024,
                0,
                std::ptr::null(),
            );
            if h == INVALID_HANDLE_VALUE {
                return Err(SILENT.into());
            }
            File::from(OwnedHandle::from_raw_handle(h))
        };
        let exe = std::env::current_exe().map_err(|_| SILENT)?;
        let process = launch::as_admin(&exe, &format!("{ARGUMENT} {name}"), window)?;
        wait_for(&pipe, &process)?;
        Ok(Admin { pipe: BufReader::new(pipe), _process: process })
    }

    /// Pose une question et attend la réponse finale. `seen` reçoit ce qui vient avant :
    /// étapes, et copies de secours.
    pub fn ask(&mut self, what: &Ask, mut seen: impl FnMut(Reply)) -> Result<Reply, String> {
        send(self.pipe.get_mut(), what).ok_or(SILENT)?;
        loop {
            match receive(&mut self.pipe).ok_or(SILENT)? {
                last @ (Reply::Found(_) | Reply::Done(_) | Reply::Removed(_)) => return Ok(last),
                early => seen(early),
            }
        }
    }
}

/// Enlève les restes choisis qui demandent une autorisation, et complète le bilan `out`.
/// Chacun est d'abord copié dans `backup` ; sans copie, il reste.
pub fn discard(gone: &App, chosen: &[Leftover], backup: &Path, window: isize, out: &mut Binned) {
    let ready: Vec<Target> = chosen.iter().map(|l| l.target.clone()).filter(|t| registry::save_machine(t, backup)).collect();
    let keep = |early: Reply| {
        if let Reply::Keep(path, text) = early {
            let name: String = path.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
            // L'écriture d'origine, pour que `schtasks /create /xml` puisse la relire.
            let bytes: Vec<u8> = std::iter::once(0xFEFF).chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
            let _ = std::fs::create_dir_all(backup).and_then(|()| std::fs::write(backup.join(format!("tâche{name}.xml")), bytes));
        }
    };
    let asked = if ready.is_empty() { Ok(Reply::Removed(vec![])) } else { Admin::start(window).and_then(|mut a| a.ask(&Ask::Remove(Gone::of(gone), ready), keep)) };
    let removed = match asked {
        Ok(Reply::Removed(r)) => r,
        Ok(_) => vec![],
        Err(e) => {
            out.note = Some(e);
            vec![]
        }
    };
    for l in chosen {
        if removed.contains(&l.target) {
            out.bytes += l.bytes;
            out.count += 1;
        } else {
            out.failed.push(l.path.clone());
        }
    }
}

/// Attend l'invité, et vérifie que c'est bien le programme qui vient d'être lancé.
fn wait_for(pipe: &File, process: &Process) -> Result<(), String> {
    let h = pipe.as_raw_handle() as HANDLE;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        // SAFETY: le canal reste ouvert pendant tout l'appel.
        unsafe {
            if ConnectNamedPipe(h, std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED {
                let mut guest = 0;
                if GetNamedPipeClientProcessId(h, &mut guest) != 0 && guest == process.id() {
                    // Les lectures attendent, à partir de maintenant.
                    let mode = PIPE_READMODE_BYTE | PIPE_WAIT;
                    return if SetNamedPipeHandleState(h, &mode, std::ptr::null(), std::ptr::null()) != 0 { Ok(()) } else { Err(SILENT.into()) };
                }
                DisconnectNamedPipe(h);
            }
        }
        if !process.running() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(SILENT.into())
}

fn send(to: &mut File, what: &impl serde::Serialize) -> Option<()> {
    let mut line = serde_json::to_vec(what).ok()?;
    line.push(b'\n');
    to.write_all(&line).ok()
}

/// `None` : canal fermé, ou message incompréhensible.
fn receive<T: serde::de::DeserializeOwned>(from: &mut BufReader<File>) -> Option<T> {
    let mut line = String::new();
    from.read_line(&mut line).ok().filter(|n| *n > 0)?;
    serde_json::from_str(&line).ok()
}

pub fn elevated() -> bool {
    // SAFETY: le jeton est refermé, et la taille donnée est celle de la structure.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let (mut e, mut size) = (TOKEN_ELEVATION { TokenIsElevated: 0 }, 0);
        let ok = GetTokenInformation(token, TokenElevation, (&raw mut e).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut size) != 0;
        CloseHandle(token);
        ok && e.TokenIsElevated != 0
    }
}

/// Ce que fait le second GoAway : répondre aux demandes jusqu'à la fermeture du canal.
pub fn serve(name: &str) {
    if !elevated() || !name.strip_prefix("goaway-").is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit())) {
        return;
    }
    // L'autre bout ne doit pas pouvoir agir avec nos droits : il peut seulement nous identifier.
    let Ok(pipe) = OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(path(name)) else { return };
    let (Ok(mut out), Ok(mut keep)) = (pipe.try_clone(), pipe.try_clone()) else { return };
    let mut pipe = BufReader::new(pipe);
    while let Some(ask) = receive::<Ask>(&mut pipe) {
        let mut said = None;
        let mut step = |task: Task, percent: Option<f32>| {
            // Une étape par pour cent suffit.
            let now = Some((task, percent.map(|p| p as u32)));
            if said != now {
                said = now;
                let _ = send(&mut out, &Reply::Step { task, percent });
            }
        };
        let last = match ask {
            Ask::Remove(gone, wanted) => Reply::Removed(protected::remove(&gone, &wanted, &mut |path, text| {
                let _ = send(&mut keep, &Reply::Keep(path, text));
            })),
            Ask::Look => Reply::Found(system::look(&mut step)),
            Ask::Clean(tasks) => Reply::Done(system::clean(&tasks, &mut step)),
        };
        if send(&mut out, &last).is_none() {
            return;
        }
    }
}
