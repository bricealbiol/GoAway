//! Mises à jour. GoAway demande à GitHub si une version plus récente existe ; rien n'est
//! envoyé, et rien n'est installé sans un clic. Le plugin refuse tout installateur qui
//! n'est pas signé avec la clé dont la moitié publique est dans `tauri.conf.json`.

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::UpdaterExt;

use crate::app::Session;

#[derive(Serialize)]
pub struct Version {
    version: String,
    notes: Option<String>,
}

/// Version plus récente, s'il y en a une. Pas de connexion : pas de message.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Option<Version> {
    let found = app.updater().ok()?.check().await.ok()??;
    Some(Version { version: found.version.clone(), notes: found.body.clone() })
}

/// Télécharge et lance la nouvelle version. L'installateur ferme GoAway puis le rouvre.
#[tauri::command]
pub async fn install_update(app: AppHandle, session: State<'_, Session>) -> Result<(), String> {
    if session.busy() {
        return Err("GoAway est en train de travailler. Réessayez quand ce sera fini.".into());
    }
    let failed = |e: tauri_plugin_updater::Error| format!("La mise à jour n’a pas pu être installée : {e}");
    let update = app.updater().map_err(failed)?.check().await.map_err(failed)?.ok_or("Vous avez déjà la dernière version.")?;
    let mut done = 0u64;
    let shown = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                done += chunk as u64;
                let _ = shown.emit("update", total.map(|t| done as f64 / t.max(1) as f64));
            },
            || {},
        )
        .await
        .map_err(failed)
}
