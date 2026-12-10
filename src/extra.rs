// Fonctions annexes: mises à jour d'applications, latence des services de jeu, points de restauration,
// fiche du PC, services, fichier hosts et mots de passe Wi-Fi.
use std::{
    fs, io,
    net::{TcpStream, ToSocketAddrs},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

fn quiet(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(c, 0x0800_0000);
    c
}

fn output(c: &mut Command) -> String {
    quiet(c).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// L'identifiant part dans une ligne de commande: lettres, chiffres, point, tiret, plus et soulignement seulement.
pub fn winget_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || ".-_+".contains(c))
}

// ---------- Mises à jour des applications (winget) ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Upgrade {
    pub name: String,
    pub id: String,
    pub current: String,
    pub available: String,
}

/// Lit le tableau texte de `winget upgrade`: colonnes repérées sur la ligne d'en-tête (au-dessus des tirets).
pub fn parse_upgrades(text: &str) -> Vec<Upgrade> {
    // winget réécrit sa barre de progression avec \r: on garde la fin de chaque ligne.
    let lines: Vec<Vec<char>> = text.lines().map(|l| l.rsplit('\r').next().unwrap_or(l).chars().collect()).collect();
    let Some(dash) = lines.iter().position(|l| l.len() > 10 && l.iter().all(|c| *c == '-')) else { return vec![] };
    let Some(header) = dash.checked_sub(1).map(|i| &lines[i]) else { return vec![] };
    let starts: Vec<usize> = (0..header.len()).filter(|&i| header[i] != ' ' && (i == 0 || header[i - 1] == ' ')).collect();
    if starts.len() < 4 {
        return vec![];
    }
    let cell = |l: &[char], a: usize, b: Option<usize>| -> String {
        let b = b.unwrap_or(l.len()).min(l.len());
        if a >= b { String::new() } else { l[a..b].iter().collect::<String>().trim().to_string() }
    };
    let mut v = vec![];
    for l in &lines[dash + 1..] {
        if l.iter().all(|c| c.is_whitespace()) || l.len() <= starts[3] {
            break; // fin du tableau (ligne vide ou phrase « N mises à niveau disponibles »)
        }
        let u = Upgrade {
            name: cell(l, starts[0], Some(starts[1])),
            id: cell(l, starts[1], Some(starts[2])),
            current: cell(l, starts[2], Some(starts[3])),
            available: cell(l, starts[3], starts.get(4).copied()),
        };
        if winget_id_ok(&u.id) {
            v.push(u);
        }
    }
    v
}

pub fn upgrades() -> Vec<Upgrade> {
    if !cfg!(windows) {
        let u = |n: &str, id: &str, c: &str, a: &str| Upgrade { name: n.into(), id: id.into(), current: c.into(), available: a.into() };
        return vec![u("Discord", "Discord.Discord", "1.0.9180", "1.0.9184"), u("7-Zip", "7zip.7zip", "24.08", "24.09")];
    }
    parse_upgrades(&output(Command::new("winget").args(["upgrade", "--accept-source-agreements", "--disable-interactivity"])))
}

// ---------- Latence des services de jeu ----------

/// (nom, hôte:port). Temps de connexion TCP: mesure la route jusqu'au serveur le plus proche du service.
pub const GAME_HOSTS: &[(&str, &str)] = &[
    ("Steam", "api.steampowered.com:443"),
    ("Epic Games", "store.epicgames.com:443"),
    ("Riot Games", "auth.riotgames.com:443"),
    ("Battle.net", "eu.battle.net:443"),
    ("EA", "www.ea.com:443"),
    ("Ubisoft", "connect.ubisoft.com:443"),
    ("Xbox Live", "xsts.auth.xboxlive.com:443"),
    ("PlayStation", "www.playstation.com:443"),
    ("Discord", "discord.com:443"),
    ("Twitch", "www.twitch.tv:443"),
];

/// (meilleur temps, gigue) en ms sur 5 connexions. Gigue = écart moyen entre deux mesures successives.
pub fn ping(host: &str) -> Option<(f64, f64)> {
    let addr = host.to_socket_addrs().ok()?.next()?;
    let v: Vec<f64> = (0..5)
        .filter_map(|_| {
            let t = Instant::now();
            TcpStream::connect_timeout(&addr, Duration::from_millis(2000)).ok()?;
            Some(t.elapsed().as_secs_f64() * 1000.0)
        })
        .collect();
    let best = v.iter().copied().reduce(f64::min)?;
    let jitter = if v.len() > 1 { v.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (v.len() - 1) as f64 } else { 0.0 };
    Some((best, jitter))
}

// ---------- Points de restauration ----------

/// (description, date), du plus récent au plus ancien.
pub fn restore_points() -> Vec<(String, String)> {
    if !cfg!(windows) {
        return vec![("optirust: avant modifications".into(), "2026-12-01 18:42".into())];
    }
    let script = "Get-ComputerRestorePoint | Sort-Object SequenceNumber -Descending | ForEach-Object { [pscustomobject]@{ d=$_.Description; \
        t=$_.ConvertToDateTime($_.CreationTime).ToString('yyyy-MM-dd HH:mm') } } | ConvertTo-Json -Compress";
    crate::powershell_json(script, &[])
        .unwrap_or_default()
        .iter()
        .map(|p| (p["d"].as_str().unwrap_or_default().into(), p["t"].as_str().unwrap_or_default().into()))
        .collect()
}

// ---------- Fiche du PC ----------

/// Lignes (élément, valeur): processeur, cartes graphiques, mémoire et barrettes, carte mère, BIOS, disques, Windows.
pub fn pc_info() -> Vec<(String, String)> {
    if !cfg!(windows) {
        return [
            ("Processeur", "AMD Ryzen 7 5800X3D (8 cœurs / 16 threads)"),
            ("Carte graphique", "NVIDIA GeForce RTX 3060"),
            ("Mémoire", "32 Go, 2 barrette(s) à 3600 MHz"),
            ("  Barrette", "DIMM_A2: 16 Go G.Skill F4-3600C16-16GVKC"),
            ("  Barrette", "DIMM_B2: 16 Go G.Skill F4-3600C16-16GVKC"),
            ("Carte mère", "ASUSTeK TUF GAMING B550-PLUS"),
            ("BIOS", "3607 du 2024-03-11"),
            ("Disque", "Samsung SSD 980 PRO 1TB (932 Go)"),
            ("Windows", "Windows 11 Pro 10.0.26100 (build 26100)"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    }
    let script = r#"$o=@(); function a($k,$v){ $script:o += [pscustomobject]@{k=$k;v="$v".Trim()} }
$c=Get-CimInstance Win32_Processor | Select-Object -First 1; a 'Processeur' "$($c.Name.Trim()) ($($c.NumberOfCores) cœurs / $($c.NumberOfLogicalProcessors) threads)"
foreach($g in Get-CimInstance Win32_VideoController){ a 'Carte graphique' $g.Name }
$m=@(Get-CimInstance Win32_PhysicalMemory); a 'Mémoire' "$([math]::Round(($m | Measure-Object Capacity -Sum).Sum/1GB)) Go, $($m.Count) barrette(s) à $($m[0].ConfiguredClockSpeed) MHz"
foreach($x in $m){ a '  Barrette' "$($x.DeviceLocator): $([math]::Round($x.Capacity/1GB)) Go $($x.Manufacturer) $("$($x.PartNumber)".Trim())" }
$b=Get-CimInstance Win32_BaseBoard; a 'Carte mère' "$($b.Manufacturer) $($b.Product)"
$i=Get-CimInstance Win32_BIOS; a 'BIOS' "$($i.SMBIOSBIOSVersion) du $($i.ReleaseDate.ToString('yyyy-MM-dd'))"
foreach($d in Get-CimInstance Win32_DiskDrive){ a 'Disque' "$($d.Model) ($([math]::Round($d.Size/1GB)) Go)" }
$w=Get-CimInstance Win32_OperatingSystem; a 'Windows' "$($w.Caption) $($w.Version) (build $($w.BuildNumber))"
$o | ConvertTo-Json -Compress"#;
    crate::powershell_json(script, &[])
        .unwrap_or_default()
        .iter()
        .map(|p| (p["k"].as_str().unwrap_or_default().into(), p["v"].as_str().unwrap_or_default().into()))
        .collect()
}

// ---------- Services ----------

#[derive(Clone, Debug)]
pub struct Service {
    pub name: String,
    pub display: String,
    pub running: bool,
    /// 0 démarrage, 1 système, 2 automatique, 3 manuel, 4 désactivé.
    pub start: u32,
}

/// Services que la page ne laisse jamais modifier: cœur de Windows, réseau, son, sécurité, mises à jour, UAC.
const PROTECTED: &[&str] = &[
    "appinfo", "audioendpointbuilder", "audiosrv", "bfe", "brokerinfrastructure", "coremessagingregistrar", "cryptsvc", "dcomlaunch",
    "dhcp", "dnscache", "eventlog", "fontcache", "gpsvc", "lanmanworkstation", "lsm", "mpssvc", "netprofm", "nlasvc", "nsi",
    "plugplay", "power", "profsvc", "rpcepmapper", "rpcss", "samss", "schedule", "securityhealthservice", "sense", "sgrmbroker",
    "sppsvc", "staterepository", "systemeventsbroker", "themes", "timebrokersvc", "trustedinstaller", "usermanager", "usosvc",
    "waasmedicsvc", "wcmsvc", "windefend", "winmgmt", "wlansvc", "wdnissvc", "wscsvc", "wuauserv", "bits", "mdcoresvc",
];

pub fn protected(s: &Service) -> bool {
    s.start < 2 || s.name.contains('_') || PROTECTED.contains(&s.name.to_lowercase().as_str())
}

pub fn services() -> Vec<Service> {
    if !cfg!(windows) {
        let s = |n: &str, d: &str, r: bool, st: u32| Service { name: n.into(), display: d.into(), running: r, start: st };
        return vec![
            s("Spooler", "Spouleur d'impression", true, 2),
            s("WSearch", "Windows Search", true, 2),
            s("XboxGipSvc", "Xbox Accessory Management Service", false, 3),
            s("wuauserv", "Windows Update", true, 3),
        ];
    }
    let script = "Get-CimInstance Win32_Service | ForEach-Object { [pscustomobject]@{ n=$_.Name; d=$_.DisplayName; s=$_.State; m=$_.StartMode } } | ConvertTo-Json -Compress";
    let mut v: Vec<Service> = crate::powershell_json(script, &[])
        .unwrap_or_default()
        .iter()
        .map(|p| {
            let s = |k: &str| p[k].as_str().unwrap_or_default().to_string();
            let start = match s("m").as_str() {
                "Boot" => 0,
                "System" => 1,
                "Auto" => 2,
                "Disabled" => 4,
                _ => 3,
            };
            Service { name: s("n"), display: s("d"), running: s("s") == "Running", start }
        })
        .collect();
    v.sort_by_key(|s| s.display.to_lowercase());
    v
}

// ---------- Fichier hosts ----------

const BEGIN: &str = "# --- optirust: blocage publicités (début) ---";
const END: &str = "# --- optirust: blocage publicités (fin) ---";

/// Régies publicitaires et traceurs courants. Pas de domaines Microsoft: Defender signalerait le fichier.
pub const AD_HOSTS: &[&str] = &[
    "doubleclick.net", "ad.doubleclick.net", "googleads.g.doubleclick.net", "stats.g.doubleclick.net", "pagead2.googlesyndication.com",
    "tpc.googlesyndication.com", "adservice.google.com", "googleadservices.com", "www.googleadservices.com", "adnxs.com", "ib.adnxs.com",
    "secure.adnxs.com", "ads.pubmatic.com", "static.criteo.net", "bidder.criteo.com", "cdn.taboola.com", "trc.taboola.com",
    "widgets.outbrain.com", "sb.scorecardresearch.com", "pixel.quantserve.com", "aax.amazon-adsystem.com", "c.amazon-adsystem.com",
    "ads.linkedin.com", "analytics.tiktok.com", "ads.tiktok.com", "static.hotjar.com", "script.hotjar.com", "mc.yandex.ru",
    "ads.yahoo.com", "an.facebook.com",
];

pub fn hosts_path() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\drivers\etc\hosts")
    } else {
        crate::data_dir().join("hosts-demo")
    }
}

/// Texte du fichier hosts avec (on) ou sans (off) le bloc optirust. Le reste du fichier est conservé tel quel.
pub fn hosts_with(text: &str, on: bool) -> String {
    let mut out: Vec<&str> = vec![];
    let mut inside = false;
    for l in text.lines() {
        match l.trim() {
            BEGIN => inside = true,
            END => inside = false,
            _ if !inside => out.push(l),
            _ => {}
        }
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let mut s = out.join("\r\n");
    if on {
        s += &format!("\r\n\r\n{BEGIN}\r\n");
        for h in AD_HOSTS {
            s += &format!("0.0.0.0 {h}\r\n");
        }
        s += END;
    }
    s + "\r\n"
}

pub fn hosts_blocked() -> bool {
    fs::read_to_string(hosts_path()).is_ok_and(|t| t.contains(BEGIN))
}

/// Active ou retire le bloc. Copie d'origine gardée une fois dans hosts.optirust.bak.
pub fn set_hosts(on: bool) -> io::Result<()> {
    let p = hosts_path();
    let text = fs::read_to_string(&p).unwrap_or_default();
    let bak = p.with_extension("optirust.bak");
    if on && !bak.exists() {
        fs::write(&bak, &text)?;
    }
    fs::write(&p, hosts_with(&text, on))
}

// ---------- Wi-Fi ----------

/// Noms des profils Wi-Fi enregistrés (sortie de `netsh wlan show profiles`, anglais ou français).
pub fn parse_profiles(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split_once(':'))
        .filter(|(k, v)| k.to_lowercase().contains("rofil") && !v.trim().is_empty())
        .map(|(_, v)| v.trim().to_string())
        .collect()
}

/// Mot de passe dans `netsh wlan show profile name=X key=clear` (« Key Content » / « Contenu de la clé »).
pub fn parse_key(text: &str) -> Option<String> {
    text.lines().filter(|l| l.contains("Key Content") || l.contains("Contenu de la cl")).find_map(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string())
}

/// (réseau, mot de passe). shortcut: sortie lue en UTF-8, les noms accentués peuvent mal s'afficher; décoder la page OEM si signalé.
pub fn wifi() -> Vec<(String, Option<String>)> {
    if !cfg!(windows) {
        return vec![("Livebox-1234".into(), Some("demo-motdepasse".into())), ("Hotspot iPhone".into(), None)];
    }
    parse_profiles(&output(Command::new("netsh").args(["wlan", "show", "profiles"])))
        .into_iter()
        .map(|n| {
            // Arguments passés sans shell: un nom de réseau ne peut pas injecter de commande.
            let key = parse_key(&output(Command::new("netsh").args(["wlan", "show", "profile", &format!("name={n}"), "key=clear"])));
            (n, key)
        })
        .collect()
}

/// Durée des 10 derniers démarrages de Windows (date, secondes), du plus ancien au plus récent.
/// Lu dans le journal « Diagnostics-Performance » (événement 100). Vide si le journal est désactivé.
pub fn boot_times() -> Vec<(String, f32)> {
    let script = "Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-Diagnostics-Performance/Operational'; Id=100} -MaxEvents 10 -ErrorAction SilentlyContinue | \
        ForEach-Object { $d = ([xml]$_.ToXml()).Event.EventData.Data; \
        [pscustomobject]@{ date = $_.TimeCreated.ToString('dd/MM'); ms = [double](($d | Where-Object Name -eq 'BootTime').'#text') } } | ConvertTo-Json -Compress";
    let mut v: Vec<(String, f32)> = crate::powershell_json(script, &[])
        .unwrap_or_default()
        .iter()
        .filter_map(|e| Some((e["date"].as_str()?.to_string(), e["ms"].as_f64()? as f32 / 1000.0)))
        .filter(|(_, s)| *s > 0.0)
        .collect();
    v.reverse();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_table() {
        let text = "   - \r\\ \rName                 Id                Version  Available Source\n\
                    ---------------------------------------------------------------------\n\
                    Discord              Discord.Discord   1.0.9180 1.0.9184  winget\n\
                    Mozilla Firefox (x6… Mozilla.Firefox   133.0    134.0     winget\n\
                    2 upgrades available.\n";
        let v = parse_upgrades(text);
        assert_eq!(v.len(), 2);
        assert_eq!((v[1].id.as_str(), v[1].current.as_str(), v[1].available.as_str()), ("Mozilla.Firefox", "133.0", "134.0"));
        assert!(parse_upgrades("No installed package found matching input criteria.").is_empty());
    }

    #[test]
    fn hosts_roundtrip() {
        let orig = "# hosts\r\n127.0.0.1 localhost\r\n";
        let on = hosts_with(orig, true);
        assert!(on.contains("0.0.0.0 doubleclick.net") && on.contains("127.0.0.1 localhost"));
        assert_eq!(hosts_with(&hosts_with(&on, true), true), on, "pas de doublon");
        assert_eq!(hosts_with(&on, false), orig);
        assert!(!AD_HOSTS.iter().any(|h| h.contains("microsoft") || h.contains("windows")));
    }

    #[test]
    fn wifi_parse() {
        let fr = "Profils sur l'interface Wi-Fi :\n\nProfils utilisateurs\n---\n    Profil Tous les utilisateurs : Livebox-12\n    Profil Tous les utilisateurs : Café: wifi\n";
        assert_eq!(parse_profiles(fr), vec!["Livebox-12", "Café: wifi"]);
        assert_eq!(parse_key("    Contenu de la clé            : a:b c\n"), Some("a:b c".into()));
        assert_eq!(parse_key("    Key Content            : pass\n"), Some("pass".into()));
    }

    #[test]
    fn protected_services() {
        let s = |n: &str, st: u32| Service { name: n.into(), display: n.into(), running: true, start: st };
        assert!(protected(&s("WinDefend", 2)) && protected(&s("wuauserv", 3)) && protected(&s("Appinfo", 3)));
        assert!(protected(&s("CDPUserSvc_1a2b", 2)) && protected(&s("disk", 0)));
        assert!(!protected(&s("Spooler", 2)));
    }
}
