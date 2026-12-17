//! Réglages laissés dans le registre du compte. Ceux de toute la machine demandent les
//! droits administrateur : GoAway n'y touche pas.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use goaway_core::apps::{App, Kind};
use goaway_core::key::{inside, key};
use goaway_core::names::{self, Match, Names};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};

use crate::uninstall::{Leftover, Target};

const SOFTWARE: &str = "Software";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn subkeys(path: &str) -> Vec<String> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(path).map(|k| k.enum_keys().flatten().collect()).unwrap_or_default()
}

/// Seulement les noms identiques : une clé de registre ne dit pas à qui elle est.
pub fn leftovers(wanted: &Names, others: &[App], gone: &App) -> Vec<Leftover> {
    let taken = |name: &str| others.iter().any(|o| Names::of(o).matches(name) == Some(Match::Exact));
    let mut keys = Vec::new();
    for name in subkeys(SOFTWARE) {
        if wanted.matches(&name) == Some(Match::Exact) {
            if !taken(&name) {
                keys.push(name);
            }
        } else if wanted.is_publisher(&name) && !names::shared(&name) {
            let inner = subkeys(&format!(r"{SOFTWARE}\{name}"));
            keys.extend(inner.into_iter().filter(|s| wanted.matches_inside(&name, s) == Some(Match::Exact) && !taken(s)).map(|s| format!(r"{name}\{s}")));
        }
    }
    // Un jeu garde parfois sa progression dans le registre.
    let sure = gone.kind != Kind::Game;
    let mut out: Vec<Leftover> = keys
        .into_iter()
        .map(|k| Leftover {
            id: 0,
            path: format!(r"HKEY_CURRENT_USER\{SOFTWARE}\{k}"),
            bytes: 0,
            sure,
            why: if sure { "Réglages dans le registre" } else { "Réglages dans le registre, parfois la progression du jeu" },
            target: Target::Key(k),
        })
        .collect();
    if let (Some(dir), Ok(run)) = (&gone.key, RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN)) {
        for (name, _) in run.enum_values().flatten() {
            let command: String = run.get_value(&name).unwrap_or_default();
            if inside(&key(command.trim_start_matches('"')), dir) {
                out.push(Leftover { id: 0, path: format!("Démarrage avec Windows : {name}"), bytes: 0, sure: true, why: "Lancement automatique", target: Target::Startup(name) });
            }
        }
    }
    out
}

/// Enregistre une clé dans un fichier .reg : un double-clic dessus la remet en place.
fn save(path: &str, backup: &Path) -> bool {
    let safe: String = path.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    if std::fs::create_dir_all(backup).is_err() {
        return false;
    }
    let file = backup.join(format!("{safe}.reg"));
    let done = Command::new("reg.exe").args(["export", &format!(r"HKCU\{path}")]).arg(&file).arg("/y").creation_flags(CREATE_NO_WINDOW).output();
    done.is_ok_and(|o| o.status.success()) && file.is_file()
}

/// Supprime une clé de `HKCU\Software`, seulement si sa copie a réussi.
pub fn remove_key(name: &str, backup: &Path) -> bool {
    let depth = name.split('\\').count();
    let last = name.rsplit('\\').next().unwrap_or("");
    if name.is_empty() || depth > 2 || names::shared(last) || name.split('\\').any(|p| p.is_empty()) {
        return false;
    }
    let path = format!(r"{SOFTWARE}\{name}");
    save(&path, backup) && RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&path).is_ok()
}

pub fn remove_startup(name: &str, backup: &Path) -> bool {
    save(RUN, backup) && RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_READ | KEY_SET_VALUE).and_then(|k| k.delete_value(name)).is_ok()
}
