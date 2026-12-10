// Catalogue des réglages. risk: 1 = sûr, 2 = avancé (effet de bord possible), 3 = risqué (sécurité ou matériel).
// Une clé terminée par `\*` s'applique à chaque sous-clé directe (ex: chaque interface réseau).
// Volontairement absents (mythes ou dangereux): désactiver Defender / Windows Update / UAC,
// LargeSystemCache, IRQ priority, TcpWindowSize, NonBestEffortLimit, bcdedit useplatformclock.
use crate::Val;

pub struct Tweak {
    pub id: String,
    pub name: String,
    pub risk: u8,
    pub sets: Vec<(String, String, Val)>, // (clé, valeur, donnée)
    pub cmds: Vec<(String, String)>,      // (commande, commande d'annulation)
    pub min_build: u32,                   // build Windows minimum (0 = tous)
}

/// Nom de catégorie affiché, d'après le préfixe de l'ID.
pub fn category(id: &str) -> &'static str {
    match id.split('-').next().unwrap_or("") {
        "GAME" => "Jeu",
        "CPU" => "Processeur",
        "PWR" => "Alimentation",
        "TMR" => "Timers",
        "GPU" => "Carte graphique",
        "MSI" => "Interruptions",
        "MEM" => "Mémoire",
        "STO" => "Stockage",
        "NET" => "Réseau",
        "INP" => "Souris et clavier",
        "UI" => "Interface",
        "TEL" => "Confidentialité",
        "SVC" => "Services",
        "SEC" => "Sécurité",
        _ => "Autres",
    }
}

impl Tweak {
    fn min_build(mut self, build: u32) -> Self {
        self.min_build = build;
        self
    }

    fn cmd(mut self, run: &str, undo: &str) -> Self {
        self.cmds.push((run.into(), undo.into()));
        self
    }
}

const MM: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
const GAMES: &str =
    r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games";
const TCP_IF: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\*";
const NETBT_IF: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\NetBT\Parameters\Interfaces\*";
const MEM: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
const GFX: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
const GCS: &str = r"HKCU\System\GameConfigStore";
const DESK: &str = r"HKCU\Control Panel\Desktop";
const CDM: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const FS: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem";
const PLAN_HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const PLAN_BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const ACTIVE_PLAN_VAR: &str = "{plan_actif}";
pub const ACTIVE_PLAN_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes";

/// Profils: (nom, niveau max, ID exclus, description).
pub const PROFILES: &[(&str, u8, &[&str], &str)] = &[
    ("equilibre", 1, &[], "réglages sûrs uniquement"),
    (
        "competitif",
        2,
        &[],
        "latence minimale, réglages avancés inclus",
    ),
    // OBS: la priorité forte au premier plan affame l'encodeur, HAGS a des soucis connus avec l'encodage.
    (
        "streaming",
        2,
        &["CPU-01", "GPU-01"],
        "comme competitif, mais préserve OBS / l'encodage",
    ),
];
const USB_SUSPEND: &str =
    "2a737441-1930-4402-8d77-b2bebba308a3 48e6b7a6-50f5-4782-a5d4-53bb8f07e226";

fn d(n: u32) -> Val {
    Val::Dword(n)
}
fn s(v: &str) -> Val {
    Val::Sz(v.into())
}
fn r(key: &str, name: &str, v: Val) -> (String, String, Val) {
    (key.into(), name.into(), v)
}
/// Type de démarrage d'un service: 3 = manuel, 4 = désactivé.
fn svc(name: &str, start: u32) -> (String, String, Val) {
    r(
        &format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{name}"),
        "Start",
        d(start),
    )
}
fn t(id: &str, name: &str, risk: u8, sets: Vec<(String, String, Val)>) -> Tweak {
    Tweak {
        id: id.into(),
        name: name.into(),
        risk,
        sets,
        cmds: vec![],
        min_build: 0,
    }
}
fn task_off(id: &str, name: &str, tasks: &[&str]) -> Tweak {
    tasks.iter().fold(t(id, name, 1, vec![]), |tw, task| {
        tw.cmd(
            &format!(r#"schtasks /Change /TN "{task}" /Disable"#),
            &format!(r#"schtasks /Change /TN "{task}" /Enable"#),
        )
    })
}

/// Réglages pour un jeu précis: priorité CPU/IO haute + GPU haute performance.
pub fn game(exe_path: &str) -> Tweak {
    let exe = exe_path.rsplit(['\\', '/']).next().unwrap_or(exe_path);
    let ifeo = format!(
        r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions"
    );
    t(
        &format!("JEU-{exe}"),
        &format!("Priorité haute + GPU performance pour {exe}"),
        1,
        vec![
            r(&ifeo, "CpuPriorityClass", d(3)),
            r(&ifeo, "IoPriority", d(3)),
            r(
                r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences",
                exe_path,
                s("GpuPreference=2;"),
            ),
        ],
    )
}

/// Mode MSI (Message Signaled Interrupts) pour les cartes graphiques et réseau détectées.
pub fn msi(devices: &[String]) -> Tweak {
    let key = |dev: &String| format!(r"{dev}\Device Parameters\Interrupt Management\MessageSignaledInterruptProperties");
    let sets = devices.iter().map(|dev| r(&key(dev), "MSISupported", d(1))).collect();
    t("MSI-01", "Mode MSI pour carte graphique et réseau (rare risque de non-démarrage)", 3, sets)
}

// shortcut: l'annulation remet le DNS automatique (DHCP), pas un éventuel DNS fixe d'avant.
/// DNS des cartes réseau physiques actives.
pub fn dns(primary: &str, secondary: &str) -> Tweak {
    let ps = "powershell -NoProfile -Command \"Get-NetAdapter -Physical | Where-Object Status -eq 'Up' | Set-DnsClientServerAddress";
    t("DNS-01", &format!("DNS {primary} / {secondary}"), 1, vec![])
        .cmd(&format!("{ps} -ServerAddresses '{primary}','{secondary}'\""), &format!("{ps} -ResetServerAddresses\""))
}

pub fn all() -> Vec<Tweak> {
    vec![
        // ---------- Jeu ----------
        t("GAME-01", "Mode Jeu Windows activé", 1, vec![r(r"HKCU\Software\Microsoft\GameBar", "AutoGameModeEnabled", d(1))]),
        t("GAME-02", "Game DVR / capture en arrière-plan désactivés", 1, vec![
            r(GCS, "GameDVR_Enabled", d(0)),
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", d(0)),
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR", "AllowGameDVR", d(0)),
        ]),
        t("GAME-03", "Optimisations pour jeux fenêtrés (flip model, moins de latence)", 1, vec![
            r(r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences", "DirectXUserGlobalSettings", s("SwapEffectUpgradeEnable=1;")),
        ])
        .min_build(22000),
        t("GAME-04", "Optimisations plein écran désactivées (vrai plein écran exclusif)", 2, vec![
            r(GCS, "GameDVR_FSEBehaviorMode", d(2)),
            r(GCS, "GameDVR_FSEBehavior", d(2)),
            r(GCS, "GameDVR_HonorUserFSEBehaviorMode", d(1)),
            r(GCS, "GameDVR_DXGIHonorFSEWindowsCompatible", d(1)),
        ]),
        // ---------- CPU / planificateur ----------
        t("CPU-01", "Priorité au premier plan (Win32PrioritySeparation=0x26)", 1, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl", "Win32PrioritySeparation", d(0x26)),
        ]),
        t("CPU-02", "Planificateur multimédia orienté jeux", 1, vec![
            r(MM, "SystemResponsiveness", d(10)),
            r(MM, "NetworkThrottlingIndex", d(0xFFFF_FFFF)),
        ]),
        t("CPU-03", "Priorité GPU/CPU de la tâche « Games »", 1, vec![
            r(GAMES, "GPU Priority", d(8)),
            r(GAMES, "Priority", d(6)),
            r(GAMES, "Scheduling Category", s("High")),
            r(GAMES, "SFIO Priority", s("High")),
        ]),
        t("CPU-04", "Power Throttling désactivé", 2, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling", "PowerThrottlingOff", d(1)),
        ]),
        t("CPU-05", "Atténuations Spectre/Meltdown désactivées (BAISSE LA SÉCURITÉ)", 3, vec![
            r(MEM, "FeatureSettingsOverride", d(3)),
            r(MEM, "FeatureSettingsOverrideMask", d(3)),
        ]),
        // ---------- Alimentation ----------
        // {plan_actif} est remplacé au moment d'appliquer par le plan en cours: restore le remet.
        t("PWR-01", "Plan d'alimentation Performances élevées", 1, vec![])
            .cmd(&format!("powercfg /setactive {PLAN_HIGH}"), &format!("powercfg /setactive {ACTIVE_PLAN_VAR}")),
        t("PWR-02", "Mise en veille sélective USB désactivée (moins de micro-coupures)", 2, vec![]).cmd(
            &format!("powercfg /setacvalueindex scheme_current {USB_SUSPEND} 0 && powercfg /setactive scheme_current"),
            &format!("powercfg /setacvalueindex scheme_current {USB_SUSPEND} 1 && powercfg /setactive scheme_current"),
        ),
        t("PWR-03", "Démarrage rapide et hibernation désactivés (démarrages propres, libère hiberfil.sys)", 2, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Power", "HiberbootEnabled", d(0)),
        ])
        .cmd("powercfg -h off", "powercfg -h on"),
        // ---------- Timers ----------
        t("TMR-01", "Résolution de timer globale (Win 11)", 2, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\kernel", "GlobalTimerResolutionRequests", d(1)),
        ])
        .min_build(22000),
        t("TMR-02", "Tick dynamique désactivé (bcdedit)", 3, vec![])
            .cmd("bcdedit /set disabledynamictick yes", "bcdedit /deletevalue disabledynamictick"),
        // ---------- GPU ----------
        t("GPU-01", "Planification GPU accélérée matériellement (HAGS)", 2, vec![r(GFX, "HwSchMode", d(2))]).min_build(19041),
        t("GPU-02", "Multiplane Overlay désactivé (corrige scintillement/saccades)", 2, vec![
            r(r"HKLM\SOFTWARE\Microsoft\Windows\Dwm", "OverlayTestMode", d(5)),
        ]),
        // ---------- Mémoire / disque ----------
        t("MEM-01", "Noyau gardé en RAM (DisablePagingExecutive)", 2, vec![r(MEM, "DisablePagingExecutive", d(1))]),
        t("MEM-02", "Compression mémoire désactivée (16 Go de RAM minimum)", 3, vec![]).cmd(
            "powershell -NoProfile -Command Disable-MMAgent -MemoryCompression",
            "powershell -NoProfile -Command Enable-MMAgent -MemoryCompression",
        ),
        t("STO-01", "NTFS: plus de mise à jour de la date du dernier accès", 1, vec![r(FS, "NtfsDisableLastAccessUpdate", d(0x8000_0001))]),
        t("STO-02", "NTFS: plus de noms courts 8.3", 2, vec![r(FS, "NtfsDisable8dot3NameCreation", d(1))]),
        // ---------- Réseau ----------
        t("NET-01", "Algorithme de Nagle désactivé (toutes interfaces)", 2, vec![
            r(TCP_IF, "TCPNoDelay", d(1)),
            r(TCP_IF, "TcpAckFrequency", d(1)),
            r(TCP_IF, "TcpDelAckTicks", d(0)),
        ]),
        t("NET-02", "Partage P2P des mises à jour Windows désactivé", 1, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", d(0)),
        ]),
        t("NET-03", "NetBIOS et LLMNR désactivés", 2, vec![
            r(NETBT_IF, "NetbiosOptions", d(2)),
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient", "EnableMulticast", d(0)),
        ]),
        // shortcut: l'annulation remet 1, la valeur par défaut de la plupart des pilotes.
        t("NET-04", "Carte réseau: économie d'énergie, EEE et modération d'interruptions coupées (coupe aussi le Wake-on-LAN)", 2, vec![])
            .cmd(
                "powershell -NoProfile -Command \"Get-NetAdapter -Physical | Disable-NetAdapterPowerManagement -NoRestart -ErrorAction SilentlyContinue\"",
                "powershell -NoProfile -Command \"Get-NetAdapter -Physical | Enable-NetAdapterPowerManagement -NoRestart -ErrorAction SilentlyContinue\"",
            )
            .cmd(
                "powershell -NoProfile -Command \"Get-NetAdapter -Physical | Set-NetAdapterAdvancedProperty -RegistryKeyword '*InterruptModeration','*EEE' -RegistryValue 0 -NoRestart -ErrorAction SilentlyContinue\"",
                "powershell -NoProfile -Command \"Get-NetAdapter -Physical | Set-NetAdapterAdvancedProperty -RegistryKeyword '*InterruptModeration','*EEE' -RegistryValue 1 -NoRestart -ErrorAction SilentlyContinue\"",
            ),
        // ---------- Entrées ----------
        t("INP-01", "Souris 1:1 (accélération désactivée)", 1, vec![
            r(r"HKCU\Control Panel\Mouse", "MouseSpeed", s("0")),
            r(r"HKCU\Control Panel\Mouse", "MouseThreshold1", s("0")),
            r(r"HKCU\Control Panel\Mouse", "MouseThreshold2", s("0")),
        ]),
        t("INP-02", "Files d'entrée souris/clavier réduites (=20)", 3, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Services\mouclass\Parameters", "MouseDataQueueSize", d(20)),
            r(r"HKLM\SYSTEM\CurrentControlSet\Services\kbdclass\Parameters", "KeyboardDataQueueSize", d(20)),
        ]),
        t("INP-03", "Répétition clavier la plus rapide", 1, vec![
            r(r"HKCU\Control Panel\Keyboard", "KeyboardDelay", s("0")),
            r(r"HKCU\Control Panel\Keyboard", "KeyboardSpeed", s("31")),
        ]),
        t("INP-04", "Raccourci Touches rémanentes (5x Maj) désactivé", 1, vec![
            r(r"HKCU\Control Panel\Accessibility\StickyKeys", "Flags", s("506")),
        ]),
        // ---------- Réactivité de l'interface ----------
        t("UI-01", "Menus instantanés", 1, vec![r(DESK, "MenuShowDelay", s("0"))]),
        t("UI-02", "Pas de délai au lancement des programmes de démarrage", 1, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "StartupDelayInMSec", d(0)),
        ]),
        t("UI-03", "Transparence désactivée", 1, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", d(0)),
        ]),
        t("UI-04", "Effets visuels: meilleures performances", 1, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects", "VisualFXSetting", d(2)),
        ]),
        t("UI-05", "Arrêt plus rapide (sans fermer de force les applis non enregistrées)", 2, vec![
            r(DESK, "WaitToKillAppTimeout", s("2000")),
            r(DESK, "HungAppTimeout", s("1000")),
            r(r"HKLM\SYSTEM\CurrentControlSet\Control", "WaitToKillServiceTimeout", s("2000")),
        ]),
        t("UI-06", "Applications en arrière-plan désactivées", 1, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications", "GlobalUserDisabled", d(1)),
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Search", "BackgroundAppGlobalToggle", d(0)),
        ]),
        t("UI-07", "Widgets, Copilot et démarrage anticipé d'Edge désactivés", 1, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests", d(0)),
            r(r"HKCU\Software\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot", d(1)),
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled", d(0)),
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled", d(0)),
        ]),
        t("UI-08", "Recherche Bing dans le menu Démarrer désactivée", 1, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Search", "BingSearchEnabled", d(0)),
            r(r"HKCU\Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", d(1)),
        ]),
        // ---------- Télémétrie / pubs ----------
        t("TEL-01", "Télémétrie au minimum", 1, vec![r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", d(0))]),
        t("TEL-02", "Identifiant publicitaire désactivé", 1, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", d(0)),
        ]),
        t("TEL-03", "Suggestions, pubs et applis installées en silence désactivées", 1, vec![
            r(CDM, "SilentInstalledAppsEnabled", d(0)),
            r(CDM, "SystemPaneSuggestionsEnabled", d(0)),
            r(CDM, "SoftLandingEnabled", d(0)),
            r(CDM, "SubscribedContent-338388Enabled", d(0)),
            r(CDM, "SubscribedContent-338389Enabled", d(0)),
            r(CDM, "SubscribedContent-353694Enabled", d(0)),
        ]),
        t("TEL-04", "Historique d'activité et expériences personnalisées désactivés", 1, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "PublishUserActivities", d(0)),
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "EnableActivityFeed", d(0)),
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", d(0)),
        ]),
        t("TEL-05", "Rapports d'erreurs et programme d'amélioration désactivés", 1, vec![
            r(r"HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting", "Disabled", d(1)),
            r(r"HKLM\SOFTWARE\Policies\Microsoft\SQMClient\Windows", "CEIPEnable", d(0)),
        ]),
        task_off("TEL-06", "Tâches planifiées de télémétrie désactivées", &[
            r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser",
            r"\Microsoft\Windows\Application Experience\ProgramDataUpdater",
            r"\Microsoft\Windows\Customer Experience Improvement Program\Consolidator",
            r"\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip",
            r"\Microsoft\Windows\DiskDiagnostic\Microsoft-Windows-DiskDiagnosticDataCollector",
        ]),
        // ---------- Services ----------
        t("SVC-01", "Services de télémétrie désactivés (DiagTrack, dmwappushservice)", 1, vec![
            svc("DiagTrack", 4),
            svc("dmwappushservice", 4),
        ]),
        t("SVC-02", "Services inutiles désactivés (Registre à distance, Fax, Cartes, Démo)", 1, vec![
            svc("RemoteRegistry", 4),
            svc("Fax", 4),
            svc("MapsBroker", 4),
            svc("RetailDemo", 4),
        ]),
        t("SVC-03", "SysMain (Superfetch) désactivé (utile seulement sur disque dur)", 2, vec![svc("SysMain", 4)]),
        t("SVC-04", "Indexation Windows Search désactivée (recherche de fichiers plus lente)", 2, vec![svc("WSearch", 4)]),
        // ---------- Sécurité (à vos risques) ----------
        t("SEC-01", "VBS / HVCI désactivés (BAISSE LA SÉCURITÉ)", 3, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard", "EnableVirtualizationBasedSecurity", d(0)),
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity", "Enabled", d(0)),
        ]),
    ]
}
