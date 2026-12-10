//! Cœur partagé par la ligne de commande (`optirust`) et l'interface graphique (`optirust-gui`).
#![cfg_attr(not(windows), allow(dead_code))]

/// `writeln!` qui ignore les erreurs d'écriture (sortie console ou journal).
macro_rules! say {
    ($o:expr, $($a:tt)*) => {{ let _ = writeln!($o, $($a)*); }};
}

pub mod agent;
pub mod apps;
pub mod bench;
pub mod disk;
pub mod extra;
pub mod games;
pub mod glass;
pub mod media;
pub mod overlay;
pub mod overlay_app;
pub mod perf;
pub mod session;
pub mod sys;
pub mod tune;
pub mod tweaks;

use serde_json::{Map, Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tweaks::Tweak;

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Dword(u32),
    Sz(String),
}

/// Accès système. Clés écrites en entier: `HKLM\...` ou `HKCU\...`.
pub trait Reg {
    fn run(&mut self, cmd: &str) -> io::Result<()>;
    fn get(&self, key: &str, name: &str) -> Option<Val>;
    fn set(&mut self, key: &str, name: &str, v: &Val) -> io::Result<()>;
    fn del(&mut self, key: &str, name: &str) -> io::Result<()>;
    fn subkeys(&self, key: &str) -> Vec<String>;
}

pub type Backup = Map<String, Value>;

/// Dossier des données: sauvegarde, journal, mesures.
pub fn data_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(std::env::var("ProgramData").unwrap_or(r"C:\ProgramData".into())).join("optirust")
    } else {
        std::env::temp_dir().join("optirust-demo")
    }
}

pub fn backup_path() -> PathBuf {
    data_dir().join("backup.json")
}

fn to_json(v: &Option<Val>) -> Value {
    match v {
        None => Value::Null,
        Some(Val::Dword(n)) => json!({ "dword": n }),
        Some(Val::Sz(s)) => json!({ "sz": s }),
    }
}

fn from_json(v: &Value) -> Option<Val> {
    if let Some(n) = v.get("dword").and_then(Value::as_u64) {
        return Some(Val::Dword(n as u32));
    }
    v.get("sz").and_then(Value::as_str).map(|s| Val::Sz(s.into()))
}

/// Remplace `\*` final par chaque sous-clé existante.
fn expand(reg: &dyn Reg, key: &str) -> Vec<String> {
    match key.strip_suffix(r"\*") {
        Some(parent) => reg.subkeys(parent).into_iter().map(|k| format!(r"{parent}\{k}")).collect(),
        None => vec![key.to_string()],
    }
}

pub fn load_backup(path: &Path) -> Backup {
    fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_backup(path: &Path, b: &Backup) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, serde_json::to_string_pretty(b)?)
}

/// ID des réglages présents dans la sauvegarde, avec leur nombre d'entrées.
pub fn backup_ids(b: &Backup) -> Vec<(String, usize)> {
    let mut m: Vec<(String, usize)> = vec![];
    for k in b.keys() {
        let id = k.split('|').next().unwrap_or_default();
        match m.iter_mut().find(|(i, _)| i == id) {
            Some(e) => e.1 += 1,
            None => m.push((id.to_string(), 1)),
        }
    }
    m
}

#[derive(Default, Clone)]
pub struct Opts {
    pub level: u8,
    pub only: Option<Vec<String>>,
    pub exclude: Vec<String>,
    pub dry: bool,
    pub no_restore_point: bool,
    pub yes: bool,
    pub all: bool,
    pub arg: Option<String>,
}

impl Opts {
    pub fn only(ids: &[&str]) -> Self {
        Opts { level: 3, only: Some(ids.iter().map(|s| s.to_string()).collect()), ..Default::default() }
    }
    pub fn profile(name: &str) -> Option<Self> {
        let (_, level, excl, _) = tweaks::PROFILES.iter().find(|p| p.0.eq_ignore_ascii_case(name))?;
        Some(Opts { level: *level, exclude: excl.iter().map(|s| s.to_string()).collect(), ..Default::default() })
    }
}

pub fn windows_build(reg: &dyn Reg) -> u32 {
    match reg.get(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber") {
        Some(Val::Sz(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

const PCI: &str = r"HKLM\SYSTEM\CurrentControlSet\Enum\PCI";

/// Cartes graphiques et réseau PCI (clés d'instance), pour le mode MSI.
pub fn msi_devices(reg: &dyn Reg) -> Vec<String> {
    let mut v = vec![];
    for dev in reg.subkeys(PCI) {
        for inst in reg.subkeys(&format!(r"{PCI}\{dev}")) {
            let k = format!(r"{PCI}\{dev}\{inst}");
            if matches!(reg.get(&k, "Class"), Some(Val::Sz(c)) if c == "Display" || c == "Net") {
                v.push(k);
            }
        }
    }
    v
}

/// Catalogue complet pour cette machine (réglages fixes + mode MSI des périphériques détectés).
pub fn catalog(reg: &dyn Reg) -> Vec<Tweak> {
    let mut v = tweaks::all();
    let devs = msi_devices(reg);
    if !devs.is_empty() {
        v.push(tweaks::msi(&devs));
    }
    v
}

pub fn selected(reg: &dyn Reg, o: &Opts) -> Vec<Tweak> {
    catalog(reg)
        .into_iter()
        .filter(|t| match &o.only {
            Some(ids) => ids.iter().any(|i| i.eq_ignore_ascii_case(&t.id)),
            None => (1..=o.level).contains(&t.risk) && !o.exclude.iter().any(|x| x == &t.id),
        })
        .collect()
}

fn active_plan(reg: &dyn Reg) -> String {
    match reg.get(tweaks::ACTIVE_PLAN_KEY, "ActivePowerScheme") {
        Some(Val::Sz(g)) if !g.is_empty() => g,
        _ => tweaks::PLAN_BALANCED.into(),
    }
}

/// Applique les réglages. Renvoie le nombre d'échecs.
pub fn apply(reg: &mut dyn Reg, backup_path: &Path, list: Vec<Tweak>, dry: bool, out: &mut dyn Write) -> io::Result<usize> {
    let mut backup = load_backup(backup_path);
    let build = windows_build(reg);
    let mut errors = 0;
    for t in list {
        if build > 0 && t.min_build > build {
            say!(out, "[{}] ignoré: nécessite Windows build {} (ici {build})", t.id, t.min_build);
            continue;
        }
        say!(out, "[{}] {}", t.id, t.name);
        for (key, name, val) in &t.sets {
            for k in expand(reg, key) {
                let cur = reg.get(&k, name);
                if cur.as_ref() == Some(val) {
                    say!(out, "    = {k}\\{name} (déjà)");
                    continue;
                }
                say!(out, "    {} {k}\\{name}: {:?} -> {:?}", if dry { "~" } else { "+" }, cur, val);
                if dry {
                    continue;
                }
                // Garde la toute première valeur d'origine, même si on réapplique.
                let entry = format!("{}|{k}|{name}", t.id);
                backup.entry(entry).or_insert_with(|| to_json(&cur));
                save_backup(backup_path, &backup)?; // sauvegarde AVANT écriture
                if let Err(e) = reg.set(&k, name, val) {
                    errors += 1;
                    say!(out, "    ! échec: {e}");
                }
            }
        }
        for (run, undo) in &t.cmds {
            // Mémorise le plan d'alimentation actuel pour que restore le remette.
            let undo = undo.replace(tweaks::ACTIVE_PLAN_VAR, &active_plan(reg));
            let entry = format!("{}|cmd|{run}", t.id);
            if backup.contains_key(&entry) {
                say!(out, "    = {run} (déjà)");
                continue;
            }
            say!(out, "    {} {run}", if dry { "~" } else { "+" });
            if dry {
                continue;
            }
            backup.insert(entry.clone(), json!({ "undo": undo }));
            save_backup(backup_path, &backup)?;
            if let Err(e) = reg.run(run) {
                errors += 1;
                say!(out, "    ! échec: {e}");
                backup.remove(&entry);
                save_backup(backup_path, &backup)?;
            }
        }
    }
    Ok(errors)
}

/// Remet les valeurs d'origine (tout, ou `o.only`). Renvoie le nombre d'échecs.
pub fn restore(reg: &mut dyn Reg, backup_path: &Path, o: &Opts, out: &mut dyn Write) -> io::Result<usize> {
    let mut backup = load_backup(backup_path);
    let mut errors = 0;
    let keys: Vec<String> = backup.keys().cloned().collect();
    for entry in keys {
        let mut parts = entry.splitn(3, '|');
        let (Some(id), Some(k), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if o.only.as_ref().is_some_and(|ids| !ids.iter().any(|i| i.eq_ignore_ascii_case(id))) {
            continue;
        }
        let undo = backup[&entry].get("undo").and_then(Value::as_str);
        let orig = from_json(&backup[&entry]);
        match (k, undo) {
            ("cmd", Some(u)) => say!(out, "[{id}] {u}"),
            _ => say!(out, "[{id}] {k}\\{name} <- {orig:?}"),
        }
        if o.dry {
            continue;
        }
        let r = match (k, undo, &orig) {
            ("cmd", Some(u), _) => reg.run(u),
            (_, _, Some(v)) => reg.set(k, name, v),
            (_, _, None) => reg.del(k, name),
        };
        match r {
            Ok(()) => {
                backup.remove(&entry);
                save_backup(backup_path, &backup)?;
            }
            Err(e) => {
                errors += 1;
                say!(out, "    ! échec: {e}");
            }
        }
    }
    Ok(errors)
}

/// (valeurs déjà au bon réglage, total) pour un réglage.
pub fn state(reg: &dyn Reg, backup: &Backup, t: &Tweak) -> (u32, u32) {
    let (mut ok, mut n) = (0, 0);
    for (key, name, val) in &t.sets {
        for k in expand(reg, key) {
            n += 1;
            ok += (reg.get(&k, name).as_ref() == Some(val)) as u32;
        }
    }
    for (run, _) in &t.cmds {
        n += 1;
        ok += backup.contains_key(&format!("{}|cmd|{run}", t.id)) as u32;
    }
    (ok, n)
}

pub fn status(reg: &dyn Reg, backup: &Backup, o: &Opts, out: &mut dyn Write) {
    let build = windows_build(reg);
    for t in selected(reg, &Opts { level: 3, only: o.only.clone(), ..Default::default() }) {
        let (ok, n) = state(reg, backup, &t);
        let s = if build > 0 && t.min_build > build {
            "non pris en charge"
        } else if n > 0 && ok == n {
            "appliqué"
        } else if ok > 0 {
            "partiel"
        } else {
            "-"
        };
        say!(out, "{:8} niv.{} {:9} {}", t.id, t.risk, s, t.name);
    }
}

/// Crée un point de restauration Windows. Windows n'en crée pas plus d'un par 24 h (sans erreur).
pub fn restore_point(reg: &mut dyn Reg, out: &mut dyn Write) -> bool {
    say!(out, "Création d'un point de restauration Windows...");
    let cmd = "powershell -NoProfile -Command \"Checkpoint-Computer -Description 'optirust' -RestorePointType MODIFY_SETTINGS -ErrorAction Stop\"";
    match reg.run(cmd) {
        Ok(()) => true,
        Err(e) => {
            say!(
                out,
                "Point de restauration impossible ({e}). Activez la Protection du système \
                 (sysdm.cpl > Protection du système) ou désactivez cette option."
            );
            false
        }
    }
}

/// Lance un script PowerShell sans fenêtre et lit sa sortie JSON (objet seul ramené en liste).
/// Les valeurs venant de l'utilisateur passent par `env`, jamais dans le texte du script.
pub fn powershell_json(script: &str, env: &[(&str, &str)]) -> Option<Vec<Value>> {
    let mut c = std::process::Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command", &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}")]);
    c.envs(env.iter().copied());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let out = c.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    match serde_json::from_str(text.trim()).ok()? {
        Value::Array(v) => Some(v),
        Value::Null => Some(vec![]),
        v => Some(vec![v]),
    }
}

/// Envoie des fichiers à la corbeille (récupérables). Renvoie le nombre réussi.
pub fn to_recycle_bin(paths: &[PathBuf]) -> usize {
    let list = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
    let script = "Add-Type -AssemblyName Microsoft.VisualBasic; $n=0; foreach ($p in $env:OPTIRUST_PATHS -split \"`n\") { \
        try { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p,'OnlyErrorDialogs','SendToRecycleBin'); $n++ } catch {} }; $n";
    powershell_json(script, &[("OPTIRUST_PATHS", &list)]).and_then(|v| v.first()?.as_u64()).unwrap_or(0) as usize
}

/// Date UTC lisible, sans dépendance (algorithme « days from civil » inversé).
pub fn now_utc() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = ((secs / 86400) as i64, secs % 86400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

/// Écrit à la fois vers une sortie (console, interface) et dans le journal `log.txt`.
pub struct Tee<W: Write> {
    pub out: W,
    log: Option<fs::File>,
}

impl<W: Write> Tee<W> {
    /// Ouvre le journal en ajout et y note la commande lancée.
    pub fn new(out: W, what: &str) -> Self {
        let _ = fs::create_dir_all(data_dir());
        let mut log = fs::OpenOptions::new().create(true).append(true).open(data_dir().join("log.txt")).ok();
        if let Some(f) = &mut log {
            say!(f, "\n=== {} : {what}", now_utc());
        }
        Tee { out, log }
    }
}

impl<W: Write> Write for Tee<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(f) = &mut self.log {
            let _ = f.write_all(buf);
        }
        self.out.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

#[cfg(windows)]
pub mod win {
    use super::{Reg, Val};
    use std::{io, os::windows::process::CommandExt};
    use winreg::{RegKey, enums::*};

    pub struct WinReg;

    /// Vrai si le processus peut écrire dans HKLM (lancé en administrateur).
    pub fn is_admin() -> bool {
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(r"SYSTEM\CurrentControlSet\Control", KEY_WRITE).is_ok()
    }

    fn open(key: &str) -> io::Result<(RegKey, &str)> {
        let (hive, path) = key.split_once('\\').unwrap_or((key, ""));
        let h = match hive {
            "HKLM" => HKEY_LOCAL_MACHINE,
            "HKCU" => HKEY_CURRENT_USER,
            _ => return Err(io::Error::other(format!("ruche inconnue: {hive}"))),
        };
        Ok((RegKey::predef(h), path))
    }

    impl Reg for WinReg {
        fn run(&mut self, cmd: &str) -> io::Result<()> {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000; // pas de fenêtre noire depuis l'interface
            // raw_arg: Rust échapperait les guillemets en \" que cmd ne comprend pas (chemins avec espaces cassés).
            let st = std::process::Command::new("cmd").raw_arg(format!("/S /C \"{cmd}\"")).creation_flags(CREATE_NO_WINDOW).status()?;
            if st.success() { Ok(()) } else { Err(io::Error::other(format!("code de sortie {st}"))) }
        }
        fn get(&self, key: &str, name: &str) -> Option<Val> {
            let (h, p) = open(key).ok()?;
            let k = h.open_subkey(p).ok()?;
            k.get_value::<u32, _>(name).map(Val::Dword).or_else(|_| k.get_value::<String, _>(name).map(Val::Sz)).ok()
        }
        fn set(&mut self, key: &str, name: &str, v: &Val) -> io::Result<()> {
            let (h, p) = open(key)?;
            let (k, _) = h.create_subkey(p)?;
            match v {
                Val::Dword(n) => k.set_value(name, n),
                Val::Sz(s) => k.set_value(name, s),
            }
        }
        fn del(&mut self, key: &str, name: &str) -> io::Result<()> {
            let (h, p) = open(key)?;
            match h.open_subkey_with_flags(p, KEY_SET_VALUE).and_then(|k| k.delete_value(name)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                r => r,
            }
        }
        fn subkeys(&self, key: &str) -> Vec<String> {
            open(key).and_then(|(h, p)| h.open_subkey(p)).map(|k| k.enum_keys().filter_map(Result::ok).collect()).unwrap_or_default()
        }
    }
}

/// Registre en mémoire: tests, et démo de l'interface hors Windows.
#[derive(Default)]
pub struct MemReg {
    pub values: HashMap<(String, String), Val>,
    pub ran: Vec<String>,
}

impl MemReg {
    pub fn demo() -> Self {
        let mut r = MemReg::default();
        let nt = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        for (k, n, v) in [
            (nt, "ProductName", "Windows 10 Pro"),
            (nt, "DisplayVersion", "24H2"),
            (nt, "CurrentBuildNumber", "26100"),
            (r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString", "AMD Ryzen 7 7800X3D 8-Core Processor"),
            (&format!(r"{}\0000", sys::GPU_CLASS), "DriverDesc", "NVIDIA GeForce RTX 4070 SUPER"),
            (r"HKCU\Control Panel\Mouse", "MouseSpeed", "1"),
        ] {
            let _ = r.set(k, n, &Val::Sz(v.into()));
        }
        let _ = r.set(r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{demo}", "EnableDHCP", &Val::Dword(1));
        r
    }
}

impl Reg for MemReg {
    fn run(&mut self, cmd: &str) -> io::Result<()> {
        self.ran.push(cmd.into());
        Ok(())
    }
    fn get(&self, k: &str, n: &str) -> Option<Val> {
        self.values.get(&(k.into(), n.into())).cloned()
    }
    fn set(&mut self, k: &str, n: &str, v: &Val) -> io::Result<()> {
        self.values.insert((k.into(), n.into()), v.clone());
        Ok(())
    }
    fn del(&mut self, k: &str, n: &str) -> io::Result<()> {
        self.values.remove(&(k.into(), n.into()));
        Ok(())
    }
    fn subkeys(&self, k: &str) -> Vec<String> {
        let pre = format!(r"{k}\");
        let mut v: Vec<String> = self
            .values
            .keys()
            .filter_map(|(key, _)| key.strip_prefix(&pre).map(|s| s.split('\\').next().unwrap_or(s).to_string()))
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

/// Accès système de la plateforme: le vrai registre sous Windows, une démo ailleurs.
pub fn system() -> Box<dyn Reg + Send> {
    #[cfg(windows)]
    return Box::new(win::WinReg);
    #[cfg(not(windows))]
    Box::new(MemReg::demo())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_then_restore_returns_exact_original_state() {
        let tmp = std::env::temp_dir().join(format!("optirust-test-{}.json", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let out = &mut io::sink();
        let iface = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{abc}";
        let gpu = format!(r"{PCI}\VEN_10DE&DEV_2783\4&1234");
        let mut reg = MemReg::default();
        reg.set(r"HKCU\Control Panel\Mouse", "MouseSpeed", &Val::Sz("1".into())).unwrap();
        reg.set(iface, "DhcpIPAddress", &Val::Sz("10.0.0.2".into())).unwrap();
        reg.set(&gpu, "Class", &Val::Sz("Display".into())).unwrap();
        let my_plan = Val::Sz("aaaaaaaa-1111-2222-3333-444444444444".into());
        reg.set(tweaks::ACTIVE_PLAN_KEY, "ActivePowerScheme", &my_plan).unwrap();
        let before = reg.values.clone();

        let dry = Opts { level: 3, dry: true, ..Default::default() };
        let l = selected(&reg, &dry);
        assert_eq!(apply(&mut reg, &tmp, l, true, out).unwrap(), 0);
        assert_eq!(reg.values, before, "dry-run ne doit rien écrire");
        assert!(reg.ran.is_empty(), "dry-run ne doit rien lancer");

        let all = Opts { level: 3, ..Default::default() };
        let l = selected(&reg, &all);
        assert_eq!(apply(&mut reg, &tmp, l, false, out).unwrap(), 0);
        let ran = reg.ran.len();
        assert_eq!(reg.get(iface, "TCPNoDelay"), Some(Val::Dword(1)), "joker \\* étendu");
        let msi = format!(r"{gpu}\Device Parameters\Interrupt Management\MessageSignaledInterruptProperties");
        assert_eq!(reg.get(&msi, "MSISupported"), Some(Val::Dword(1)), "MSI pour la carte graphique");
        let l = selected(&reg, &all);
        apply(&mut reg, &tmp, l, false, out).unwrap(); // ne doit pas écraser l'original
        assert_eq!(reg.ran.len(), ran, "commandes déjà faites non relancées");
        apply(&mut reg, &tmp, vec![tweaks::game(r"C:\Jeux\cs2.exe")], false, out).unwrap();
        apply(&mut reg, &tmp, vec![tweaks::dns("1.1.1.1", "1.0.0.1")], false, out).unwrap();

        assert_eq!(restore(&mut reg, &tmp, &all, out).unwrap(), 0);
        assert_eq!(reg.values, before);
        assert_eq!(reg.ran.len(), (ran + 1) * 2, "chaque commande annulée une fois");
        assert!(reg.ran.contains(&"powercfg /setactive aaaaaaaa-1111-2222-3333-444444444444".to_string()));
        assert!(load_backup(&tmp).is_empty());

        assert!(selected(&reg, &Opts { level: 1, ..Default::default() }).iter().all(|t| t.risk == 1));
        let ids: Vec<String> = selected(&reg, &Opts::profile("streaming").unwrap()).into_iter().map(|t| t.id).collect();
        assert!(ids.contains(&"NET-01".into()) && !ids.contains(&"CPU-01".into()));
        assert!(!ids.iter().any(|i| i.starts_with("SEC") || i.starts_with("PREF") || i.starts_with("FEAT")), "ni sécurité ni préférences dans un profil");
        assert!(Opts::profile("x").is_none());

        let ids: Vec<String> = catalog(&reg).into_iter().map(|t| t.id).collect();
        let mut uniq = ids.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(ids.len(), uniq.len(), "ID en double");
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn skips_tweaks_needing_newer_windows() {
        let tmp = std::env::temp_dir().join(format!("optirust-build-{}.json", std::process::id()));
        let mut reg = MemReg::default();
        let nt = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        reg.set(nt, "CurrentBuildNumber", &Val::Sz("19045".into())).unwrap();
        let l = selected(&reg, &Opts::only(&["TMR-01"]));
        apply(&mut reg, &tmp, l, false, &mut io::sink()).unwrap();
        assert_eq!(reg.values.len(), 1, "Windows 10: TMR-01 ignoré");
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn date_format() {
        let d = now_utc();
        assert!(d.starts_with("20") && d.ends_with("UTC") && d.len() == 20, "{d}");
    }
}

/// Logo de l'application (PNG embarqué) en RGBA 8 bits: (pixels, largeur, hauteur).
/// `small`: version 32 px pour la zone de notification, sinon 256 px.
pub fn logo_rgba(small: bool) -> (Vec<u8>, u32, u32) {
    let bytes: &[u8] = if small { include_bytes!("../assets/icon-32.png") } else { include_bytes!("../assets/icon.png") };
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut r = dec.read_info().expect("logo PNG embarqué");
    let mut buf = vec![0; r.output_buffer_size().expect("taille du logo")];
    let info = r.next_frame(&mut buf).expect("logo PNG embarqué");
    assert_eq!(info.color_type, png::ColorType::Rgba, "le logo doit être en RGBA");
    buf.truncate(info.buffer_size());
    (buf, info.width, info.height)
}

#[cfg(test)]
mod logo_tests {
    #[test]
    fn logo_se_decode() {
        for (small, n) in [(true, 32), (false, 256)] {
            let (px, w, h) = super::logo_rgba(small);
            assert_eq!((w, h, px.len()), (n, n, (n * n * 4) as usize));
        }
    }
}
