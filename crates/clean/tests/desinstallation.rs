//! Recherche des restes d'une application, sur un faux PC.

use std::fs;
use std::path::Path;

use goaway_clean::uninstall::{Leftover, discard, disposable, leftovers, orphan};
use goaway_core::apps::{App, Steam, collect};
use goaway_core::machine::{Machine, RawApp, UserFolder};

fn file(p: &Path) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, [1u8; 1000]).unwrap();
}

fn raw(id: &str, name: &str, publisher: &str, dir: Option<&Path>) -> RawApp {
    RawApp {
        id: id.into(),
        name: name.into(),
        publisher: Some(publisher.into()),
        install_location: dir.map(|d| d.to_string_lossy().into_owned()),
        uninstall: Some("x.exe".into()),
        declared_size: Some(1),
        ..RawApp::default()
    }
}

fn fake_pc(c: &Path) -> Machine {
    let u = c.join("Users/lea");
    for p in [
        // Hytale : le jeu et les mondes sont au même endroit.
        "Users/lea/AppData/Roaming/Hytale/install/release/jeu.pak",
        "Users/lea/AppData/Roaming/Hytale/UserData/Saves/monde/a",
        "Program Files/Hytale Launcher/desinstalle.log",
        "Users/lea/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Hytale Launcher.lnk",
        // Montage : deux applications du même éditeur.
        "Program Files/Studio Lune/Montage/reste.dll",
        "Program Files/Studio Lune/Son/son.exe",
        "Users/lea/AppData/Local/Studio Lune/Montage/cache/a",
        "Users/lea/AppData/Local/Studio Lune/Son/reglages",
        "Users/lea/AppData/Roaming/Montage/prefs",
        "Users/lea/AppData/Roaming/Montage Express/prefs",
        "ProgramData/Montage/licence",
        "Users/lea/Documents/Montage/film.prj",
        "Users/lea/Saved Games/Hytale/a",
        // À personne.
        "Users/lea/AppData/Local/Vieux Jeu/data",
        "Users/lea/AppData/Local/Google/Chrome/User Data/Default/Login Data",
        "Users/lea/AppData/Local/Microsoft/Edge/x",
        "Windows/System32/a.dll",
    ] {
        file(&c.join(p));
    }
    Machine {
        root: c.into(),
        windows: c.join("Windows"),
        program_files: vec![c.join("Program Files"), c.join("Program Files (x86)")],
        program_data: c.join("ProgramData"),
        users: c.join("Users"),
        local: u.join("AppData/Local"),
        local_low: u.join("AppData/LocalLow"),
        roaming: u.join("AppData/Roaming"),
        temp: u.join("AppData/Local/Temp"),
        folders: vec![(UserFolder::Documents, u.join("Documents")), (UserFolder::Desktop, u.join("Desktop"))],
        profile: u,
        apps: vec![
            raw("hytale", "Hytale Launcher", "Hypixel Studios Canada Inc.", Some(&c.join("Program Files/Hytale Launcher"))),
            raw("montage", "Montage 3.2 (x64)", "Studio Lune SAS", Some(&c.join("Program Files/Studio Lune/Montage"))),
            raw("son", "Son", "Studio Lune SAS", Some(&c.join("Program Files/Studio Lune/Son"))),
        ],
        now: 2_000_000_000,
        ..Machine::default()
    }
}

/// Retire une application de la liste, comme le ferait son programme de désinstallation.
fn uninstall(m: &mut Machine, id: &str) -> App {
    let gone = collect(m, &Steam::default()).into_iter().find(|a| a.id == format!("reg:{id}")).unwrap();
    m.apps.retain(|a| a.id != id);
    gone
}

fn search(m: &Machine, gone: &App) -> Vec<Leftover> {
    leftovers(m, &Steam::default(), gone)
}

/// Chemins relatifs au faux disque, avec leur case cochée ou non.
fn shown(c: &Path, list: &[Leftover]) -> Vec<(String, bool)> {
    let root = c.to_string_lossy().replace('/', "\\");
    let mut v: Vec<_> =
        list.iter().filter(|l| !l.path.starts_with("HKEY")).map(|l| (l.path.strip_prefix(&root).unwrap_or(&l.path).trim_start_matches('\\').replace('\\', "/"), l.sure)).collect();
    v.sort();
    v
}

#[test]
fn les_sauvegardes_sont_mises_a_part() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let gone = uninstall(&mut m, "hytale");
    let found = search(&m, &gone);
    let own = |v: &[(&str, bool)]| v.iter().map(|(p, s)| (p.to_string(), *s)).collect::<Vec<_>>();
    assert_eq!(
        shown(t.path(), &found),
        own(&[
            ("Program Files/Hytale Launcher", true),
            ("Users/lea/AppData/Roaming/Hytale/UserData", false),
            ("Users/lea/AppData/Roaming/Hytale/install", true),
            ("Users/lea/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Hytale Launcher.lnk", true),
            ("Users/lea/Saved Games/Hytale", false),
        ])
    );
    // Ce qui est coché d'office part, les mondes restent.
    let sure: Vec<Leftover> = found.into_iter().filter(|l| l.sure).collect();
    let done = discard(&m, &sure, t.path(), 0);
    assert_eq!((done.count, done.failed.len()), (3, 0));
    assert!(m.roaming.join("Hytale/UserData/Saves/monde/a").exists());
    assert!(!m.roaming.join("Hytale/install").exists());
}

#[test]
fn ne_touche_pas_aux_autres_applications_de_l_editeur() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let gone = uninstall(&mut m, "montage");
    let found = shown(t.path(), &search(&m, &gone));
    let own = |v: &[(&str, bool)]| v.iter().map(|(p, s)| (p.to_string(), *s)).collect::<Vec<_>>();
    assert_eq!(
        found,
        own(&[
            ("Program Files/Studio Lune/Montage", true),
            ("ProgramData/Montage", true),
            ("Users/lea/AppData/Local/Studio Lune/Montage", true),
            ("Users/lea/AppData/Roaming/Montage", true),
            ("Users/lea/AppData/Roaming/Montage Express", false),
            ("Users/lea/Documents/Montage", false),
        ])
    );
}

#[test]
fn laisse_ce_qui_sert_encore() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    // Une autre application porte le même nom, et un programme tourne encore.
    m.apps.push(raw("montage2", "Montage", "Autre", None));
    m.running = vec![goaway_core::key::path_key(&t.path().join("Program Files/Studio Lune/Montage/reste.dll"))];
    let gone = uninstall(&mut m, "montage");
    let found = shown(t.path(), &search(&m, &gone));
    assert!(!found.iter().any(|(p, _)| p.ends_with("Roaming/Montage") || p.starts_with("Program Files") || p.starts_with("ProgramData")), "{found:?}");
}

#[test]
fn le_rapport_suit_la_desinstallation() {
    use goaway_core::scan::Progress;
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let big = |p: &Path, mo: usize| fs::write(p, vec![1u8; mo * 1024 * 1024]).unwrap();
    big(&m.roaming.join("Hytale/install/release/jeu.pak"), 120);
    big(&t.path().join("Program Files/Hytale Launcher/lanceur.exe"), 2);
    (m.total, m.free) = (1 << 30, 1 << 29);
    let report = goaway_core::analyse(&m, &Progress::default(), None).unwrap();
    let data = report.items.iter().find(|i| i.label == "Hytale").unwrap();
    assert_eq!((data.app.as_deref(), data.orphan), (Some("reg:hytale"), false));
    let mut report = serde_json::to_value(&report).unwrap();

    let gone = uninstall(&mut m, "hytale");
    let sure: Vec<Leftover> = search(&m, &gone).into_iter().filter(|l| l.sure).collect();
    discard(&m, &sure, t.path(), 0);
    let touched = [m.roaming.join("Hytale/install"), t.path().join("Program Files/Hytale Launcher")];
    goaway_core::after_uninstall(&mut report, Some(&gone.id), &touched).unwrap();
    let free = m.free + 122 * 1024 * 1024;
    goaway_core::after_cleaning(&mut report, &[], free).unwrap();

    let items = report["items"].as_array().unwrap();
    assert!(!report["apps"].as_array().unwrap().iter().any(|a| a["id"] == "reg:hytale"));
    assert!(!items.iter().any(|i| i["id"] == "app:reg:hytale"));
    // Il reste les mondes : mille octets.
    assert_eq!(items.iter().find(|i| i["label"] == "Hytale").unwrap()["bytes"], 1000);
    assert_eq!(items.iter().map(|i| i["bytes"].as_u64().unwrap()).sum::<u64>(), m.total - free);
}

#[test]
fn un_orphelin_doit_vraiment_l_etre() {
    let t = tempfile::tempdir().unwrap();
    let m = fake_pc(t.path());
    let orphan = |m: &Machine, p: &Path| orphan(m, &Steam::default(), p);
    assert!(orphan(&m, &m.local.join("Vieux Jeu")));
    for no in [
        m.local.join("Google"),
        m.local.join("Google/Chrome"),
        m.local.join("Microsoft"),
        m.local.join("Studio Lune"),
        m.local.join("Absent"),
        m.roaming.join("Hytale"),
        m.roaming.join("Montage"),
        m.profile.join("Documents"),
        m.local.clone(),
        m.windows.join("System32"),
        t.path().join("Program Files/Studio Lune"),
    ] {
        assert!(!orphan(&m, &no), "{}", no.display());
    }
}

#[test]
fn le_second_avis_protege_les_dossiers_importants() {
    let t = tempfile::tempdir().unwrap();
    let m = fake_pc(t.path());
    for no in [
        &m.root,
        &m.windows,
        &m.users,
        &m.profile,
        &m.local,
        &m.roaming,
        &m.program_data,
        &m.program_files[0],
        &m.windows.join("System32"),
        &m.profile.join("Documents"),
        &m.profile.join("AppData"),
    ] {
        assert!(!disposable(&m, no), "{}", no.display());
    }
    assert!(disposable(&m, &m.roaming.join("Hytale")));
    // Même si une liste demandait de jeter le compte entier, rien ne part.
    let gone = uninstall(&mut m.clone(), "hytale");
    let mut bad = search(&m, &gone);
    bad.truncate(1);
    bad[0].target = goaway_clean::uninstall::Target::Path(m.profile.clone());
    assert_eq!(discard(&m, &bad, t.path(), 0).failed.len(), 1);
    assert!(m.profile.join("Documents").exists());
}

/// Un installateur de module audio déclare le dossier commun comme le sien.
#[test]
fn les_modules_des_autres_restent() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let vst = t.path().join("Program Files/Common Files/VST3");
    for p in ["Reverbe.vst3/x", "Echo.vst3/x", "Presets/a", "Choeur.vst3/x"] {
        file(&vst.join(p));
    }
    m.apps.push(raw("reverbe", "Reverbe version 1.1", "Studio Son", Some(&vst)));
    let gone = uninstall(&mut m, "reverbe");
    assert_eq!(gone.location, None);
    assert!(search(&m, &gone).is_empty());
    // Même si la liste venait d'ailleurs, le second avis refuse.
    assert!(!disposable(&m, &vst));
}

/// Même principe avec un dossier commun que GoAway ne connaît pas d'avance.
#[test]
fn un_dossier_commun_inconnu_n_est_pas_coche() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let common = t.path().join("Program Files/Rangement");
    for p in ["Pinceau/a", "Gomme/a", "Crayon/Saves/a", "commun.dll"] {
        file(&common.join(p));
    }
    m.apps.push(raw("pinceau", "Pinceau", "A", Some(&common)));
    let seul = uninstall(&mut m.clone(), "pinceau");
    let found = search(&Machine { apps: m.apps.iter().filter(|a| a.id != "pinceau").cloned().collect(), ..m.clone() }, &seul);
    assert!(!found.is_empty() && found.iter().all(|l| !l.sure), "{found:?}");
    // Un autre programme y est installé : on n'en propose pas même un morceau.
    m.apps.push(raw("gomme", "Gomme", "B", Some(&common.join("Gomme"))));
    let gone = uninstall(&mut m, "pinceau");
    assert!(search(&m, &gone).is_empty());
    // Deux autres éditeurs y sont installés : ce dossier n'est à personne.
    m.apps.push(raw("crayon", "Crayon", "C", Some(&common.join("Crayon"))));
    m.apps.push(raw("pinceau", "Pinceau", "A", Some(&common)));
    assert_eq!(uninstall(&mut m, "pinceau").location, None);
}

/// Tout ce qui prouve qu'un programme est encore là protège son dossier.
#[test]
fn un_programme_encore_la_n_a_pas_d_orphelin() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let data = |n: &str| m.roaming.join(n).join("donnees");
    for n in ["app.auteur.hytale", "CielGame", "Verger", "Ruche", "com.auteur.lampe", "Recent"] {
        file(&data(n));
    }
    let free = |m: &Machine, n: &str| orphan(m, &Steam::default(), &m.roaming.join(n));
    assert!(!free(&m, "app.auteur.hytale"));
    for n in ["CielGame", "Verger", "Ruche", "com.auteur.lampe", "Recent"] {
        assert!(free(&m, n), "{n}");
    }
    // Installé sur un autre disque.
    m.apps.push(raw("ciel", "Ciel", "Z", Some(Path::new("/autre/Ciel"))));
    // Seulement un raccourci dans le menu Démarrer.
    file(&m.roaming.join("Microsoft/Windows/Start Menu/Programs/Outils/Verger.lnk"));
    // Seulement un dossier de Program Files.
    file(&t.path().join("Program Files/Ruche/ruche.exe"));
    // Seulement ouvert en ce moment, sans installation.
    m.running = vec!["c:/cles/lampe.exe".into()];
    for n in ["CielGame", "Verger", "Ruche", "com.auteur.lampe"] {
        assert!(!free(&m, n), "{n}");
    }
    // Utilisé ce mois-ci.
    assert!(free(&m, "Recent"));
    m.now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    assert!(!free(&m, "Recent"));
}

/// Une application d'un autre disque porte le même nom : ses données ne sont pas un reste.
#[test]
fn les_autres_disques_comptent() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    m.apps.push(raw("montage-d", "Montage", "Autre", Some(Path::new("/autre/Montage"))));
    let gone = uninstall(&mut m, "montage");
    assert!(!collect(&m, &Steam::default()).iter().any(|a| a.name == "Montage"));
    let found = shown(t.path(), &search(&m, &gone));
    assert!(!found.iter().any(|(p, _)| p.ends_with("Roaming/Montage") || p.starts_with("ProgramData")), "{found:?}");
}
