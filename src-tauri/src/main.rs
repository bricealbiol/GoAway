// Sans console noire derrière la fenêtre.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod update;

#[cfg(windows)]
fn main() {
    // Le second GoAway, sans fenêtre, qui nettoie Windows avec les droits administrateur.
    let args: Vec<String> = std::env::args().skip(1).take(2).collect();
    if let [what, name] = args.as_slice()
        && what == goaway_clean::admin::ARGUMENT
    {
        return goaway_clean::admin::serve(name);
    }
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("GoAway ne fonctionne que sous Windows.");
    std::process::exit(1);
}
