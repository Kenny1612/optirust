use optirust::{games, sys, tweaks, *};
use std::io::{self, Write};

const USAGE: &str = "optirust <commande> [--level 1-3 | --profile NOM] [--only ID,ID] [--dry-run] [--no-restore-point]
  list          catalogue des réglages et profils
  status        état actuel de chaque réglage
  apply         applique les réglages de niveau <= --level (défaut 1), sauvegarde l'original
  restore       remet les valeurs d'origine (tout, ou --only)
  game <exe>    priorité haute + GPU performance pour un jeu (annuler: restore --only JEU-<nom.exe>)
  games         détecte les jeux Steam et Epic installés et applique `game` à chacun
  info          matériel, Windows, et mesures avant/après optimisation
  dns [--set NOM]  teste la latence des DNS publics; --set applique (annuler: restore --only DNS-01)
  clean [--all --yes]  vide temporaires et caches de shaders; --all ajoute mises à jour, dumps, miniatures
  debloat [--only PAQUET,..] --yes  supprime des applis préinstallées (IRRÉVERSIBLE)
Niveaux: 1 = sûr, 2 = avancé, 3 = risqué (baisse de sécurité ou effet matériel)
Profils: equilibre (niv. 1), competitif (niv. 2), streaming (niv. 2 sans CPU-01 ni GPU-01, préserve OBS)
apply, game, games et dns --set créent d'abord un point de restauration (sauf --no-restore-point).
Journal: %ProgramData%\\optirust\\log.txt";

fn parse(args: &[String]) -> Result<(String, Opts), String> {
    let cmd = args.first().ok_or(USAGE)?.clone();
    let mut o = Opts { level: 1, ..Default::default() };
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dry-run" => o.dry = true,
            "--no-restore-point" => o.no_restore_point = true,
            "--yes" => o.yes = true,
            "--all" => o.all = true,
            "--set" => o.arg = Some(it.next().ok_or("--set attend un nom de DNS")?.clone()),
            "--profile" => {
                let name = it.next().ok_or("--profile attend un nom")?;
                let p = Opts::profile(name).ok_or(format!("profil inconnu: {name}"))?;
                (o.level, o.exclude) = (p.level, p.exclude);
            }
            "--level" => {
                o.level = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|l| (1..=3).contains(l))
                    .ok_or("--level attend 1, 2 ou 3")?
            }
            "--only" => {
                o.only = Some(it.next().ok_or("--only attend des ID")?.split(',').map(|s| s.trim().into()).collect())
            }
            _ if !a.starts_with("--") && o.arg.is_none() => o.arg = Some(a.clone()),
            _ => return Err(format!("option inconnue: {a}\n{USAGE}")),
        }
    }
    Ok((cmd, o))
}

fn exit(msg: &str, code: i32) -> ! {
    eprintln!("{msg}");
    std::process::exit(code)
}

fn say(out: &mut dyn Write, s: String) {
    let _ = writeln!(out, "{s}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, o) = parse(&args).unwrap_or_else(|e| exit(&e, 2));
    if !cfg!(windows) {
        eprintln!("(démo hors Windows: registre simulé en mémoire)");
    }
    let backup = backup_path();
    let mut sys_reg = system();
    let reg = sys_reg.as_mut();
    let dns_set = cmd == "dns" && o.arg.is_some();
    let writes = dns_set || matches!(cmd.as_str(), "apply" | "restore" | "game" | "games" | "clean" | "debloat");
    #[cfg(windows)]
    if writes && !o.dry && !win::is_admin() {
        exit("Droits administrateur requis: clic droit sur le terminal > Exécuter en tant qu'administrateur.", 1);
    }
    let out = &mut Tee::new(io::stdout(), &args.join(" "));
    let needs_rp = dns_set || matches!(cmd.as_str(), "apply" | "game" | "games");
    if writes && needs_rp && !o.dry && !o.no_restore_point && !restore_point(reg, out) {
        exit("Arrêt: relancez avec --no-restore-point pour passer cette étape.", 1);
    }
    if cmd == "apply" && !o.dry {
        sys::save_before_once(&sys::measure()); // référence « avant » pour la commande info
    }
    let res = match cmd.as_str() {
        "list" => {
            for (name, lvl, excl, desc) in tweaks::PROFILES {
                say(out, format!("profil {name:11} niv.{lvl} {desc} {excl:?}"));
            }
            for t in catalog(reg) {
                say(out, format!("{:8} niv.{} {}", t.id, t.risk, t.name));
                for (k, n, v) in &t.sets {
                    say(out, format!("           {k}\\{n} = {v:?}"));
                }
                for (c, _) in &t.cmds {
                    say(out, format!("           > {c}"));
                }
            }
            Ok(0)
        }
        "status" => {
            status(reg, &load_backup(&backup), &o, out);
            Ok(0)
        }
        "apply" => {
            let list = selected(reg, &o);
            apply(reg, &backup, list, o.dry, out)
        }
        "restore" => restore(reg, &backup, &o, out),
        "game" => match &o.arg {
            Some(exe) => apply(reg, &backup, vec![tweaks::game(exe)], o.dry, out),
            None => exit("usage: optirust game \"C:\\chemin\\du\\jeu.exe\"", 2),
        },
        "games" => {
            let found = games::detect(reg);
            if found.is_empty() {
                say(out, "Aucun jeu Steam ou Epic détecté. Utilisez: optirust game \"C:\\...\\jeu.exe\"".into());
            }
            let list = found
                .iter()
                .map(|(name, exe)| {
                    say(out, format!("{name} -> {exe}"));
                    tweaks::game(exe)
                })
                .collect();
            apply(reg, &backup, list, o.dry, out)
        }
        "info" => {
            let i = sys::info(reg);
            say(
                out,
                format!(
                    "Système          {}\nProcesseur       {}\nCarte graphique  {}\nMémoire          {:.0} Go\nAlimentation     {}",
                    i.os, i.cpu, i.gpu, i.ram_gb, i.plan
                ),
            );
            let now = sys::measure();
            let b = sys::before();
            let bm = b.as_ref().map(|x| x.1);
            let row = |label: &str, before: Option<String>, now: String| format!("{label:24}{:>12}{now:>12}", before.unwrap_or("-".into()));
            say(out, format!("\n{:24}{:>12}{:>12}", "Au repos", "Avant", "Maintenant"));
            say(out, row("Processus", bm.map(|m| m.processes.to_string()), now.processes.to_string()));
            say(out, row("Charge CPU", bm.map(|m| format!("{:.1} %", m.cpu_pct)), format!("{:.1} %", now.cpu_pct)));
            say(out, row("RAM utilisée", bm.map(|m| format!("{:.1} Go", m.ram_used_gb)), format!("{:.1} Go", now.ram_used_gb)));
            if let Some((d, _)) = b {
                say(out, format!("(« avant » mesuré le {d})"));
            }
            Ok(0)
        }
        "dns" => match &o.arg {
            None => {
                for (name, p, _) in sys::DNS {
                    let ms = sys::dns_ping(p).map_or("injoignable".into(), |v| format!("{v:.1} ms"));
                    say(out, format!("{name:12} {p:16} {ms}"));
                }
                Ok(0)
            }
            Some(n) => match sys::DNS.iter().find(|d| d.0.eq_ignore_ascii_case(n)) {
                Some((_, p, s)) => apply(reg, &backup, vec![tweaks::dns(p, s)], o.dry, out),
                None => exit(&format!("DNS inconnu: {n}"), 2),
            },
        },
        "clean" => {
            if o.all && !o.yes && !o.dry {
                exit("--all supprime aussi mises à jour téléchargées, dumps et miniatures: ajoutez --yes pour confirmer.", 2);
            }
            let freed = sys::clean(&sys::clean_dirs(|k| std::env::var(k).ok(), o.all), o.dry, out);
            let verb = if o.dry { "À libérer:" } else { "Libéré:" };
            say(out, format!("{verb} {:.1} Mo (fichiers en cours d'utilisation ignorés)", freed as f64 / 1e6));
            Ok(0)
        }
        "debloat" => {
            let pkgs: Vec<&str> = match &o.only {
                Some(ids) => ids.iter().map(String::as_str).collect(),
                None => sys::BLOAT.iter().map(|b| b.0).collect(),
            };
            let dry = o.dry || !o.yes;
            if dry {
                say(out, "Aperçu (ajoutez --yes pour supprimer, IRRÉVERSIBLE sauf via le Microsoft Store):".into());
            }
            Ok(sys::debloat(reg, &pkgs, dry, out))
        }
        _ => exit(USAGE, 2),
    };
    match res {
        Ok(0) => {
            if matches!(cmd.as_str(), "apply" | "restore" | "game" | "games") && !o.dry {
                say(out, "Terminé. Redémarrez pour que tous les réglages prennent effet.".into());
            }
        }
        Ok(n) => exit(&format!("{n} opération(s) en échec: voir le journal {}", data_dir().join("log.txt").display()), 1),
        Err(e) => exit(&format!("erreur sauvegarde: {e}"), 1),
    }
}
