//! Pilotes rangés par Windows dans « DriverStore », et ce qui s'en sert encore.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use goaway_core::caches::folder_size;
use goaway_core::key::{inside, key, last, parent, path_key};
use goaway_core::list::{Kind, list};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, HDEVINFO, INF_STYLE_WIN4, INFCONTEXT, SP_DEVINFO_DATA, SetupCloseInfFile, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDevicePropertyW, SetupFindFirstLineW, SetupGetInfDriverStoreLocationW, SetupGetStringFieldW, SetupOpenInfFileW,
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
    let v = Version::open(&path)?;
    let (date, version) = read_driver_version(&v.field("DriverVer", 1)?, &v.field("DriverVer", 2)?)?;
    let driver = Driver {
        inf: inf.to_string(),
        original: file.file_name()?.to_string_lossy().into_owned(),
        provider: v.field("Provider", 1)?,
        class: v.field("ClassGuid", 1)?,
        date,
        version,
        bytes: folder_size(&dir),
        used: used.by_device(inf) || used.by_program(&k),
    };
    Some((driver, dir))
}

/// Partie « Version » d'un fichier de pilote, lue par Windows : il remplace lui-même les noms
/// comme « %Editeur% ».
struct Version(*mut core::ffi::c_void);

impl Version {
    fn open(path: &[u16]) -> Option<Version> {
        // SAFETY: le chemin se termine par zéro.
        let inf = unsafe { SetupOpenInfFileW(path.as_ptr(), null(), INF_STYLE_WIN4, null_mut()) };
        (!inf.is_null() && inf as isize != -1).then_some(Version(inf))
    }

    /// Valeur numéro `n` d'une ligne : « DriverVer = date, version » en a deux.
    fn field(&self, name: &str, n: u32) -> Option<String> {
        let (section, name, mut value) = (wide("Version"), wide(name), [0u16; 512]);
        // SAFETY: le fichier est ouvert, les chaînes se terminent par zéro et la taille du
        // tampon est exacte.
        let ok = unsafe {
            let mut line: INFCONTEXT = std::mem::zeroed();
            SetupFindFirstLineW(self.0, section.as_ptr(), name.as_ptr(), &mut line) != 0 && SetupGetStringFieldW(&line, n, value.as_mut_ptr(), value.len() as u32, null_mut()) != 0
        };
        ok.then(|| text(&value)).filter(|v| !v.is_empty())
    }
}

impl Drop for Version {
    fn drop(&mut self) {
        // SAFETY: fermé une seule fois.
        unsafe { SetupCloseInfFile(self.0) };
    }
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
