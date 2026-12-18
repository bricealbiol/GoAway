//! Lancé sans droits : cherche puis enlève les restes d'une fausse application.
#[cfg(windows)]
fn main() {
    use goaway_clean::{admin::{ARGUMENT, discard, serve}, uninstall::{self, leftovers}};
    use goaway_core::{apps::{App, Kind, Steam}, machine::Machine};
    use std::{io::Write, path::Path};
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == ARGUMENT) { return serve(&args[1]); }
    let mut log = std::fs::File::create(&args[0]).unwrap();
    writeln!(log, "ecrire dans Windows : {:?}", std::fs::write(r"C:\Windows\essai-droits.txt", "x").map_err(|e| e.kind())).unwrap();
    let out = std::process::Command::new("reg.exe").args(["export", r"HKLM\SOFTWARE\Studio Essai\Jeu Essai", r"C:\canal\essai.reg", "/y"]).output();
    writeln!(log, "REG {:?}", out.map(|o| (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()))).unwrap();
    writeln!(log, "DOSSIER {:?}", std::fs::create_dir_all(r"C:\canal\copies")).unwrap();
    let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    let cache = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache";
    for k in ["", r"\Tasks", r"\Tree", r"\Tree\Studio Essai"] {
        let o = hklm.open_subkey(format!("{cache}{k}"));
        writeln!(log, "CACHE {k} {:?}", o.map(|k| k.enum_keys().flatten().count()).map_err(|e| e.to_string())).unwrap();
    }
    for d in [r"C:\Windows\System32\Tasks", r"C:\Windows\System32\Tasks\Studio Essai"] { writeln!(log, "TACHES {d} {:?}", std::fs::read_dir(d).map(|r| r.count()).map_err(|e| e.to_string())).unwrap(); }
    let m = Machine::read(Path::new("C:\\")).unwrap();
    let gone = App::gone("Jeu Essai Launcher", Some("Studio Essai"), Some(&args[1]), Kind::Game);
    let found = leftovers(&m, &Steam::default(), &gone);
    for l in &found { writeln!(log, "TROUVE admin={} coche={} {} ({})", l.admin, l.sure, l.path, l.why).unwrap(); }
    let backup = Path::new(&args[0]).parent().unwrap().join("copies");
    let (protected, own): (Vec<_>, Vec<_>) = found.into_iter().filter(|l| l.sure).partition(|l| l.admin);
    let mut out = uninstall::discard(&m, &own, &backup, 0);
    writeln!(log, "SANS DROITS {out:?}").unwrap();
    discard(&gone, &protected, &backup, 0, &mut out);
    writeln!(log, "AVEC DROITS {out:?}").unwrap();
    for l in leftovers(&m, &Steam::default(), &gone) { writeln!(log, "ENCORE {} {}", l.sure, l.path).unwrap(); }
    writeln!(log, "FIN").unwrap();
}
#[cfg(not(windows))]
fn main() {}
