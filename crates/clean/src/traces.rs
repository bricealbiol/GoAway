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

/// Commandes d'une tâche planifiée, telles que Windows les range dans le registre.
pub fn task_commands(data: &[u8]) -> Vec<String> {
    /// Marque d'une action qui lance un programme.
    const RUN: u16 = 0x6666;
    struct Reader<'a>(&'a [u8]);
    impl Reader<'_> {
        fn short(&mut self) -> Option<u16> {
            let (n, rest) = self.0.split_first_chunk::<2>()?;
            self.0 = rest;
            Some(u16::from_le_bytes(*n))
        }
        /// Longueur en octets, puis texte.
        fn text(&mut self) -> Option<String> {
            let (n, rest) = self.0.split_first_chunk::<4>()?;
            let (text, rest) = rest.split_at_checked(u32::from_le_bytes(*n) as usize)?;
            self.0 = rest;
            Some(String::from_utf16_lossy(&text.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()))
        }
    }
    let mut out = Vec::new();
    let mut r = Reader(data);
    let mut read = || {
        let version = r.short()?;
        if version >= 2 {
            r.text()?;
        }
        while r.short()? == RUN {
            let (_id, command, _arguments, _folder) = (r.text()?, r.text()?, r.text()?, r.text()?);
            out.push(command);
            if version >= 3 {
                r.short()?;
            }
        }
        Some(())
    };
    // Une autre sorte d'action arrête la lecture : on garde ce qui la précède.
    let _ = read();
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
        let text = |s: &str| {
            let t: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
            [(t.len() as u32).to_le_bytes().to_vec(), t].concat()
        };
        let run = |c: &str| [0x6666u16.to_le_bytes().to_vec(), text(""), text(c), text("-a"), text(""), 0u16.to_le_bytes().to_vec()].concat();
        let start = [3u16.to_le_bytes().to_vec(), text("Author")].concat();
        let two = [start.clone(), run(r"C:\Été\maj.exe"), run("b.exe")].concat();
        assert_eq!(task_commands(&two), vec![r"C:\Été\maj.exe", "b.exe"]);
        // Une action d'une autre sorte, des données coupées ou absentes : rien d'inventé.
        assert!(task_commands(&[start, 0x7777u16.to_le_bytes().to_vec()].concat()).is_empty());
        for end in 0..two.len() {
            assert!(task_commands(&two[..end]).len() <= 2);
        }
        assert!(task_commands(&[3, 0, 255, 255, 255, 255]).is_empty());
    }

    #[test]
    fn nomme_les_programmes() {
        let p = |l: &[&str]| programs(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(p(&[r"C:\a\jeu.exe"]), "jeu.exe");
        assert_eq!(p(&[r"C:\a\jeu.exe", "b.exe"]), "jeu.exe et un autre");
        assert_eq!(p(&[r"C:\a\jeu.exe", "b.exe", "c.exe"]), "jeu.exe et 2 autres");
    }
}
