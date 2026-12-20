//! Interface graphique d'optirust (egui), style Apple « Liquid Glass »: verre translucide sur un
//! fond coloré, reflets spéculaires, boutons en capsule, barre latérale flottante, mode sombre.
#![windows_subsystem = "windows"]

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Event, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Pos2, Rect, Response,
    RichText, Sense, Shadow, Shape, Stroke, TextStyle, Ui, UiBuilder, Vec2, pos2, vec2,
};
use optirust::{
    agent, apps, bench, disk, extra, glass,
    overlay::{self, OverlayCfg},
    perf::Sample,
    perf, session, sys, tune, tweaks, *,
};
use std::{
    io::{self, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

// ---------- Palette (clair / sombre) ----------

static DARK: AtomicBool = AtomicBool::new(false);
/// Thème choisi: 0 = celui de Windows, 1 = clair, 2 = sombre.
static THEME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// « Effets de transparence » coupés dans Windows: le verre devient opaque.
static OPAQUE: AtomicBool = AtomicBool::new(false);
/// Flou natif de Windows 11 derrière la fenêtre (fond de l'interface rendu translucide).
static BLUR: AtomicBool = AtomicBool::new(false);

struct Pal {
    bg: Color32,
    text: Color32,
    text2: Color32,
    glass: Color32,
    glass_hi: Color32,
    rim: Color32,
    rim_top: Color32,
    sep: Color32,
    track: Color32,
    fill: Color32,
    card: Color32,
    shadow: u8,
    hl: u8,
    accent: Color32,
    green: Color32,
    orange: Color32,
    red: Color32,
    blobs: [Color32; 4],
}

fn pal() -> Pal {
    let mut p = pal_base();
    if OPAQUE.load(Ordering::Relaxed) {
        let o = if DARK.load(Ordering::Relaxed) { Color32::from_rgb(0x2C, 0x2C, 0x2E) } else { Color32::from_rgb(0xF7, 0xF7, 0xFA) };
        (p.glass, p.glass_hi) = (o, o);
    }
    p
}

/// Couleurs (contrastes vérifiés: accent clair #0066CC sur blanc 5,6:1, texte secondaire #5E5E63 6,3:1).
fn pal_base() -> Pal {
    let c = Color32::from_rgba_unmultiplied;
    if DARK.load(Ordering::Relaxed) {
        Pal {
            bg: Color32::from_rgb(0x08, 0x0A, 0x12),
            text: Color32::from_rgb(0xF5, 0xF5, 0xF7),
            text2: Color32::from_rgb(0x98, 0x98, 0x9D),
            glass: c(40, 40, 48, 150),
            glass_hi: c(255, 255, 255, 34),
            rim: c(255, 255, 255, 30),
            rim_top: c(255, 255, 255, 70),
            sep: c(255, 255, 255, 20),
            track: Color32::from_rgb(0x39, 0x39, 0x3D),
            fill: c(118, 118, 128, 61),
            card: Color32::from_rgb(0x1C, 0x1C, 0x22),
            shadow: 80,
            hl: 26,
            accent: Color32::from_rgb(0x0A, 0x84, 0xFF),
            green: Color32::from_rgb(0x30, 0xD1, 0x58),
            orange: Color32::from_rgb(0xFF, 0x9F, 0x0A),
            red: Color32::from_rgb(0xFF, 0x45, 0x3A),
            blobs: [c(10, 132, 255, 170), c(191, 90, 242, 150), c(100, 210, 255, 120), c(255, 55, 95, 105)],
        }
    } else {
        Pal {
            bg: Color32::from_rgb(0xEE, 0xF1, 0xF7),
            text: Color32::from_rgb(0x1D, 0x1D, 0x1F),
            text2: Color32::from_rgb(0x5E, 0x5E, 0x63),
            glass: c(255, 255, 255, 150),
            glass_hi: c(255, 255, 255, 215),
            rim: c(255, 255, 255, 190),
            rim_top: Color32::WHITE,
            sep: Color32::from_rgb(0xE5, 0xE5, 0xEA),
            track: Color32::from_rgb(0xC7, 0xC7, 0xCC),
            fill: c(118, 118, 128, 31),
            card: Color32::WHITE,
            shadow: 20,
            hl: 120,
            accent: Color32::from_rgb(0x00, 0x66, 0xCC),
            green: Color32::from_rgb(0x24, 0x8A, 0x3D),
            orange: Color32::from_rgb(0xFF, 0x95, 0x00),
            red: Color32::from_rgb(0xFF, 0x3B, 0x30),
            blobs: [c(0, 122, 255, 135), c(175, 82, 222, 105), c(90, 200, 250, 115), c(255, 55, 95, 70)],
        }
    }
}

fn apply_style(ctx: &egui::Context) {
    let p = pal();
    let dark = DARK.load(Ordering::Relaxed);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.glass_hi;
    v.override_text_color = Some(p.text);
    v.extreme_bg_color = p.glass_hi;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.slider_trailing_fill = true;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive] {
        w.corner_radius = egui::CornerRadius::same(12);
    }
    v.widgets.inactive.bg_fill = p.track;
    v.widgets.inactive.weak_bg_fill = p.glass_hi;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.rim);
    v.widgets.hovered.weak_bg_fill = p.glass_hi;
    v.widgets.hovered.bg_fill = p.accent;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent.gamma_multiply(0.5));
    v.widgets.active.bg_fill = p.accent;
    // Bulles d'aide et menus en verre.
    v.window_corner_radius = egui::CornerRadius::same(16);
    v.menu_corner_radius = egui::CornerRadius::same(14);
    v.window_stroke = Stroke::new(1.0, p.rim);
    v.popup_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(p.shadow + 10) };
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 6.0);
        s.spacing.slider_width = 220.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating(); // barre fine qui flotte sur le verre
        s.text_styles = [
            (TextStyle::Heading, FontId::new(26.0, FontFamily::Name("bold".into()))),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
    });
}

mod charts;
mod pages;
mod widgets;
use charts::*;
use widgets::*;

// ---------- Application ----------

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Home,
    Tweaks,
    Games,
    Overlay,
    Sessions,
    Network,
    Clean,
    Apps,
    Disk,
    Tools,
    Monitor,
    Backups,
    Log,
    Updates,
    Settings,
}

const PAGES: &[(Page, &str, &str, &str)] = &[
    (Page::Home, "🏠", "Accueil", "Votre PC en un coup d'œil."),
    (Page::Tweaks, "⚡", "Optimisations", "Chaque réglage s'annule en un clic: la valeur d'origine est restaurée."),
    (Page::Games, "🎮", "Jeux", "Priorité, mode jeu automatique et tests de performance."),
    (Page::Network, "🌐", "Réseau", "DNS, latence des services de jeu, profil de connexion et Wi-Fi."),
    (Page::Clean, "🗑", "Nettoyage", "Libérez de l'espace et retirez les applications inutiles."),
    (Page::Disk, "💽", "Disque", "Ce qui prend de la place, fichiers en double et santé des disques."),
    (Page::Apps, "🧩", "Applications", "Démarrage, installation, mises à jour, pilotes, tâches et services."),
    (Page::Monitor, "📈", "Moniteur", "Processeur, carte graphique, mémoire, températures et processus en direct."),
    (Page::Overlay, "📊", "Overlay", "Vos performances par-dessus le jeu, entièrement personnalisables."),
    (Page::Sessions, "⏱", "Sessions", "Enregistrez vos parties et comparez avant / après optimisation."),
    (Page::Tools, "🔧", "Outils", "Outils en un clic, réparation de Windows, fiche du PC et bloqueur de pubs."),
    (Page::Backups, "⟲", "Sauvegardes", "Valeurs d'origine, points de restauration et sauvegarde des pilotes."),
    (Page::Updates, "⬇", "Mises à jour", "Nouvelles versions, notes de version et retour à la version précédente."),
    (Page::Log, "📄", "Journal", "Détail de chaque opération, aussi enregistré sur le disque."),
    (Page::Settings, "⚙", "Réglages", "Apparence, démarrage, configuration et assistance."),
];

/// Titres de groupe dans la barre latérale: (index dans PAGES du premier élément, titre).
const GROUPS: &[(usize, &str)] = &[(1, "OPTIMISER"), (4, "NETTOYER"), (7, "SURVEILLER"), (10, "SYSTÈME")];

/// Onglets de chaque page (vide = pas d'onglets). Optimisations: onglets construits d'après les catégories.
fn page_tabs(page: Page) -> &'static [&'static str] {
    match page {
        Page::Games => &["Mes jeux", "Mode jeu automatique", "Carte graphique"],
        Page::Network => &["DNS", "Latence des jeux", "Profil de connexion", "Wi-Fi"],
        Page::Clean => &["Fichiers", "Raccourcis cassés", "Applications préinstallées"],
        Page::Disk => &["Espace", "Doublons", "Santé"],
        Page::Apps => &["Démarrage", "Installées", "Installer", "Mises à jour", "Pilotes", "Tâches", "Services"],
        Page::Monitor => &["Graphiques", "Processus"],
        Page::Overlay => &["Général", "Position et apparence", "Mesures", "Lecture en cours"],
        Page::Tools => &["Outils rapides", "Réparation", "Fiche PC", "Bloqueur de pubs", "Panneaux Windows"],
        Page::Backups => &["Réglages optirust", "Points de restauration", "Pilotes"],
        _ => &[],
    }
}

/// Outils en un clic: (titre, description, commande, confirmation demandée, groupe: 0 rapide, 1 réparation, 2 réseau, 3 sauvegarde).
const TOOLS: &[(&str, &str, &str, bool, u8)] = &[
    ("Sauvegarder les pilotes", "Copie tous les pilotes installés dans Documents\\optirust-pilotes. Utile avant de réinstaller Windows.", "mkdir \"%USERPROFILE%\\Documents\\optirust-pilotes\" 2>nul & dism /online /export-driver /destination:\"%USERPROFILE%\\Documents\\optirust-pilotes\"", false, 3),
    ("Libérer la mémoire", "Vide la mémoire « en attente » de Windows. Utile avant de lancer un jeu.", "ram", false, 0),
    ("Vider la corbeille", "Supprime définitivement le contenu de la corbeille de tous les disques.", "PowerShell -NoProfile -Command Clear-RecycleBin -Force -ErrorAction SilentlyContinue", true, 0),
    ("Vider le cache DNS", "Corrige les sites qui ne s'ouvrent plus après un changement de réseau ou de DNS.", "ipconfig /flushdns", false, 0),
    ("Optimiser les disques", "TRIM pour les SSD, défragmentation pour les disques durs. Plusieurs minutes.", "defrag /C /O /H", false, 0),
    ("Réparer les fichiers de Windows", "DISM puis SFC: répare les fichiers système abîmés. 10 à 30 minutes.", "DISM /Online /Cleanup-Image /RestoreHealth && sfc /scannow", true, 1),
    ("Nettoyer les composants Windows Update", "Supprime les anciennes versions des mises à jour installées (WinSxS). Plusieurs minutes, non réversible.", "Dism /Online /Cleanup-Image /StartComponentCleanup", true, 1),
    ("Rapport de batterie (portable)", "Capacité réelle et usure de la batterie, ouvert dans le navigateur.", "powercfg /batteryreport /output \"%TEMP%\\batterie.html\" && start \"\" \"%TEMP%\\batterie.html\"", false, 0),
    ("Rapport d'énergie", "Analyse de 60 s: ce qui empêche la mise en veille ou vide la batterie.", "powercfg /energy /output \"%TEMP%\\energie.html\" /duration 60 & start \"\" \"%TEMP%\\energie.html\"", false, 0),
    ("Plan d'alimentation Performances optimales", "Ajoute le plan caché « Performances optimales » de Windows (à choisir ensuite dans les options d'alimentation). Déconseillé sur portable.", "powercfg -duplicatescheme e9a42b02-d5df-448d-aa00-03f14749eb61", false, 0),
    ("Nettoyage de disque Windows", "Ouvre l'outil de nettoyage intégré à Windows, toutes les catégories cochées.", "cleanmgr.exe /d C: /VERYLOWDISK", false, 0),
    (NET_GAME, "Connexion TCP réglée pour le jeu: auto-réglage TCP désactivé, URO activé. Peut baisser les débits de téléchargement.", "netsh int tcp set global autotuninglevel=disabled & netsh int tcp set security profiles=disabled & netsh winsock set autotuning on & netsh int set global uro=enabled", false, 2),
    (NET_DL, "Remet les réglages TCP par défaut de Windows (auto-réglage normal): débits maximum pour les téléchargements.", "netsh int tcp set global autotuninglevel=normal & netsh int tcp set security profiles=normal & netsh winsock set autotuning on & netsh int set global uro=enabled", false, 2),
    ("Réparer Windows Update", "Arrête les services de mise à jour, renomme leurs caches (SoftwareDistribution, catroot2) puis les relance. À faire si les mises à jour bloquent.", "net stop wuauserv & net stop bits & net stop cryptsvc & rd /s /q \"%SystemRoot%\\SoftwareDistribution.old\" & ren \"%SystemRoot%\\SoftwareDistribution\" SoftwareDistribution.old & rd /s /q \"%SystemRoot%\\System32\\catroot2.old\" & ren \"%SystemRoot%\\System32\\catroot2\" catroot2.old & net start cryptsvc & net start bits & net start wuauserv", true, 1),
    ("Réparer winget", "Réinscrit le Programme d'installation d'applications de Windows si la commande winget ne marche plus.", "powershell -NoProfile -Command \"Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe\"", false, 1),
    ("Resynchroniser l'heure", "Remet l'horloge à l'heure exacte depuis Internet.", "net start w32time & w32tm /resync /force", false, 1),
    ("Réinitialiser le réseau", "Remet à zéro Winsock et la pile TCP/IP en cas de problème de connexion. Redémarrage nécessaire.", "netsh winsock reset && netsh int ip reset", true, 1),
];

/// Applications installables avec winget: (catégorie, nom, identifiant winget).
const WINGET: &[(&str, &str, &str)] = &[
    ("Jeux", "Steam", "Valve.Steam"),
    ("Jeux", "Epic Games", "EpicGames.EpicGamesLauncher"),
    ("Jeux", "GOG Galaxy", "GOG.Galaxy"),
    ("Jeux", "EA App", "ElectronicArts.EADesktop"),
    ("Jeux", "Ubisoft Connect", "Ubisoft.Connect"),
    ("Jeux", "Battle.net", "Blizzard.BattleNet"),
    ("Jeux", "League of Legends (EUW)", "RiotGames.LeagueOfLegends.EUW"),
    ("Jeux", "Xbox", "9MV0B5HZVK9Z"),
    ("Jeux", "Playnite", "Playnite.Playnite"),
    ("Navigateurs", "Firefox", "Mozilla.Firefox"),
    ("Navigateurs", "Chrome", "Google.Chrome"),
    ("Navigateurs", "Brave", "Brave.Brave"),
    ("Navigateurs", "LibreWolf", "LibreWolf.LibreWolf"),
    ("Communication", "Discord", "Discord.Discord"),
    ("Communication", "Thunderbird", "Mozilla.Thunderbird"),
    ("Communication", "TeamSpeak", "TeamSpeakSystems.TeamSpeakClient"),
    ("Communication", "Zoom", "Zoom.Zoom"),
    ("Communication", "WhatsApp", "9NKSQGP7F2NH"),
    ("Communication", "Telegram", "Telegram.TelegramDesktop"),
    ("Multimédia", "Spotify", "Spotify.Spotify"),
    ("Multimédia", "VLC", "VideoLAN.VLC"),
    ("Multimédia", "OBS Studio", "OBSProject.OBSStudio"),
    ("Multimédia", "ShareX", "ShareX.ShareX"),
    ("Multimédia", "Audacity", "Audacity.Audacity"),
    ("Multimédia", "HandBrake", "HandBrake.HandBrake"),
    ("Multimédia", "GIMP", "GIMP.GIMP.3"),
    ("Multimédia", "Medal", "Medal.TV"),
    ("Matériel", "HWiNFO", "REALiX.HWiNFO"),
    ("Matériel", "CPU-Z", "CPUID.CPU-Z"),
    ("Matériel", "GPU-Z", "TechPowerUp.GPU-Z"),
    ("Matériel", "MSI Afterburner", "Guru3D.Afterburner"),
    ("Matériel", "CrystalDiskInfo", "CrystalDewWorld.CrystalDiskInfo"),
    ("Matériel", "DDU (désinstalleur de pilotes)", "Wagnardsoft.DisplayDriverUninstaller"),
    ("Matériel", "NVCleanstall", "TechPowerUp.NVCleanstall"),
    ("Matériel", "Core Temp", "ALCPU.CoreTemp"),
    ("Matériel", "OCCT", "OCBase.OCCT.Personal"),
    ("Matériel", "Fan Control", "Rem0o.FanControl"),
    ("Utilitaires", "7-Zip", "7zip.7zip"),
    ("Utilitaires", "Everything", "voidtools.Everything"),
    ("Utilitaires", "PowerToys", "Microsoft.PowerToys"),
    ("Utilitaires", "WizTree", "AntibodySoftware.WizTree"),
    ("Utilitaires", "Bitwarden", "Bitwarden.Bitwarden"),
    ("Utilitaires", "qBittorrent", "qBittorrent.qBittorrent"),
    ("Utilitaires", "Parsec", "Parsec.Parsec"),
    ("Utilitaires", "VS Code", "Microsoft.VisualStudioCode"),
    ("Utilitaires", "Notepad++", "Notepad++.Notepad++"),
    ("Utilitaires", "WinRAR", "RARLab.WinRAR"),
    ("Utilitaires", "Revo Uninstaller", "RevoUninstaller.RevoUninstaller"),
    ("Utilitaires", "Malwarebytes", "Malwarebytes.Malwarebytes"),
    ("Utilitaires", "TeamViewer", "TeamViewer.TeamViewer"),
    ("Utilitaires", "AnyDesk", "AnyDeskSoftwareGmbH.AnyDesk"),
    ("Utilitaires", "Google Drive", "Google.GoogleDrive"),
    ("Utilitaires", "Adobe Acrobat Reader", "Adobe.Acrobat.Reader.64-bit"),
    ("Utilitaires", "LibreOffice", "TheDocumentFoundation.LibreOffice"),
    ("Utilitaires", "Python 3", "Python.Python.3.13"),
    ("Utilitaires", "Git", "Git.Git"),
    ("Utilitaires", "Windows Terminal", "Microsoft.WindowsTerminal"),
];

/// Anciens panneaux de Windows: (nom, commande passée à `start`).
const PANELS: &[(&str, &str)] = &[
    ("Panneau de configuration", "control"),
    ("Gestion de l'ordinateur", "compmgmt.msc"),
    ("Programmes et fonctionnalités", "appwiz.cpl"),
    ("Propriétés système", "sysdm.cpl"),
    ("Connexions réseau", "ncpa.cpl"),
    ("Options d'alimentation", "powercfg.cpl"),
    ("Son", "mmsys.cpl"),
    ("Souris", "main.cpl"),
    ("Imprimantes", "shell:::{A8A91A66-3A7D-4424-8D24-04E180695C7A}"),
    ("Date et heure", "timedate.cpl"),
    ("Région", "intl.cpl"),
    ("Pare-feu", "firewall.cpl"),
    ("Sécurité et maintenance", "wscui.cpl"),
    ("Restauration du système", "rstrui.exe"),
];

const NET_GAME: &str = "Profil réseau Jeu";
const NET_DL: &str = "Profil réseau Téléchargement (Windows par défaut)";

/// Taille d'un fichier, et chaque copie avec sa case « à supprimer ».
type DupGroup = (u64, Vec<(PathBuf, bool)>);

const PROFILE_NAMES: [&str; 3] = ["Équilibré", "Compétitif", "Streaming"];

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    On,
    Off,
    Safe,
    Advanced,
    Risky,
}

enum Msg {
    Boots(Vec<(String, f32)>),
    Done(Option<String>),
    /// Simple notification, sans rafraîchir l'état.
    Notify(String),
    Info(sys::Info),
    Metrics(sys::Metrics),
    Games(Vec<(String, String)>),
    Dns(usize, Option<f64>),
    Estimate(u64),
    Autostart(bool),
    Update(Result<Option<agent::Release>, String>),
    Updated,
    Nvidia(Result<bool, String>),
    CleanSched(bool),
    Apps(Vec<apps::StartupItem>, Vec<apps::Program>),
    Extra(Vec<apps::Driver>, Vec<apps::Task>),
    Disk(disk::Scan),
    Drives(Vec<disk::Drive>),
    Dups(Vec<(u64, Vec<PathBuf>)>),
    Health(Vec<disk::Health>),
    Shortcuts(Vec<PathBuf>),
    BenchCpu(f64, f64, f64),
    Ping(usize, Option<(f64, f64)>),
    Wifi(Vec<(String, Option<String>)>),
    Upgrades(Vec<extra::Upgrade>),
    Services(Vec<extra::Service>),
    RestorePoints(Vec<(String, String)>),
    PcInfo(Vec<(String, String)>),
    Loaded(&'static str),
}

enum Act {
    Apply(Vec<String>),
    Restore(Vec<String>),
    RestoreAll,
    Profile(usize),
    Game(String),
    Detect,
    DnsTest,
    DnsSet(usize),
    Estimate,
    Clean,
    Debloat(Vec<&'static str>),
    Measure,
    Overlay(bool),
    Autostart(bool),
    CheckUpdate,
    InstallUpdate(agent::Release),
    Rollback,
    Report,
    CleanSched(bool),
    BenchImage,
    LoadApps,
    Startup(usize, bool),
    Uninstall(usize),
    Tool(usize),
    Winget(bool),
    PingTest,
    Upgrade(Option<String>),
    Service(String, u32),
    Kill(u32),
    Hosts(bool),
    RestorePoint,
    Task(usize, bool),
    Launch(String, String),
    Analyze(String),
    Nav(usize),
    FindDups,
    StopScan,
    Health,
    ScanShortcuts,
    Trash(Vec<PathBuf>),
    Open(String),
    Export,
    Import(PathBuf),
    Nvidia(bool),
    Diagnostic,
    Bench,
    Confirm(Confirm),
}

struct Confirm {
    title: String,
    body: String,
    danger: bool,
    then: Box<Act>,
}

struct Row {
    id: String,
    name: String,
    risk: u8,
    ok: u32,
    n: u32,
    supported: bool,
    detail: String,
}

#[derive(Default)]
struct Onboard {
    step: u8,
    usage: usize,
    laptop: usize,
    overlay: usize,
}

struct BenchRun {
    started: Instant,
    /// Réactivité moyenne, 99e centile (µs) et score processeur, une fois mesurés.
    cpu: Option<(f64, f64, f64)>,
    dts: Vec<f32>,
    render_from: Option<Instant>,
}

/// Rapport texte pour l'assistance, à côté de l'exe (sinon dans le dossier de données).
fn diagnostic(reg: &mut dyn Reg, overlay: bool, applied: (usize, usize), ids: &[String]) -> PathBuf {
    let i = sys::info(reg);
    let mut t = format!("optirust {} — diagnostic du {}\n\n", env!("CARGO_PKG_VERSION"), now_utc());
    #[cfg(windows)]
    let admin = win::is_admin();
    #[cfg(not(windows))]
    let admin = false;
    for (k, v) in [
        ("Système", i.os),
        ("Processeur", i.cpu),
        ("Carte graphique", i.gpu),
        ("Mémoire", format!("{:.0} Go", i.ram_gb)),
        ("Alimentation", i.plan),
        ("Administrateur", admin.to_string()),
        ("Overlay en cours", overlay.to_string()),
        ("Démarrage avec Windows", agent::autostart_enabled().to_string()),
        ("NVIDIA", format!("{:?}", tune::nvidia::state())),
        ("Mémoire libre (Mo)", format!("{:?}", tune::free_mb())),
        ("Réglages appliqués", format!("{} / {}", applied.0, applied.1)),
        ("Éléments sauvegardés", ids.join(", ")),
        ("Dossier de données", data_dir().display().to_string()),
    ] {
        t += &format!("{k}: {v}\n");
    }
    for (k, v) in perf::diagnose() {
        t += &format!("{k}: {v}\n");
    }
    let log = std::fs::read_to_string(data_dir().join("log.txt")).unwrap_or_default();
    let tail: Vec<&str> = log.lines().rev().take(60).collect();
    t += "\n--- Fin du journal ---\n";
    t += &tail.into_iter().rev().collect::<Vec<_>>().join("\n");
    write_beside_exe("diagnostic.txt", &t)
}

/// Écrit à côté de l'exe (ex: D:\\optimiseur), sinon dans le dossier de données.
fn write_beside_exe(name: &str, text: &str) -> PathBuf {
    let dirs = [std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)), Some(data_dir())];
    for d in dirs.into_iter().flatten() {
        let p = d.join(name);
        if std::fs::write(&p, text).is_ok() {
            return p;
        }
    }
    PathBuf::from(name)
}

type Job = Box<dyn FnOnce(&mut dyn Reg, &mut dyn Write, &Sender<Msg>) -> Option<String> + Send>;

struct App {
    ctx: egui::Context,
    page: Page,
    reg: Arc<Mutex<Box<dyn Reg + Send>>>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    log: Arc<Mutex<String>>,
    busy: Option<String>,
    toast: Option<(String, Instant)>,
    rows: Vec<Row>,
    backup: Backup,
    info: Option<sys::Info>,
    now: Option<sys::Metrics>,
    before: Option<(String, sys::Metrics)>,
    profile: usize,
    restore_point: bool,
    rp_done: Arc<Mutex<bool>>,
    search: String,
    filter: Filter,
    games: Option<Vec<(String, String)>>,
    custom_exe: String,
    dns: Vec<Option<Option<f64>>>,
    extended: bool,
    estimate: Option<u64>,
    bloat: Vec<bool>,
    confirm: Option<Confirm>,
    // Overlay
    ocfg: OverlayCfg,
    ocfg_saved: OverlayCfg,
    ocfg_dirty_since: Option<Instant>,
    overlay_on: bool,
    overlay_checked: Instant,
    /// Raccourci en cours de saisie: 0 = afficher l'overlay, 1 = enregistrer.
    capturing: Option<u8>,
    /// Onglet choisi dans chaque page (index = Page as usize).
    sub: [usize; 16],
    shown: ((Page, usize), Instant), // vue affichée et depuis quand (fondu d'entrée)
    /// Listes en cours de chargement, par nom (« wifi », « services »…).
    loading: String,
    ping: Vec<Option<Option<(f64, f64)>>>,
    wifi: Option<Vec<(String, Option<String>)>>,
    wifi_shown: Vec<usize>,
    upgrades: Option<Vec<extra::Upgrade>>,
    services: Option<Vec<extra::Service>>,
    svc_q: String,
    rpoints: Option<Vec<(String, String)>>,
    pcinfo: Option<Vec<(String, String)>>,
    hosts_on: Option<bool>,
    procs_view: Option<(sysinfo::System, Instant)>,
    proc_sort_ram: bool,
    /// Profil d'overlay en cours d'édition (None = global).
    oprofile: Option<String>,
    hotkey_error: Option<String>,
    preview_size: Vec2,
    started: Instant,
    sessions: Option<Vec<session::Summary>>,
    /// Sessions comparées: (avant, après), index dans `sessions`.
    cmp: (usize, usize),
    /// Zone du comparatif à l'écran (image précédente), pour l'export en PNG.
    cmp_rect: Rect,
    close_input: String,
    import_path: String,
    autostart: Option<bool>,
    update: Option<Result<Option<agent::Release>, String>>,
    restart_ready: bool,
    auto_check: bool,
    beta: bool,
    clean_sched: Option<bool>,
    bench_rect: egui::Rect,
    startup: Option<Vec<apps::StartupItem>>,
    programs: Option<Vec<apps::Program>>,
    apps_loading: bool,
    winget: Vec<String>,
    winget_id: String,
    prog_filter: String,
    /// Moniteur de la page Moniteur (créé à l'ouverture de la page, arrêté en la quittant).
    mon: Option<(perf::Monitor, Instant)>,
    mon_hist: Vec<perf::Sample>,
    /// Période des courbes du Moniteur: 0 = 1 min, 1 = 5 min, 2 = 15 min.
    mon_window: usize,
    /// Charge par cœur (grille de chaleur du Moniteur).
    cores: Option<(sysinfo::System, Instant)>,
    /// Résultats successifs du test de latence, par service (ms), pour la courbe.
    ping_hist: Vec<Vec<f64>>,
    /// Relance le test de latence toutes les 15 s tant que l'onglet est ouvert.
    ping_auto: Option<Instant>,
    /// Durées des derniers démarrages de Windows: (date, secondes).
    boots: Option<Vec<(String, f32)>>,
    drivers: Option<Vec<apps::Driver>>,
    tasks: Option<Vec<apps::Task>>,
    disk_root: String,
    disk_scan: Option<disk::Scan>,
    drives: Option<Vec<disk::Drive>>,
    /// Analyse de disque en cours (compteurs et arrêt).
    disk_prog: Option<Arc<disk::Progress>>,
    /// Dossier affiché, onglet (0 dossiers, 1 extensions, 2+ types) et fichiers directs du dossier.
    disk_cur: usize,
    disk_tab: usize,
    disk_files: Vec<disk::Entry>,
    /// Analyse ou recherche de doublons en cours (arrêtable).
    scanning: Option<Arc<AtomicBool>>,
    /// Groupes de doublons, avec la case « à supprimer » de chaque fichier.
    dups: Option<Vec<DupGroup>>,
    health: Option<Vec<disk::Health>>,
    shortcuts: Option<Vec<PathBuf>>,
    #[cfg(windows)]
    hwnd: Option<isize>,
    nvidia: Option<Result<bool, String>>,
    onboard: Option<Onboard>,
    logo: egui::TextureHandle,
    onboarded: bool,
    bench: Option<BenchRun>,
    ocfg_checked: Instant,
    procs: Option<sysinfo::System>,
}

/// Sortie des opérations vers le panneau Journal.
struct LogW {
    buf: Arc<Mutex<String>>,
    ctx: egui::Context,
}

impl Write for LogW {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.buf.lock().unwrap_or_else(|e| e.into_inner()).push_str(&String::from_utf8_lossy(b));
        self.ctx.request_repaint();
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn outcome(r: io::Result<usize>, ok: &str) -> Option<String> {
    Some(match r {
        Ok(0) => ok.into(),
        Ok(n) => format!("{n} opération(s) en échec. Détails dans le Journal."),
        Err(e) => format!("Erreur de sauvegarde: {e}"),
    })
}

fn game_id(exe: &str) -> String {
    format!("JEU-{}", exe.rsplit(['\\', '/']).next().unwrap_or(exe))
}

/// L'overlay est ce même exe lancé avec `--overlay`.
fn self_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| "optirust-gui.exe".into())
}

/// Processus overlay en cours (ce même exe lancé avec `--overlay`).
fn overlay_procs(procs: &mut sysinfo::System) -> Vec<&sysinfo::Process> {
    let kind = sysinfo::ProcessRefreshKind::nothing().with_cmd(sysinfo::UpdateKind::OnlyIfNotSet);
    procs.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, kind);
    let name = self_exe().file_name().map(|n| n.to_os_string()).unwrap_or_default();
    procs.processes_by_exact_name(&name).filter(|p| p.cmd().iter().any(|a| a == "--overlay")).collect()
}

fn gui_prefs() -> PathBuf {
    data_dir().join("interface.json")
}

/// Fichier d'export: dossier Documents de l'utilisateur (sinon dossier de données).
fn export_path() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join("Documents"))
        .filter(|d| d.is_dir())
        .unwrap_or_else(data_dir)
        .join("optirust-config.json")
}

fn confirm_restore_all() -> Act {
    Act::Confirm(Confirm {
        title: "Tout restaurer ?".into(),
        body: "Toutes les valeurs d'origine sauvegardées vont être remises. Un redémarrage sera nécessaire.".into(),
        danger: false,
        then: Box::new(Act::RestoreAll),
    })
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        glass::fonts(&cc.egui_ctx);
        let prefs: serde_json::Value =
            std::fs::read_to_string(gui_prefs()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        // Thème: celui de Windows par défaut; anciens réglages « dark » repris comme choix manuel.
        let theme = prefs["theme"].as_u64().map(|t| t.min(2) as u8).or_else(|| prefs["dark"].as_bool().map(|d| 1 + d as u8)).unwrap_or(0);
        THEME.store(theme, Ordering::Relaxed);
        let sys_dark = cc.egui_ctx.system_theme() == Some(egui::Theme::Dark);
        DARK.store(if theme == 0 { sys_dark } else { theme == 2 }, Ordering::Relaxed);
        OPAQUE.store(
            matches!(system().get(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency"), Some(Val::Dword(0))),
            Ordering::Relaxed,
        );
        BLUR.store(cfg!(windows) && prefs["blur"].as_bool().unwrap_or(false), Ordering::Relaxed);
        if let Ok(v) = std::env::var("OPTIRUST_DARK") {
            THEME.store(1 + (v == "1") as u8, Ordering::Relaxed);
            DARK.store(v == "1", Ordering::Relaxed);
        }
        apply_style(&cc.egui_ctx);
        let (tx, rx) = channel();
        let page = match std::env::var("OPTIRUST_PAGE").ok().and_then(|p| p.parse::<usize>().ok()) {
            Some(i) if i < PAGES.len() => PAGES[i].0,
            _ => Page::Home,
        };
        let ocfg = overlay::load();
        let mut app = App {
            ctx: cc.egui_ctx.clone(),
            page,
            reg: Arc::new(Mutex::new(system())),
            tx,
            rx,
            log: Arc::default(),
            busy: None,
            toast: None,
            rows: vec![],
            backup: Backup::new(),
            info: None,
            now: None,
            before: sys::before(),
            profile: 1,
            restore_point: true,
            rp_done: Arc::default(),
            search: String::new(),
            filter: Filter::All,
            games: None,
            custom_exe: String::new(),
            dns: vec![None; sys::DNS.len()],
            extended: false,
            estimate: None,
            bloat: vec![false; sys::BLOAT.len()],
            confirm: None,
            ocfg_saved: ocfg.clone(),
            ocfg,
            ocfg_dirty_since: None,
            overlay_on: false,
            overlay_checked: Instant::now() - Duration::from_secs(10),
            capturing: None,
            shown: ((Page::Home, 0), Instant::now()),
            sub: [std::env::var("OPTIRUST_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0); 16],
            loading: String::new(),
            ping: vec![None; extra::GAME_HOSTS.len()],
            wifi: None,
            wifi_shown: vec![],
            upgrades: None,
            services: None,
            svc_q: String::new(),
            rpoints: None,
            pcinfo: None,
            hosts_on: None,
            procs_view: None,
            proc_sort_ram: false,
            oprofile: None,
            hotkey_error: None,
            preview_size: vec2(180.0, 160.0),
            started: Instant::now(),
            sessions: None,
            cmp: (1, 0),
            cmp_rect: Rect::NOTHING,
            close_input: String::new(),
            import_path: export_path().display().to_string(),
            autostart: None,
            update: None,
            restart_ready: false,
            auto_check: prefs["auto_check"].as_bool().unwrap_or(true),
            beta: prefs["beta"].as_bool().unwrap_or(false),
            clean_sched: None,
            bench_rect: egui::Rect::NOTHING,
            startup: None,
            programs: None,
            apps_loading: false,
            winget: vec![],
            winget_id: String::new(),
            prog_filter: String::new(),
            mon: None,
            mon_hist: vec![],
            mon_window: 0,
            cores: None,
            ping_hist: vec![vec![]; extra::GAME_HOSTS.len()],
            ping_auto: None,
            boots: None,
            drivers: None,
            tasks: None,
            disk_root: std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| "C:\\".into()),
            disk_scan: None,
            drives: None,
            disk_prog: None,
            disk_cur: 0,
            disk_tab: 0,
            disk_files: vec![],
            scanning: None,
            dups: None,
            health: None,
            shortcuts: None,
            nvidia: None,
            onboard: None,
            logo: {
                let (rgba, w, h) = optirust::logo_rgba(false);
                cc.egui_ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba), egui::TextureOptions::LINEAR)
            },
            onboarded: prefs["onboarded"].as_bool().unwrap_or(false),
            bench: None,
            ocfg_checked: Instant::now(),
            #[cfg(windows)]
            hwnd: {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                match cc.window_handle().map(|h| h.as_raw()) {
                    Ok(RawWindowHandle::Win32(h)) => Some(h.hwnd.get()),
                    _ => None,
                }
            },
            procs: sysinfo::System::new().ok(),
        };
        #[cfg(windows)]
        if let Some(h) = app.hwnd {
            set_window_icon(h);
        }
        #[cfg(windows)]
        if !win::is_admin() {
            app.notify("Lancé sans droits administrateur: les modifications échoueront.");
        }
        app.refresh();
        app.load_info();
        if BLUR.load(Ordering::Relaxed) {
            app.set_blur(true);
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            agent::cleanup(dir);
        }
        if !app.onboarded && std::env::var("OPTIRUST_PAGE").is_err() {
            app.onboard = Some(Onboard::default());
        }
        let (tx, ctx, auto, beta) = (app.tx.clone(), app.ctx.clone(), app.auto_check, app.beta);
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Autostart(agent::autostart_enabled()));
            let _ = tx.send(Msg::CleanSched(agent::clean_scheduled()));
            // Vérification silencieuse au démarrage: on ne signale qu'une nouvelle version.
            if auto && let Ok(Some(r)) = agent::check(beta) {
                let _ = tx.send(Msg::Update(Ok(Some(r))));
            }
            let _ = tx.send(Msg::Nvidia(tune::nvidia::state()));
            ctx.request_repaint();
        });
        app
    }

    /// Calcul en arrière-plan dont le résultat revient par un message.
    /// Charge une liste en arrière-plan une seule fois tant que le chargement n'est pas fini.
    fn lazy(&mut self, key: &'static str, f: impl FnOnce() -> Msg + Send + 'static) {
        if !self.loading.contains(key) {
            self.loading += key;
            self.bg(f);
        }
    }

    fn bg(&self, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    fn save_prefs(&self) {
        let _ = std::fs::create_dir_all(data_dir());
        let prefs = serde_json::json!({ "theme": THEME.load(Ordering::Relaxed), "dark": DARK.load(Ordering::Relaxed), "blur": BLUR.load(Ordering::Relaxed), "onboarded": self.onboarded, "auto_check": self.auto_check, "beta": self.beta });
        let _ = std::fs::write(gui_prefs(), prefs.to_string());
    }

    /// Active / coupe le flou natif. Renvoie l'état obtenu (faux si Windows ne le permet pas).
    fn set_blur(&mut self, on: bool) -> bool {
        #[cfg(windows)]
        let on = self.hwnd.is_some_and(|h| set_backdrop(h, on, DARK.load(Ordering::Relaxed)) && on);
        #[cfg(not(windows))]
        let on = on && false;
        BLUR.store(on, Ordering::Relaxed);
        self.save_prefs();
        on
    }

    /// Exe des jeux connus pour l'overlay et le mode jeu: jeux détectés et jeux optimisés.
    fn sync_game_exes(&mut self) {
        let mut exes: Vec<String> = backup_ids(&self.backup).into_iter().filter_map(|(id, _)| id.strip_prefix("JEU-").map(str::to_lowercase)).collect();
        if let Some(g) = &self.games {
            exes.extend(g.iter().filter_map(|(_, exe)| exe.rsplit(['\\', '/']).next()).map(str::to_lowercase));
        }
        for e in exes {
            if !self.ocfg.game_exes.contains(&e) {
                self.ocfg.game_exes.push(e);
            }
        }
    }

    fn export(&mut self) {
        let tweaks: Vec<&str> = self.rows.iter().filter(|r| r.supported && r.n > 0 && r.ok == r.n).map(|r| r.id.as_str()).collect();
        let doc = serde_json::json!({
            "format": "optirust-config",
            "version": env!("CARGO_PKG_VERSION"),
            "tweaks": tweaks,
            "overlay": self.ocfg,
            "dark": DARK.load(Ordering::Relaxed),
        });
        let path = export_path();
        match serde_json::to_string_pretty(&doc).map_err(io::Error::other).and_then(|t| std::fs::write(&path, t)) {
            Ok(()) => self.notify(format!("Configuration exportée: {}", path.display())),
            Err(e) => self.notify(format!("Erreur d'export: {e}")),
        }
    }

    /// Importe overlay et thème tout de suite; les réglages système passent par une confirmation.
    fn import(&mut self, path: &std::path::Path) -> Option<Act> {
        let doc: serde_json::Value = match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
            Ok(d) => d,
            Err(e) => {
                self.notify(format!("Erreur d'import: {e}"));
                return None;
            }
        };
        if doc["format"] != "optirust-config" {
            self.notify("Erreur d'import: ce fichier n'est pas une configuration optirust.");
            return None;
        }
        if let Ok(o) = serde_json::from_value::<OverlayCfg>(doc["overlay"].clone()) {
            self.ocfg = o.normalized();
        }
        if let Some(d) = doc["dark"].as_bool() {
            self.set_theme(1 + d as u8);
        }
        let ids: Vec<String> = doc["tweaks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
            .filter(|id| self.rows.iter().any(|r| r.id == *id && r.supported && r.ok < r.n))
            .map(String::from)
            .collect();
        self.notify("Overlay et apparence importés.");
        (!ids.is_empty()).then(|| {
            Act::Confirm(Confirm {
                title: format!("Appliquer {} réglage(s) importé(s) ?", ids.len()),
                body: "Ces réglages étaient actifs sur le PC d'origine. Chaque valeur actuelle est sauvegardée avant modification.".into(),
                danger: false,
                then: Box::new(Act::Apply(ids)),
            })
        })
    }

    /// Capture la fenêtre et enregistre la zone du comparatif en PNG dans le dossier des sessions, puis l'ouvre.
    fn export_cmp(&self, ctx: &egui::Context) {
        let (rect, ppp) = (self.cmp_rect.intersect(ctx.content_rect()), ctx.pixels_per_point());
        let (tx, ctx2) = (self.tx.clone(), ctx.clone());
        ctx.request_screenshot(move |img| {
            let msg = match save_region(&img, rect, ppp) {
                Ok(path) => {
                    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
                    let _ = std::process::Command::new(opener).arg(&path).spawn();
                    format!("Image enregistrée: {}", path.display())
                }
                Err(e) => format!("Export impossible: {e}"),
            };
            let _ = tx.send(Msg::Notify(msg));
            ctx2.request_repaint();
        });
    }

    fn notify(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

    /// 0 = thème de Windows, 1 = clair, 2 = sombre.
    fn set_theme(&mut self, theme: u8) {
        THEME.store(theme, Ordering::Relaxed);
        let dark = if theme == 0 { self.ctx.system_theme() == Some(egui::Theme::Dark) } else { theme == 2 };
        self.set_dark(dark);
    }

    fn set_dark(&mut self, dark: bool) {
        DARK.store(dark, Ordering::Relaxed);
        apply_style(&self.ctx);
        #[cfg(windows)]
        if let Some(h) = self.hwnd {
            set_backdrop(h, BLUR.load(Ordering::Relaxed), dark);
        }
        self.save_prefs();
    }

    fn refresh(&mut self) {
        self.backup = load_backup(&backup_path());
        let reg = self.reg.lock().unwrap_or_else(|e| e.into_inner());
        let build = windows_build(reg.as_ref());
        self.rows = catalog(reg.as_ref())
            .iter()
            .map(|t| {
                let (ok, n) = state(reg.as_ref(), &self.backup, t);
                let mut detail: Vec<String> = t.sets.iter().map(|(k, n, v)| format!("{k}\\{n} = {v:?}")).collect();
                detail.extend(t.cmds.iter().map(|(c, _)| format!("> {c}")));
                if t.min_build > 0 {
                    detail.push(format!("Windows build {} minimum", t.min_build));
                }
                Row {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    risk: t.risk,
                    ok,
                    n,
                    supported: build == 0 || t.min_build <= build,
                    detail: detail.join("\n"),
                }
            })
            .collect();
    }

    fn load_info(&mut self) {
        let (reg, tx, ctx) = (self.reg.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let i = sys::info(reg.lock().unwrap_or_else(|e| e.into_inner()).as_ref());
            let _ = tx.send(Msg::Info(i));
            let _ = tx.send(Msg::Metrics(sys::measure()));
            ctx.request_repaint();
        });
    }

    /// Lance une opération en arrière-plan (une seule à la fois).
    fn job(&mut self, label: &str, f: Job) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(label.into());
        let (reg, tx, log, ctx, label) = (self.reg.clone(), self.tx.clone(), self.log.clone(), self.ctx.clone(), label.to_string());
        std::thread::spawn(move || {
            let mut w = Tee::new(LogW { buf: log, ctx: ctx.clone() }, &label);
            let _ = writeln!(w, "\n— {label} —");
            let banner = f(reg.lock().unwrap_or_else(|e| e.into_inner()).as_mut(), &mut w, &tx);
            let _ = tx.send(Msg::Done(banner));
            ctx.request_repaint();
        });
    }

    /// Comme `job`, avec point de restauration (une fois par session) et mesure « avant ».
    fn write_job(&mut self, label: &str, f: Job) {
        let (rp, done) = (self.restore_point, self.rp_done.clone());
        self.job(
            label,
            Box::new(move |reg, out, tx| {
                let mut done = done.lock().unwrap_or_else(|e| e.into_inner());
                if rp && !*done {
                    if !restore_point(reg, out) {
                        return Some("Point de restauration impossible: rien n'a été modifié. Voir le Journal.".into());
                    }
                    *done = true;
                }
                drop(done);
                sys::save_before_once(&sys::measure());
                f(reg, out, tx)
            }),
        );
    }

    fn overlay_running(&mut self) -> bool {
        if self.overlay_checked.elapsed() > Duration::from_secs(3) {
            self.overlay_checked = Instant::now();
            if let Some(procs) = &mut self.procs {
                self.overlay_on = !overlay_procs(procs).is_empty();
            }
        }
        self.overlay_on
    }

    fn set_overlay(&mut self, on: bool) {
        self.save_overlay_cfg();
        if on {
            match std::process::Command::new(self_exe()).arg("--overlay").spawn() {
                Ok(_) => {
                    let hk = self.ocfg.hotkey.clone();
                    self.notify(format!("Overlay lancé. {hk} pour l'afficher ou le masquer en jeu."));
                }
                Err(e) => self.notify(format!("Impossible de lancer l'overlay: {e}")),
            }
        } else {
            if let Some(procs) = &mut self.procs {
                for p in overlay_procs(procs) {
                    p.kill();
                }
            }
            self.notify("Overlay arrêté.");
        }
        self.overlay_on = on;
        self.overlay_checked = Instant::now();
    }

    fn save_overlay_cfg(&mut self) {
        if self.ocfg != self.ocfg_saved {
            match overlay::save(&self.ocfg) {
                Ok(()) => self.ocfg_saved = self.ocfg.clone(),
                Err(e) => self.notify(format!("Réglages de l'overlay non enregistrés: {e}")),
            }
        }
        self.ocfg_dirty_since = None;
    }

    fn run(&mut self, a: Act) {
        const REBOOT: &str = "Terminé. Redémarrez le PC pour que tous les réglages prennent effet.";
        match a {
            Act::Confirm(c) => self.confirm = Some(c),
            Act::Apply(ids) => self.write_job(
                "Application",
                Box::new(move |reg, out, _| {
                    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                    let list = selected(reg, &Opts::only(&ids));
                    outcome(apply(reg, &backup_path(), list, false, out), REBOOT)
                }),
            ),
            Act::Profile(i) => {
                let name = tweaks::PROFILES[i].0;
                self.write_job(
                    "Optimisation",
                    Box::new(move |reg, out, _| {
                        let list = selected(reg, &Opts::profile(name).unwrap_or_default());
                        outcome(apply(reg, &backup_path(), list, false, out), REBOOT)
                    }),
                )
            }
            Act::Restore(ids) => self.job(
                "Restauration",
                Box::new(move |reg, out, _| {
                    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                    outcome(restore(reg, &backup_path(), &Opts::only(&ids), out), "Réglage d'origine rétabli.")
                }),
            ),
            Act::RestoreAll => self.job(
                "Restauration complète",
                Box::new(|reg, out, _| outcome(restore(reg, &backup_path(), &Opts::default(), out), REBOOT)),
            ),
            Act::Game(exe) => self.write_job(
                "Réglage du jeu",
                Box::new(move |reg, out, _| outcome(apply(reg, &backup_path(), vec![tweaks::game(&exe)], false, out), "Jeu optimisé.")),
            ),
            Act::Detect => self.job(
                "Détection des jeux",
                Box::new(|reg, _, tx| {
                    let _ = tx.send(Msg::Games(games::detect(reg)));
                    None
                }),
            ),
            Act::DnsTest => {
                self.dns = vec![None; sys::DNS.len()];
                self.job(
                    "Test DNS",
                    Box::new(|_, _, tx| {
                        for (i, (_, ip, _)) in sys::DNS.iter().enumerate() {
                            let _ = tx.send(Msg::Dns(i, sys::dns_ping(ip)));
                        }
                        None
                    }),
                )
            }
            Act::DnsSet(i) => {
                let (name, p, s) = sys::DNS[i];
                self.write_job(
                    "Changement de DNS",
                    Box::new(move |reg, out, _| {
                        let r = restore(reg, &backup_path(), &Opts::only(&["DNS-01"]), out)
                            .and_then(|e| Ok(e + apply(reg, &backup_path(), vec![tweaks::dns(p, s)], false, out)?));
                        outcome(r, &format!("DNS {name} activé."))
                    }),
                )
            }
            Act::Estimate => {
                let ext = self.extended;
                self.job(
                    "Analyse",
                    Box::new(move |_, out, tx| {
                        let _ = tx.send(Msg::Estimate(sys::clean(&sys::clean_dirs(|k| std::env::var(k).ok(), ext), true, out)));
                        None
                    }),
                )
            }
            Act::Clean => {
                let ext = self.extended;
                self.job(
                    "Nettoyage",
                    Box::new(move |_, out, tx| {
                        let freed = sys::clean(&sys::clean_dirs(|k| std::env::var(k).ok(), ext), false, out);
                        let _ = tx.send(Msg::Estimate(0));
                        Some(format!("{:.0} Mo libérés.", freed as f64 / 1e6))
                    }),
                )
            }
            Act::Debloat(pkgs) => self.job(
                "Suppression d'applications",
                Box::new(move |reg, out, _| outcome(Ok(sys::debloat(reg, &pkgs, false, out)), "Applications supprimées.")),
            ),
            Act::Measure => {
                self.now = None;
                self.load_info();
            }
            Act::Overlay(on) => self.set_overlay(on),
            Act::Autostart(on) => {
                let exe = self_exe();
                self.job(
                    "Démarrage avec Windows",
                    Box::new(move |_, _, tx| {
                        let ok = agent::set_autostart(on, &exe);
                        let _ = tx.send(Msg::Autostart(agent::autostart_enabled()));
                        Some(match (ok, on) {
                            (true, true) => "La tâche de fond démarrera avec Windows.".into(),
                            (true, false) => "Démarrage automatique désactivé.".into(),
                            (false, _) => "Impossible de modifier la tâche planifiée (voir Journal).".into(),
                        })
                    }),
                );
                if on && !self.overlay_running() {
                    self.set_overlay(true);
                }
            }
            Act::CheckUpdate => {
                let beta = self.beta;
                self.job(
                    "Recherche de mise à jour",
                    Box::new(move |_, _, tx| {
                        let _ = tx.send(Msg::Update(agent::check(beta)));
                        None
                    }),
                )
            }
            Act::Rollback => {
                if self.overlay_running() {
                    self.set_overlay(false);
                }
                self.job(
                    "Retour à la version précédente",
                    Box::new(move |_, out, tx| {
                        let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).unwrap_or_default();
                        match agent::rollback(&dir) {
                            Ok(_) => {
                                let _ = tx.send(Msg::Updated);
                                Some("Version précédente remise en place. Redémarrez optirust.".into())
                            }
                            Err(e) => {
                                let _ = writeln!(out, "Retour arrière: {e}");
                                Some(format!("Retour impossible: {e}"))
                            }
                        }
                    }),
                );
            }
            Act::Report => {
                let crash = std::env::current_exe()
                    .ok()
                    .and_then(|e| std::fs::read_to_string(e.with_file_name("crash.txt")).ok())
                    .or_else(|| std::fs::read_to_string(data_dir().join("crash.txt")).ok())
                    .unwrap_or_else(|| "(pas de crash.txt)".into());
                match agent::issue_url(&crash) {
                    Ok(url) => open_url(&url),
                    Err(e) => self.notify(e),
                }
            }
            Act::CleanSched(on) => self.job(
                "Nettoyage automatique",
                Box::new(move |_, _, tx| {
                    let ok = std::env::current_exe().is_ok_and(|exe| agent::set_clean_schedule(on, &exe));
                    let _ = tx.send(Msg::CleanSched(agent::clean_scheduled()));
                    Some(match (ok, on) {
                        (true, true) => "Nettoyage programmé chaque dimanche à 12 h.".into(),
                        (true, false) => "Nettoyage automatique désactivé.".into(),
                        (false, _) => "Impossible de modifier la tâche planifiée (droits administrateur ?).".into(),
                    })
                }),
            ),
            Act::LoadApps => {
                self.apps_loading = true;
                let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Apps(apps::startup(), apps::programs()));
                    ctx.request_repaint();
                    let _ = tx.send(Msg::Extra(apps::drivers(), apps::tasks()));
                    ctx.request_repaint();
                });
            }
            Act::Startup(i, on) => {
                let err = self.startup.as_mut().and_then(|v| v.get_mut(i)).and_then(|item| match apps::set_startup(item, on) {
                    Ok(()) => {
                        item.enabled = on;
                        None
                    }
                    Err(e) => Some(format!("{}: {e}", item.name)),
                });
                if let Some(e) = err {
                    self.notify(e);
                }
            }
            Act::Uninstall(i) => {
                if let Some(p) = self.programs.as_ref().and_then(|v| v.get(i)).cloned() {
                    match apps::uninstall(&p) {
                        Ok(()) => self.notify(format!("Désinstalleur de {} lancé. Cliquez sur Actualiser une fois terminé.", p.name)),
                        Err(e) => self.notify(format!("{}: {e}", p.name)),
                    }
                }
            }
            Act::PingTest => {
                self.ping = vec![None; extra::GAME_HOSTS.len()];
                for (i, (_, host)) in extra::GAME_HOSTS.iter().enumerate() {
                    self.bg(move || Msg::Ping(i, extra::ping(host)));
                }
            }
            Act::Upgrade(id) => {
                let what = id.clone().unwrap_or_else(|| "toutes les applications".into());
                self.job(
                    "Mise à jour des applications",
                    Box::new(move |reg, out, tx| {
                        let target = match &id {
                            Some(i) if extra::winget_id_ok(i) => format!("--id {i} -e"),
                            Some(_) => return Some("Identifiant invalide.".into()),
                            None => "--all".into(),
                        };
                        let cmd = format!("winget upgrade {target} --silent --accept-source-agreements --accept-package-agreements --disable-interactivity");
                        let _ = writeln!(out, "{cmd}");
                        let r = reg.run(&cmd);
                        let _ = tx.send(Msg::Upgrades(extra::upgrades()));
                        Some(match r {
                            Ok(()) => format!("Mise à jour terminée: {what}."),
                            Err(e) => format!("Mise à jour incomplète ({e}). Voir le Journal."),
                        })
                    }),
                );
            }
            Act::Service(name, start) => self.write_job(
                "Service",
                Box::new(move |reg, out, tx| {
                    let r = outcome(apply(reg, &backup_path(), vec![tweaks::service(&name, start)], false, out), "Service modifié (effet au prochain démarrage).");
                    let _ = tx.send(Msg::Services(extra::services()));
                    r
                }),
            ),
            Act::Kill(pid) => {
                let ok = self.procs_view.as_ref().and_then(|(s, _)| s.process(sysinfo::Pid::from_u32(pid))).is_some_and(|p| p.kill());
                self.notify(if ok { "Programme fermé." } else { "Impossible de fermer ce programme." });
            }
            Act::Hosts(on) => {
                match extra::set_hosts(on) {
                    Ok(()) => {
                        self.notify(if on { "Régies publicitaires bloquées." } else { "Blocage retiré du fichier hosts." });
                        self.bg(|| {
                            let _ = std::process::Command::new("ipconfig").arg("/flushdns").output();
                            Msg::Loaded("")
                        });
                    }
                    Err(e) => self.notify(format!("Fichier hosts non modifié: {e}")),
                }
                self.hosts_on = None;
            }
            Act::RestorePoint => self.job(
                "Point de restauration",
                Box::new(|reg, out, tx| {
                    let ok = restore_point(reg, out);
                    let _ = tx.send(Msg::RestorePoints(extra::restore_points()));
                    Some(if ok { "Point de restauration créé.".into() } else { "Point de restauration impossible (Windows en autorise un toutes les 24 h). Voir le Journal.".into() })
                }),
            ),
            Act::Winget(install) => {
                let ids = std::mem::take(&mut self.winget);
                let verb = if install { "install --accept-package-agreements" } else { "uninstall" };
                self.job(
                    if install { "Installation d'applications" } else { "Désinstallation d'applications" },
                    Box::new(move |reg, out, _| {
                        let fails: Vec<&str> = ids
                            .iter()
                            .map(String::as_str)
                            .filter(|id| extra::winget_id_ok(id))
                            .filter(|id| {
                                let cmd = format!("winget {verb} --id {id} -e --silent --accept-source-agreements");
                                let _ = writeln!(out, "{cmd}");
                                reg.run(&cmd).map_err(|e| writeln!(out, "  échec: {e}")).is_err()
                            })
                            .collect();
                        Some(if fails.is_empty() { format!("{} application(s): terminé.", ids.len()) } else { format!("Échec pour: {}. Voir le Journal.", fails.join(", ")) })
                    }),
                );
            }
            Act::Tool(i) => {
                let (title, _, cmd, _, _) = TOOLS[i];
                self.job(
                    title,
                    Box::new(move |reg, out, _| {
                        if cmd == "ram" {
                            let before = tune::free_mb();
                            let r = tune::purge_standby();
                            let _ = writeln!(out, "Mémoire en attente: {r:?}");
                            return Some(match r {
                                Ok(()) => match (before, tune::free_mb()) {
                                    (Some(a), Some(b)) => format!("Mémoire libérée: {:.0} Mo de plus disponibles.", (b - a).max(0.0)),
                                    _ => "Mémoire en attente libérée.".into(),
                                },
                                Err(e) => format!("Impossible: {e}"),
                            });
                        }
                        let _ = writeln!(out, "{title}: {cmd}");
                        Some(match reg.run(cmd) {
                            Ok(()) => format!("{title}: terminé."),
                            Err(e) => {
                                let _ = writeln!(out, "{title}: {e}");
                                format!("{title}: échec ({e}).")
                            }
                        })
                    }),
                );
            }
            Act::Task(i, on) => {
                let err = self.tasks.as_mut().and_then(|v| v.get_mut(i)).and_then(|t| match apps::set_task(t, on) {
                    Ok(()) => {
                        t.enabled = on;
                        None
                    }
                    Err(e) => Some(format!("{}: {e}", t.name)),
                });
                if let Some(e) = err {
                    self.notify(e);
                }
            }
            Act::Launch(name, exe) => {
                let _ = tune::purge_standby(); // mémoire « en attente » vidée avant le chargement du jeu
                let path = PathBuf::from(&exe);
                let dir = path.parent().map(PathBuf::from).unwrap_or_default();
                match std::process::Command::new(&path).current_dir(dir).spawn() {
                    Ok(c) => {
                        let boosted = self.ocfg.boost && tune::boost(c.id());
                        self.notify(format!("{name} lancé{}.", if boosted { " avec priorité haute" } else { "" }));
                    }
                    Err(e) => self.notify(format!("{name}: {e}")),
                }
            }
            Act::Analyze(root) => {
                let (root, prog) = (PathBuf::from(root.trim().trim_matches('"')), Arc::new(disk::Progress::default()));
                (self.disk_prog, self.disk_scan) = (Some(prog.clone()), None);
                self.bg(move || Msg::Disk(disk::scan(&root, &prog)));
            }
            Act::Nav(i) => {
                if let Some(sc) = &self.disk_scan {
                    self.disk_cur = i;
                    self.disk_files = disk::files_in(&sc.path(i));
                }
            }
            Act::FindDups => {
                let stop = Arc::new(AtomicBool::new(false));
                self.scanning = Some(stop.clone());
                let home = PathBuf::from(std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default());
                let roots: Vec<PathBuf> = ["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music"].iter().map(|d| home.join(d)).collect();
                self.bg(move || Msg::Dups(disk::duplicates(&roots, 1 << 20, &stop)));
            }
            Act::StopScan => {
                if let Some(s) = &self.scanning {
                    s.store(true, Ordering::Relaxed);
                }
                if let Some(p) = &self.disk_prog {
                    p.stop.store(true, Ordering::Relaxed);
                }
            }
            Act::Health => {
                self.health = Some(vec![]);
                self.bg(|| Msg::Health(disk::health()));
            }
            Act::ScanShortcuts => {
                self.shortcuts = Some(vec![]);
                self.bg(|| Msg::Shortcuts(apps::broken_shortcuts()));
            }
            Act::Trash(paths) => {
                let trashed: Vec<PathBuf> = paths.clone();
                if let Some(groups) = &mut self.dups {
                    for (_, files) in groups.iter_mut() {
                        files.retain(|(p, _)| !trashed.contains(p));
                    }
                    groups.retain(|(_, f)| f.len() > 1);
                }
                if let Some(v) = &mut self.shortcuts {
                    v.retain(|p| !trashed.contains(p));
                }
                self.job(
                    "Mise à la corbeille",
                    Box::new(move |_, out, _| {
                        let n = to_recycle_bin(&paths);
                        let _ = writeln!(out, "Corbeille: {n}/{} fichier(s)", paths.len());
                        Some(format!("{n} fichier(s) mis à la corbeille (récupérables depuis la corbeille)."))
                    }),
                );
            }
            Act::Open(target) => open_path(&target),
            Act::BenchImage => {
                let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                let rect = self.bench_rect * self.ctx.pixels_per_point();
                self.ctx.request_screenshot(move |img| {
                    let path = data_dir().join(format!("test-{}.png", now_utc().replace([':', ' '], "-")));
                    let msg = match save_png(&img, rect, &path) {
                        Ok(()) => {
                            open_url(&path.to_string_lossy());
                            format!("Image enregistrée: {}", path.display())
                        }
                        Err(e) => format!("Image impossible: {e}"),
                    };
                    let _ = tx.send(Msg::Done(Some(msg)));
                    ctx.request_repaint();
                });
            }
            Act::InstallUpdate(rel) => {
                let was_running = self.overlay_running();
                if was_running {
                    self.set_overlay(false);
                }
                self.job(
                    "Mise à jour",
                    Box::new(move |_, out, tx| {
                        let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).unwrap_or_default();
                        match agent::install(&rel, &dir) {
                            Ok(n) => {
                                let _ = tx.send(Msg::Updated);
                                Some(format!("{n} fichier(s) mis à jour vers {}. Redémarrez optirust.", rel.tag))
                            }
                            Err(e) => {
                                let _ = writeln!(out, "Mise à jour: {e}");
                                Some(format!("Mise à jour impossible: {e}"))
                            }
                        }
                    }),
                );
            }
            Act::Export => self.export(),
            Act::Nvidia(on) => self.job(
                "Réglage NVIDIA",
                Box::new(move |_, out, tx| {
                    let r = tune::nvidia::set(on);
                    let _ = writeln!(out, "NVIDIA ({}): {r:?}", if on { "activation" } else { "valeurs par défaut" });
                    let msg = match &r {
                        Ok(_) if on => "Profil NVIDIA réglé: latence faible et performances maximales.".to_string(),
                        Ok(_) => "Profil NVIDIA remis aux valeurs par défaut du pilote.".to_string(),
                        Err(e) => format!("NVIDIA: {e}"),
                    };
                    let _ = tx.send(Msg::Nvidia(r.and_then(|_| tune::nvidia::state())));
                    Some(msg)
                }),
            ),
            Act::Diagnostic => {
                let overlay = self.overlay_running();
                let applied = self.applied();
                let ids: Vec<String> = backup_ids(&self.backup).into_iter().map(|x| x.0).collect();
                self.job(
                    "Diagnostic",
                    Box::new(move |reg, _, _| {
                        let path = diagnostic(reg, overlay, applied, &ids);
                        let opener = if cfg!(windows) { "notepad" } else { "xdg-open" };
                        let _ = std::process::Command::new(opener).arg(&path).spawn();
                        Some(format!("Rapport créé: {}", path.display()))
                    }),
                );
            }
            Act::Bench => {
                self.page = Page::Sessions;
                self.bench = Some(BenchRun { started: Instant::now(), cpu: None, dts: vec![], render_from: None });
                let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let (a, p) = bench::latency(Duration::from_secs(bench::LATENCY_S));
                    let c = bench::cpu(Duration::from_secs(bench::CPU_S));
                    let _ = tx.send(Msg::BenchCpu(a, p, c));
                    ctx.request_repaint();
                });
            }
            Act::Import(path) => {
                if let Some(next) = self.import(&path) {
                    self.confirm = Some(match next {
                        Act::Confirm(c) => c,
                        _ => unreachable!(),
                    });
                }
            }
        }
    }

    fn poll(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Done(b) => {
                    self.busy = None;
                    if let Some(b) = b {
                        self.notify(b);
                    }
                    self.before = sys::before();
                    self.refresh();
                    self.sync_game_exes();
                }
                Msg::Notify(n) => self.notify(n),
                Msg::Info(i) => self.info = Some(i),
                Msg::Metrics(m) => self.now = Some(m),
                Msg::Games(g) => {
                    self.games = Some(g);
                    self.sync_game_exes();
                }
                Msg::Dns(i, v) => self.dns[i] = Some(v),
                Msg::Estimate(v) => self.estimate = Some(v),
                Msg::Autostart(on) => self.autostart = Some(on),
                Msg::Update(r) => {
                    if let Ok(Some(rel)) = &r
                        && self.page != Page::Updates
                    {
                        self.notify(format!("Version {} disponible: onglet Mises à jour.", rel.tag));
                    }
                    self.update = Some(r);
                }
                Msg::CleanSched(on) => self.clean_sched = Some(on),
                Msg::Apps(st, pr) => {
                    (self.startup, self.programs) = (Some(st), Some(pr));
                }
                Msg::Ping(i, v) => {
                    if let Some((ms, _)) = v {
                        self.ping_hist[i].push(ms);
                        let n = self.ping_hist[i].len().saturating_sub(40);
                        self.ping_hist[i].drain(..n);
                    }
                    self.ping[i] = Some(v);
                }
                Msg::Boots(v) => self.boots = Some(v),
                Msg::Wifi(v) => (self.wifi, self.loading) = (Some(v), self.loading.replace("wifi", "")),
                Msg::Upgrades(v) => (self.upgrades, self.loading) = (Some(v), self.loading.replace("upgrades", "")),
                Msg::Services(v) => (self.services, self.loading) = (Some(v), self.loading.replace("services", "")),
                Msg::RestorePoints(v) => (self.rpoints, self.loading) = (Some(v), self.loading.replace("rpoints", "")),
                Msg::PcInfo(v) => (self.pcinfo, self.loading) = (Some(v), self.loading.replace("pcinfo", "")),
                Msg::Loaded(k) => self.loading = self.loading.replace(k, ""),
                Msg::Extra(d, t) => {
                    (self.drivers, self.tasks, self.apps_loading) = (Some(d), Some(t), false);
                }
                Msg::Disk(sc) => {
                    (self.disk_cur, self.disk_files, self.disk_prog) = (0, disk::files_in(&sc.root), None);
                    self.disk_scan = Some(sc);
                }
                Msg::Drives(d) => self.drives = Some(d),
                Msg::Dups(g) => {
                    // Par groupe: on garde le premier fichier, les copies sont cochées.
                    self.dups = Some(g.into_iter().map(|(s, v)| (s, v.into_iter().enumerate().map(|(i, p)| (p, i > 0)).collect())).collect());
                    self.scanning = None;
                }
                Msg::Health(h) => self.health = Some(h),
                Msg::Shortcuts(v) => self.shortcuts = Some(v),
                Msg::Nvidia(r) => self.nvidia = Some(r),
                Msg::BenchCpu(a, p, c) => {
                    if let Some(b) = &mut self.bench {
                        b.cpu = Some((a, p, c));
                    }
                }
                Msg::Updated => {
                    self.restart_ready = true;
                    self.update = None;
                }
            }
        }
    }

    fn applied(&self) -> (usize, usize) {
        let ok = self.rows.iter().filter(|r| r.supported && r.n > 0 && r.ok == r.n).count();
        (ok, self.rows.iter().filter(|r| r.supported).count())
    }

    fn profile_count(&self, name: &str) -> usize {
        let o = Opts::profile(name).unwrap_or_default();
        self.rows.iter().filter(|r| r.supported && (1..=o.level).contains(&r.risk) && !o.exclude.contains(&r.id)).count()
    }

    fn confirm_profile(&self) -> Act {
        let count = self.profile_count(tweaks::PROFILES[self.profile].0);
        Act::Confirm(Confirm {
            title: format!("Appliquer le profil {} ?", PROFILE_NAMES[self.profile]),
            body: format!("{count} réglages vont être appliqués. Chaque valeur d'origine est sauvegardée. Un redémarrage sera nécessaire."),
            danger: false,
            then: Box::new(Act::Profile(self.profile)),
        })
    }

    /// Capture d'un raccourci: première touche non modificatrice + modificateurs tenus.
    fn capture_hotkey(&mut self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            if let Event::Key { key, pressed: true, modifiers, .. } = e {
                let Some(slot) = self.capturing.take() else { return };
                if key == Key::Escape {
                    return;
                }
                let mut s = String::new();
                if modifiers.ctrl {
                    s += "Ctrl+";
                }
                if modifiers.alt {
                    s += "Alt+";
                }
                if modifiers.shift {
                    s += "Shift+";
                }
                s += key.name();
                let taken = (0..3).filter(|o| *o != slot).any(|o| *self.ocfg.hotkey_slot(o) == s);
                if !overlay::hotkey_valid(&s) {
                    self.hotkey_error = Some(format!("« {s} » n'est pas utilisable comme raccourci global."));
                } else if taken {
                    self.hotkey_error = Some(format!("« {s} » est déjà utilisé par un autre raccourci."));
                } else {
                    *self.ocfg.hotkey_slot(slot) = s;
                    self.hotkey_error = None;
                }
                return;
            }
        }
    }
}

/// Processus qu'on ne propose jamais de fermer (Windows planterait ou se déconnecterait).
fn critical_process(name: &str, pid: u32) -> bool {
    const SYS: &[&str] = &[
        "system", "registry", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "svchost.exe",
        "dwm.exe", "fontdrvhost.exe", "memory compression", "secure system", "lsaiso.exe", "msmpeng.exe", "optirust-gui.exe",
    ];
    pid <= 4 || SYS.contains(&name.to_lowercase().as_str())
}

/// Découpe `rect` (en points) dans la capture et l'enregistre en PNG.
fn save_region(img: &egui::ColorImage, rect: Rect, ppp: f32) -> io::Result<PathBuf> {
    let [iw, ih] = img.resolution();
    let px = |v: f32, max: usize| ((v * ppp).max(0.0) as usize).min(max);
    let (x0, y0) = (px(rect.min.x, iw), px(rect.min.y, ih));
    let (x1, y1) = (px(rect.max.x, iw).max(x0), px(rect.max.y, ih).max(y0));
    if x1 == x0 || y1 == y0 {
        return Err(io::Error::other("comparatif hors de l'écran"));
    }
    let part = img.region_by_pixels([x0, y0], [x1 - x0, y1 - y0]);
    let rgba: Vec<u8> = part.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    std::fs::create_dir_all(session::dir())?;
    let path = session::dir().join(format!("comparatif_{}.png", now_utc().replace([':', ' '], "-")));
    session::save_png(&path, &rgba, (x1 - x0) as u32, (y1 - y0) as u32)?;
    Ok(path)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let ctx = ui.ctx().clone();
        let p = pal();
        let mut act: Option<Act> = None;
        if THEME.load(Ordering::Relaxed) == 0
            && let Some(t) = ctx.system_theme()
            && (t == egui::Theme::Dark) != DARK.load(Ordering::Relaxed)
        {
            self.set_dark(t == egui::Theme::Dark);
        }
        paint_background(ui);

        if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| p.extension().is_some_and(|e| e == "json"))) {
            act = Some(Act::Import(path));
        }
        if self.capturing.is_some() {
            self.capture_hotkey(&ctx);
        } else if self.confirm.is_none() {
            // Raccourcis: Ctrl+1..8 pour les pages, Ctrl+F pour rechercher.
            let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9, Key::Num0];
            if let Some(n) = ctx.input(|i| if i.modifiers.command { keys.iter().position(|k| i.key_pressed(*k)) } else { None }) {
                self.page = PAGES[n].0;
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
                self.page = Page::Tweaks;
                ctx.memory_mut(|m| m.request_focus(Id::unique("search")));
            }
        }
        // Enregistre les réglages de l'overlay peu après la dernière modification.
        if self.ocfg != self.ocfg_saved {
            let since = *self.ocfg_dirty_since.get_or_insert_with(Instant::now);
            if since.elapsed() > Duration::from_millis(300) {
                self.save_overlay_cfg();
            } else {
                ctx.request_repaint_after(Duration::from_millis(320));
            }
        }

        if self.page != Page::Monitor && self.mon.is_some() {
            (self.mon, self.mon_hist) = (None, vec![]); // arrête la mesure hors de la page Moniteur
        }
        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(244.0)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin { left: 10, right: 0, top: 10, bottom: 10 }))
            .show(ui, |ui| {
                glass_card(ui, 22.0, 12, |ui| {
                    ui.set_min_height(ui.available_height());
                    ui.horizontal(|ui| {
                        ui.add(egui::Image::new((self.logo.id(), vec2(32.0, 32.0))));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(bold("optirust", 17.0));
                            ui.label(muted("Optimiseur Windows"));
                        });
                    });
                    ui.add_space(10.0);
                    let nav_h = ui.available_height() - 30.0;
                    egui::ScrollArea::vertical().max_height(nav_h).show(ui, |ui| for (n, (pg, icon, label, _)) in PAGES.iter().enumerate() {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if let Some((_, g)) = GROUPS.iter().find(|g| g.0 == n) {
                            ui.add_space(8.0);
                            ui.label(RichText::new(capitalize(&g.to_lowercase())).size(11.5).strong().color(p.text2));
                        }
                        let selected = self.page == *pg;
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                        if selected {
                            ui.painter().rect_filled(r, 11.0, p.accent);
                            ui.painter().add(glass::highlight(r, 11.0, 60));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 11.0, p.fill);
                        }
                        focus_ring(ui, &resp, r, 11.0);
                        let color = if selected { Color32::WHITE } else { p.text };
                        ui.painter().text(r.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, *icon, FontId::proportional(15.0), if selected { color } else { p.text2 });
                        let font = if selected { FontId::new(13.5, FontFamily::Name("bold".into())) } else { FontId::proportional(13.5) };
                        ui.painter().text(r.left_center() + vec2(42.0, 0.0), Align2::LEFT_CENTER, *label, font, color);
                        if *pg == Page::Overlay && self.overlay_on {
                            ui.painter().circle_filled(r.right_center() - vec2(16.0, 0.0), 4.0, p.green);
                        }
                        if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!("Ctrl+{}", (n + 1) % 10)).clicked() {
                            self.page = *pg;
                        }
                    });
                    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                        ui.label(muted(format!("v{}{}", env!("CARGO_PKG_VERSION"), if cfg!(windows) { "" } else { " · démo" })));
                    });
                });
            });

        egui::CentralPanel::default().frame(Frame::NONE.inner_margin(Margin { left: 16, right: 14, top: 10, bottom: 12 })).show(ui, |ui| {
            let (_, _, title, sub) = PAGES.iter().find(|x| x.0 == self.page).copied().unwrap_or(PAGES[0]);
            // Barre du haut en verre: titre, sous-titre, recherche.
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(bold(title, 28.0));
                    ui.label(RichText::new(sub).color(p.text2).size(13.0));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let te = egui::TextEdit::singleline(&mut self.search)
                        .id(Id::unique("search"))
                        .hint_text("🔍  Rechercher   Ctrl+F")
                        .desired_width(240.0)
                        .frame(Frame::new().fill(p.glass_hi).stroke(Stroke::new(1.0, p.rim)).corner_radius(18.0).inner_margin(Margin::symmetric(14, 9)));
                    if ui.add(te).changed() && !self.search.is_empty() {
                        self.page = Page::Tweaks;
                    }
                });
            });
            ui.add_space(14.0);
            // Optimisations a sa propre colonne de catégories.
            let tabs: Vec<String> = if self.page == Page::Tweaks { vec![] } else { page_tabs(self.page).iter().map(|t| t.to_string()).collect() };
            if !tabs.is_empty() {
                let cur = &mut self.sub[self.page as usize];
                *cur = (*cur).min(tabs.len() - 1);
                tabbar(ui, Id::unique(("tabs", self.page as usize)), cur, &tabs);
                ui.add_space(8.0);
            }
            egui::ScrollArea::vertical().id_salt((self.page as usize, self.sub[self.page as usize])).auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(1100.0));
                // Fondu et léger glissement vers le haut à chaque changement de vue.
                let view = (self.page, self.sub[self.page as usize]);
                if self.shown.0 != view {
                    self.shown = (view, Instant::now());
                }
                let t = (self.shown.1.elapsed().as_secs_f32() / 0.25).min(1.0);
                if t < 1.0 {
                    ui.ctx().request_repaint();
                }
                let t = 1.0 - (1.0 - t).powi(3);
                ui.set_opacity(t);
                ui.add_space(4.0 + 16.0 * (1.0 - t));
                ui.add_enabled_ui(self.busy.is_none(), |ui| match self.page {
                    Page::Home => self.page_home(ui, &mut act),
                    Page::Tweaks => self.page_tweaks(ui, &mut act),
                    Page::Games => self.page_games(ui, &mut act),
                    Page::Overlay => self.page_overlay(ui, &mut act),
                    Page::Network => self.page_network(ui, &mut act),
                    Page::Clean => self.page_clean(ui, &mut act),
                    Page::Backups => self.page_backups(ui, &mut act),
                    Page::Log => self.page_log(ui),
                    Page::Sessions => self.page_sessions(ui, &mut act),
                    Page::Updates => self.page_updates(ui, &mut act),
                    Page::Apps => self.page_apps(ui, &mut act),
                    Page::Disk => self.page_disk(ui, &mut act),
                    Page::Tools => self.page_tools(ui, &mut act),
                    Page::Monitor => self.page_monitor(ui, &mut act),
                    Page::Settings => self.page_settings(ui, &mut act),
                });
                ui.add_space(70.0);
            });
        });

        // Notification flottante (capsule de verre en bas).
        let msg = match (&self.busy, &self.toast) {
            (Some(b), _) => Some((format!("{b}…"), true)),
            (None, Some((t, at))) if at.elapsed() < Duration::from_secs(7) => Some((t.clone(), false)),
            _ => None,
        };
        if let Some((text, spinning)) = msg {
            let warn = ["échec", "impossible", "Erreur", "sans droits", "non enregistrés"].iter().any(|w| text.contains(w));
            let screen = ctx.content_rect();
            egui::Area::new(Id::unique("toast")).anchor(Align2::CENTER_BOTTOM, vec2(125.0, -22.0)).order(egui::Order::Foreground).show(&ctx, |ui| {
                let galley = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(14.0), p.text);
                let w = (galley.size().x + 70.0).min(screen.width() - 300.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 44.0), Sense::click());
                ui.painter().rect_filled(rect.translate(vec2(0.0, 8.0)).shrink(6.0), 22.0, Color32::from_black_alpha(p.shadow + 20));
                paint_glass(ui, rect, 22.0, p.glass_hi, p.hl);
                let icon_pos = rect.left_center() + vec2(24.0, 0.0);
                if spinning {
                    let t = ui.input(|i| i.time) as f32 * 6.0;
                    ui.painter().circle_stroke(icon_pos, 7.0, Stroke::new(2.0, p.track));
                    ui.painter().circle_filled(pos2(icon_pos.x + 7.0 * t.cos(), icon_pos.y + 7.0 * t.sin()), 2.5, p.accent);
                    ui.ctx().request_repaint();
                } else {
                    let (ic, c) = if warn { ("⚠", p.orange) } else { ("✔", p.green) };
                    ui.painter().text(icon_pos, Align2::CENTER_CENTER, ic, FontId::proportional(16.0), c);
                }
                let pos = rect.left_center() + vec2(44.0, -galley.size().y / 2.0);
                ui.painter().with_clip_rect(rect.shrink(4.0)).galley(pos, galley, p.text);
                if resp.clicked() {
                    self.toast = None;
                }
            });
            if !spinning {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }

        if self.onboard.is_some() && self.confirm.is_none() {
            self.onboarding(&ctx, &mut act);
        }
        // Recharge les réglages de l'overlay qu'il a lui-même modifiés (placement à la souris).
        if self.ocfg_checked.elapsed() > Duration::from_secs(1) {
            self.ocfg_checked = Instant::now();
            if self.ocfg == self.ocfg_saved {
                let disk = overlay::load();
                if disk != self.ocfg_saved {
                    self.ocfg = disk.clone();
                    self.ocfg_saved = disk;
                }
            }
        }

        if let Some(c) = &self.confirm {
            let mut answer = None;
            let modal = egui::Modal::new(Id::unique("confirm")).backdrop_color(Color32::from_black_alpha(90)).frame(Frame::new().fill(pal().bg).corner_radius(26.0)).show(&ctx, |ui| {
                glass_card(ui, 26.0, 24, |ui| {
                    ui.set_width(400.0);
                    ui.label(bold(&c.title, 18.0));
                    ui.add_space(4.0);
                    ui.label(RichText::new(&c.body).size(13.5).color(p.text2));
                    ui.add_space(16.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Continuer", if c.danger { Kind::Danger } else { Kind::Primary }).clicked() {
                            answer = Some(true);
                        }
                        if pill(ui, "Annuler", Kind::Glass).clicked() {
                            answer = Some(false);
                        }
                    });
                });
            });
            if modal.should_close() && answer.is_none() {
                answer = Some(false);
            }
            if let Some(yes) = answer {
                let c = self.confirm.take().unwrap();
                if yes {
                    act = Some(*c.then);
                }
            }
        }

        if let Some(a) = act {
            self.run(a);
        }
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // le fond est peint par paint_background (translucide si flou natif)
    }

    fn on_exit(&mut self) {
        self.save_overlay_cfg();
    }
}

/// Enregistre en PNG la zone `rect` (pixels) d'une capture de la fenêtre.
fn save_png(img: &egui::ColorImage, rect: egui::Rect, path: &std::path::Path) -> Result<(), String> {
    let [w, h] = img.resolution();
    let (x0, y0) = (rect.left().max(0.0) as usize, rect.top().max(0.0) as usize);
    let (x1, y1) = ((rect.right() as usize).min(w), (rect.bottom() as usize).min(h));
    if x1 <= x0 || y1 <= y0 {
        return Err("zone vide".into());
    }
    let mut data = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        for c in &img.pixels()[y * w + x0..y * w + x1] {
            data.extend_from_slice(&c.to_srgba_unmultiplied());
        }
    }
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(path));
    let file = std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?);
    let mut enc = png::Encoder::new(file, (x1 - x0) as u32, (y1 - y0) as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().and_then(|mut w| w.write_image_data(&data)).map_err(|e| e.to_string())
}

/// Taille lisible: Go, Mo, Ko ou octets.
fn human(b: u64) -> String {
    match b {
        b if b >= 1 << 40 => format!("{:.2} To", b as f64 / (1u64 << 40) as f64),
        b if b >= 1 << 30 => format!("{:.1} Go", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.0} Mo", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{:.0} Ko", b as f64 / 1024.0),
        b => format!("{b} o"),
    }
}

const PIE: [Color32; 9] = [
    Color32::from_rgb(10, 132, 255),
    Color32::from_rgb(255, 55, 95),
    Color32::from_rgb(175, 82, 222),
    Color32::from_rgb(255, 159, 10),
    Color32::from_rgb(48, 209, 88),
    Color32::from_rgb(90, 200, 250),
    Color32::from_rgb(255, 214, 10),
    Color32::from_rgb(100, 210, 255),
    Color32::from_rgb(142, 142, 147),
];


/// Ouvre un dossier, ou l'Explorateur sur un fichier sélectionné.
fn open_path(p: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer");
        if std::path::Path::new(p).is_file() { c.raw_arg(format!("/select,\"{p}\"")) } else { c.raw_arg(format!("\"{p}\"")) };
        let _ = c.spawn();
    }
    #[cfg(not(windows))]
    open_url(p);
}

/// Liste des outils d'un groupe (voir TOOLS), avec confirmation si demandée.
fn tool_list(ui: &mut Ui, act: &mut Option<Act>, group: u8) {
    card(ui, |ui| {
        for (n, (i, (title, sub, _, confirm, _))) in TOOLS.iter().enumerate().filter(|(_, t)| t.4 == group).enumerate() {
            if n > 0 {
                separator(ui);
            }
            row(
                ui,
                title,
                |ui| {
                    ui.label(muted(*sub));
                },
                |ui| {
                    if pill(ui, "Lancer", Kind::Glass).clicked() {
                        *act = Some(if *confirm {
                            Act::Confirm(Confirm { title: format!("{title} ?"), body: (*sub).into(), danger: false, then: Box::new(Act::Tool(i)) })
                        } else {
                            Act::Tool(i)
                        });
                    }
                },
            );
        }
    });
    ui.label(muted("Le détail de chaque outil est écrit dans le Journal."));
}

fn open_panel(cmd: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", cmd]).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

fn open_url(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

fn crash_report(what: &str) {
    let text = format!("optirust {} — plantage le {}\n\n{what}\n\n{}", env!("CARGO_PKG_VERSION"), now_utc(), std::backtrace::Backtrace::force_capture());
    write_beside_exe("crash.txt", &text);
}

fn main() -> eframe::Result {
    std::panic::set_hook(Box::new(|info| crash_report(&info.to_string())));
    if std::env::args().any(|a| a == "--clean") {
        // Lancé par la tâche planifiée hebdomadaire: nettoyage normal, sans fenêtre.
        let mut log = Vec::new();
        let freed = sys::clean(&sys::clean_dirs(|k| std::env::var(k).ok(), false), false, &mut log);
        let _ = writeln!(log, "Libéré: {:.1} Mo", freed as f64 / 1e6);
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::write(data_dir().join("nettoyage.txt"), log);
        return Ok(());
    }
    let r = if std::env::args().any(|a| a == "--overlay") { optirust::overlay_app::run() } else { gui() };
    if let Err(e) = &r {
        crash_report(&format!("Démarrage impossible: {e}"));
    }
    r
}

fn gui() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([1040.0, 640.0])
            .with_title("optirust")
            .with_icon({
                let (rgba, width, height) = optirust::logo_rgba(false);
                std::sync::Arc::new(egui::IconData { rgba, width, height })
            })
            .with_transparent(cfg!(windows)), // pour le flou natif de Windows 11
        ..Default::default()
    };
    eframe::run_native("optirust", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(test)]
mod winget_tests {
    #[test]
    fn winget_id_rejects_shell() {
        assert!(optirust::extra::winget_id_ok("Notepad++.Notepad++") && optirust::extra::winget_id_ok("9NKSQGP7F2NH"));
        for bad in ["", "a b", "a&calc", "x|y", "a\"b", "a;b"] {
            assert!(!optirust::extra::winget_id_ok(bad), "{bad}");
        }
        assert!(super::WINGET.iter().all(|w| optirust::extra::winget_id_ok(w.2)));
    }
}
