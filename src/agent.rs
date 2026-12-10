//! Tâche de fond (optirust-gui.exe --overlay): mode jeu automatique, démarrage avec Windows,
//! mises à jour depuis les releases GitHub.
use crate::{data_dir, overlay::OverlayCfg};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn cmd(program: &str) -> Command {
    #[allow(unused_mut)] // modifié seulement sous Windows
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    c
}

fn run(program: &str, args: &[&str]) -> Option<String> {
    let o = cmd(program).args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

// ---------- Mode jeu automatique ----------

/// Plan d'alimentation « Performances élevées » de Windows.
pub const HIGH_PERF: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

/// Premier GUID trouvé dans la sortie de `powercfg /getactivescheme` (quelle que soit la langue).
pub fn parse_guid(text: &str) -> Option<String> {
    text.split(|c: char| !(c.is_ascii_hexdigit() || c == '-'))
        .find(|w| w.len() == 36 && w.split('-').map(str::len).eq([8, 4, 4, 4, 12]))
        .map(str::to_lowercase)
}

#[derive(serde::Serialize, serde::Deserialize, Default, Debug, PartialEq)]
struct Active {
    game: String,
    plan: Option<String>,
    closed: Vec<PathBuf>,
}

/// Pendant qu'un jeu de la liste tourne: plan Performances élevées et fermeture des applications
/// choisies; à la fermeture du jeu, tout revient (plan d'origine, applications relancées).
#[derive(Default)]
pub struct GameMode {
    active: Option<Active>,
    last_purge: Option<std::time::Instant>,
}

fn state_path() -> PathBuf {
    data_dir().join("mode-jeu.json")
}

impl GameMode {
    /// Reprend l'état laissé par un arrêt brutal pour pouvoir le défaire.
    pub fn recover() -> Self {
        GameMode { active: fs::read_to_string(state_path()).ok().and_then(|s| serde_json::from_str(&s).ok()), last_purge: None }
    }

    pub fn game(&self) -> Option<&str> {
        self.active.as_ref().map(|a| a.game.as_str())
    }

    /// À appeler régulièrement. Renvoie un message quand le mode jeu démarre ou s'arrête.
    pub fn tick(&mut self, cfg: &OverlayCfg, sys: &mut sysinfo::System) -> Option<String> {
        if !cfg!(windows) {
            return None; // pas de powercfg ni de processus à fermer en démo
        }
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let name = |p: &sysinfo::Process| p.name().to_string_lossy().to_lowercase();
        let running = sys.processes().values().find(|p| cfg.game_exes.contains(&name(p))).map(|p| (name(p), p.pid().as_u32()));
        // Priorité et mémoire: réglages du profil du jeu s'il en a un (page Overlay > Profil).
        if let Some(a) = &self.active
            && cfg.for_app(&a.game).purge_standby
        {
            let since = self.last_purge.map(|t| t.elapsed().as_secs());
            if crate::tune::should_purge(crate::tune::free_mb(), since) {
                let _ = crate::tune::purge_standby();
                self.last_purge = Some(std::time::Instant::now());
            }
        }
        match (&self.active, running) {
            (None, Some((game, pid))) if cfg.game_mode => {
                if cfg.for_app(&game).boost {
                    crate::tune::boost(pid);
                }
                let plan = run("powercfg", &["/getactivescheme"]).and_then(|o| parse_guid(&o));
                if plan.as_deref() != Some(HIGH_PERF) {
                    run("powercfg", &["/setactive", HIGH_PERF]);
                }
                let mut closed = vec![];
                for p in sys.processes().values().filter(|p| cfg.close_apps.contains(&name(p))) {
                    if let Some(exe) = p.exe()
                        && !closed.iter().any(|c: &PathBuf| c == exe)
                    {
                        closed.push(exe.to_path_buf());
                    }
                    p.kill();
                }
                let a = Active { game: game.clone(), plan, closed };
                let _ = fs::create_dir_all(data_dir());
                let _ = fs::write(state_path(), serde_json::to_string(&a).unwrap_or_default());
                self.active = Some(a);
                Some(format!("Mode jeu activé pour {game}"))
            }
            (Some(_), None) => self.stop(),
            _ => None,
        }
    }

    pub fn stop(&mut self) -> Option<String> {
        let a = self.active.take()?;
        if let Some(plan) = &a.plan {
            run("powercfg", &["/setactive", plan]);
        }
        for exe in &a.closed {
            // Via l'explorateur: l'application repart sans les droits administrateur de l'agent.
            let _ = cmd("explorer.exe").arg(exe).spawn();
        }
        let _ = fs::remove_file(state_path());
        Some(format!("Mode jeu terminé ({})", a.game))
    }
}

// ---------- Démarrage avec Windows ----------

const TASK: &str = "optirust-agent";

/// Tâche planifiée à l'ouverture de session, avec les droits les plus élevés (l'overlay en a
/// besoin pour lire les événements DirectX), sans limite de durée et aussi sur batterie.
pub fn set_autostart(on: bool, exe: &Path) -> bool {
    if !on {
        return run("schtasks", &["/Delete", "/TN", TASK, "/F"]).is_some();
    }
    let exe = exe.display().to_string().replace('\'', "''");
    let script = format!(
        "$a=New-ScheduledTaskAction -Execute '{exe}' -Argument '--overlay'; $t=New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME; \
         $s=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Seconds 0); \
         Register-ScheduledTask -TaskName {TASK} -Action $a -Trigger $t -Settings $s -RunLevel Highest -Force | Out-Null"
    );
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]).is_some()
}

pub fn autostart_enabled() -> bool {
    cfg!(windows) && run("schtasks", &["/Query", "/TN", TASK]).is_some()
}

// ---------- Mises à jour ----------

/// Dépôt GitHub, fixé à la compilation par la CI (variable OPTIRUST_REPO = owner/nom).
pub const REPO: Option<&str> = option_env!("OPTIRUST_REPO");
pub const EXES: [&str; 2] = ["optirust.exe", "optirust-gui.exe"];

fn version(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split(['.', '-']).map_while(|x| x.parse().ok()).collect()
}

pub fn newer(tag: &str, current: &str) -> bool {
    version(tag) > version(current)
}

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub notes: String,
    pub prerelease: bool,
    pub assets: Vec<(String, String)>,
}

fn repo() -> Result<&'static str, String> {
    REPO.filter(|r| !r.is_empty()).ok_or("Mises à jour indisponibles: cette version n'a pas été compilée par GitHub.".into())
}

/// Release la plus récente de la liste GitHub (bêta comprises si `beta`), si plus récente que `current`.
pub fn pick(list: &serde_json::Value, beta: bool, current: &str) -> Option<Release> {
    let r = list.as_array()?.iter().find(|r| !r["draft"].as_bool().unwrap_or(false) && (beta || !r["prerelease"].as_bool().unwrap_or(false)))?;
    let tag = r["tag_name"].as_str().unwrap_or_default().to_string();
    let assets = r["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some((a["name"].as_str()?.to_string(), a["browser_download_url"].as_str()?.to_string())))
        .filter(|(n, _)| EXES.contains(&n.as_str()))
        .collect();
    let notes = r["body"].as_str().unwrap_or_default().replace("\r", "");
    newer(&tag, current).then_some(Release { tag, notes, prerelease: r["prerelease"].as_bool().unwrap_or(false), assets })
}

/// Dernière release publiée (canal bêta compris si `beta`), si elle est plus récente que cette version.
pub fn check(beta: bool) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{}/releases?per_page=20", repo()?);
    let body = run("curl", &["-fsSL", "-H", "User-Agent: optirust", &url]).ok_or("GitHub injoignable.")?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    Ok(pick(&v, beta, env!("CARGO_PKG_VERSION")))
}

/// Télécharge les exe puis remplace ceux de `dir` (un exe en cours d'exécution peut être
/// renommé sous Windows: l'ancien devient .old, gardé pour revenir en arrière).
pub fn install(rel: &Release, dir: &Path) -> Result<usize, String> {
    if rel.assets.is_empty() {
        return Err("Aucun exécutable dans cette release.".into());
    }
    for (name, url) in &rel.assets {
        let new = dir.join(format!("{name}.new"));
        run("curl", &["-fsSL", "-o", &new.to_string_lossy(), url]).ok_or(format!("Téléchargement de {name} échoué."))?;
    }
    for (name, _) in &rel.assets {
        let (cur, old, new) = (dir.join(name), dir.join(format!("{name}.old")), dir.join(format!("{name}.new")));
        let _ = fs::remove_file(&old);
        if cur.exists() {
            fs::rename(&cur, &old).map_err(|e| format!("{name}: {e}"))?;
        }
        fs::rename(&new, &cur).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(rel.assets.len())
}

/// Une version précédente est gardée (.old) après chaque mise à jour.
pub fn has_backup(dir: &Path) -> bool {
    EXES.iter().any(|n| dir.join(format!("{n}.old")).exists())
}

/// Échange les exe actuels et ceux de la version précédente (refaire = revenir à la nouvelle).
pub fn rollback(dir: &Path) -> Result<usize, String> {
    let mut n = 0;
    for name in EXES {
        let (cur, old, tmp) = (dir.join(name), dir.join(format!("{name}.old")), dir.join(format!("{name}.swap")));
        if !old.exists() {
            continue;
        }
        let _ = fs::remove_file(&tmp);
        if cur.exists() {
            fs::rename(&cur, &tmp).map_err(|e| format!("{name}: {e}"))?;
        }
        fs::rename(&old, &cur).map_err(|e| format!("{name}: {e}"))?;
        let _ = fs::rename(&tmp, &old);
        n += 1;
    }
    if n == 0 { Err("Aucune version précédente.".into()) } else { Ok(n) }
}

/// Supprime les fichiers temporaires d'échange (un exe en cours ne peut pas l'être tout de suite).
pub fn cleanup(dir: &Path) {
    for name in EXES {
        let _ = fs::remove_file(dir.join(format!("{name}.swap")));
    }
}

/// Page GitHub « nouveau ticket », préremplie avec la version et le rapport de plantage.
pub fn issue_url(report: &str) -> Result<String, String> {
    let enc = |t: &str| {
        t.bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect::<String>()
    };
    // shortcut: rapport tronqué à 4000 octets (limite de longueur d'URL des navigateurs).
    let mut body = format!("Version: {}\n\nQue faisiez-vous ?\n\n```\n", env!("CARGO_PKG_VERSION"));
    body.extend(report.chars().scan(0, |n, c| { *n += c.len_utf8(); (*n <= 4000).then_some(c) }));
    body.push_str("\n```");
    Ok(format!("https://github.com/{}/issues/new?title={}&body={}", repo()?, enc("Problème optirust"), enc(&body)))
}

// ---------- Nettoyage planifié ----------

const CLEAN_TASK: &str = "optirust-clean";

/// Nettoyage chaque dimanche à 12 h (rattrapé au démarrage si le PC était éteint).
pub fn set_clean_schedule(on: bool, exe: &Path) -> bool {
    if !on {
        return run("schtasks", &["/Delete", "/TN", CLEAN_TASK, "/F"]).is_some();
    }
    let exe = exe.display().to_string().replace('\'', "''");
    let script = format!(
        "$a=New-ScheduledTaskAction -Execute '{exe}' -Argument '--clean'; $t=New-ScheduledTaskTrigger -Weekly -DaysOfWeek Sunday -At 12:00; \
         $s=New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries; \
         Register-ScheduledTask -TaskName {CLEAN_TASK} -Action $a -Trigger $t -Settings $s -RunLevel Highest -Force | Out-Null"
    );
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]).is_some()
}

pub fn clean_scheduled() -> bool {
    cfg!(windows) && run("schtasks", &["/Query", "/TN", CLEAN_TASK]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_and_versions() {
        let fr = "GUID du mode de gestion de l'alimentation : 381b4222-f694-41f0-9685-ff5bb260df2e  (Utilisation normale)";
        assert_eq!(parse_guid(fr).as_deref(), Some("381b4222-f694-41f0-9685-ff5bb260df2e"));
        assert_eq!(parse_guid("rien"), None);
        let list = serde_json::json!([
            {"tag_name": "v0.3.0-beta", "prerelease": true, "draft": false, "body": "bêta", "assets": []},
            {"tag_name": "v0.2.0", "prerelease": false, "draft": false, "body": "notes", "assets": [{"name": "optirust-gui.exe", "browser_download_url": "u"}, {"name": "x.zip", "browser_download_url": "z"}]}
        ]);
        let r = pick(&list, false, "0.1.0").unwrap();
        assert_eq!((r.tag.as_str(), r.notes.as_str(), r.assets.len()), ("v0.2.0", "notes", 1));
        assert_eq!(pick(&list, true, "0.1.0").unwrap().tag, "v0.3.0-beta");
        assert!(pick(&list, false, "0.2.0").is_none());
        let dir = std::env::temp_dir().join("optirust-rollback-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("optirust-gui.exe"), "new").unwrap();
        fs::write(dir.join("optirust-gui.exe.old"), "old").unwrap();
        assert_eq!(rollback(&dir), Ok(1));
        assert_eq!(fs::read_to_string(dir.join("optirust-gui.exe")).unwrap(), "old");
        assert_eq!(fs::read_to_string(dir.join("optirust-gui.exe.old")).unwrap(), "new");
        assert!(newer("v0.2.0", "0.1.9") && newer("v1.0.0", "0.9.0") && !newer("v0.1.0", "0.1.0") && !newer("", "0.1.0"));
    }
}
