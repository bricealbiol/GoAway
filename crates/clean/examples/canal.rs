//! Lancé sans droits : demande à son double administrateur de chercher.
#[cfg(windows)]
fn main() {
    use goaway_clean::{admin::{ARGUMENT, Admin, serve}, system::{Ask, Reply, Task}};
    use std::io::Write;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == ARGUMENT) { return serve(&args[1]); }
    let mut log = std::fs::File::create(&args[0]).unwrap();
    // Sans droits, écrire dans C:\Windows doit échouer.
    writeln!(log, "ecrire dans Windows : {:?}", std::fs::write(r"C:\Windows\essai-droits.txt", "x").map_err(|e| e.kind())).unwrap();
    match Admin::start(0) {
        Err(e) => writeln!(log, "REFUS {e}").unwrap(),
        Ok(mut a) => {
            writeln!(log, "CANAL OUVERT").unwrap();
            let mut steps = 0;
            let r = a.ask(&Ask::Clean(vec![Task::Crashes, Task::Updates, Task::Drivers]), |_, _| steps += 1);
            writeln!(log, "NETTOYE {steps} etapes : {r:?}").unwrap();
            let r = a.ask(&Ask::Look, |_, _| steps += 1);
            if let Ok(Reply::Found(f)) = &r { writeln!(log, "TROUVE {} taches", f.len()).unwrap(); } else { writeln!(log, "ECHEC {r:?}").unwrap(); }
        }
    }
    writeln!(log, "FIN").unwrap();
}
#[cfg(not(windows))]
fn main() {}
