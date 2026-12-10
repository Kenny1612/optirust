//! Détection des jeux Steam et Epic installés.
use crate::{Reg, Val};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct Game {
    pub name: String,
    pub exe: PathBuf,
}

// Exe utilitaires ou noms trop génériques: Image File Execution Options agit par NOM d'exe,
// donc régler « launcher.exe » toucherait tous les programmes de ce nom.
const SKIP: &[&str] = &[
    "unins",
    "setup",
    "install",
    "crash",
    "report",
    "redist",
    "dxsetup",
    "launcher",
    "helper",
    "updater",
    "update",
    "easyanticheat",
    "battleye",
    "prereq",
    "dotnet",
    "vc_",
    "cef",
    "browser",
    "service",
    "uploader",
    "server",
    "editor",
    "benchmark",
    "config",
];
const GENERIC: &[&str] = &[
    "game.exe",
    "start.exe",
    "play.exe",
    "client.exe",
    "main.exe",
    "app.exe",
    "run.exe",
];

pub fn is_game_exe(p: &Path) -> bool {
    let n = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    n.ends_with(".exe") && !SKIP.iter().any(|s| n.contains(s)) && !GENERIC.contains(&n.as_str())
}

/// Valeurs d'une clé dans un fichier VDF/ACF Steam (lignes `"clé"  "valeur"`).
pub fn vdf_values(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split('"').collect();
            (p.len() >= 4 && p[1].eq_ignore_ascii_case(key)).then(|| p[3].replace(r"\\", r"\"))
        })
        .collect()
}

/// shortcut: Steam n'indique pas l'exe du jeu; on prend le plus gros .exe non utilitaire
/// (4 niveaux de dossiers). Lire appinfo.vdf (binaire) si ça se trompe trop souvent.
pub fn pick_exe(dir: &Path) -> Option<PathBuf> {
    fn walk(d: &Path, depth: u8, best: &mut Option<(u64, PathBuf)>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let (p, Ok(m)) = (e.path(), e.metadata()) else {
                continue;
            };
            if m.is_dir() {
                if depth > 0 {
                    walk(&p, depth - 1, best);
                }
            } else if is_game_exe(&p) && best.as_ref().is_none_or(|(s, _)| m.len() > *s) {
                *best = Some((m.len(), p));
            }
        }
    }
    let mut best = None;
    walk(dir, 4, &mut best);
    best.map(|b| b.1)
}

pub fn steam_root(reg: &dyn Reg) -> Option<PathBuf> {
    match reg.get(r"HKCU\Software\Valve\Steam", "SteamPath") {
        Some(Val::Sz(p)) if !p.is_empty() => Some(PathBuf::from(p)),
        _ => None,
    }
}

pub fn steam(root: &Path) -> Vec<Game> {
    let mut libs: Vec<PathBuf> =
        fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
            .map(|t| {
                vdf_values(&t, "path")
                    .into_iter()
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default();
    if libs.is_empty() {
        libs.push(root.to_path_buf());
    }
    let mut games = vec![];
    for lib in libs {
        let apps = lib.join("steamapps");
        let Ok(rd) = fs::read_dir(&apps) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "acf") {
                continue;
            }
            let Ok(t) = fs::read_to_string(&p) else {
                continue;
            };
            let (Some(name), Some(dir)) = (
                vdf_values(&t, "name").pop(),
                vdf_values(&t, "installdir").pop(),
            ) else {
                continue;
            };
            if name.contains("Redistributable")
                || name.contains("Steam Linux Runtime")
                || name.contains("Proton")
            {
                continue;
            }
            if let Some(exe) = pick_exe(&apps.join("common").join(dir)) {
                games.push(Game { name, exe });
            }
        }
    }
    games
}

/// Tous les jeux Steam et Epic: (nom, chemin de l'exe au format Windows).
pub fn detect(reg: &dyn Reg) -> Vec<(String, String)> {
    let mut found = steam_root(reg).map(|r| steam(&r)).unwrap_or_default();
    if let Ok(pd) = std::env::var("ProgramData") {
        found.extend(epic(&Path::new(&pd).join(r"Epic\EpicGamesLauncher\Data\Manifests")));
    }
    found.into_iter().map(|g| (g.name, g.exe.to_string_lossy().replace('/', r"\"))).collect()
}

pub fn epic(manifests: &Path) -> Vec<Game> {
    let Ok(rd) = fs::read_dir(manifests) else {
        return vec![];
    };
    rd.flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "item"))
        .filter_map(|e| {
            let v: Value = serde_json::from_str(&fs::read_to_string(e.path()).ok()?).ok()?;
            let exe =
                Path::new(v["InstallLocation"].as_str()?).join(v["LaunchExecutable"].as_str()?);
            is_game_exe(&exe).then(|| Game {
                name: v["DisplayName"].as_str().unwrap_or("?").into(),
                exe,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_steam_and_epic_games() {
        let root = std::env::temp_dir().join(format!("optirust-games-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let apps = root.join("steamapps");
        let bin = apps
            .join("common")
            .join("Counter-Strike Global Offensive")
            .join("game")
            .join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("cs2.exe"), vec![0; 50]).unwrap();
        fs::write(bin.join("UnityCrashHandler64.exe"), vec![0; 500]).unwrap();
        fs::write(bin.join("launcher.exe"), vec![0; 900]).unwrap();
        let lib = root.to_string_lossy().replace('\\', r"\\");
        fs::write(
            apps.join("libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{lib}\"\n\t}}\n}}"),
        )
        .unwrap();
        fs::write(apps.join("appmanifest_730.acf"), "\"AppState\"\n{\n\t\"name\"\t\t\"Counter-Strike 2\"\n\t\"installdir\"\t\t\"Counter-Strike Global Offensive\"\n}").unwrap();
        fs::write(
            apps.join("appmanifest_228980.acf"),
            "\"name\" \"Steamworks Common Redistributables\"\n\"installdir\" \"Steamworks Shared\"",
        )
        .unwrap();

        let g = steam(&root);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "Counter-Strike 2");
        assert_eq!(
            g[0].exe,
            bin.join("cs2.exe"),
            "utilitaires ignorés même plus gros"
        );

        let man = root.join("epic");
        fs::create_dir_all(&man).unwrap();
        fs::write(man.join("a.item"), r#"{"DisplayName":"Fortnite","InstallLocation":"C:\\Epic\\Fortnite","LaunchExecutable":"FortniteGame/Binaries/Win64/FortniteLauncher.exe"}"#).unwrap();
        fs::write(man.join("b.item"), r#"{"DisplayName":"Rocket League","InstallLocation":"C:\\Epic\\RL","LaunchExecutable":"Binaries/Win64/RocketLeague.exe"}"#).unwrap();
        let e = epic(&man);
        assert_eq!(e.len(), 1, "launcher ignoré");
        assert_eq!(e[0].name, "Rocket League");
        fs::remove_dir_all(&root).unwrap();
    }
}
