//! Analyse complète d'un faux PC, construit dans un dossier temporaire.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use goaway_core::accounting::Category;
use goaway_core::apps::{Kind, SizeFrom};
use goaway_core::history::History;
use goaway_core::machine::{Machine, RawApp, UserFolder};
use goaway_core::scan::Progress;
use goaway_core::{Report, analyse};

const MO: u64 = 1024 * 1024;

/// Fichier « à trous » : grande taille, sans remplir le disque des tests.
fn file(p: &Path, mo: u64) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::File::create(p).unwrap().set_len(mo * MO).unwrap();
}

fn fake_pc(c: &Path) -> Machine {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let u = c.join("Users/lea");
    let steam = c.join("Program Files (x86)/Steam");
    file(&steam.join("steam.exe"), 100);
    file(&steam.join("steamapps/common/Citadelle/data.pak"), 2000);
    file(&steam.join("steamapps/common/Rallye/data.pak"), 3000);
    file(&steam.join("steamapps/shadercache/11/x"), 50);
    file(&steam.join("steamapps/shadercache/12/x"), 70);
    let manifest = |id: u32, name: &str, played: i64| {
        fs::write(
            steam.join(format!("steamapps/appmanifest_{id}.acf")),
            format!("\"AppState\"\n{{\n\"appid\" \"{id}\"\n\"name\" \"{name}\"\n\"installdir\" \"{name}\"\n\"LastPlayed\" \"{played}\"\n}}"),
        )
        .unwrap()
    };
    manifest(11, "Citadelle", now - 240 * 86_400);
    manifest(12, "Rallye", now - 86_400);
    file(&c.join("Program Files/Montage/bin/montage.exe"), 400);
    file(&c.join("Program Files/Inconnu/x"), 30);
    file(&c.join("Windows/System32/gros.dll"), 900);
    file(&u.join("Videos/film.mkv"), 1500);
    file(&u.join("Documents/a.pdf"), 10);
    file(&u.join("notes.txt"), 1);
    file(&u.join("AppData/Roaming/discord/Cache/f"), 60);
    file(&u.join("AppData/Roaming/discord/base"), 5);
    file(&c.join("Projets/x"), 20);
    file(&c.join("pagefile.sys"), 800);
    let raw = |id: &str, name: &str, dir: &Path| RawApp { id: id.into(), name: name.into(), install_location: Some(dir.to_string_lossy().into_owned()), ..RawApp::default() };
    Machine {
        root: c.into(),
        // 1 000 Mo invisibles (points de restauration) en plus des fichiers créés.
        total: 20_000 * MO,
        free: 20_000 * MO - 8_946 * MO - 1_000 * MO,
        windows: c.join("Windows"),
        program_files: vec![c.join("Program Files"), c.join("Program Files (x86)")],
        program_data: c.join("ProgramData"),
        users: c.join("Users"),
        local: u.join("AppData/Local"),
        local_low: u.join("AppData/LocalLow"),
        roaming: u.join("AppData/Roaming"),
        temp: u.join("AppData/Local/Temp"),
        folders: vec![(UserFolder::Videos, u.join("Videos")), (UserFolder::Documents, u.join("Documents"))],
        steam: Some(steam.clone()),
        store: vec![],
        apps: vec![
            raw("Steam", "Steam", &steam),
            raw("Steam App 11", "Citadelle", &steam.join("steamapps/common/Citadelle")),
            raw("m", "Montage", &c.join("Program Files/Montage")),
        ],
        launches: vec![],
        running: vec![],
        profile: u,
        now,
    }
}

fn mo(r: &Report, id: &str) -> Option<u64> {
    // Les manifestes ajoutent quelques octets : on arrondit au Mo.
    r.items.iter().find(|i| i.id == id).map(|i| (i.bytes + MO / 2) / MO)
}

#[test]
fn chaque_octet_est_compte_une_fois() {
    let t = tempfile::tempdir().unwrap();
    let m = fake_pc(t.path());
    let r = analyse(&m, &Progress::default(), None).unwrap();

    assert_eq!(r.items.iter().map(|i| i.bytes).sum::<u64>(), m.total - m.free, "la somme doit donner l'espace occupé");

    assert_eq!(mo(&r, "app:steam:11"), Some(2000));
    assert_eq!(mo(&r, "app:steam:12"), Some(3000));
    // Steam sans ses jeux ni le cache de Citadelle, mais avec celui de Rallye, gardé.
    assert_eq!(mo(&r, "app:reg:steam"), Some(170));
    assert_eq!(mo(&r, "cache:shaders-steam"), Some(50));
    assert_eq!(mo(&r, "cache:caches-applis"), Some(60));
    assert_eq!(mo(&r, "donnees-applis"), Some(5));
    assert_eq!(mo(&r, "app:reg:m"), Some(400));
    assert_eq!(mo(&r, "autres-programmes"), Some(30));
    assert_eq!(mo(&r, "dossier:videos"), Some(1500));
    assert_eq!(mo(&r, "compte"), Some(1));
    assert_eq!(mo(&r, "racine:projets"), Some(20));
    assert_eq!(mo(&r, "memoire-virtuelle"), Some(800));
    // Windows, et à part ce qu'on ne peut pas lire.
    assert_eq!((mo(&r, "windows-systeme"), mo(&r, "protege")), (Some(900), Some(1000)));
}

#[test]
fn les_gros_dossiers_partages_sont_detailles() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    file(&m.local.join("Medal/clip.mp4"), 300);
    file(&m.local.join("Petit/x"), 50);
    file(&m.local.join("Packages/SpotifyAB.SpotifyMusic_zpdnekdrzrea0/x"), 200);
    file(&m.temp.join("recent"), 400);
    file(&m.roaming.join("discord/autre"), 115);
    file(&m.program_data.join("Microsoft/Recherche/x"), 150);
    file(&m.profile.join(".gradle/x"), 120);
    m.free -= 1335 * MO;
    let r = analyse(&m, &Progress::default(), None).unwrap();
    assert_eq!(r.items.iter().map(|i| i.bytes).sum::<u64>(), m.total - m.free, "la somme doit donner l'espace occupé");
    let get = |label: &str| r.items.iter().find(|i| i.label == label).map(|i| ((i.bytes + MO / 2) / MO, i.category, i.detail.clone().unwrap_or_default()));
    assert_eq!(get("Medal"), Some((300, Category::Apps, r"AppData\Local\Medal".into())));
    assert_eq!(get("SpotifyMusic"), Some((200, Category::Apps, r"AppData\Local\Packages\SpotifyAB.SpotifyMusic_zpdnekdrzrea0".into())));
    assert_eq!(get("Microsoft Recherche"), Some((150, Category::Apps, r"ProgramData\Microsoft\Recherche".into())));
    assert_eq!(get(".gradle"), Some((120, Category::Files, r"Dossier du compte\.gradle".into())));
    // Le cache de Discord est compté avec les caches, pas une seconde fois ici.
    assert_eq!(get("discord").map(|i| i.0), Some(120));
    assert_eq!(mo(&r, "cache:caches-applis"), Some(60));
    // Les petits dossiers et les fichiers temporaires récents restent ensemble.
    assert_eq!(mo(&r, "donnees-applis"), Some(450));
    assert_eq!(mo(&r, "compte"), Some(1));
    let medal = r.items.iter().find(|i| i.label == "Medal").unwrap();
    assert!(Path::new(medal.location.as_ref().unwrap()).is_dir());
}

#[test]
fn les_blocs_d_une_meme_marque_vont_ensemble() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let pf = t.path().join("Program Files");
    for p in [
        pf.join("Nacre/Son/a"),
        pf.join("Nacre/Image/a"),
        m.local.join("Nacre"),
        m.program_data.join("Nacre Corporation"),
        // Une appli et ses données.
        pf.join("Lampe/a"),
        m.roaming.join("app.auteur.lampe"),
        m.local.join("Lampe"),
        // Un jeu et ses données.
        pf.join("Tournoi/a"),
        m.local.join("Tournoi"),
        // Le même inconnu à deux endroits, puis un inconnu seul.
        m.local.join("Mystere"),
        m.roaming.join("Mystere"),
        m.roaming.join("Seul"),
    ] {
        file(&p.join("x"), 110);
    }
    m.free -= 12 * 110 * MO;
    let raw = |name: &str, maker: &str, dir: &str| RawApp {
        id: name.into(),
        name: name.into(),
        publisher: Some(maker.into()),
        install_location: Some(pf.join(dir).to_string_lossy().into_owned()),
        ..RawApp::default()
    };
    m.apps.extend([
        raw("Son", "Nacre Corporation", "Nacre/Son"),
        raw("Image", "Nacre Corporation", "Nacre/Image"),
        raw("Lampe version 2.1", "Atelier B.V.", "Lampe"),
        raw("Tournoi", "Mojang AB", "Tournoi"),
    ]);
    let r = analyse(&m, &Progress::default(), None).unwrap();
    assert_eq!(r.items.iter().map(|i| i.bytes).sum::<u64>(), m.total - m.free);
    let group = |name: &str| {
        let of: Vec<_> = r.items.iter().filter(|i| i.group.as_deref() == Some(name)).collect();
        (of.len(), of.iter().all(|i| i.category == Category::Games))
    };
    assert_eq!(group("Nacre"), (4, false), "{:#?}", r.items);
    assert_eq!(group("Lampe"), (3, false));
    assert_eq!(group("Tournoi"), (2, true));
    assert_eq!(group("Mystere"), (2, false));
    assert!(r.items.iter().filter(|i| i.label == "Seul").all(|i| i.group.is_none() && !i.orphan));
    assert_eq!(r.apps.iter().find(|a| a.name.starts_with("Lampe")).map(|a| (a.bytes / MO, a.data / MO)), Some((110, 220)));

    // Un mois plus tard, les dossiers sans programme deviennent des restes à examiner.
    m.now += 40 * 86_400;
    let r = analyse(&m, &Progress::default(), None).unwrap();
    let remains: Vec<_> = r.items.iter().filter(|i| i.group.as_deref() == Some("Restes d’applications")).map(|i| (i.label.as_str(), i.category)).collect();
    assert_eq!(remains.iter().map(|r| r.0).collect::<Vec<_>>(), vec!["Mystere", "Mystere", "Seul"]);
    assert!(remains.iter().all(|r| r.1 == Category::Review));
}

/// Un module audio rangé dans le dossier commun ne doit pas hériter de ceux des autres.
#[test]
fn les_modules_audio_ont_chacun_leur_bloc() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let vst = t.path().join("Program Files/Common Files/VST3");
    file(&vst.join("Choeur.vst3/Contents/x"), 400);
    file(&vst.join("Petit.vst3/x"), 120);
    file(&vst.join("Mini.vst3/x"), 10);
    file(&vst.join("Studio Son/Echo/x"), 30);
    m.free -= 560 * MO;
    let raw = |name: &str, dir: std::path::PathBuf| RawApp { id: name.into(), name: name.into(), install_location: Some(dir.to_string_lossy().into_owned()), ..RawApp::default() };
    m.apps.extend([raw("Echo", vst.join("Studio Son")), raw("Choeur version 1.1", vst.clone())]);
    let r = analyse(&m, &Progress::default(), None).unwrap();
    assert_eq!(r.items.iter().map(|i| i.bytes).sum::<u64>(), m.total - m.free);
    let get = |label: &str| r.items.iter().find(|i| i.label == label).map(|i| (i.bytes / MO, i.app.as_deref()));
    assert_eq!(get("Choeur"), Some((400, Some("reg:choeur version 1.1"))));
    assert_eq!(get("Petit"), Some((120, None)));
    assert_eq!(get("Modules audio"), Some((10, None)));
    assert_eq!(get("Echo"), Some((30, None)));
    assert_eq!(r.apps.iter().find(|a| a.name == "Echo").map(|a| a.data), Some(0));
}

#[test]
fn windows_est_detaille() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let w = &m.windows;
    for (p, mo) in [
        ("System32/DriverStore/FileRepository/x/a", 300),
        ("WinSxS/ancien/a", 200),
        ("Installer/a.msi", 40),
        ("LiveKernelReports/a.dmp", 60),
        ("MEMORY.DMP", 500),
        ("Minidump/a", 1),
    ] {
        file(&w.join(p), mo);
    }
    file(&t.path().join("$WinREAgent/x"), 10);
    m.free -= 1111 * MO;
    let r = analyse(&m, &Progress::default(), None).unwrap();
    assert_eq!(r.items.iter().map(|i| i.bytes).sum::<u64>(), m.total - m.free);
    let parts = ["pilotes", "reserve", "installateurs", "plantages", "systeme", "niveau"].map(|p| mo(&r, &format!("windows-{p}")));
    assert_eq!(parts, [Some(300), Some(200), Some(40), Some(561), Some(900), Some(10)]);
    assert_eq!(mo(&r, "protege"), Some(1000));

    // Après un nettoyage de Windows, la carte reste juste sans relire le disque.
    let mut after = serde_json::to_value(&r).unwrap();
    goaway_core::after_windows(&mut after, &[("windows-pilotes", 250 * MO), ("windows-plantages", 900 * MO), ("protege", 400 * MO), ("absent", 5)]).unwrap();
    let free = m.free + (250 + 561 + 400) * MO;
    goaway_core::after_cleaning(&mut after, &r.caches, free).unwrap();
    let get = |id: &str| after["items"].as_array().unwrap().iter().find(|i| i["id"] == id).map(|i| (i["bytes"].as_u64().unwrap() + MO / 2) / MO);
    assert_eq!((get("windows-pilotes"), get("windows-plantages"), get("protege")), (Some(50), None, Some(600)));
    assert_eq!(after["items"].as_array().unwrap().iter().map(|i| i["bytes"].as_u64().unwrap()).sum::<u64>(), m.total - free);
}

#[cfg(unix)]
#[test]
fn une_appli_du_store_se_mesure_meme_si_son_dossier_est_cache() {
    use goaway_core::apps::Way;
    use goaway_core::machine::StoreApp;
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    // Le dossier des applis du Store est sur le disque, mais pas dans l'analyse.
    let place = t.path().join("Program Files/WindowsApps");
    let elsewhere = tempfile::tempdir().unwrap();
    file(&elsewhere.path().join("Studio.Dessin_1/dessin.exe"), 40);
    fs::create_dir_all(t.path().join("Program Files")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), &place).unwrap();
    file(&m.local.join("Packages/Studio.Dessin_8wekyb3d8bbwe/x"), 110);
    m.free -= 150 * MO;
    m.store = vec![StoreApp {
        id: "Studio.Dessin".into(),
        family: "Studio.Dessin_8wekyb3d8bbwe".into(),
        name: Some("Dessin".into()),
        path: place.join("Studio.Dessin_1").to_string_lossy().into_owned(),
        ..StoreApp::default()
    }];
    let r = analyse(&m, &Progress::default(), None).unwrap();
    assert_eq!(r.items.iter().map(|i| i.bytes).sum::<u64>(), m.total - m.free);
    let a = r.apps.iter().find(|a| a.name == "Dessin").unwrap();
    assert_eq!((a.bytes / MO, a.way), (40, Way::Store));
    assert_eq!(mo(&r, "app:store:studio.dessin_8wekyb3d8bbwe"), Some(40));
    let data = r.items.iter().find(|i| i.detail.as_deref().is_some_and(|d| d.ends_with("Studio.Dessin_8wekyb3d8bbwe"))).unwrap();
    assert_eq!((data.app.as_deref(), data.orphan), (Some("store:studio.dessin_8wekyb3d8bbwe"), false));
}

#[test]
fn jeu_abandonne_a_examiner() {
    let t = tempfile::tempdir().unwrap();
    let r = analyse(&fake_pc(t.path()), &Progress::default(), None).unwrap();
    let cat = |id: &str| r.items.iter().find(|i| i.id == id).unwrap().category;
    assert_eq!(cat("app:steam:11"), Category::Review);
    assert_eq!(cat("app:steam:12"), Category::Games);
    // Aucune trace d'utilisation : surtout ne pas conclure « inutilisée ».
    assert_eq!(cat("app:reg:m"), Category::Apps);
    let names: Vec<_> = r.apps.iter().map(|a| (a.name.as_str(), a.kind, a.size_from)).collect();
    assert_eq!(
        names,
        vec![
            ("Rallye", Kind::Game, SizeFrom::Measured),
            ("Citadelle", Kind::Game, SizeFrom::Measured),
            ("Montage", Kind::Software, SizeFrom::Measured),
            ("Steam", Kind::Software, SizeFrom::Measured)
        ]
    );
}

#[test]
fn l_analyse_ne_modifie_rien() {
    fn snapshot(p: &Path, out: &mut Vec<(String, u64, SystemTime)>) {
        for e in fs::read_dir(p).unwrap().flatten() {
            // Pas `e.metadata()` : dans une liste, Windows donne parfois la date d'un dossier en retard.
            let m = fs::metadata(e.path()).unwrap();
            out.push((e.path().to_string_lossy().into_owned(), m.len(), m.modified().unwrap()));
            if m.is_dir() {
                snapshot(&e.path(), out);
            }
        }
    }
    let t = tempfile::tempdir().unwrap();
    let m = fake_pc(t.path());
    let (mut before, mut after) = (vec![], vec![]);
    snapshot(t.path(), &mut before);
    analyse(&m, &Progress::default(), None).unwrap();
    snapshot(t.path(), &mut after);
    before.sort();
    after.sort();
    assert_eq!(before, after);
}

#[test]
fn dit_ce_qui_a_grossi() {
    let t = tempfile::tempdir().unwrap();
    let mut m = fake_pc(t.path());
    let mut h = History::in_memory().unwrap();
    let first = analyse(&m, &Progress::default(), Some(&mut h)).unwrap();
    assert_eq!(first.trend.since, None);
    file(&m.roaming.join("discord/Cache/g"), 500);
    m.now += 7 * 86_400;
    m.free -= 500 * MO;
    let second = analyse(&m, &Progress::default(), Some(&mut h)).unwrap();
    assert_eq!(second.trend.since, Some(first.at));
    assert_eq!(second.trend.free_delta, -500 * MO as i64);
    let c = &second.trend.changes;
    assert_eq!((c.len(), c[0].id.as_str(), c[0].category), (1, "cache:caches-applis", Category::Removable));
}

#[test]
fn un_disque_sans_windows() {
    let (c, d) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    file(&d.path().join("Films/a.mkv"), 300);
    let m = Machine { root: d.path().into(), total: 1000 * MO, free: 600 * MO, ..fake_pc(c.path()) };
    let r = analyse(&m, &Progress::default(), None).unwrap();
    assert_eq!((mo(&r, "racine:films"), mo(&r, "protege"), mo(&r, "windows-systeme")), (Some(300), Some(100), None));
    // Les applis et les caches de C: ne concernent pas ce disque.
    assert!(r.apps.is_empty() && r.caches.is_empty(), "{:?}", r.apps);
}
