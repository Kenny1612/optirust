//! Programmes lancés au démarrage (activables comme dans le Gestionnaire des tâches) et
//! programmes installés (désinstallation par leur propre désinstalleur).
use std::io;

#[derive(Clone, Debug)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    /// « Utilisateur », « Tous les utilisateurs » ou « Dossier Démarrage ».
    pub location: &'static str,
    pub enabled: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    /// Clé StartupApproved où Windows range l'état (hive, chemin), comme le Gestionnaire des tâches.
    approved: (bool, &'static str),
}

#[derive(Clone, Debug)]
pub struct Program {
    pub name: String,
    pub publisher: String,
    pub size_mb: Option<f64>,
    pub uninstall: String,
}

/// État lu dans StartupApproved: premier octet pair = activé (02, 06), impair = désactivé (03, 07).
pub fn approved(bytes: &[u8]) -> bool {
    bytes.first().is_none_or(|b| b % 2 == 0)
}

#[cfg(windows)]
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\";

#[cfg(windows)]
mod win {
    use super::*;
    use winreg::{RegKey, RegValue, enums::*};

    fn hive(hklm: bool) -> RegKey {
        RegKey::predef(if hklm { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER })
    }

    fn state(hklm: bool, sub: &str, name: &str) -> bool {
        hive(hklm).open_subkey(format!("{APPROVED}{sub}")).and_then(|k| k.get_raw_value(name)).map_or(true, |v| approved(&v.bytes))
    }

    pub fn startup() -> Vec<StartupItem> {
        let mut v = vec![];
        for (hklm, run, sub, location) in [
            (false, r"Software\Microsoft\Windows\CurrentVersion\Run", "Run", "Utilisateur"),
            (true, r"Software\Microsoft\Windows\CurrentVersion\Run", "Run", "Tous les utilisateurs"),
            (true, r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run", "Run32", "Tous les utilisateurs"),
        ] {
            let Ok(k) = hive(hklm).open_subkey(run) else { continue };
            for (name, val) in k.enum_values().filter_map(Result::ok) {
                let command = val.to_string().trim_matches('"').to_string();
                let enabled = state(hklm, sub, &name);
                v.push(StartupItem { name, command, location, enabled, approved: (hklm, sub) });
            }
        }
        let dirs = [
            (false, std::env::var("APPDATA").ok().map(|a| format!(r"{a}\Microsoft\Windows\Start Menu\Programs\Startup"))),
            (true, std::env::var("ProgramData").ok().map(|a| format!(r"{a}\Microsoft\Windows\Start Menu\Programs\StartUp"))),
        ];
        for (hklm, dir) in dirs {
            let Some(entries) = dir.and_then(|d| std::fs::read_dir(d).ok()) else { continue };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case("desktop.ini") {
                    continue;
                }
                let enabled = state(hklm, "StartupFolder", &name);
                v.push(StartupItem {
                    name: name.trim_end_matches(".lnk").to_string(),
                    command: e.path().display().to_string(),
                    location: "Dossier Démarrage",
                    enabled,
                    approved: (hklm, "StartupFolder"),
                });
            }
        }
        v
    }

    pub fn set_startup(item: &StartupItem, on: bool) -> io::Result<()> {
        let (hklm, sub) = item.approved;
        // Nom de valeur: nom de l'entrée Run, ou nom du fichier (avec .lnk) pour le dossier Démarrage.
        let name = if sub == "StartupFolder" {
            std::path::Path::new(&item.command).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
        } else {
            item.name.clone()
        };
        let (k, _) = hive(hklm).create_subkey(format!("{APPROVED}{sub}"))?;
        let mut bytes = vec![if on { 2 } else { 3 }];
        bytes.extend([0u8; 11]);
        k.set_raw_value(name, &RegValue { bytes, vtype: REG_BINARY })
    }

    pub fn programs() -> Vec<Program> {
        let mut v: Vec<Program> = vec![];
        for (hklm, path) in [
            (true, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
            (true, r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
            (false, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
        ] {
            let Ok(root) = hive(hklm).open_subkey(path) else { continue };
            for key in root.enum_keys().filter_map(Result::ok) {
                let Ok(k) = root.open_subkey(&key) else { continue };
                let s = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
                let (name, uninstall) = (s("DisplayName"), s("UninstallString"));
                // Composants système et mises à jour: masqués, comme dans les Paramètres de Windows.
                if name.is_empty() || uninstall.is_empty() || k.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 || !s("ParentKeyName").is_empty() {
                    continue;
                }
                if v.iter().any(|p| p.name == name) {
                    continue;
                }
                let size_mb = k.get_value::<u32, _>("EstimatedSize").ok().map(|kb| kb as f64 / 1024.0);
                v.push(Program { name, publisher: s("Publisher"), size_mb, uninstall });
            }
        }
        v.sort_by_key(|p| p.name.to_lowercase());
        v
    }

    pub fn uninstall(p: &Program) -> io::Result<()> {
        use std::os::windows::process::CommandExt;
        // /S retire les guillemets extérieurs: la commande du registre passe telle quelle.
        std::process::Command::new("cmd").raw_arg(format!("/S /C \"{}\"", p.uninstall)).spawn().map(|_| ())
    }
}

#[cfg(windows)]
pub use win::{programs, set_startup, startup, uninstall};

#[cfg(not(windows))]
pub fn startup() -> Vec<StartupItem> {
    let demo = |name: &str, command: &str, location, enabled| StartupItem {
        name: name.into(),
        command: command.into(),
        location,
        enabled,
        approved: (false, "Run"),
    };
    vec![
        demo("Discord", r"C:\Users\demo\AppData\Local\Discord\Update.exe --processStart Discord.exe", "Utilisateur", true),
        demo("Steam", r"C:\Program Files (x86)\Steam\steam.exe -silent", "Utilisateur", true),
        demo("OneDrive", r"C:\Program Files\Microsoft OneDrive\OneDrive.exe /background", "Utilisateur", false),
        demo("RtkAudUService", r"C:\Windows\System32\DriverStore\RtkAudUService64.exe", "Tous les utilisateurs", true),
    ]
}

#[cfg(not(windows))]
pub fn set_startup(_: &StartupItem, _: bool) -> io::Result<()> {
    Ok(())
}

#[cfg(not(windows))]
pub fn programs() -> Vec<Program> {
    let demo = |name: &str, publisher: &str, mb| Program { name: name.into(), publisher: publisher.into(), size_mb: Some(mb), uninstall: String::new() };
    vec![demo("Discord", "Discord Inc.", 412.0), demo("Google Chrome", "Google LLC", 690.0), demo("Steam", "Valve Corporation", 2100.0)]
}

#[cfg(not(windows))]
pub fn uninstall(_: &Program) -> io::Result<()> {
    Err(io::Error::other("Windows uniquement"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn approved_byte() {
        assert!(super::approved(&[2, 0, 0]) && super::approved(&[6]) && super::approved(&[]));
        assert!(!super::approved(&[3, 0]) && !super::approved(&[7]));
    }
}
