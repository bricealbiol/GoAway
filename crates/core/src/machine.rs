//! Ce que le moteur a besoin de savoir du PC.
//!
//! Rempli par [`crate::win`] sous Windows, et à la main dans les tests : toute la
//! logique d'analyse se teste donc sans Windows.

use std::path::PathBuf;

use crate::launches::Launch;

/// Une entrée brute de la liste « Programmes et fonctionnalités ».
#[derive(Debug, Clone, Default)]
pub struct RawApp {
    /// Nom de la clé de registre.
    pub id: String,
    pub name: String,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    pub display_icon: Option<String>,
    pub uninstall: Option<String>,
    /// Taille déclarée par l'installateur, en octets.
    pub declared_size: Option<u64>,
    /// Mise à jour ou composant caché par Windows.
    pub hidden: bool,
}

/// Une application du Microsoft Store.
#[derive(Debug, Clone, Default)]
pub struct StoreApp {
    /// « Éditeur.Nom »
    pub id: String,
    /// « Éditeur.Nom_8wekyb3d8bbwe » : c'est aussi le nom de son dossier de données.
    pub family: String,
    /// Nom complet avec la version, demandé pour la désinstaller.
    pub full: String,
    pub name: Option<String>,
    pub publisher: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserFolder {
    Desktop,
    Documents,
    Downloads,
    Music,
    Pictures,
    Videos,
    OneDrive,
}

#[derive(Debug, Clone, Default)]
pub struct Machine {
    /// Racine analysée, par exemple `C:\`.
    pub root: PathBuf,
    pub total: u64,
    pub free: u64,
    pub windows: PathBuf,
    pub program_files: Vec<PathBuf>,
    pub program_data: PathBuf,
    pub users: PathBuf,
    pub profile: PathBuf,
    pub local: PathBuf,
    pub local_low: PathBuf,
    pub roaming: PathBuf,
    pub temp: PathBuf,
    pub folders: Vec<(UserFolder, PathBuf)>,
    pub steam: Option<PathBuf>,
    pub apps: Vec<RawApp>,
    pub store: Vec<StoreApp>,
    pub launches: Vec<Launch>,
    /// Programmes ouverts pendant l'analyse.
    pub running: Vec<String>,
    /// Maintenant, en secondes depuis 1970.
    pub now: i64,
}
