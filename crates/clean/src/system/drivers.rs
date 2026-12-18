//! Pilotes rangés par Windows dans « DriverStore », et ce qui s'en sert encore.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use goaway_core::caches::folder_size;
use goaway_core::key::{inside, key, last, parent, path_key};
use goaway_core::list::{Kind, list};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, HDEVINFO, INFINFO_INF_NAME_IS_ABSOLUTE, SP_DEVINFO_DATA, SP_INF_INFORMATION, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDevicePropertyW, SetupGetInfDriverStoreLocationW, SetupGetInfInformationW, SetupQueryInfVersionInformationW,
};
use windows_sys::Win32::Devices::Properties::{DEVPKEY_Device_DriverInfPath, DEVPROP_TYPE_STRING};
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

use super::{Driver, read_driver_version, tools};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn text(buffer: &[u16]) -> String {
    String::from_utf16_lossy(buffer.split(|c| *c == 0).next().unwrap_or_default())
}

/// Pilotes ajoutés à Windows, avec le dossier de chacun.
pub fn all() -> Vec<(Driver, PathBuf)> {
    let folder = tools::windows().join("INF");
    let names = list(&folder).unwrap_or_default().into_iter().filter(|e| e.kind == Kind::File).map(|e| e.name.to_string_lossy().to_lowercase());
    let used = Used::read();
    names.filter(|n| n.starts_with("oem") && n.ends_with(".inf")).filter_map(|n| read(&folder, &n, &used)).collect()
}

fn read(folder: &Path, inf: &str, used: &Used) -> Option<(Driver, PathBuf)> {
    let path = wide(&folder.join(inf).to_string_lossy());
    let mut store = [0u16; 600];
    // SAFETY: le chemin se termine par zéro, et Windows reçoit la taille du tampon.
    if unsafe { SetupGetInfDriverStoreLocationW(path.as_ptr(), null(), null(), store.as_mut_ptr(), store.len() as u32, null_mut()) } == 0 {
        return None;
    }
    let file = PathBuf::from(text(&store));
    let dir = file.parent()?.to_path_buf();
    let k = path_key(&dir);
    // « …\FileRepository\ecran.inf_amd64_0123456789abcdef »
    if last(parent(&k)?) != "filerepository" {
        return None;
    }
    let field = version_fields(&path)?;
    let (date, version) = read_driver_version(&field("DriverVer")?)?;
    let driver = Driver {
        inf: inf.to_string(),
        original: file.file_name()?.to_string_lossy().into_owned(),
        provider: field("Provider")?,
        class: field("ClassGuid")?,
        date,
        version,
        bytes: folder_size(&dir),
        used: used.by_device(inf) || used.by_program(&k),
    };
    Some((driver, dir))
}

/// Lecture de la partie « Version » d'un fichier de pilote.
fn version_fields(path: &[u16]) -> Option<impl Fn(&str) -> Option<String> + use<>> {
    let mut size = 0;
    // SAFETY: premier appel pour connaître la taille, second avec un tampon de cette taille,
    // aligné sur 8 octets.
    let info = unsafe {
        SetupGetInfInformationW(path.as_ptr().cast(), INFINFO_INF_NAME_IS_ABSOLUTE, null_mut(), 0, &mut size);
        let mut info = vec![0u64; (size as usize).div_ceil(8).max(1)];
        if size == 0 || SetupGetInfInformationW(path.as_ptr().cast(), INFINFO_INF_NAME_IS_ABSOLUTE, info.as_mut_ptr().cast(), size, null_mut()) == 0 {
            return None;
        }
        info
    };
    Some(move |name: &str| {
        let (name, mut value) = (wide(name), [0u16; 512]);
        // SAFETY: `info` a été rempli par Windows ; les tailles données sont exactes.
        let ok = unsafe { SetupQueryInfVersionInformationW(info.as_ptr().cast::<SP_INF_INFORMATION>(), 0, name.as_ptr(), value.as_mut_ptr(), value.len() as u32, null_mut()) };
        (ok != 0).then(|| text(&value)).filter(|v| !v.is_empty())
    })
}

/// Tout ce qui se sert d'un pilote.
struct Used {
    /// « oem12.inf », pour les appareils branchés ou déjà branchés un jour.
    devices: HashSet<String>,
    /// Programmes ouverts et services de Windows.
    programs: Vec<String>,
}

impl Used {
    fn read() -> Used {
        let mut programs = goaway_core::win::running();
        let services = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SYSTEM\CurrentControlSet\Services");
        for s in services.iter().flat_map(|k| k.enum_keys().flatten().filter_map(|n| k.open_subkey(n).ok())) {
            programs.extend(s.get_value::<String, _>("ImagePath").ok().map(|p| key(&p)));
        }
        Used { devices: devices(), programs }
    }

    /// Sans liste d'appareils, on considère que tout sert.
    fn by_device(&self, inf: &str) -> bool {
        self.devices.is_empty() || self.devices.contains(inf)
    }

    fn by_program(&self, dir: &str) -> bool {
        // « \SystemRoot\System32\DriverStore\… » ne commence pas comme « C:\Windows\… ».
        let end = format!("/filerepository/{}/", last(dir));
        self.programs.iter().any(|p| inside(p, dir) || p.contains(&end))
    }
}

/// Pilote de chaque appareil connu de Windows, même débranché.
fn devices() -> HashSet<String> {
    let mut out = HashSet::new();
    // SAFETY: la liste est fermée à la fin, et chaque structure porte sa taille.
    unsafe {
        let list: HDEVINFO = SetupDiGetClassDevsW(null(), null(), null_mut(), DIGCF_ALLCLASSES);
        if list as isize == -1 {
            return out;
        }
        for i in 0.. {
            let mut device: SP_DEVINFO_DATA = std::mem::zeroed();
            device.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(list, i, &mut device) == 0 {
                break;
            }
            let (mut kind, mut value) = (0, [0u16; 300]);
            if SetupDiGetDevicePropertyW(list, &device, &DEVPKEY_Device_DriverInfPath, &mut kind, value.as_mut_ptr().cast(), size_of_val(&value) as u32, null_mut(), 0) != 0
                && kind == DEVPROP_TYPE_STRING
            {
                out.insert(text(&value).to_lowercase());
            }
        }
        SetupDiDestroyDeviceInfoList(list);
    }
    out
}

pub fn debug() {
    let folder = tools::windows().join("INF");
    println!("INF {}", folder.display());
    let used = Used::read();
    println!("appareils {} : {:?}", used.devices.len(), used.devices.iter().filter(|d| d.starts_with("oem")).collect::<Vec<_>>());
    for e in list(&folder).unwrap_or_default() {
        let n = e.name.to_string_lossy().to_lowercase();
        if !(n.starts_with("oem") && n.ends_with(".inf")) { continue; }
        let path = wide(&folder.join(&n).to_string_lossy());
        let mut store = [0u16; 600];
        let ok = unsafe { SetupGetInfDriverStoreLocationW(path.as_ptr(), null(), null(), store.as_mut_ptr(), store.len() as u32, null_mut()) };
        println!("{n} {:?} store={ok} err={} {}", e.kind, std::io::Error::last_os_error(), text(&store));
        match version_fields(&path) {
            None => println!("   pas de version : {}", std::io::Error::last_os_error()),
            Some(f) => println!("   {:?} {:?} {:?}", f("DriverVer"), f("Provider"), f("ClassGuid")),
        }
        println!("   lu : {:?}", read(&folder, &n, &used).map(|d| d.0));
    }
}
