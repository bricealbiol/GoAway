//! Applications du Microsoft Store, demandées à Windows : elles ne sont ni dans le
//! registre, ni dans un dossier que l'on peut parcourir.

use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Management::Deployment::PackageManager;
use windows::core::{HSTRING, Result};

use crate::machine::StoreApp;

/// Applications du compte. Vide si Windows refuse de répondre.
pub fn installed() -> Vec<StoreApp> {
    all().unwrap_or_default()
}

fn all() -> Result<Vec<StoreApp>> {
    // Une chaîne vide désigne le compte ouvert : pas besoin des droits administrateur.
    let found = PackageManager::new()?.FindPackagesByUserSecurityId(&HSTRING::new())?;
    Ok(found.into_iter().filter_map(|p| read(&p).ok().flatten()).collect())
}

fn read(p: &Package) -> Result<Option<StoreApp>> {
    if p.IsFramework()? || p.IsResourcePackage()? || p.IsBundle()? || p.SignatureKind()? == PackageSignatureKind::System {
        return Ok(None);
    }
    let id = p.Id()?;
    let text = |s: Result<HSTRING>| s.ok().map(|s| s.to_string_lossy().trim().to_string()).filter(|s| !s.is_empty() && !s.starts_with("ms-resource"));
    let Some(path) = text(p.InstalledPath()) else { return Ok(None) };
    // Les jeux Xbox sont ailleurs, et ce dossier n'est qu'un lien.
    let real = std::fs::canonicalize(&path).map(|r| r.to_string_lossy().trim_start_matches(r"\\?\").to_string()).ok();
    Ok(Some(StoreApp {
        id: id.Name()?.to_string_lossy(),
        family: id.FamilyName()?.to_string_lossy(),
        full: id.FullName()?.to_string_lossy(),
        name: text(p.DisplayName()),
        publisher: text(p.PublisherDisplayName()),
        path: real.unwrap_or(path),
    }))
}
