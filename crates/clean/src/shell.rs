//! La corbeille et l'ouverture de programmes passent par l'interface de Windows, qui veut
//! un fil d'exécution à part, préparé pour elle.

use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};

pub fn with_shell<T: Send>(work: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|s| {
        s.spawn(|| {
            // SAFETY: chaque ouverture réussie est refermée, sur le même fil.
            let ready = unsafe { CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32) } >= 0;
            let out = work();
            if ready {
                unsafe { CoUninitialize() };
            }
            out
        })
        .join()
        .ok()
    })
}
