// Catalogue des réglages. risk: 0 = préférence (jamais dans un profil), 1 = sûr, 2 = avancé (effet de bord possible), 3 = risqué (sécurité ou matériel).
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
        "PREF" => "Préférences Windows",
        "FEAT" => "Fonctions Windows",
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
const EDGE: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Edge";
const ADV: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const THEME: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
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

/// Type de démarrage d'un service choisi dans la page Applications > Services (annulable comme un réglage).
pub fn service(name: &str, start: u32) -> Tweak {
    let mode = ["démarrage", "système", "automatique", "manuel", "désactivé"].get(start as usize).copied().unwrap_or("?");
    t(&format!("SRV-{name}"), &format!("Service {name}: {mode}"), 2, vec![svc(name, start)])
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
        t("PWR-04", "Réseau coupé pendant la veille moderne (S0), moins de réveils et de batterie perdue", 1, vec![
            r(r"HKCU\Software\Policies\Microsoft\Power\PowerSettings\f15576e8-98b7-4186-b944-eafa664402d9", "ACSettingIndex", d(0)),
        ]),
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
        t("STO-03", "Stockage réservé de Windows libéré (environ 7 Go)", 1, vec![]).cmd(
            "DISM /Online /Set-ReservedStorageState /State:Disabled",
            "DISM /Online /Set-ReservedStorageState /State:Enabled",
        ),
        t("STO-04", "Assistant de stockage désactivé (ne vide plus la corbeille ni les téléchargements tout seul)", 2, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy", "01", d(0)),
        ]),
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
        // shortcut: IPv6 garde la valeur 32 (préférer IPv4) seulement; Teredo passe par netsh pour ne pas toucher la même valeur.
        t("NET-05", "IPv4 préféré à IPv6 (IPv6 reste actif)", 2, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters", "DisabledComponents", d(32)),
        ]),
        t("NET-06", "Tunnel Teredo désactivé (peut gêner le chat vocal Xbox)", 2, vec![])
            .cmd("netsh interface teredo set state disabled", "netsh interface teredo set state default"),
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
        t("UI-09", "« Fin de tâche » au clic droit sur la barre des tâches", 1, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings", "TaskbarEndTask", d(1)),
        ])
        .min_build(22631),
        t("UI-10", "Centre de notifications et notifications désactivés", 2, vec![
            r(r"HKCU\Software\Policies\Microsoft\Windows\Explorer", "DisableNotificationCenter", d(1)),
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\PushNotifications", "ToastEnabled", d(0)),
        ]),
        t("UI-11", "Explorateur: Accueil et Galerie masqués, ouvre sur Ce PC", 1, vec![
            r(r"HKCU\Software\Classes\CLSID\{f874310e-b6b7-47dc-bc84-b9e6b38f5903}", "System.IsPinnedToNameSpaceTree", d(0)),
            r(r"HKCU\Software\Classes\CLSID\{e88865ea-0e1c-4e20-9aa6-edcd0212c87c}", "System.IsPinnedToNameSpaceTree", d(0)),
            r(ADV, "LaunchTo", d(1)),
        ])
        .min_build(22000),
        t("UI-12", "Explorateur: plus de détection du type de dossier (ouverture plus rapide)", 1, vec![
            r(r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\Bags\AllFolders\Shell", "FolderType", s("NotSpecified")),
        ]),
        t("UI-13", "Menu clic droit complet de Windows 10 (après redémarrage de l'Explorateur)", 1, vec![])
            .cmd(
                r#"reg add "HKCU\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32" /ve /f"#,
                r#"reg delete "HKCU\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}" /f"#,
            )
            .min_build(22000),
        t("UI-14", "Résultats « recommandés » du Microsoft Store dans la recherche désactivés", 1, vec![]).cmd(
            r#"icacls "%LOCALAPPDATA%\Packages\Microsoft.WindowsStore_8wekyb3d8bbwe\LocalState\store.db" /deny *S-1-1-0:F"#,
            r#"icacls "%LOCALAPPDATA%\Packages\Microsoft.WindowsStore_8wekyb3d8bbwe\LocalState\store.db" /remove:d *S-1-1-0"#,
        ),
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
        t("TEL-07", "Localisation désactivée (applis et Windows)", 2, vec![
            r(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location", "Value", s("Deny")),
            r(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Sensor\Overrides\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}", "SensorPermissionState", d(0)),
            r(r"HKLM\SYSTEM\Maps", "AutoUpdateEnabled", d(0)),
        ]),
        t("TEL-08", "Applis « suggérées » installées d'office et métadonnées d'appareils en ligne désactivées", 1, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableWindowsConsumerFeatures", d(1)),
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Device Metadata", "PreventDeviceMetadataFromNetwork", d(1)),
        ]),
        t("TEL-09", "Edge allégé (pubs, achats, récompenses, collecte de données)", 1, [
            "PersonalizationReportingEnabled", "ShowRecommendationsEnabled", "UserFeedbackAllowed", "AlternateErrorPagesEnabled",
            "EdgeCollectionsEnabled", "EdgeShoppingAssistantEnabled", "MicrosoftEdgeInsiderPromotionEnabled", "ShowMicrosoftRewards",
            "WebWidgetAllowed", "DiagnosticData", "EdgeAssetDeliveryServiceEnabled", "WalletDonationEnabled",
            "DefaultBrowserSettingsCampaignEnabled",
        ]
        .iter()
        .map(|n| r(EDGE, n, d(0)))
        .chain([
            r(EDGE, "HideFirstRunExperience", d(1)),
            r(EDGE, "ConfigureDoNotTrack", d(1)),
            r(r"HKLM\SOFTWARE\Policies\Microsoft\EdgeUpdate", "CreateDesktopShortcutDefault", d(0)),
        ])
        .collect()),
        t("TEL-10", "Brave allégé (Rewards, Wallet, VPN, IA, News, Tor, statistiques)", 1, [
            ("BraveRewardsDisabled", 1), ("BraveWalletDisabled", 1), ("BraveVPNDisabled", 1), ("BraveAIChatEnabled", 0),
            ("BraveStatsPingEnabled", 0), ("BraveNewsDisabled", 1), ("BraveTalkDisabled", 1), ("TorDisabled", 1),
            ("BraveP3AEnabled", 0), ("UrlKeyedAnonymizedDataCollectionEnabled", 0), ("SafeBrowsingExtendedReportingEnabled", 0),
            ("MetricsReportingEnabled", 0),
        ]
        .iter()
        .map(|(n, v)| r(r"HKLM\SOFTWARE\Policies\BraveSoftware\Brave", n, d(*v)))
        .collect()),
        t("TEL-11", "Logiciels constructeur installés d'office avec les périphériques bloqués (Razer, etc.)", 2, vec![
            r(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Device Installer", "DisableCoInstallers", d(1)),
        ]),
        t("TEL-12", "IA de Windows: Recall et IA du Bloc-notes désactivés", 1, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis", d(1)),
            r(r"HKCU\Software\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis", d(1)),
            r(r"HKLM\SOFTWARE\Policies\WindowsNotepad", "DisableAIFeatures", d(1)),
        ]),
        t("TEL-14", "Assistant de téléchargement Logitech bloqué", 2, vec![]).cmd(
            r#"(if not exist "%ProgramFiles%\LogiDownloadAssistant" mkdir "%ProgramFiles%\LogiDownloadAssistant") & icacls "%ProgramFiles%\LogiDownloadAssistant" /deny *S-1-1-0:(OI)(CI)W"#,
            r#"icacls "%ProgramFiles%\LogiDownloadAssistant" /remove:d *S-1-1-0"#,
        ),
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
        t("TEL-13", "Logiciels constructeur injectés par le BIOS (WPBT) bloqués", 2, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager", "DisableWpbtExecution", d(1)),
        ]),
        t("SEC-02", "Avertissement des fichiers Bureau à distance (.rdp) non signés désactivé (BAISSE LA SÉCURITÉ)", 3, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services\Client", "RedirectionWarningDialogVersion", d(1)),
            r(r"HKCU\Software\Microsoft\Terminal Server Client", "RdpLaunchConsentAccepted", d(1)),
        ]),
        // ---------- Préférences Windows (jamais incluses dans un profil) ----------
        t("PREF-01", "Mode sombre (Windows et applis)", 0, vec![
            r(THEME, "AppsUseLightTheme", d(0)),
            r(THEME, "SystemUsesLightTheme", d(0)),
        ]),
        t("PREF-02", "Extensions de fichiers visibles (après redémarrage de l'Explorateur)", 0, vec![r(ADV, "HideFileExt", d(0))]),
        t("PREF-03", "Fichiers cachés visibles (après redémarrage de l'Explorateur)", 0, vec![r(ADV, "Hidden", d(1))]),
        t("PREF-04", "Barre des tâches alignée à gauche", 0, vec![r(ADV, "TaskbarAl", d(0))]).min_build(22000),
        t("PREF-05", "Bouton Recherche masqué dans la barre des tâches", 0, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Search", "SearchboxTaskbarMode", d(0)),
        ]),
        t("PREF-06", "Bouton Vue des tâches masqué", 0, vec![r(ADV, "ShowTaskViewButton", d(0))]),
        t("PREF-07", "Section « Recommandé » du menu Démarrer masquée", 0, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer", "HideRecommendedSection", d(1)),
        ])
        .min_build(22000),
        t("PREF-08", "Pourcentage de batterie dans la barre des tâches", 0, vec![r(ADV, "IsBatteryPercentageEnabled", d(1))]).min_build(22000),
        t("PREF-09", "Verr. Num activé à l'ouverture de session", 0, vec![
            r(r"HKCU\Control Panel\Keyboard", "InitialKeyboardIndicators", s("2")),
        ]),
        t("PREF-10", "Ancrage des fenêtres (Snap) désactivé", 0, vec![r(DESK, "WindowArrangementActive", s("0"))]),
        t("PREF-11", "Barres de défilement toujours visibles", 0, vec![
            r(r"HKCU\Control Panel\Accessibility", "DynamicScrollbars", d(0)),
        ]),
        t("PREF-12", "Écran de connexion sans flou", 0, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "DisableAcrylicBackgroundOnLogon", d(1)),
        ]),
        t("PREF-13", "Écran de verrouillage désactivé (directement le mot de passe)", 0, vec![
            r(r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Personalization", "NoLockScreen", d(1)),
        ]),
        t("PREF-14", "Page d'accueil des Paramètres masquée", 0, vec![
            r(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer", "SettingsPageVisibility", s("hide:home")),
        ])
        .min_build(22000),
        t("PREF-15", "Écran bleu détaillé (code d'erreur et paramètres)", 0, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\CrashControl", "DisplayParameters", d(1)),
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\CrashControl", "DisableEmoticon", d(1)),
        ]),
        t("PREF-16", "Messages détaillés au démarrage et à l'arrêt", 0, vec![
            r(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", "VerboseStatus", d(1)),
        ]),
        t("PREF-17", "Chemins de plus de 260 caractères autorisés", 0, vec![r(FS, "LongPathsEnabled", d(1))]),
        // ---------- Fonctions Windows (jamais incluses dans un profil, redémarrage souvent requis) ----------
        t("FEAT-01", ".NET Framework 3.5 et 4 (anciens jeux et logiciels)", 0, vec![]).cmd(
            "DISM /Online /Enable-Feature /FeatureName:NetFx3 /FeatureName:NetFx4-AdvSrvs /All /NoRestart",
            "DISM /Online /Disable-Feature /FeatureName:NetFx3 /FeatureName:NetFx4-AdvSrvs /NoRestart",
        ),
        t("FEAT-02", "Hyper-V (machines virtuelles; peut gêner certains anti-triche)", 0, vec![]).cmd(
            "DISM /Online /Enable-Feature /FeatureName:Microsoft-Hyper-V-All /All /NoRestart",
            "DISM /Online /Disable-Feature /FeatureName:Microsoft-Hyper-V-All /NoRestart",
        ),
        t("FEAT-03", "Sous-système Windows pour Linux (WSL)", 0, vec![]).cmd(
            "DISM /Online /Enable-Feature /FeatureName:VirtualMachinePlatform /FeatureName:Microsoft-Windows-Subsystem-Linux /All /NoRestart",
            "DISM /Online /Disable-Feature /FeatureName:VirtualMachinePlatform /FeatureName:Microsoft-Windows-Subsystem-Linux /NoRestart",
        ),
        t("FEAT-04", "Bac à sable Windows (Windows Pro uniquement)", 0, vec![]).cmd(
            "DISM /Online /Enable-Feature /FeatureName:Containers-DisposableClientVM /All /NoRestart",
            "DISM /Online /Disable-Feature /FeatureName:Containers-DisposableClientVM /NoRestart",
        ),
        t("FEAT-05", "Client NFS (partages réseau Linux/NAS)", 0, vec![]).cmd(
            "DISM /Online /Enable-Feature /FeatureName:ServicesForNFS-ClientOnly /FeatureName:ClientForNFS-Infrastructure /FeatureName:NFS-Administration /All /NoRestart",
            "DISM /Online /Disable-Feature /FeatureName:ServicesForNFS-ClientOnly /FeatureName:ClientForNFS-Infrastructure /FeatureName:NFS-Administration /NoRestart",
        ),
        t("FEAT-06", "Composants anciens: Lecteur Windows Media, DirectPlay (vieux jeux)", 0, vec![]).cmd(
            "DISM /Online /Enable-Feature /FeatureName:WindowsMediaPlayer /FeatureName:MediaPlayback /FeatureName:DirectPlay /FeatureName:LegacyComponents /All /NoRestart",
            "DISM /Online /Disable-Feature /FeatureName:WindowsMediaPlayer /FeatureName:MediaPlayback /FeatureName:DirectPlay /FeatureName:LegacyComponents /NoRestart",
        ),
        t("FEAT-07", "Serveur OpenSSH installé (non démarré)", 0, vec![]).cmd(
            "powershell -NoProfile -Command \"Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0\"",
            "powershell -NoProfile -Command \"Remove-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0\"",
        ),
        t("FEAT-08", "Menu de récupération F8 au démarrage", 0, vec![])
            .cmd("bcdedit /set {current} bootmenupolicy legacy", "bcdedit /set {current} bootmenupolicy standard"),
        t("FEAT-09", "Sauvegarde automatique du registre (dossier RegBack, 2 copies)", 0, vec![
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Configuration Manager", "EnablePeriodicBackup", d(1)),
            r(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Configuration Manager", "BackupCount", d(2)),
        ]),
        t("PREF-18", "Nouvel Outlook désactivé (garde Outlook classique)", 0, vec![
            r(r"HKCU\Software\Microsoft\Office\16.0\Outlook\Preferences", "UseNewOutlook", d(0)),
            r(r"HKCU\Software\Microsoft\Office\16.0\Outlook\Options\General", "HideNewOutlookToggle", d(1)),
            r(r"HKCU\Software\Policies\Microsoft\Office\16.0\Outlook\Options\General", "DoNewOutlookAutoMigration", d(0)),
            r(r"HKCU\Software\Policies\Microsoft\Office\16.0\Outlook\Preferences", "NewOutlookMigrationUserSetting", d(0)),
        ]),
    ]
}
