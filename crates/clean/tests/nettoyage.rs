//! Nettoyages complets d'un faux PC. Ces tests suppriment vraiment des fichiers, dans un
//! dossier temporaire créé pour l'occasion.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use goaway_clean::{Outcome, Request, allowed, clean, open_apps};
use goaway_core::apps::{Steam, read_steam};
use goaway_core::caches::measure;
use goaway_core::key::path_key;
use goaway_core::machine::{Machine, UserFolder};
use goaway_core::scan::Progress;

const DAY: u64 = 86_400;
const SAFE: [&str; 7] = ["shaders-nvidia", "shaders-steam", "shaders-autres", "navigateurs", "caches-applis", "temporaires", "plantages"];

fn file(p: &Path) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, [1u8; 1000]).unwrap();
}

/// Les fichiers sont créés maintenant, et le PC se croit 200 jours plus tard : ils sont
/// donc tous vieux, sauf ceux passés à [`touch`].
fn fake_pc(c: &Path) -> (Machine, Steam) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() + 200 * DAY;
    let u = c.join("Users/lea");
    let steam = c.join("Program Files (x86)/Steam");
    for (id, name, played) in [(11, "Citadelle", now - 150 * DAY), (12, "Rallye", now - DAY)] {
        file(&steam.join(format!("steamapps/shadercache/{id}/fozpipelinesv6/x")));
        file(&steam.join(format!("steamapps/common/{name}/data.pak")));
        fs::write(
            steam.join(format!("steamapps/appmanifest_{id}.acf")),
            format!("\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{name}\" \"installdir\" \"{name}\" \"LastPlayed\" \"{played}\" }}"),
        )
        .unwrap();
    }
    file(&steam.join("steamapps/shadercache/99/x"));
    for p in [
        "Documents/rapport.docx",
        "Downloads/vieux.zip",
        "AppData/Local/Temp/vieux.tmp",
        "AppData/Local/Temp/Export/a/b/c.mov",
        "AppData/Local/Temp/Installation/neuf.msi",
        "AppData/Local/Temp/Installation/vieux.cab",
        "AppData/Local/NVIDIA/DXCache/vieux.nvph",
        "AppData/Local/NVIDIA/DXCache/neuf.nvph",
        "AppData/Local/NVIDIA/reglages.json",
        "AppData/Local/CrashDumps/a.dmp",
        "AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Cache/Cache_Data/f_1",
        "AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Login Data",
        "AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/History",
        "AppData/Roaming/discord/Cache/Cache_Data/d",
        "AppData/Roaming/discord/Local Storage/leveldb/compte",
        "AppData/Local/Jeu/Saved/SaveGames/partie.sav",
    ] {
        file(&u.join(p));
    }
    for p in ["Windows/System32/a.dll", "Windows/SoftwareDistribution/Download/x", "Windows.old/x", "$Recycle.Bin/S-1-5/x", "ProgramData/Cache/x"] {
        file(&c.join(p));
    }
    let m = Machine {
        root: c.into(),
        total: 10_000_000,
        free: 1_000_000,
        windows: c.join("Windows"),
        program_files: vec![c.join("Program Files"), c.join("Program Files (x86)")],
        program_data: c.join("ProgramData"),
        users: c.join("Users"),
        local: u.join("AppData/Local"),
        local_low: u.join("AppData/LocalLow"),
        roaming: u.join("AppData/Roaming"),
        temp: u.join("AppData/Local/Temp"),
        folders: vec![(UserFolder::Documents, u.join("Documents")), (UserFolder::Downloads, u.join("Downloads"))],
        steam: Some(steam.clone()),
        profile: u,
        now: now as i64,
        ..Machine::default()
    };
    touch(&m, &m.temp.join("Installation/neuf.msi"));
    touch(&m, &m.local.join("NVIDIA/DXCache/neuf.nvph"));
    (m, read_steam(&steam))
}

/// Modifié il y a une heure, vu du faux PC.
fn touch(m: &Machine, p: &Path) {
    let at = UNIX_EPOCH + Duration::from_secs(m.now as u64 - 3600);
    fs::File::options().write(true).open(p).unwrap().set_modified(at).unwrap();
}

/// Tout ce qui existe, sans suivre les liens.
fn all(root: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, p: &Path, out: &mut BTreeSet<String>) {
        for e in fs::read_dir(p).unwrap().flatten() {
            out.insert(e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            if e.file_type().unwrap().is_dir() {
                walk(root, &e.path(), out);
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out);
    out
}

fn run(m: &Machine, steam: &Steam, caches: &[&str], keep: &[&str]) -> Outcome {
    let own = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    clean(m, steam, &Request { caches: &own(caches), keep: &own(keep) }, &Progress::default())
}

#[test]
fn ne_supprime_que_ce_qui_est_annonce() {
    let t = tempfile::tempdir().unwrap();
    let (m, steam) = fake_pc(t.path());
    let before = all(t.path());
    let promised: u64 = measure(&m, &steam).iter().filter(|c| c.safe).map(|c| c.removable).sum();

    let done = run(&m, &steam, &SAFE, &[]);

    let gone: Vec<String> = before.difference(&all(t.path())).cloned().collect();
    assert_eq!(
        gone,
        [
            "Program Files (x86)/Steam/steamapps/shadercache/11/fozpipelinesv6",
            "Program Files (x86)/Steam/steamapps/shadercache/11/fozpipelinesv6/x",
            "Program Files (x86)/Steam/steamapps/shadercache/99/x",
            "Users/lea/AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Cache/Cache_Data",
            "Users/lea/AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Cache/Cache_Data/f_1",
            "Users/lea/AppData/Local/CrashDumps/a.dmp",
            "Users/lea/AppData/Local/NVIDIA/DXCache/vieux.nvph",
            "Users/lea/AppData/Local/Temp/Export",
            "Users/lea/AppData/Local/Temp/Export/a",
            "Users/lea/AppData/Local/Temp/Export/a/b",
            "Users/lea/AppData/Local/Temp/Export/a/b/c.mov",
            "Users/lea/AppData/Local/Temp/Installation/vieux.cab",
            "Users/lea/AppData/Local/Temp/vieux.tmp",
            "Users/lea/AppData/Roaming/discord/Cache/Cache_Data",
            "Users/lea/AppData/Roaming/discord/Cache/Cache_Data/d",
        ]
    );
    assert_eq!((done.files, done.bytes, done.left_files, done.stopped), (9, promised, 0, false));
    // Il ne reste rien à proposer.
    assert_eq!(measure(&m, &steam).iter().filter(|c| c.safe).map(|c| c.removable).sum::<u64>(), 0);
}

#[test]
fn ce_qui_est_a_verifier_n_est_jamais_supprime() {
    let t = tempfile::tempdir().unwrap();
    let (m, steam) = fake_pc(t.path());
    let before = all(t.path());
    let done = run(&m, &steam, &["corbeille", "telechargements", "windows-old", "windows-update", "inconnu", "../Documents", ""], &[]);
    assert_eq!((done.files, all(t.path())), (0, before));
    assert_eq!(run(&m, &steam, &[], &[]).files, 0);
}

#[test]
fn garde_ce_qu_on_demande_de_garder() {
    let t = tempfile::tempdir().unwrap();
    let (m, steam) = fake_pc(t.path());
    let done = run(&m, &steam, &["temporaires"], &["EXPORT"]);
    assert!(m.temp.join("Export/a/b/c.mov").exists());
    assert!(!m.temp.join("vieux.tmp").exists());
    assert_eq!(done.files, 2);
}

#[test]
fn laisse_les_programmes_ouverts() {
    let t = tempfile::tempdir().unwrap();
    let (mut m, steam) = fake_pc(t.path());
    m.running = vec!["c:/program files/bravesoftware/brave.exe".into(), path_key(&m.temp.join("Export/a/b/c.mov"))];
    let (caches, keep) = (SAFE.map(String::from), []);
    assert_eq!(open_apps(&m, &steam, &Request { caches: &caches, keep: &keep }), vec!["Brave"]);
    let done = run(&m, &steam, &SAFE, &[]);
    assert_eq!(done.open, vec!["Brave"]);
    assert!(m.local.join("BraveSoftware/Brave-Browser/User Data/Default/Cache/Cache_Data/f_1").exists());
    assert!(m.temp.join("Export/a/b/c.mov").exists());
    assert!(!m.roaming.join("discord/Cache/Cache_Data").exists());
}

fn link(target: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
    #[cfg(windows)]
    {
        let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &win(at), &win(target)]).output().unwrap();
        assert!(made.status.success() && at.symlink_metadata().is_ok(), "{made:?}");
    }
}

#[test]
fn ne_suit_aucun_lien() {
    let t = tempfile::tempdir().unwrap();
    let (m, steam) = fake_pc(t.path());
    let documents = m.profile.join("Documents");
    link(&documents, &m.temp.join("lien"));
    fs::create_dir_all(m.temp.join("Export/x")).unwrap();
    link(&documents, &m.temp.join("Export/x/lien"));
    // Le cache lui-même remplacé par un lien.
    fs::remove_dir_all(m.local.join("CrashDumps")).unwrap();
    link(&documents, &m.local.join("CrashDumps"));
    run(&m, &steam, &SAFE, &[]);
    assert!(documents.join("rapport.docx").exists());
}

#[cfg(windows)]
#[test]
fn laisse_un_fichier_ouvert_et_supprime_un_fichier_en_lecture_seule() {
    use std::os::windows::fs::OpenOptionsExt;
    let t = tempfile::tempdir().unwrap();
    let (m, steam) = fake_pc(t.path());
    // Ouvert de la façon la plus permissive : même la suppression serait acceptée.
    let open = fs::OpenOptions::new().read(true).share_mode(7).open(m.temp.join("Export/a/b/c.mov")).unwrap();
    let locked = m.temp.join("vieux.tmp");
    let mut rights = fs::metadata(&locked).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&locked, rights).unwrap();
    let done = run(&m, &steam, &["temporaires"], &[]);
    assert_eq!((done.files, done.left_files, done.left_bytes), (2, 1, 1000));
    assert!(m.temp.join("Export/a/b/c.mov").exists() && !locked.exists());
    drop(open);
    assert_eq!(run(&m, &steam, &["temporaires"], &[]).files, 1);
}

#[test]
fn s_arrete_quand_on_le_demande() {
    let t = tempfile::tempdir().unwrap();
    let (m, steam) = fake_pc(t.path());
    let before = all(t.path());
    let p = Progress::default();
    p.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let done = clean(&m, &steam, &Request { caches: &SAFE.map(String::from), keep: &[] }, &p);
    assert_eq!((done.stopped, done.files, all(t.path())), (true, 0, before));
}

#[test]
fn le_second_avis_refuse_les_dossiers_importants() {
    let u = PathBuf::from("C:/Users/cache");
    let m = Machine {
        root: "C:/".into(),
        windows: "C:/Windows".into(),
        users: "C:/Users".into(),
        program_data: "C:/ProgramData".into(),
        program_files: vec!["C:/Program Files".into(), "C:/Program Files (x86)".into()],
        local: u.join("AppData/Local"),
        local_low: u.join("AppData/LocalLow"),
        roaming: u.join("AppData/Roaming"),
        temp: u.join("AppData/Local/Temp"),
        folders: vec![(UserFolder::Documents, u.join("Documents")), (UserFolder::Music, "D:/Musique".into())],
        steam: Some("C:/Program Files (x86)/Steam".into()),
        profile: u,
        ..Machine::default()
    };
    for ok in [
        "C:/Users/cache/AppData/Local/Temp",
        "C:/Users/cache/AppData/Local/NVIDIA/DXCache",
        "C:/Users/cache/AppData/Local/CrashDumps",
        "C:/Users/cache/AppData/Roaming/discord/Code Cache",
        "D:/SteamLibrary/steamapps/shadercache/730",
    ] {
        assert!(allowed(&m, Path::new(ok)), "{ok}");
    }
    for bad in [
        "C:/",
        "C:/Windows",
        "C:/Windows/Temp",
        "C:/Windows/SoftwareDistribution/Download",
        "C:/Users",
        "C:/Users/cache",
        "C:/Users/cache/Documents",
        "C:/Users/cache/Documents/Cache",
        "C:/Users/cache/AppData",
        "C:/Users/cache/AppData/Local",
        "C:/Users/cache/AppData/Local/Google",
        "C:/Users/cache/AppData/Local/Temp/..",
        "C:/Program Files (x86)/Steam",
        "C:/Program Files (x86)/Steam/steamapps/shadercache",
        "C:/Program Files (x86)/Steam/steamapps/common/730",
        "D:/Musique/cache",
        "D:/",
        "",
    ] {
        assert!(!allowed(&m, Path::new(bad)), "{bad}");
    }
    // Un dossier temporaire réglé n'importe comment.
    for temp in ["C:/", "C:/Users/cache", "D:/Travail", "D:/Musique"] {
        assert!(!allowed(&Machine { temp: temp.into(), ..m.clone() }, Path::new(temp)), "{temp}");
    }
}

#[test]
fn le_rapport_suit_le_nettoyage() {
    let t = tempfile::tempdir().unwrap();
    let (m, steam) = fake_pc(t.path());
    let report = goaway_core::analyse(&m, &Progress::default(), None).unwrap();
    let mut report = serde_json::to_value(&report).unwrap();
    let done = run(&m, &steam, &SAFE, &[]);
    let free = m.free + done.bytes;
    goaway_core::after_cleaning(&mut report, &measure(&m, &steam), free).unwrap();
    let items = report["items"].as_array().unwrap();
    assert_eq!(items.iter().map(|i| i["bytes"].as_u64().unwrap()).sum::<u64>(), m.total - free);
    assert_eq!(report["free"], free);
    assert!(!items.iter().any(|i| i["category"] == "removable"), "{items:?}");
    assert!(items.iter().any(|i| i["id"] == "cache:corbeille"));
}
