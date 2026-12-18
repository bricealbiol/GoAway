//! Tâches planifiées. On passe par le Planificateur de Windows : sans droits, il ne montre
//! que celles du compte, et leurs fichiers sont illisibles.

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TaskScheduler};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Result};

/// Montre aussi les tâches cachées.
const HIDDEN: i32 = 1;

pub struct Task {
    /// « \\Studio\\Mise à jour »
    pub path: String,
    pub xml: String,
}

fn root() -> Result<ITaskFolder> {
    // SAFETY: `with_shell` a préparé ce fil pour COM ; les objets vivent moins longtemps que lui.
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let here = VARIANT::default();
        service.Connect(&here, &here, &here, &here)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

fn walk(folder: &ITaskFolder, out: &mut Vec<Task>) -> Result<()> {
    // SAFETY: les numéros vont de 1 au nombre donné par Windows.
    unsafe {
        let tasks = folder.GetTasks(HIDDEN)?;
        for i in 1..=tasks.Count()? {
            if let Ok(t) = tasks.get_Item(&VARIANT::from(i))
                && let (Ok(path), Ok(xml)) = (t.Path(), t.Xml())
            {
                out.push(Task { path: path.to_string(), xml: xml.to_string() });
            }
        }
        let folders = folder.GetFolders(0)?;
        for i in 1..=folders.Count()? {
            if let Ok(f) = folders.get_Item(&VARIANT::from(i)) {
                let _ = walk(&f, out);
            }
        }
    }
    Ok(())
}

/// Toutes les tâches que ce compte a le droit de voir.
pub fn all() -> Vec<Task> {
    crate::shell::with_shell(|| {
        let mut out = Vec::new();
        let _ = root().and_then(|r| walk(&r, &mut out));
        out
    })
    .unwrap_or_default()
}

pub fn remove(path: &str) -> bool {
    // SAFETY: comme dans `root`.
    crate::shell::with_shell(|| root().and_then(|r| unsafe { r.DeleteTask(&BSTR::from(path.trim_start_matches('\\')), 0) }).is_ok()) == Some(true)
}
