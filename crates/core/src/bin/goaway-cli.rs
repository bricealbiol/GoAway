//! Analyse un disque dans un terminal. Sert aux essais : `goaway-cli C:\ [--json]`.

#[cfg(windows)]
fn main() {
    use goaway_core::{analyse, machine::Machine, scan::Progress};
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = args.iter().find(|a| !a.starts_with("--")).cloned().unwrap_or_else(|| r"C:\".into());
    let machine = match Machine::read(std::path::Path::new(&root)) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("Impossible de lire {root} : {e}");
            std::process::exit(1);
        }
    };
    let r = analyse(&machine, &Progress::default(), None).expect("analyse non annulée");
    if args.iter().any(|a| a == "--json") {
        println!("{}", serde_json::to_string_pretty(&r).expect("rapport sérialisable"));
        return;
    }
    let go = |b: u64| b as f64 / 1024f64.powi(3);
    println!("{} : {:.1} Go libres sur {:.1}. {} fichiers en {:.1} s, {} dossiers refusés.", r.drive, go(r.free), go(r.total), r.files, r.duration_ms as f64 / 1000.0, r.denied);
    println!("\nRépartition");
    for i in r.items.iter().take(25) {
        println!("{:>8.2} Go  {:<10} {}", go(i.bytes), format!("{:?}", i.category), i.label);
    }
    println!("\nCaches");
    for c in &r.caches {
        println!("{:>8.2} Go  (gardé {:.2})  {}", go(c.removable), go(c.kept), c.name);
    }
    println!("\nApplications : {}", r.apps.len());
    for a in r.apps.iter().take(15) {
        println!("{:>8.2} Go  {:<9} {:<9} {}", go(a.bytes), format!("{:?}", a.size_from), format!("{:?}", a.use_from), a.name);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("goaway-cli ne fonctionne que sous Windows.");
    std::process::exit(1);
}
