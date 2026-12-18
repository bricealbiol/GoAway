//! Réglages et traces laissés dans le registre.
//!
//! Ceux du compte (`HKCU`) sont enlevés directement. Ceux de tout le PC (`HKLM`) sont
//! seulement lus ici : c'est [`crate::protected`] qui les enlève.

use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use goaway_core::apps::{App, Kind};
use goaway_core::key::{inside, inside_or_same, key};
use goaway_core::names::{self, Match, Names};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};
use winreg::{HKEY, RegKey};

use crate::traces::{firewall_program, missing, programs, system_key, task_commands};
use crate::uninstall::{Leftover, Target, exists};

const SOFTWARE: &str = "Software";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Les deux moitiés du registre commun : programmes 64 bits, puis 32 bits.
const MACHINE: [&str; 2] = ["SOFTWARE", r"SOFTWARE\WOW6432Node"];
const SERVICES: &str = r"SYSTEM\CurrentControlSet\Services";
pub const FIREWALL: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
const TASKS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tasks";

fn open(hive: HKEY, path: &str) -> Option<RegKey> {
    RegKey::predef(hive).open_subkey(path).ok()
}

fn subkeys(hive: HKEY, path: &str) -> Vec<String> {
    open(hive, path).map(|k| k.enum_keys().flatten().collect()).unwrap_or_default()
}

fn values(hive: HKEY, path: &str) -> Vec<(String, String)> {
    let Some(k) = open(hive, path) else { return vec![] };
    k.enum_values().flatten().filter_map(|(name, _)| Some((name.clone(), k.get_value(&name).ok()?))).collect()
}

/// Clés au nom de l'application, sous `base`. Seulement les noms identiques : une clé de
/// registre ne dit pas à qui elle est.
fn software(hive: HKEY, base: &str, wanted: &Names, others: &[App]) -> Vec<String> {
    let taken = |name: &str| others.iter().any(|o| Names::of(o).matches(name) == Some(Match::Exact));
    let mut keys = Vec::new();
    for name in subkeys(hive, base) {
        if wanted.matches(&name) == Some(Match::Exact) {
            if !taken(&name) {
                keys.push(name);
            }
        } else if wanted.is_publisher(&name) && !names::shared(&name) {
            let inner = subkeys(hive, &format!(r"{base}\{name}"));
            keys.extend(inner.into_iter().filter(|s| wanted.matches_inside(&name, s) == Some(Match::Exact) && !taken(s)).map(|s| format!(r"{name}\{s}")));
        }
    }
    keys
}

fn line(path: String, sure: bool, why: &'static str, target: Target) -> Leftover {
    let admin = target.machine();
    Leftover { id: 0, path, bytes: 0, sure, admin, why, target }
}

pub fn leftovers(wanted: &Names, others: &[App], gone: &App) -> Vec<Leftover> {
    // Un jeu garde parfois sa progression dans le registre.
    let sure = gone.kind != Kind::Game;
    let why = if sure { "Réglages dans le registre" } else { "Réglages dans le registre, parfois la progression du jeu" };
    let mut out: Vec<Leftover> =
        software(HKEY_CURRENT_USER, SOFTWARE, wanted, others).into_iter().map(|k| line(format!(r"HKEY_CURRENT_USER\{SOFTWARE}\{k}"), sure, why, Target::Key(k))).collect();
    for base in MACHINE {
        let keys = software(HKEY_LOCAL_MACHINE, base, wanted, others).into_iter().filter(|k| !system_key(k)).map(|k| format!(r"{base}\{k}"));
        out.extend(keys.map(|k| line(format!(r"HKEY_LOCAL_MACHINE\{k}"), true, "Réglages communs à tous les comptes", Target::MachineKey(k))));
    }
    let Some(dir) = gone.key.as_deref() else { return out };
    for (name, command) in values(HKEY_CURRENT_USER, RUN) {
        if inside(&key(command.trim_start_matches('"')), dir) {
            out.push(line(format!("Démarrage avec Windows : {name}"), true, "Lancement automatique", Target::Startup(name)));
        }
    }
    // Une autre application est installée dans ce dossier : ces traces sont peut-être à elle.
    if !others.iter().any(|o| o.key.as_deref().is_some_and(|k| inside_or_same(k, dir))) {
        out.extend(machine(dir));
    }
    out
}

/// Traces communes à tout le PC, dont le programme était dans `dir` et n'existe plus.
fn machine(dir: &str) -> Vec<Leftover> {
    const GONE: &str = "Son programme n’existe plus";
    let left = |command: &str| missing(command, dir, exists);
    let mut out = Vec::new();

    for name in subkeys(HKEY_LOCAL_MACHINE, SERVICES) {
        let Some(k) = open(HKEY_LOCAL_MACHINE, &format!(r"{SERVICES}\{name}")) else { continue };
        // Seulement les vrais services : un pilote (types 1 et 2) ne se juge pas à son fichier.
        let program = k.get_value::<u32, _>("Type").is_ok_and(|t| t & 0x30 != 0);
        if program && k.get_value::<String, _>("ImagePath").is_ok_and(|c| left(&c).is_some()) {
            let label = k.get_value::<String, _>("DisplayName").ok().filter(|l| !l.starts_with('@') && !l.trim().is_empty()).unwrap_or(name.clone());
            out.push(line(format!("Service : {label}"), true, GONE, Target::Service(name)));
        }
    }
    for id in subkeys(HKEY_LOCAL_MACHINE, TASKS) {
        let Some(k) = open(HKEY_LOCAL_MACHINE, &format!(r"{TASKS}\{id}")) else { continue };
        let (Ok(path), Ok(actions)) = (k.get_value::<String, _>("Path"), k.get_raw_value("Actions")) else { continue };
        let commands = task_commands(&actions.bytes);
        if !commands.is_empty() && commands.iter().all(|c| left(c).is_some()) && !key(&path).starts_with("/microsoft/") {
            out.push(line(format!("Tâche planifiée : {}", path.trim_start_matches('\\')), true, GONE, Target::Task(path)));
        }
    }
    let mut rules: BTreeMap<String, String> = BTreeMap::new();
    for (_, rule) in values(HKEY_LOCAL_MACHINE, FIREWALL) {
        if let Some(program) = firewall_program(&rule).filter(|p| left(&format!("\"{p}\"")).is_some()) {
            rules.entry(key(program)).or_insert(program.to_string());
        }
    }
    if !rules.is_empty() {
        let all: Vec<String> = rules.into_values().collect();
        out.push(line(format!("Pare-feu : règles pour {}", programs(&all)), true, GONE, Target::Firewall(all)));
    }
    for base in MACHINE {
        let run = format!(r"{base}\Microsoft\Windows\CurrentVersion\Run");
        for (name, command) in values(HKEY_LOCAL_MACHINE, &run) {
            if left(&command).is_some() {
                out.push(line(format!("Démarrage avec Windows : {name}"), true, GONE, Target::MachineValue(run.clone(), name)));
            }
        }
        let paths = format!(r"{base}\Microsoft\Windows\CurrentVersion\App Paths");
        for name in subkeys(HKEY_LOCAL_MACHINE, &paths) {
            let k = format!(r"{paths}\{name}");
            // La valeur est un chemin, souvent sans guillemets.
            let program = open(HKEY_LOCAL_MACHINE, &k).and_then(|k| k.get_value::<String, _>("").ok());
            if program.is_some_and(|p| left(&format!("\"{}\"", p.trim().trim_matches('"'))).is_some()) {
                out.push(line(format!("Commande enregistrée : {name}"), true, GONE, Target::MachineKey(k)));
            }
        }
    }
    out
}

/// Enregistre une clé dans un fichier .reg : un double-clic dessus la remet en place.
fn save(path: &str, backup: &Path) -> bool {
    let safe: String = path.trim_start_matches(r"HKCU\").chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    if std::fs::create_dir_all(backup).is_err() {
        return false;
    }
    let file = backup.join(format!("{safe}.reg"));
    let done = Command::new("reg.exe").args(["export", path]).arg(&file).arg("/y").creation_flags(CREATE_NO_WINDOW).output();
    done.is_ok_and(|o| o.status.success()) && file.is_file()
}

/// Copie ce qu'une trace commune à tout le PC contient dans le registre, avant de demander
/// au GoAway administrateur de l'enlever. Une tâche planifiée est copiée par lui.
pub fn save_machine(target: &Target, backup: &Path) -> bool {
    let copy = |k: &str| save(&format!(r"HKLM\{k}"), backup);
    match target {
        Target::MachineKey(k) | Target::MachineValue(k, _) => copy(k),
        Target::Service(name) => copy(&format!(r"{SERVICES}\{name}")),
        Target::Firewall(_) => copy(FIREWALL),
        _ => true,
    }
}

/// Supprime une clé de `HKCU\Software`, seulement si sa copie a réussi.
pub fn remove_key(name: &str, backup: &Path) -> bool {
    let depth = name.split('\\').count();
    let last = name.rsplit('\\').next().unwrap_or("");
    if name.is_empty() || depth > 2 || names::shared(last) || name.split('\\').any(|p| p.is_empty()) {
        return false;
    }
    let path = format!(r"{SOFTWARE}\{name}");
    save(&format!(r"HKCU\{path}"), backup) && RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&path).is_ok()
}

pub fn remove_startup(name: &str, backup: &Path) -> bool {
    save(&format!(r"HKCU\{RUN}"), backup) && RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_READ | KEY_SET_VALUE).and_then(|k| k.delete_value(name)).is_ok()
}
