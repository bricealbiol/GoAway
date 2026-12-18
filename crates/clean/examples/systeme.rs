//! `systeme` : cherche. `systeme drivers crashes` : nettoie.
#[cfg(windows)]
fn main() {
    use goaway_clean::system::{Task, clean, look};
    use std::time::Instant;
    let start = Instant::now();
    goaway_clean::system::debug_drivers();
    let mut last = String::new();
    let mut step = |t: Task, p: Option<f32>| { let s = format!("{t:?} {:?}", p.map(|p| (p / 10.0) as u32 * 10)); if s != last { println!("{:>5.1} s  {s}", start.elapsed().as_secs_f32()); last = s } };
    let tasks: Vec<Task> = std::env::args().skip(1).map(|a| serde_json::from_str(&format!("\"{a}\"")).unwrap()).collect();
    if tasks.is_empty() {
        for f in look(&mut step) { println!("TROUVÉ {:?} {:?} exact={} n={} {:?}", f.task, f.bytes, f.exact, f.count, f.lines); }
    } else {
        for d in clean(&tasks, &mut step) { println!("FAIT {:?} {:.1} Mo {:?}", d.task, d.bytes as f64 / 1048576.0, d.error); }
    }
    println!("fini en {:.0} s", start.elapsed().as_secs_f32());
}
#[cfg(not(windows))]
fn main() {}
