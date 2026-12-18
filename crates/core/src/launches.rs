//! Dernières utilisations, d'après l'historique de lancement de Windows (UserAssist).
//!
//! Windows note les programmes ouverts depuis le menu Démarrer, la barre des
//! tâches ou l'Explorateur. Un programme qui démarre avec Windows n'y est pas :
//! l'absence de trace veut dire « inconnue », jamais « inutilisée ».

use crate::key::{inside, key, last};

#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    /// Chemin normalisé du programme ou du raccourci.
    pub target: String,
    /// Secondes depuis 1970.
    pub at: i64,
}

const KNOWN: &[(&str, &str)] = &[
    ("{6D809377-6AF0-444B-8957-A3773F02200E}", r"%ProgramW6432%"),
    ("{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}", r"%ProgramFiles(x86)%"),
    ("{905E63B6-C1BF-494E-B29C-65B732D3D21A}", r"%ProgramFiles%"),
    ("{F38BF404-1D43-42F2-9305-67DE0B28FC23}", r"%SystemRoot%"),
    ("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}", r"%SystemRoot%\System32"),
    ("{D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27}", r"%SystemRoot%\SysWOW64"),
    ("{0139D44E-6AFE-49F2-8690-3DAFCAE6FFB8}", r"%ProgramData%\Microsoft\Windows\Start Menu\Programs"),
    ("{A77F5D77-2E2B-44C3-A6A2-ABA601054A51}", r"%AppData%\Microsoft\Windows\Start Menu\Programs"),
    ("{9E3995AB-1F9C-4F13-B827-48B24B6C7174}", r"%AppData%\Microsoft\Internet Explorer\Quick Launch\User Pinned"),
];

pub fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            c => c,
        })
        .collect()
}

/// Une date Windows (centaines de nanosecondes depuis 1601) en secondes Unix.
pub fn filetime_to_unix(ft: u64) -> Option<i64> {
    const GAP: i64 = 11_644_473_600;
    let secs = (ft / 10_000_000) as i64 - GAP;
    (secs > 0).then_some(secs)
}

/// Décode une entrée. `expand` remplace les variables d'environnement.
pub fn decode(name: &str, data: &[u8], expand: impl Fn(&str) -> Option<String>) -> Option<Launch> {
    let at = filetime_to_unix(u64::from_le_bytes(data.get(60..68)?.try_into().ok()?))?;
    let name = rot13(name);
    if name.starts_with("UEME_") {
        return None;
    }
    let path = match name.strip_prefix('{').and_then(|r| r.split_once('}')) {
        Some((guid, rest)) => {
            let guid = format!("{{{guid}}}");
            let (_, template) = KNOWN.iter().find(|(g, _)| g.eq_ignore_ascii_case(&guid))?;
            format!("{}{rest}", expand(template)?)
        }
        None => name,
    };
    Some(Launch { target: key(&path), at })
}

/// Dernier lancement d'une application, par son dossier ou par son raccourci.
pub fn last_use(app_name: &str, location: Option<&str>, launches: &[Launch]) -> Option<i64> {
    let shortcut = format!("{}.lnk", app_name.to_lowercase());
    launches.iter().filter(|l| location.is_some_and(|dir| inside(&l.target, dir)) || last(&l.target) == shortcut).map(|l| l.at).max()
}

/// Dernier lancement d'une application du Store : Windows la note « Famille!Programme ».
pub fn last_store_use(family: &str, launches: &[Launch]) -> Option<i64> {
    let start = format!("{}!", family.to_lowercase());
    launches.iter().filter(|l| l.target.starts_with(&start)).map(|l| l.at).max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(unix: i64) -> Vec<u8> {
        let mut d = vec![0u8; 72];
        d[60..68].copy_from_slice(&(((unix + 11_644_473_600) as u64) * 10_000_000).to_le_bytes());
        d
    }

    fn expand(t: &str) -> Option<String> {
        Some(t.replace("%ProgramW6432%", r"C:\Program Files"))
    }

    #[test]
    fn decode_un_dossier_connu() {
        let nom = rot13(r"{6D809377-6AF0-444B-8957-A3773F02200E}\Montage\app.exe");
        let l = decode(&nom, &entry(1_790_000_000), expand).unwrap();
        assert_eq!(l, Launch { target: "c:/program files/montage/app.exe".into(), at: 1_790_000_000 });
    }

    #[test]
    fn ignore_ce_qui_n_a_pas_de_date() {
        assert!(decode("k", &[0; 72], expand).is_none());
        assert!(decode("k", &[0; 10], expand).is_none());
        assert!(decode(&rot13("UEME_CTLSESSION"), &entry(1_790_000_000), expand).is_none());
    }

    #[test]
    fn retrouve_par_dossier_ou_raccourci() {
        let l = vec![
            Launch { target: "c:/jeux/alpha/bin/alpha.exe".into(), at: 10 },
            Launch { target: "c:/jeux/alpha 2/alpha2.exe".into(), at: 99 },
            Launch { target: "c:/menu/alpha.lnk".into(), at: 20 },
        ];
        assert_eq!(last_use("Alpha", Some("c:/jeux/alpha"), &l), Some(20));
        assert_eq!(last_use("Autre", Some("c:/jeux/alpha"), &l), Some(10));
        assert_eq!(last_use("Autre", None, &l), None);
    }
}
