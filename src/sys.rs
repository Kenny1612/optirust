//! Infos système, mesures avant/après, test DNS, nettoyage et applications préinstallées.
use crate::{Reg, Val, data_dir};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const GPU_CLASS: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
const NT: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";

fn sz(reg: &dyn Reg, key: &str, name: &str) -> String {
    match reg.get(key, name) {
        Some(Val::Sz(s)) => s.trim().to_string(),
        _ => "?".into(),
    }
}

pub struct Info {
    pub os: String,
    pub cpu: String,
    pub gpu: String,
    pub ram_gb: f64,
    pub plan: String,
}

pub fn info(reg: &dyn Reg) -> Info {
    let build = crate::windows_build(reg);
    let mut os = sz(reg, NT, "ProductName");
    if build >= 22000 {
        os = os.replace("Windows 10", "Windows 11"); // ProductName dit toujours « Windows 10 »
    }
    let gpus: Vec<String> = reg
        .subkeys(GPU_CLASS)
        .iter()
        .filter_map(|k| match reg.get(&format!(r"{GPU_CLASS}\{k}"), "DriverDesc") {
            Some(Val::Sz(s)) if !s.contains("Basic") => Some(s),
            _ => None,
        })
        .collect();
    let plan = match reg.get(crate::tweaks::ACTIVE_PLAN_KEY, "ActivePowerScheme") {
        Some(Val::Sz(g)) => match g.as_str() {
            "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c" => "Performances élevées".into(),
            "381b4222-f694-41f0-9685-ff5bb260df2e" => "Utilisation normale".into(),
            "a1841308-3541-4fab-bc81-f71556f20b4a" => "Économie d'énergie".into(),
            "e9a42b02-d5df-448d-aa00-03f14749eb61" => "Performances optimales".into(),
            _ => "Personnalisé".into(),
        },
        _ => "?".into(),
    };
    let ram_gb = sysinfo::System::new()
        .map(|mut s| {
            s.refresh_memory();
            s.total_memory() as f64 / 1e9
        })
        .unwrap_or(0.0);
    Info {
        os: format!("{os} {} (build {build})", sz(reg, NT, "DisplayVersion")),
        cpu: sz(reg, r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString"),
        gpu: if gpus.is_empty() { "?".into() } else { gpus.join(", ") },
        ram_gb,
        plan,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    pub processes: usize,
    pub cpu_pct: f32,
    pub ram_used_gb: f64,
}

/// Mesure l'état au repos (dure environ 1 s, le temps de mesurer la charge CPU).
pub fn measure() -> Metrics {
    let Ok(mut s) = sysinfo::System::new() else { return Metrics::default() };
    s.refresh_cpu_usage();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.max(Duration::from_millis(1000)));
    s.refresh_cpu_usage();
    s.refresh_memory();
    s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    Metrics { processes: s.processes().len(), cpu_pct: s.global_cpu_usage(), ram_used_gb: s.used_memory() as f64 / 1e9 }
}

fn metrics_path() -> PathBuf {
    data_dir().join("mesures.json")
}

/// Mesure « avant optimisation » enregistrée (la première seulement).
pub fn before() -> Option<(String, Metrics)> {
    let v: Value = serde_json::from_str(&fs::read_to_string(metrics_path()).ok()?).ok()?;
    Some((
        v["date"].as_str()?.into(),
        Metrics {
            processes: v["processes"].as_u64()? as usize,
            cpu_pct: v["cpu_pct"].as_f64()? as f32,
            ram_used_gb: v["ram_used_gb"].as_f64()?,
        },
    ))
}

/// Enregistre `m` comme référence « avant », sauf si une référence existe déjà.
pub fn save_before_once(m: &Metrics) {
    if before().is_none() {
        let _ = fs::create_dir_all(data_dir());
        let v = json!({ "date": crate::now_utc(), "processes": m.processes, "cpu_pct": m.cpu_pct, "ram_used_gb": m.ram_used_gb });
        let _ = fs::write(metrics_path(), v.to_string());
    }
}

/// (nom, DNS principal, DNS secondaire)
pub const DNS: &[(&str, &str, &str)] = &[
    ("Cloudflare", "1.1.1.1", "1.0.0.1"),
    ("Google", "8.8.8.8", "8.8.4.4"),
    ("Quad9", "9.9.9.9", "149.112.112.112"),
    ("OpenDNS", "208.67.222.222", "208.67.220.220"),
    ("AdGuard", "94.140.14.14", "94.140.15.15"),
];

/// Meilleur temps de connexion TCP (port 53) sur 3 essais, en ms. `None` = injoignable.
pub fn dns_ping(ip: &str) -> Option<f64> {
    let addr: SocketAddr = format!("{ip}:53").parse().ok()?;
    (0..3)
        .filter_map(|_| {
            let t = Instant::now();
            TcpStream::connect_timeout(&addr, Duration::from_millis(1500)).ok()?;
            Some(t.elapsed().as_secs_f64() * 1000.0)
        })
        .reduce(f64::min)
}

/// Vide le contenu des dossiers (pas les dossiers eux-mêmes). Fichiers verrouillés ignorés.
/// Un préfixe limite la suppression aux fichiers dont le nom commence par lui.
pub fn clean(dirs: &[(PathBuf, Option<&str>)], dry: bool, out: &mut dyn Write) -> u64 {
    let mut freed = 0;
    for (dir, prefix) in dirs {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            if prefix.is_some_and(|p| !e.file_name().to_string_lossy().starts_with(p)) {
                continue;
            }
            let p = e.path();
            let size = dir_size(&p);
            let ok = dry || if p.is_dir() { fs::remove_dir_all(&p).is_ok() } else { fs::remove_file(&p).is_ok() };
            if ok {
                freed += size;
            }
        }
        say!(out, "    {}", dir.display());
    }
    freed
}

fn dir_size(p: &Path) -> u64 {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => fs::read_dir(p).map(|r| r.flatten().map(|e| dir_size(&e.path())).sum()).unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// Dossiers à vider. `extended` ajoute mises à jour téléchargées, rapports de plantage et miniatures.
/// Une variable d'environnement absente ou relative saute le dossier (jamais la racine).
pub fn clean_dirs(var: impl Fn(&str) -> Option<String>, extended: bool) -> Vec<(PathBuf, Option<&'static str>)> {
    let base = |name: &str| var(name).filter(|v| Path::new(v).is_absolute()).map(PathBuf::from);
    let mut v: Vec<(PathBuf, Option<&str>)> = vec![];
    v.extend(base("TEMP").map(|p| (p, None)));
    let root = base("SystemRoot");
    v.extend(root.clone().map(|p| (p.join("Temp"), None)));
    let local = base("LOCALAPPDATA");
    if let Some(l) = &local {
        for sub in ["D3DSCache", r"NVIDIA\DXCache", r"NVIDIA\GLCache", r"AMD\DxCache", r"AMD\DxcCache", r"AMD\GLCache"] {
            v.push((l.join(sub), None));
        }
        // Caches des navigateurs (ni mots de passe, ni historique, ni connexions).
        for browser in [r"Google\Chrome", r"Microsoft\Edge", r"BraveSoftware\Brave-Browser"] {
            for sub in [r"Cache\Cache_Data", "Code Cache", "GPUCache"] {
                v.push((l.join(browser).join(r"User Data\Default").join(sub), None));
            }
        }
        // Firefox: un cache par profil.
        if let Ok(rd) = std::fs::read_dir(l.join(r"Mozilla\Firefox\Profiles")) {
            v.extend(rd.flatten().map(|e| (e.path().join("cache2"), None)));
        }
        for sub in [r"Steam\htmlcache", r"Microsoft\Windows\INetCache\IE"] {
            v.push((l.join(sub), None));
        }
    }
    if let Some(a) = base("APPDATA") {
        for sub in [r"discord\Cache\Cache_Data", r"discord\Code Cache", r"discord\GPUCache"] {
            v.push((a.join(sub), None));
        }
    }
    if extended {
        if let Some(r) = &root {
            v.push((r.join(r"SoftwareDistribution\Download"), None));
            v.push((r.join("Minidump"), None));
            v.push((r.join("LiveKernelReports"), None));
            v.push((r.join(r"Logs\CBS"), None));
            v.push((r.join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache"), None));
        }
        if let Some(l) = &local {
            v.push((l.join(r"Microsoft\Windows\Explorer"), Some("thumbcache_")));
            v.push((l.join("CrashDumps"), None));
        }
        if let Some(pd) = base("ProgramData") {
            v.push((pd.join(r"Microsoft\Windows\WER\ReportArchive"), None));
            v.push((pd.join(r"Microsoft\Windows\WER\ReportQueue"), None));
        }
    }
    v
}

/// Applications préinstallées supprimables: (paquet Appx, nom affiché).
pub const BLOAT: &[(&str, &str)] = &[
    ("king.com.CandyCrushSaga", "Candy Crush Saga"),
    ("king.com.CandyCrushSodaSaga", "Candy Crush Soda Saga"),
    ("Clipchamp.Clipchamp", "Clipchamp"),
    ("Microsoft.BingNews", "Actualités"),
    ("Microsoft.BingWeather", "Météo"),
    ("Microsoft.GetHelp", "Obtenir de l'aide"),
    ("Microsoft.Getstarted", "Astuces"),
    ("Microsoft.MicrosoftOfficeHub", "Microsoft 365 (Office)"),
    ("Microsoft.MicrosoftSolitaireCollection", "Solitaire Collection"),
    ("Microsoft.People", "Contacts"),
    ("Microsoft.PowerAutomateDesktop", "Power Automate"),
    ("Microsoft.Todos", "Microsoft To Do"),
    ("Microsoft.WindowsFeedbackHub", "Hub de commentaires"),
    ("Microsoft.549981C3F5F10", "Cortana"),
    ("MicrosoftTeams", "Teams (personnel)"),
];

/// Supprime les paquets pour l'utilisateur courant. Irréversible (réinstallation via le Microsoft Store).
pub fn debloat(reg: &mut dyn Reg, pkgs: &[&str], dry: bool, out: &mut dyn Write) -> usize {
    let mut errors = 0;
    for p in pkgs {
        if !BLOAT.iter().any(|b| b.0 == *p) {
            say!(out, "    ! paquet hors liste ignoré: {p}");
            continue;
        }
        say!(out, "    {} {p}", if dry { "~" } else { "-" });
        if !dry {
            let cmd = format!("powershell -NoProfile -Command \"Get-AppxPackage -Name '{p}' | Remove-AppxPackage\"");
            if let Err(e) = reg.run(&cmd) {
                errors += 1;
                say!(out, "    ! échec: {e}");
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::sink;

    #[test]
    fn clean_is_safe_and_counts() {
        assert!(clean_dirs(|_| None, true).is_empty());
        assert!(clean_dirs(|_| Some("relatif".into()), true).is_empty());
        let root = std::env::temp_dir().join(format!("optirust-clean-{}", std::process::id()));
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("a.tmp"), b"12345").unwrap();
        fs::write(root.join("sub").join("b.tmp"), b"123").unwrap();
        fs::write(root.join("thumbcache_32.db"), b"12").unwrap();
        let all = [(root.clone(), None)];
        assert_eq!(clean(&[(root.clone(), Some("thumbcache_"))], true, &mut sink()), 2);
        assert_eq!(clean(&all, true, &mut sink()), 10);
        assert!(root.join("a.tmp").exists(), "dry-run garde les fichiers");
        assert_eq!(clean(&all, false, &mut sink()), 10);
        assert!(root.exists() && fs::read_dir(&root).unwrap().next().is_none());
        fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn debloat_only_known_packages() {
        let mut reg = crate::MemReg::default();
        debloat(&mut reg, &["Microsoft.BingNews", "Evil'; rm -rf"], false, &mut sink());
        assert_eq!(reg.ran.len(), 1);
        assert!(reg.ran[0].contains("'Microsoft.BingNews'"));
    }

    #[test]
    fn info_reads_demo_registry() {
        let i = info(&crate::MemReg::demo());
        assert!(i.os.starts_with("Windows 11 Pro 24H2"), "{}", i.os);
        assert!(i.gpu.contains("RTX"));
    }
}
