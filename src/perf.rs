//! Mesures en temps réel pour l'overlay: FPS du jeu au premier plan, CPU, GPU, mémoire, ping.
//!
//! FPS: compte les images présentées via les événements ETW de DXGI (DirectX 10/11/12), de
//! Direct3D 9 et du noyau graphique (DxgKrnl, qui voit aussi Vulkan et OpenGL), comme PresentMon,
//! sans injection dans le jeu (donc sans risque anti-triche).
//! Ping: vers le serveur avec lequel le jeu échange le plus de paquets (événements réseau du
//! noyau), sinon vers 1.1.1.1.
use std::{
    collections::{HashMap, VecDeque},
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub fps: Option<f32>,
    pub frametime_ms: Option<f32>,
    pub low1: Option<f32>,
    /// Temps d'image récents (ms), du plus ancien au plus récent, pour le graphique.
    pub frametimes: Vec<f32>,
    pub cpu: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub gpu: Option<f32>,
    pub vram_gb: Option<f64>,
    pub ping_ms: Option<f64>,
    /// Cible du ping: serveur du jeu détecté, sinon 1.1.1.1.
    pub ping_target: String,
    pub gpu_temp: Option<f32>,
    pub cpu_temp: Option<f32>,
    /// Températures récentes (GPU, sinon CPU), pour le graphique.
    pub temps: Vec<f32>,
    pub app: String,
    /// Temps d'image apparus depuis la mesure précédente (pour l'enregistrement de session).
    pub new_frames: Vec<f32>,
    /// Enregistrement de session en cours (pastille dans l'overlay).
    pub rec: bool,
}

impl Sample {
    /// Valeurs fictives animées, pour l'aperçu de l'overlay.
    pub fn demo(t: f64) -> Self {
        let fps = 144.0 + 18.0 * (t * 1.3).sin() as f32 + 6.0 * (t * 4.1).sin() as f32;
        let frametimes = (0..120)
            .map(|i| {
                let x = t * 8.0 + i as f64 * 0.37;
                1000.0 / 144.0 + 0.6 * x.sin() as f32 + if i % 47 == 0 { 4.0 } else { 0.0 }
            })
            .collect();
        Sample {
            fps: Some(fps),
            frametime_ms: Some(1000.0 / fps),
            low1: Some(fps * 0.71),
            frametimes,
            cpu: 34.0 + 8.0 * (t * 0.7).sin() as f32,
            ram_used_gb: 11.4,
            ram_total_gb: 32.0,
            gpu: Some(92.0 + 5.0 * (t * 0.9).sin() as f32),
            vram_gb: Some(7.2),
            ping_ms: Some(14.0 + 2.0 * (t * 0.5).sin()),
            ping_target: "155.133.248.34".into(),
            gpu_temp: Some(66.0 + 2.0 * (t * 0.3).sin() as f32),
            cpu_temp: Some(58.0 + 3.0 * (t * 0.4).sin() as f32),
            temps: (0..60).map(|i| 66.0 + 2.0 * ((t - (59 - i) as f64 * 0.5) * 0.3).sin() as f32).collect(),
            app: "cs2.exe".into(),
            new_frames: vec![],
            rec: false,
        }
    }
}

/// Horodatages des images présentées, par (processus, type d'événement).
type Presents = Arc<Mutex<HashMap<(u32, u16), VecDeque<f64>>>>;
/// Paquets envoyés par processus et adresse distante: (nombre récent, dernier envoi en ms).
type Conns = Arc<Mutex<HashMap<u32, HashMap<Ipv4Addr, (u32, f64)>>>>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Monitor {
    sys: Option<sysinfo::System>,
    presents: Presents,
    conns: Conns,
    ping: Arc<Mutex<(Option<f64>, String)>>,
    target: Arc<Mutex<Option<Ipv4Addr>>>,
    last_ms: f64,
    temps: Vec<f32>,
    #[cfg(windows)]
    gpu: Option<win::Gpu>,
    #[cfg(windows)]
    gpu_temp: Option<win::GpuTemp>,
    #[cfg(windows)]
    cpu_temp: (Arc<Mutex<Option<f32>>>, Option<std::process::Child>),
    #[cfg(windows)]
    _trace: Option<ferrisetw::trace::UserTrace>,
}

fn ping(ip: Ipv4Addr) -> Option<f64> {
    #[cfg(windows)]
    if let Some(ms) = win::icmp(ip) {
        return Some(ms);
    }
    crate::sys::dns_ping(&ip.to_string())
}

impl Monitor {
    pub fn new() -> Self {
        Self::named("optirust-fps")
    }

    /// Session ETW distincte par utilisateur du moniteur (overlay, page Moniteur): deux
    /// sessions du même nom s'arrêteraient l'une l'autre.
    pub fn named(session: &str) -> Self {
        let _ = session; // utilisé seulement sous Windows
        let presents: Presents = Arc::default();
        let conns: Conns = Arc::default();
        let ping_out: Arc<Mutex<(Option<f64>, String)>> = Arc::default();
        let target: Arc<Mutex<Option<Ipv4Addr>>> = Arc::default();
        let (p, t) = (ping_out.clone(), target.clone());
        std::thread::spawn(move || {
            let fallback = Ipv4Addr::new(1, 1, 1, 1);
            loop {
                // Beaucoup de serveurs de jeu ignorent le ping: on se rabat alors sur 1.1.1.1.
                let server = *lock(&t);
                let v = match server.and_then(|ip| ping(ip).map(|ms| (ms, ip))) {
                    Some((ms, ip)) => (Some(ms), ip.to_string()),
                    None => (ping(fallback), fallback.to_string()),
                };
                *lock(&p) = v;
                std::thread::sleep(Duration::from_secs(2));
            }
        });
        #[cfg(windows)]
        let cpu_temp = {
            let out = Arc::<Mutex<Option<f32>>>::default();
            let child = win::cpu_temp_reader(out.clone());
            (out, child)
        };
        Monitor {
            sys: sysinfo::System::new().ok(),
            #[cfg(windows)]
            _trace: win::start_trace(session, presents.clone(), conns.clone()),
            #[cfg(windows)]
            gpu: win::Gpu::new(),
            #[cfg(windows)]
            gpu_temp: win::GpuTemp::new(),
            #[cfg(windows)]
            cpu_temp,
            presents,
            conns,
            ping: ping_out,
            target,
            last_ms: now_ms(),
            temps: vec![],
        }
    }

    pub fn sample(&mut self) -> Sample {
        let (ping_ms, ping_target) = lock(&self.ping).clone();
        let now = now_ms();
        let mut s = Sample { ping_ms, ping_target, ..Default::default() };
        if let Some(sys) = &mut self.sys {
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            s.cpu = sys.global_cpu_usage();
            s.ram_used_gb = sys.used_memory() as f64 / 1e9;
            s.ram_total_gb = sys.total_memory() as f64 / 1e9;
        }
        #[cfg(windows)]
        {
            if let Some(g) = &self.gpu {
                (s.gpu, s.vram_gb) = g.read();
            }
            s.gpu_temp = self.gpu_temp.as_ref().and_then(|g| g.read());
            s.cpu_temp = *lock(&self.cpu_temp.0);
            if let Some(pid) = win::foreground_pid() {
                if let Some(sys) = &mut self.sys {
                    let id = sysinfo::Pid::from_u32(pid);
                    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[id]), false);
                    s.app = sys.process(id).map(|p| p.name().to_string_lossy().into_owned()).unwrap_or_default();
                }
                if let Some(times) = best_series(&lock(&self.presents), pid, now) {
                    fill_fps(&mut s, times, now);
                    s.new_frames = new_frames(times, self.last_ms);
                }
                *lock(&self.target) = lock(&self.conns).get(&pid).and_then(|c| game_server(c, now));
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (&self.presents, &self.conns, &self.target);
            let d = Sample::demo(now / 1000.0);
            (s.fps, s.frametime_ms, s.low1, s.frametimes, s.gpu, s.vram_gb, s.app, s.gpu_temp, s.cpu_temp) =
                (d.fps, d.frametime_ms, d.low1, d.frametimes, d.gpu, d.vram_gb, d.app, d.gpu_temp, d.cpu_temp);
            let ft = d.frametime_ms.unwrap_or(7.0);
            s.new_frames = vec![ft; (((now - self.last_ms) as f32 / ft) as usize).min(2000)];
        }
        self.last_ms = now;
        if let Some(t) = s.gpu_temp.or(s.cpu_temp) {
            self.temps.push(t);
            let n = self.temps.len().saturating_sub(120);
            self.temps.drain(..n);
        }
        s.temps = self.temps.clone();
        s
    }
}

#[cfg(windows)]
impl Drop for Monitor {
    fn drop(&mut self) {
        if let Some(c) = &mut self.cpu_temp.1 {
            let _ = c.kill();
        }
    }
}

/// Contrôles pour le rapport de diagnostic: (élément, résultat).
pub fn diagnose() -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> = vec![];
    #[cfg(windows)]
    {
        // Nom de session distinct: ne coupe pas l'overlay s'il tourne.
        let t = win::start_trace("optirust-diagnostic", Presents::default(), Conns::default());
        v.push(("Mesure des FPS et du réseau (ETW)", if t.is_some() { "OK" } else { "REFUSÉE (droits administrateur ?)" }.into()));
        drop(t);
        let gpu = win::Gpu::new().map(|g| {
            std::thread::sleep(Duration::from_millis(500));
            g.read()
        });
        v.push(("Charge GPU / VRAM (compteurs Windows)", format!("{gpu:?}")));
        v.push(("Température GPU (pilote)", format!("{:?}", win::GpuTemp::new().and_then(|g| g.read()))));
        v.push(("Ping ICMP vers 1.1.1.1 (ms)", format!("{:?}", win::icmp(Ipv4Addr::new(1, 1, 1, 1)))));
    }
    #[cfg(not(windows))]
    v.push(("Plateforme", "démo hors Windows: mesures simulées".into()));
    v.push(("Ping TCP vers 1.1.1.1 (ms)", format!("{:?}", crate::sys::dns_ping("1.1.1.1"))));
    v
}

/// Une même image peut produire plusieurs événements (DXGI puis noyau graphique): on garde,
/// pour ce processus, la série la plus fournie sur la dernière seconde pour ne pas compter double.
pub fn best_series(map: &HashMap<(u32, u16), VecDeque<f64>>, pid: u32, now: f64) -> Option<&VecDeque<f64>> {
    map.iter()
        .filter(|((p, _), _)| *p == pid)
        .max_by_key(|(_, q)| q.iter().filter(|t| now - **t <= 1000.0).count())
        .map(|(_, q)| q)
}

/// Temps d'image (ms) des images présentées après `since`.
pub fn new_frames(times: &VecDeque<f64>, since: f64) -> Vec<f32> {
    times.iter().zip(times.iter().skip(1)).filter(|(_, b)| **b > since).map(|(a, b)| (b - a) as f32).collect()
}

fn is_public(ip: &Ipv4Addr) -> bool {
    !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_multicast() || ip.is_broadcast() || ip.is_unspecified())
}

/// Serveur du jeu: adresse publique qui a reçu le plus de paquets ces 5 dernières secondes.
pub fn game_server(conns: &HashMap<Ipv4Addr, (u32, f64)>, now: f64) -> Option<Ipv4Addr> {
    conns.iter().filter(|(ip, (_, last))| now - last <= 5000.0 && is_public(ip)).max_by_key(|(_, (n, _))| *n).map(|(ip, _)| *ip)
}

/// Compte un paquet envoyé; le compteur repart de zéro après 5 s de silence.
pub fn count_packet(conns: &mut HashMap<u32, HashMap<Ipv4Addr, (u32, f64)>>, pid: u32, ip: Ipv4Addr, now: f64) {
    let e = conns.entry(pid).or_default().entry(ip).or_insert((0, now));
    if now - e.1 > 5000.0 {
        e.0 = 0;
    }
    *e = (e.0 + 1, now);
}

impl Default for Monitor {
    fn default() -> Self {
        Self::new()
    }
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// FPS sur la dernière seconde, 1 % low sur les 10 dernières secondes.
pub fn fill_fps(s: &mut Sample, times: &VecDeque<f64>, now: f64) {
    let recent: Vec<f64> = times.iter().copied().filter(|t| now - t <= 10_000.0).collect();
    let last_sec = recent.iter().filter(|t| now - **t <= 1000.0).count();
    if last_sec < 2 {
        return; // le jeu ne présente plus d'images (en pause, minimisé, ou pas un jeu DirectX)
    }
    let mut ft: Vec<f32> = recent.windows(2).map(|w| (w[1] - w[0]) as f32).filter(|d| *d > 0.0).collect();
    s.fps = Some(last_sec as f32);
    s.frametimes = ft[ft.len().saturating_sub(120)..].to_vec();
    s.frametime_ms = s.frametimes.last().map(|_| {
        let n = s.frametimes.len().min(30);
        s.frametimes[s.frametimes.len() - n..].iter().sum::<f32>() / n as f32
    });
    ft.sort_by(|a, b| b.total_cmp(a));
    let worst = &ft[..ft.len().div_ceil(100)];
    s.low1 = Some(1000.0 / (worst.iter().sum::<f32>() / worst.len() as f32));
}

#[cfg(windows)]
mod win {
    use super::{Conns, Presents, count_packet, lock};
    use ferrisetw::{
        EventRecord,
        parser::Parser,
        provider::{EventFilter, Provider},
        schema_locator::SchemaLocator,
        trace::{UserTrace, stop_trace_by_name},
    };
    use std::{
        ffi::c_void,
        io::{BufRead, BufReader},
        net::{IpAddr, Ipv4Addr},
        os::windows::process::CommandExt,
        process::{Child, Command, Stdio},
        sync::{Arc, Mutex},
    };
    use windows_sys::Win32::{
        NetworkManagement::IpHelper::{ICMP_ECHO_REPLY, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho},
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryA},
            Performance::*,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    };

    const DXGI: &str = "CA11C036-0102-4A2D-A6AD-F03CFED5D3C9"; // Microsoft-Windows-DXGI, Present_Start = 42
    const D3D9: &str = "783ACA0A-790E-4D7F-8451-AA850511C6B9"; // Microsoft-Windows-D3D9, Present_Start = 1
    // Microsoft-Windows-DxgKrnl: Blit_Info 166, Flip_Info 168, PresentHistory_Start 171,
    // Present_Info 184, PresentHistoryDetailed_Start 215 (présentations de toutes les API).
    const DXGKRNL: &str = "802EC45A-1E99-4B83-9920-87C98277BA9D";
    const DXGKRNL_IDS: [u16; 5] = [166, 168, 171, 184, 215];
    // Microsoft-Windows-Kernel-Network: 10 = envoi TCP IPv4, 42 = envoi UDP IPv4.
    const NET: &str = "7DD42A49-5329-4832-8DFD-43D979153A88";

    fn ms(r: &EventRecord) -> f64 {
        // Horodatage FILETIME (pas de 100 ns depuis 1601), converti en ms Unix.
        r.raw_timestamp() as f64 / 1e4 - 11_644_473_600_000.0
    }

    pub fn start_trace(session: &str, presents: Presents, conns: Conns) -> Option<UserTrace> {
        let cb = |ids: &'static [u16], presents: Presents| {
            move |r: &EventRecord, _: &SchemaLocator| {
                let id = r.event_id();
                if !ids.contains(&id) {
                    return;
                }
                let t = ms(r);
                let mut map = lock(&presents);
                let q = map.entry((r.process_id(), id)).or_default();
                q.push_back(t);
                while q.front().is_some_and(|f| t - f > 10_000.0) {
                    q.pop_front();
                }
            }
        };
        let net_cb = move |r: &EventRecord, sl: &SchemaLocator| {
            let Ok(schema) = sl.event_schema(r) else { return };
            let p = Parser::create(r, &schema);
            if let (Ok(pid), Ok(IpAddr::V4(ip))) = (p.try_parse::<u32>("PID"), p.try_parse::<IpAddr>("daddr")) {
                count_packet(&mut lock(&conns), pid, ip, ms(r));
            }
        };
        let build = || {
            UserTrace::new()
                .named(session.into())
                .enable(Provider::by_guid(DXGI).add_callback(cb(&[42], presents.clone())).build())
                .enable(Provider::by_guid(D3D9).add_callback(cb(&[1], presents.clone())).build())
                .enable(
                    Provider::by_guid(DXGKRNL)
                        .any(0x1) // mot-clé Base
                        .level(4)
                        .add_filter(EventFilter::ByEventIds(DXGKRNL_IDS.to_vec()))
                        .add_callback(cb(&DXGKRNL_IDS, presents.clone()))
                        .build(),
                )
                .enable(
                    Provider::by_guid(NET)
                        .any(0x10) // mot-clé IPv4
                        .add_filter(EventFilter::ByEventIds(vec![10, 42]))
                        .add_callback(net_cb.clone())
                        .build(),
                )
                .start_and_process()
        };
        build().ok().or_else(|| {
            // Session restée ouverte après un arrêt brutal: on la ferme et on réessaie.
            let _ = stop_trace_by_name(session);
            build().ok()
        })
    }

    /// Ping ICMP (comme la commande ping), délai max 1 s.
    pub fn icmp(ip: Ipv4Addr) -> Option<f64> {
        let mut reply = [0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + 32 + 8];
        let data = [0u8; 32];
        // SAFETY: tampons locaux de la taille annoncée; le handle est fermé avant de sortir.
        unsafe {
            let h = IcmpCreateFile();
            if h.is_null() || h as isize == -1 {
                return None;
            }
            let addr = u32::from_ne_bytes(ip.octets());
            let n = IcmpSendEcho(h, addr, data.as_ptr().cast(), 32, std::ptr::null(), reply.as_mut_ptr().cast(), reply.len() as u32, 1000);
            IcmpCloseHandle(h);
            let r = std::ptr::read_unaligned(reply.as_ptr() as *const ICMP_ECHO_REPLY);
            (n > 0 && r.Status == 0).then_some(r.RoundTripTime as f64)
        }
    }

    /// Température GPU via le pilote graphique (comme le Gestionnaire des tâches), toutes marques.
    pub struct GpuTemp {
        query: unsafe extern "system" fn(*mut QueryInfo) -> i32,
        adapters: Vec<u32>,
    }

    #[repr(C)]
    struct AdapterInfo {
        handle: u32,
        luid_low: u32,
        luid_high: i32,
        sources: u32,
        precise: i32,
    }

    #[repr(C)]
    struct EnumAdapters2 {
        count: u32,
        adapters: *mut AdapterInfo,
    }

    #[repr(C)]
    pub struct QueryInfo {
        handle: u32,
        kind: u32,
        data: *mut c_void,
        size: u32,
    }

    /// D3DKMT_ADAPTER_PERFDATA
    #[repr(C)]
    #[derive(Default)]
    struct PerfData {
        index: u32,
        mem_freq: u64,
        max_mem_freq: u64,
        max_mem_freq_oc: u64,
        mem_bandwidth: u64,
        pcie_bandwidth: u64,
        fan_rpm: u32,
        power: u32,
        temperature: u32, // dixièmes de °C
        power_override: u8,
    }

    const KMTQAITYPE_ADAPTERPERFDATA: u32 = 62;

    impl GpuTemp {
        pub fn new() -> Option<Self> {
            // SAFETY: fonctions de gdi32 chargées dynamiquement (absentes avant Windows 10 1803);
            // signatures conformes à d3dkmthk.h; tampon dimensionné par le premier appel.
            // shortcut: adaptateurs jamais fermés (D3DKMTCloseAdapter), vivent autant que le processus.
            unsafe {
                let lib = LoadLibraryA(c"gdi32.dll".as_ptr().cast());
                let en = GetProcAddress(lib, c"D3DKMTEnumAdapters2".as_ptr().cast())?;
                let query = GetProcAddress(lib, c"D3DKMTQueryAdapterInfo".as_ptr().cast())?;
                let en = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut EnumAdapters2) -> i32>(en);
                let mut e = EnumAdapters2 { count: 0, adapters: std::ptr::null_mut() };
                if en(&mut e) != 0 || e.count == 0 {
                    return None;
                }
                let mut list: Vec<AdapterInfo> = (0..e.count).map(|_| AdapterInfo { handle: 0, luid_low: 0, luid_high: 0, sources: 0, precise: 0 }).collect();
                e.adapters = list.as_mut_ptr();
                if en(&mut e) != 0 {
                    return None;
                }
                list.truncate(e.count as usize);
                Some(GpuTemp { query: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut QueryInfo) -> i32>(query), adapters: list.iter().map(|a| a.handle).collect() })
            }
        }

        /// Température la plus haute parmi les cartes qui en donnent une.
        pub fn read(&self) -> Option<f32> {
            self.adapters
                .iter()
                .filter_map(|h| {
                    let mut d = PerfData::default();
                    let mut q = QueryInfo { handle: *h, kind: KMTQAITYPE_ADAPTERPERFDATA, data: (&mut d as *mut PerfData).cast(), size: std::mem::size_of::<PerfData>() as u32 };
                    // SAFETY: q pointe vers une structure locale de la taille annoncée.
                    let ok = unsafe { (self.query)(&mut q) } == 0;
                    (ok && d.temperature > 0).then_some(d.temperature as f32 / 10.0)
                })
                .reduce(f32::max)
        }
    }

    /// Température CPU: capteur ACPI lu par WMI dans un PowerShell qui tourne en tâche de fond
    /// (une seule instance, s'arrête avec l'overlay). Approximative: c'est souvent la zone
    /// thermique de la carte mère, et beaucoup de PC n'en exposent pas.
    pub fn cpu_temp_reader(out: Arc<Mutex<Option<f32>>>) -> Option<Child> {
        let script = format!(
            "while($true){{ if(-not (Get-Process -Id {} -EA 0)){{exit}}; \
             $t=(Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -EA 0 | Measure-Object CurrentTemperature -Maximum).Maximum; \
             [Console]::Out.WriteLine([string]$t); Start-Sleep 5 }}",
            std::process::id()
        );
        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take()?;
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                // Dixièmes de kelvin.
                *lock(&out) = line.trim().parse::<f32>().ok().map(|k| k / 10.0 - 273.15).filter(|c| (1.0..130.0).contains(c));
            }
        });
        Some(child)
    }

    pub fn foreground_pid() -> Option<u32> {
        let mut pid = 0u32;
        // SAFETY: appels Win32 sans pointeur conservé; pid est une variable locale valide.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
        (pid != 0).then_some(pid)
    }

    /// Compteurs de performance Windows: utilisation 3D et mémoire dédiée de tous les GPU.
    pub struct Gpu {
        query: PDH_HQUERY,
        util: PDH_HCOUNTER,
        mem: PDH_HCOUNTER,
    }

    // SAFETY: les handles PDH ne sont utilisés que depuis le thread qui possède le Monitor.
    unsafe impl Send for Gpu {}

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    impl Gpu {
        pub fn new() -> Option<Self> {
            let mut g = Gpu { query: std::ptr::null_mut(), util: std::ptr::null_mut(), mem: std::ptr::null_mut() };
            // SAFETY: pointeurs de sortie valides, chaînes terminées par 0 vivantes pendant l'appel.
            unsafe {
                if PdhOpenQueryW(std::ptr::null(), 0, &mut g.query) != 0 {
                    return None;
                }
                let u = wide(r"\GPU Engine(*engtype_3D)\Utilization Percentage");
                let m = wide(r"\GPU Adapter Memory(*)\Dedicated Usage");
                if PdhAddEnglishCounterW(g.query, u.as_ptr(), 0, &mut g.util) != 0 {
                    return None;
                }
                PdhAddEnglishCounterW(g.query, m.as_ptr(), 0, &mut g.mem);
                PdhCollectQueryData(g.query);
            }
            Some(g)
        }

        fn sum(counter: PDH_HCOUNTER) -> Option<f64> {
            if counter.is_null() {
                return None;
            }
            let (mut size, mut count) = (0u32, 0u32);
            // SAFETY: premier appel pour la taille, puis tampon aligné de cette taille.
            unsafe {
                PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
                if size == 0 {
                    return None;
                }
                let n = (size as usize).div_ceil(std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
                let mut buf: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::with_capacity(n);
                if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, buf.as_mut_ptr()) != 0 {
                    return None;
                }
                buf.set_len(count as usize);
                Some(buf.iter().filter(|i| i.FmtValue.CStatus == 0).map(|i| i.FmtValue.Anonymous.doubleValue).sum())
            }
        }

        pub fn read(&self) -> (Option<f32>, Option<f64>) {
            // SAFETY: requête ouverte dans new() et jamais fermée avant drop.
            unsafe { PdhCollectQueryData(self.query) };
            (Self::sum(self.util).map(|v| v.min(100.0) as f32), Self::sum(self.mem).map(|b| b / 1e9))
        }
    }

    impl Drop for Gpu {
        fn drop(&mut self) {
            // SAFETY: handle ouvert par PdhOpenQueryW.
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sur un vrai Windows (CI, administrateur): la session ETW démarre avec tous ses fournisseurs
    /// et les sondes GPU / ping ne plantent pas (sans GPU ni ICMP, elles renvoient None).
    #[cfg(windows)]
    #[test]
    fn windows_probes() {
        let trace = win::start_trace("optirust-test", Presents::default(), Conns::default());
        assert!(trace.is_some(), "session ETW (DXGI, D3D9, DxgKrnl, Kernel-Network) refusée");
        drop(trace);
        let _ = win::GpuTemp::new().and_then(|g| g.read());
        let _ = win::icmp(Ipv4Addr::new(1, 1, 1, 1));
        let mut m = Monitor::new();
        std::thread::sleep(Duration::from_millis(300));
        let s = m.sample();
        assert!(s.ram_total_gb > 0.5, "{s:?}");
    }

    #[test]
    fn best_series_avoids_double_count_and_picks_game_server() {
        let mut map = HashMap::new();
        let q: VecDeque<f64> = (0..100).map(|i| i as f64 * 10.0).collect();
        map.insert((7, 42), q.clone());
        map.insert((7, 215), q.iter().step_by(2).copied().collect());
        map.insert((8, 42), (0..300).map(|i| i as f64 * 3.0).collect());
        assert_eq!(best_series(&map, 7, 990.0).unwrap().len(), 100);
        assert_eq!(new_frames(&q, 970.0), vec![10.0, 10.0]);

        let mut conns = HashMap::new();
        let (game, voice, lan) = (Ipv4Addr::new(155, 133, 248, 34), Ipv4Addr::new(162, 159, 128, 1), Ipv4Addr::new(192, 168, 1, 1));
        for i in 0..50 {
            count_packet(&mut conns, 1, game, i as f64);
            count_packet(&mut conns, 1, lan, i as f64);
        }
        count_packet(&mut conns, 1, voice, 10.0);
        assert_eq!(game_server(&conns[&1], 100.0), Some(game));
        assert_eq!(game_server(&conns[&1], 60_000.0), None, "plus de trafic récent");
    }

    #[test]
    fn fps_and_low1_from_present_times() {
        // 1 s à 100 FPS (10 ms) avec un accroc de 50 ms.
        let mut t = 0.0;
        let mut q = VecDeque::new();
        for i in 0..100 {
            t += if i == 50 { 50.0 } else { 10.0 };
            q.push_back(t);
        }
        let mut s = Sample::default();
        fill_fps(&mut s, &q, t);
        assert!((95.0..=100.0).contains(&s.fps.unwrap()), "{:?}", s.fps);
        assert!(s.low1.unwrap() < 25.0, "1 % low reflète l'accroc: {:?}", s.low1);
        assert!((s.frametime_ms.unwrap() - 10.0).abs() < 0.1);

        let mut idle = Sample::default();
        fill_fps(&mut idle, &q, t + 5000.0);
        assert!(idle.fps.is_none(), "plus d'images depuis 5 s: pas de FPS");
    }
}
