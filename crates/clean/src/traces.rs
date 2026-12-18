//! Ce qu'une application laisse dans Windows pour tout le PC : services, tâches planifiées,
//! règles du pare-feu, démarrage automatique, registre commun.
//!
//! Une trace n'est proposée que si elle désigne un programme du dossier de l'application,
//! et que ce programme n'existe plus. Les lire ne demande aucun droit ; les enlever demande
//! les droits administrateur, donc passe par [`crate::admin`].

use goaway_core::key::{inside, key, last};

use crate::uninstall::{Launch, split_command};

/// Programme désigné par une commande, s'il était dans `dir` et n'existe plus.
pub fn missing(command: &str, dir: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    // « \??\C:\… » : l'écriture de certains services.
    let command = command.trim().trim_start_matches(r"\??\");
    let Some(Launch::Program { path, .. }) = split_command(command, &exists) else { return None };
    // Un « .. » pourrait désigner un autre dossier.
    let k = key(&path);
    (inside(&k, dir) && !k.split('/').any(|p| p == "..") && !exists(&path)).then_some(path)
}

/// Programme d'une règle du pare-feu : « v2.33|Action=Allow|…|App=C:\Jeu\jeu.exe|Name=… ».
pub fn firewall_program(rule: &str) -> Option<&str> {
    rule.split('|').find_map(|p| p.strip_prefix("App="))
}

/// Programmes lancés par une tâche planifiée, d'après sa description XML. Vide si elle fait
/// aussi autre chose que lancer des programmes.
pub fn task_commands(xml: &str) -> Vec<String> {
    if ["<ComHandler", "<SendEmail", "<ShowMessage"].iter().any(|other| xml.contains(other)) {
        return vec![];
    }
    let plain = |t: &str| t.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    xml.split("<Command>").skip(1).filter_map(|rest| Some(plain(rest.split_once("</Command>")?.0.trim()))).collect()
}

/// Une clé de registre à copier : son chemin complet, et ses valeurs (nom, type, contenu).
pub type KeyCopy = (String, Vec<(String, u32, Vec<u8>)>);

/// Écrit des clés comme le fait l'Éditeur du registre : un double-clic sur ce fichier les
/// remet en place.
pub fn reg_file(keys: &[KeyCopy]) -> String {
    const BINARY: u32 = 3;
    const DWORD: u32 = 4;
    let mut out = String::from("Windows Registry Editor Version 5.00\r\n");
    for (path, values) in keys {
        out += &format!("\r\n[{path}]\r\n");
        for (name, kind, data) in values {
            let name = if name.is_empty() { "@".to_string() } else { format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\"")) };
            let value = match (*kind, data.as_slice()) {
                (DWORD, &[a, b, c, d]) => format!("dword:{:08x}", u32::from_le_bytes([a, b, c, d])),
                (kind, data) => {
                    let head = if kind == BINARY { "hex:".to_string() } else { format!("hex({kind:x}):") };
                    let lines: Vec<String> = data.chunks(25).map(|l| l.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(",")).collect();
                    head + &lines.join(",\\\r\n  ")
                }
            };
            out += &format!("{name}={value}\r\n");
        }
    }
    out
}

/// « jeu.exe », « jeu.exe et 2 autres ».
pub fn programs(paths: &[String]) -> String {
    let first = paths.first().map(|p| p.rsplit(['\\', '/']).next().unwrap_or(p)).unwrap_or_default();
    match paths.len() {
        0 | 1 => first.to_string(),
        2 => format!("{first} et un autre"),
        n => format!("{first} et {} autres", n - 1),
    }
}

/// Clés de `HKEY_LOCAL_MACHINE\SOFTWARE` qui appartiennent à Windows, quel que soit le nom
/// de l'application.
pub fn system_key(name: &str) -> bool {
    ["classes", "clients", "policies", "registeredapplications", "odbc", "openssh", "wow6432node", "dotnet", "microsoft", "windows", "defaultuserenvironment", "partner"]
        .contains(&last(&key(name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seulement_un_programme_disparu_de_ce_dossier() {
        let dir = "c:/program files/jeu";
        let there = |p: &str| p == r"C:\Program Files\Jeu\encore.exe";
        let gone = |c: &str| missing(c, dir, there);
        let exe = Some(r"C:\Program Files\Jeu\service.exe".to_string());
        assert_eq!(gone(r#""C:\Program Files\Jeu\service.exe" -k"#), exe);
        assert_eq!(gone(r"C:\Program Files\Jeu\service.exe -k"), exe);
        assert_eq!(gone(r"\??\C:\Program Files\Jeu\service.exe"), exe);
        // Encore là, ailleurs, d'un voisin, ou un chemin qui ressort du dossier.
        for c in [
            r#""C:\Program Files\Jeu\encore.exe""#,
            r"C:\Windows\System32\svchost.exe -k netsvcs",
            r"C:\Program Files\Jeu 2\service.exe",
            r#""C:\Program Files\Jeu\..\Autre\service.exe""#,
            r#""C:\Windows\System32\cmd.exe" /c "C:\Program Files\Jeu\service.exe""#,
            "",
        ] {
            assert_eq!(gone(c), None, "{c}");
        }
    }

    #[test]
    fn lit_une_regle_du_pare_feu() {
        assert_eq!(firewall_program(r"v2.33|Action=Allow|Active=TRUE|Dir=In|App=D:\Jeux\Jeu\jeu.exe|Name=Jeu|"), Some(r"D:\Jeux\Jeu\jeu.exe"));
        assert_eq!(firewall_program("v2.33|Action=Allow|Svc=dhcp|"), None);
    }

    #[test]
    fn lit_les_actions_d_une_tache() {
        let exec = |c: &str| format!("<Exec><Command>{c}</Command><Arguments>-a</Arguments></Exec>");
        let task = |actions: &str| format!("<?xml version=\"1.0\"?><Task><Actions Context=\"Author\">{actions}</Actions></Task>");
        let two = task(&[exec(r"C:\Été &amp; Co\maj.exe"), exec("&quot;b.exe&quot;")].concat());
        assert_eq!(task_commands(&two), vec![r"C:\Été & Co\maj.exe", "\"b.exe\""]);
        // Elle fait aussi autre chose, ou le texte est coupé : on n'en conclut rien.
        assert!(task_commands(&task(&[exec("a.exe"), "<ComHandler><ClassId>{1}</ClassId></ComHandler>".into()].concat())).is_empty());
        assert!(task_commands("<Exec><Command>a.exe").is_empty());
    }

    #[test]
    fn ecrit_un_fichier_reg() {
        let long: Vec<u8> = (0..30).collect();
        let keys = [
            (
                r"HKEY_LOCAL_MACHINE\SOFTWARE\Jeu".to_string(),
                vec![(String::new(), 1, vec![0x61, 0, 0, 0]), (r#"un "nom"\"#.to_string(), 4, vec![1, 0, 0, 0x80]), ("b".to_string(), 3, long)],
            ),
            (r"HKEY_LOCAL_MACHINE\SOFTWARE\Jeu\Vide".to_string(), vec![]),
        ];
        let text = reg_file(&keys);
        let wanted = "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Jeu]\r\n@=hex(1):61,00,00,00\r\n\"un \\\"nom\\\"\\\\\"=dword:80000001\r\n\"b\"=hex:00,01,02,03,04,05,06,07,08,09,0a,0b,0c,0d,0e,0f,10,11,12,13,14,15,16,17,18,\\\r\n  19,1a,1b,1c,1d\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Jeu\\Vide]\r\n";
        assert_eq!(text, wanted);
    }

    #[test]
    fn nomme_les_programmes() {
        let p = |l: &[&str]| programs(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(p(&[r"C:\a\jeu.exe"]), "jeu.exe");
        assert_eq!(p(&[r"C:\a\jeu.exe", "b.exe"]), "jeu.exe et un autre");
        assert_eq!(p(&[r"C:\a\jeu.exe", "b.exe", "c.exe"]), "jeu.exe et 2 autres");
    }
}
