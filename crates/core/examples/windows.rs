use goaway_core::scan::{Progress, Tree};
use std::path::Path;
use std::time::Instant;
fn main() {
    let w = Path::new(r"C:\Windows");
    let go = |b: u64| b as f64 / 1024f64.powi(3);
    for (name, windows) in [("une fois par contenu", w), ("deuxieme lecture", w), ("sans y penser", Path::new(""))] {
        let (p, t) = (Progress::default(), Instant::now());
        let tree = Tree::scan(w, windows, &p);
        println!("== {name} : {:.2} Go, {} fichiers, {} refus, {:.1} s", go(tree.dir.size), tree.dir.files, p.denied.load(std::sync::atomic::Ordering::Relaxed), t.elapsed().as_secs_f64());
        let mut c: Vec<_> = tree.dir.children.iter().collect();
        c.sort_by_key(|d| std::cmp::Reverse(d.size));
        for d in c.iter().take(8) { println!("   {:>7.2}  {}", go(d.size), d.name.to_string_lossy()); }
        if let Some(d) = tree.size("c:/windows/system32/driverstore") { println!("   dont pilotes {:.2}", go(d)); }
    }
}
