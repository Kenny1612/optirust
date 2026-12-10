//! Réglages système ponctuels pendant le jeu: vidage de la mémoire « en attente », priorité du
//! jeu, et profil global du pilote NVIDIA (latence faible, performances max).
//! Hors Windows: fonctions inactives (démo).

/// Mémoire vraiment libre (listes « libre » et « remise à zéro »), en Mo.
pub fn free_mb() -> Option<f64> {
    #[cfg(windows)]
    return win::free_mb();
    #[cfg(not(windows))]
    None
}

/// Vide la liste de mémoire « en attente » (cache que Windows tarde à libérer, source de
/// saccades quand la mémoire libre manque). Sans risque: ce ne sont que des données en cache.
pub fn purge_standby() -> Result<(), String> {
    #[cfg(windows)]
    return win::purge_standby();
    #[cfg(not(windows))]
    Err("Windows uniquement".into())
}

/// Priorité haute pour ce processus (temporaire: disparaît à sa fermeture).
pub fn boost(pid: u32) -> bool {
    #[cfg(windows)]
    return win::boost(pid);
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Vide la mémoire en attente si la mémoire libre passe sous ce seuil (même règle qu'ISLC).
pub const PURGE_BELOW_MB: f64 = 1024.0;
/// Délai minimal entre deux vidages.
pub const PURGE_EVERY_S: u64 = 120;

pub fn should_purge(free_mb: Option<f64>, since_last_s: Option<u64>) -> bool {
    free_mb.is_some_and(|f| f < PURGE_BELOW_MB) && since_last_s.is_none_or(|s| s >= PURGE_EVERY_S)
}

/// Profil global du pilote NVIDIA: « Mode de latence faible: activé » (1 image pré-rendue) et
/// « Gestion de l'alimentation: performances maximales ». Annulation = valeurs par défaut du pilote.
pub mod nvidia {
    /// Vrai si les deux réglages sont actifs; erreur si pas de carte / pilote NVIDIA.
    pub fn state() -> Result<bool, String> {
        #[cfg(windows)]
        return super::win::nv(None);
        #[cfg(not(windows))]
        Err("Windows uniquement".into())
    }

    pub fn set(on: bool) -> Result<bool, String> {
        #[cfg(windows)]
        return super::win::nv(Some(on));
        #[cfg(not(windows))]
        {
            let _ = on;
            Err("Windows uniquement".into())
        }
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, LUID},
        Security::{AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES},
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryA},
            Performance::*,
            Threading::{GetCurrentProcess, HIGH_PRIORITY_CLASS, OpenProcess, OpenProcessToken, PROCESS_SET_INFORMATION, SetPriorityClass},
        },
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn free_mb() -> Option<f64> {
        // SAFETY: requête PDH locale, fermée avant de sortir; pointeurs vers des locales.
        unsafe {
            let (mut q, mut c) = (std::ptr::null_mut(), std::ptr::null_mut());
            if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
                return None;
            }
            let path = wide(r"\Memory\Free & Zero Page List Bytes");
            let mut v = std::mem::zeroed::<PDH_FMT_COUNTERVALUE>();
            let ok = PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) == 0
                && PdhCollectQueryData(q) == 0
                && PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut v) == 0;
            PdhCloseQuery(q);
            ok.then(|| v.Anonymous.doubleValue / 1_048_576.0)
        }
    }

    fn enable_privilege(name: &str) -> bool {
        // SAFETY: jeton du processus courant, fermé après usage; structures locales.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token) == 0 {
                return false;
            }
            let mut luid = LUID { LowPart: 0, HighPart: 0 };
            let n = wide(name);
            let ok = LookupPrivilegeValueW(std::ptr::null(), n.as_ptr(), &mut luid) != 0 && {
                let tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
                AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0
            };
            CloseHandle(token);
            ok
        }
    }

    pub fn purge_standby() -> Result<(), String> {
        const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
        const MEMORY_PURGE_STANDBY_LIST: i32 = 4;
        if !enable_privilege("SeProfileSingleProcessPrivilege") {
            return Err("privilège refusé (droits administrateur requis)".into());
        }
        // SAFETY: NtSetSystemInformation de ntdll, signature documentée par Sysinternals (RAMMap);
        // le tampon est un i32 local de la taille annoncée.
        unsafe {
            let lib = LoadLibraryA(c"ntdll.dll".as_ptr().cast());
            let f = GetProcAddress(lib, c"NtSetSystemInformation".as_ptr().cast()).ok_or("ntdll introuvable")?;
            let f = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(i32, *const c_void, u32) -> i32>(f);
            let cmd = MEMORY_PURGE_STANDBY_LIST;
            match f(SYSTEM_MEMORY_LIST_INFORMATION, (&cmd as *const i32).cast(), 4) {
                0 => Ok(()),
                e => Err(format!("NTSTATUS {e:#x}")),
            }
        }
    }

    pub fn boost(pid: u32) -> bool {
        // SAFETY: handle ouvert puis fermé ici.
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
            if h.is_null() {
                return false;
            }
            let ok = SetPriorityClass(h, HIGH_PRIORITY_CLASS) != 0;
            CloseHandle(h);
            ok
        }
    }

    // ----- NVAPI (nvapi64.dll), accès par identifiants de fonctions publiés dans le SDK NVAPI -----

    const INITIALIZE: u32 = 0x0150_E828;
    const DRS_CREATE_SESSION: u32 = 0x0694_D52E;
    const DRS_DESTROY_SESSION: u32 = 0xDAD9_CFF8;
    const DRS_LOAD_SETTINGS: u32 = 0x375D_BD6B;
    const DRS_SAVE_SETTINGS: u32 = 0xFCBC_7E14;
    const DRS_GET_BASE_PROFILE: u32 = 0xDA84_66A0;
    const DRS_GET_SETTING: u32 = 0x73BF_8338;
    const DRS_SET_SETTING: u32 = 0x577D_D202;
    const DRS_RESTORE_DEFAULT: u32 = 0x53F0_381E;
    /// (réglage, valeur voulue): PRERENDERLIMIT = 1 (latence faible), PREFERRED_PSTATE = 1 (perf max).
    const SETTINGS: [(u32, u32); 2] = [(0x007B_A09E, 1), (0x1057_EB71, 1)];
    const SETTING_NOT_FOUND: i32 = -160;

    /// NVDRS_SETTING_V1 (0x3020 octets).
    #[repr(C)]
    struct Setting {
        version: u32,
        name: [u16; 2048],
        id: u32,
        kind: u32,
        location: u32,
        is_current_predefined: u32,
        is_predefined_valid: u32,
        predefined: [u8; 4100],
        current: [u8; 4100],
    }

    impl Setting {
        fn new(id: u32) -> Box<Self> {
            Box::new(Setting {
                version: std::mem::size_of::<Setting>() as u32 | (1 << 16),
                name: [0; 2048],
                id,
                kind: 0, // NVDRS_DWORD_TYPE
                location: 0,
                is_current_predefined: 0,
                is_predefined_valid: 0,
                predefined: [0; 4100],
                current: [0; 4100],
            })
        }
        fn value(&self) -> u32 {
            u32::from_le_bytes(self.current[..4].try_into().unwrap_or_default())
        }
    }

    type Ptr = *mut c_void;

    /// Lit (`set` = None) ou change le profil global; renvoie l'état final.
    pub fn nv(set: Option<bool>) -> Result<bool, String> {
        const _: () = assert!(std::mem::size_of::<Setting>() == 0x3020);
        // SAFETY: fonctions NVAPI obtenues par nvapi_QueryInterface, signatures du SDK NVAPI;
        // la session est détruite avant de sortir; Setting a la taille et la version attendues.
        unsafe {
            let lib = LoadLibraryA(c"nvapi64.dll".as_ptr().cast());
            if lib.is_null() {
                return Err("pas de pilote NVIDIA".into());
            }
            let qi = GetProcAddress(lib, c"nvapi_QueryInterface".as_ptr().cast()).ok_or("NVAPI introuvable")?;
            let qi = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(u32) -> Ptr>(qi);
            macro_rules! f {
                ($id:expr, $t:ty) => {{
                    let p = qi($id);
                    if p.is_null() {
                        return Err(format!("fonction NVAPI {:#x} absente", $id));
                    }
                    std::mem::transmute::<Ptr, $t>(p)
                }};
            }
            let init = f!(INITIALIZE, unsafe extern "C" fn() -> i32);
            let create = f!(DRS_CREATE_SESSION, unsafe extern "C" fn(*mut Ptr) -> i32);
            let destroy = f!(DRS_DESTROY_SESSION, unsafe extern "C" fn(Ptr) -> i32);
            let load = f!(DRS_LOAD_SETTINGS, unsafe extern "C" fn(Ptr) -> i32);
            let save = f!(DRS_SAVE_SETTINGS, unsafe extern "C" fn(Ptr) -> i32);
            let base = f!(DRS_GET_BASE_PROFILE, unsafe extern "C" fn(Ptr, *mut Ptr) -> i32);
            let get = f!(DRS_GET_SETTING, unsafe extern "C" fn(Ptr, Ptr, u32, *mut Setting) -> i32);
            let put = f!(DRS_SET_SETTING, unsafe extern "C" fn(Ptr, Ptr, *mut Setting) -> i32);
            let reset = f!(DRS_RESTORE_DEFAULT, unsafe extern "C" fn(Ptr, Ptr, u32) -> i32);
            if init() != 0 {
                return Err("NVAPI: initialisation refusée (pas de carte NVIDIA ?)".into());
            }
            let mut s: Ptr = std::ptr::null_mut();
            if create(&mut s) != 0 {
                return Err("NVAPI: session refusée".into());
            }
            let result = (|| {
                let mut p: Ptr = std::ptr::null_mut();
                if load(s) != 0 || base(s, &mut p) != 0 {
                    return Err("NVAPI: profil global illisible".to_string());
                }
                if let Some(on) = set {
                    for (id, v) in SETTINGS {
                        let r = if on {
                            let mut st = Setting::new(id);
                            st.current[..4].copy_from_slice(&v.to_le_bytes());
                            put(s, p, &mut *st)
                        } else {
                            match reset(s, p, id) {
                                SETTING_NOT_FOUND => 0,
                                r => r,
                            }
                        };
                        if r != 0 {
                            return Err(format!("NVAPI: réglage {id:#x} refusé ({r})"));
                        }
                    }
                    if save(s) != 0 {
                        return Err("NVAPI: enregistrement refusé".into());
                    }
                }
                Ok(SETTINGS.iter().all(|(id, v)| {
                    let mut st = Setting::new(*id);
                    get(s, p, *id, &mut *st) == 0 && st.value() == *v
                }))
            })();
            destroy(s);
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purge_rule() {
        assert!(should_purge(Some(500.0), None));
        assert!(should_purge(Some(500.0), Some(PURGE_EVERY_S)));
        assert!(!should_purge(Some(500.0), Some(10)), "trop tôt après le dernier vidage");
        assert!(!should_purge(Some(4000.0), None), "assez de mémoire libre");
        assert!(!should_purge(None, None));
    }
}
