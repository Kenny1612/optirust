//! Overlay de performance et tâche de fond d'optirust, lancé par `optirust-gui.exe --overlay`
//! (processus séparé, qui continue quand l'interface est fermée): petite fenêtre transparente, toujours au
//! premier plan, que la souris traverse. Raccourcis globaux (réglables dans optirust) pour
//! l'afficher / la masquer et pour enregistrer une session. Gère aussi le mode jeu automatique et
//! l'icône dans la zone de notification.
//! Fonctionne avec les jeux en mode fenêtré ou « plein écran fenêtré » (borderless); un jeu en
//! plein écran exclusif passe au-dessus de toute fenêtre.
use eframe::egui::{self, Frame, Pos2, Vec2, ViewportCommand, WindowLevel};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use crate::{
    agent::GameMode,
    overlay::{self, OverlayCfg},
    perf::{Monitor, Sample},
    session::Recorder,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// État partagé entre la fenêtre, le thread de mesure, les raccourcis et le mode jeu.
#[derive(Default)]
struct Shared {
    visible: AtomicBool,
    recording: AtomicBool,
    show_id: AtomicU32,
    rec_id: AtomicU32,
    interval: AtomicU32,
    cfg: Mutex<OverlayCfg>,
    sample: Mutex<Sample>,
}

struct App {
    cfg: OverlayCfg,
    cfg_mtime: Option<SystemTime>,
    last_check: Instant,
    shared: Arc<Shared>,
    hotkeys: Option<GlobalHotKeyManager>,
    registered: Vec<HotKey>,
    placed: Option<(Pos2, Vec2)>,
    passthrough: bool,
    #[cfg(windows)]
    tray: Option<tray::Tray>,
}

fn mtime() -> Option<SystemTime> {
    std::fs::metadata(overlay::cfg_path()).and_then(|m| m.modified()).ok()
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        crate::glass::fonts(&cc.egui_ctx);
        let cfg = overlay::load();
        let shared = Arc::new(Shared::default());
        shared.visible.store(true, Ordering::Relaxed);
        shared.interval.store(cfg.interval_ms, Ordering::Relaxed);
        *lock(&shared.cfg) = cfg.clone();

        // Mesures et enregistrement dans un thread dédié (le Monitor y est créé).
        let (sh, ctx) = (shared.clone(), cc.egui_ctx.clone());
        std::thread::spawn(move || {
            let mut mon = Monitor::new();
            let mut rec: Option<Recorder> = None;
            loop {
                let mut v = mon.sample();
                v.rec = sh.recording.load(Ordering::Relaxed);
                match (v.rec, rec.is_some()) {
                    (true, false) => rec = Recorder::start(&v.app).ok(),
                    (false, true) => rec = None,
                    _ => {}
                }
                if let Some(r) = &mut rec
                    && r.write(&v).is_err()
                {
                    rec = None;
                    sh.recording.store(false, Ordering::Relaxed);
                }
                *lock(&sh.sample) = v;
                ctx.request_repaint();
                std::thread::sleep(Duration::from_millis(sh.interval.load(Ordering::Relaxed) as u64));
            }
        });

        // Mode jeu automatique: vérifie toutes les 3 s si un jeu de la liste tourne.
        let sh = shared.clone();
        std::thread::spawn(move || {
            let mut gm = GameMode::recover();
            gm.stop(); // défait un mode jeu resté actif après un arrêt brutal
            let Ok(mut sys) = sysinfo::System::new() else { return };
            loop {
                let cfg = lock(&sh.cfg).clone();
                if !cfg.game_mode {
                    gm.stop();
                }
                gm.tick(&cfg, &mut sys);
                std::thread::sleep(Duration::from_secs(3));
            }
        });

        // Raccourcis globaux: le gestionnaire doit vivre sur le thread de la boucle de fenêtres.
        let hotkeys = GlobalHotKeyManager::new().ok();
        let (sh, ctx) = (shared.clone(), cc.egui_ctx.clone());
        std::thread::spawn(move || {
            while let Ok(e) = GlobalHotKeyEvent::receiver().recv() {
                if e.state != HotKeyState::Pressed {
                    continue;
                }
                if e.id == sh.show_id.load(Ordering::Relaxed) {
                    sh.visible.fetch_xor(true, Ordering::Relaxed);
                } else if e.id == sh.rec_id.load(Ordering::Relaxed) {
                    sh.recording.fetch_xor(true, Ordering::Relaxed);
                }
                ctx.request_repaint();
            }
        });
        let mut app = App {
            cfg,
            cfg_mtime: mtime(),
            last_check: Instant::now(),
            shared,
            hotkeys,
            registered: vec![],
            placed: None,
            passthrough: true,
            #[cfg(windows)]
            tray: tray::Tray::new(),
        };
        app.register_hotkeys();
        app
    }

    fn register_hotkeys(&mut self) {
        let Some(m) = &self.hotkeys else { return };
        let _ = m.unregister_all(&self.registered);
        self.registered.clear();
        for (text, slot) in [(&self.cfg.hotkey, &self.shared.show_id), (&self.cfg.record_hotkey, &self.shared.rec_id)] {
            if let Ok(h) = text.parse::<HotKey>()
                && m.register(h).is_ok()
            {
                slot.store(h.id(), Ordering::Relaxed);
                self.registered.push(h);
            }
        }
    }

    /// Recharge les réglages quand l'interface les modifie.
    /// Fin du mode placement: coin le plus proche et décalage depuis ce coin, enregistrés.
    /// shortcut: s'applique au profil global, pas au profil du jeu affiché; à revoir si demandé.
    fn finish_placing(&mut self, ctx: &egui::Context) {
        let (rect, screen) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
        let mut c = overlay::load();
        if let (Some(r), Some(sc)) = (rect, screen) {
            let (right, bottom) = (r.center().x > sc.x / 2.0, r.center().y > sc.y / 2.0);
            c.corner = right as u8 + 2 * bottom as u8;
            c.offset = [
                if right { sc.x - r.right() } else { r.left() }.max(0.0).round(),
                if bottom { sc.y - r.bottom() } else { r.top() }.max(0.0).round(),
            ];
        }
        c.place_mode = false;
        let _ = overlay::save(&c);
        self.cfg_mtime = mtime();
        *lock(&self.shared.cfg) = c.clone();
        self.cfg = c;
        self.placed = None;
    }

    fn reload_if_changed(&mut self, ctx: &egui::Context) {
        if self.last_check.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.last_check = Instant::now();
        let m = mtime();
        if m != self.cfg_mtime {
            self.cfg_mtime = m;
            let new = overlay::load();
            if self.cfg.place_mode && !new.place_mode {
                return self.finish_placing(ctx); // l'interface a validé la position
            }
            let hotkeys_changed = (&new.hotkey, &new.record_hotkey) != (&self.cfg.hotkey, &self.cfg.record_hotkey);
            self.cfg = new;
            self.shared.interval.store(self.cfg.interval_ms, Ordering::Relaxed);
            *lock(&self.shared.cfg) = self.cfg.clone();
            if hotkeys_changed {
                self.register_hotkeys();
            }
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // fenêtre entièrement transparente autour du panneau
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.reload_if_changed(&ctx);
        ctx.request_repaint_after(Duration::from_millis(500));
        #[cfg(windows)]
        if let Some(t) = &self.tray
            && t.poll(&self.shared.visible, &self.shared.recording)
        {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let s = lock(&self.shared.sample).clone();
        let cfg = self.cfg.for_app(&s.app);
        let placing = self.cfg.place_mode;
        if self.passthrough == placing {
            self.passthrough = !placing;
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(!placing));
        }
        let show = placing || self.shared.visible.load(Ordering::Relaxed) && (!self.cfg.only_in_game || self.cfg.is_game(&s.app));
        let mut size = Vec2::splat(1.0);
        let mut done = false;
        egui::CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
            if show {
                size = overlay::draw(ui, cfg, &s);
            }
            if placing {
                let hint = egui::RichText::new("Glissez · clic droit pour valider").color(egui::Color32::WHITE).background_color(egui::Color32::from_black_alpha(200));
                size.y += ui.label(hint).rect.height() + 4.0;
                let resp = ui.interact(ui.max_rect(), ui.scope_id().with("place"), egui::Sense::click_and_drag());
                if resp.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                done = resp.secondary_clicked();
            }
        });
        if done {
            return self.finish_placing(&ctx);
        }
        // Taille de la fenêtre = taille du panneau; position = coin choisi + décalage.
        let size = (size + Vec2::splat(2.0)).ceil();
        let screen = ctx.input(|i| i.viewport().monitor_size).unwrap_or(egui::vec2(1920.0, 1080.0));
        let [ox, oy] = cfg.offset;
        let x = if cfg.corner.is_multiple_of(2) { ox } else { screen.x - size.x - ox };
        let y = if cfg.corner < 2 { oy } else { screen.y - size.y - oy };
        let place = (egui::pos2(x.round(), y.round()), size);
        if placing {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size.max(egui::vec2(230.0, 60.0))));
        } else if self.placed != Some(place) {
            self.placed = Some(place);
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(place.0));
        }
    }
}

/// Icône dans la zone de notification: afficher / masquer, enregistrer, ouvrir optirust, quitter.
#[cfg(windows)]
mod tray {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };

    pub struct Tray {
        _icon: TrayIcon,
        show: MenuItem,
        rec: MenuItem,
        open: MenuItem,
        quit: MenuItem,
    }

    /// Carré arrondi bleu (couleur d'accent de l'interface), 32×32.
    fn icon() -> Option<Icon> {
        let n = 32;
        let rgba = (0..n * n)
            .flat_map(|i| {
                let (x, y) = ((i % n) as f32 - 15.5, (i / n) as f32 - 15.5);
                let d = (x.abs() - 9.0).max(0.0).hypot((y.abs() - 9.0).max(0.0));
                let a = ((7.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                [10, 132, 255, a]
            })
            .collect();
        Icon::from_rgba(rgba, n as u32, n as u32).ok()
    }

    fn open_gui() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn(); // même exe, sans --overlay: l'interface
        }
    }

    impl Tray {
        pub fn new() -> Option<Self> {
            let show = MenuItem::new("Afficher / masquer l'overlay", true, None);
            let rec = MenuItem::new("Enregistrer une session", true, None);
            let open = MenuItem::new("Ouvrir optirust", true, None);
            let quit = MenuItem::new("Quitter", true, None);
            let menu = Menu::new();
            menu.append_items(&[&show, &rec, &open, &PredefinedMenuItem::separator(), &quit]).ok()?;
            let icon = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("optirust").with_icon(icon()?).build().ok()?;
            Some(Tray { _icon: icon, show, rec, open, quit })
        }

        /// Traite les clics. Renvoie vrai pour quitter.
        pub fn poll(&self, visible: &AtomicBool, recording: &AtomicBool) -> bool {
            let rec_on = recording.load(Ordering::Relaxed);
            self.rec.set_text(if rec_on { "Arrêter l'enregistrement" } else { "Enregistrer une session" });
            while let Ok(e) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    open_gui();
                }
            }
            while let Ok(e) = MenuEvent::receiver().try_recv() {
                if e.id == *self.show.id() {
                    visible.fetch_xor(true, Ordering::Relaxed);
                } else if e.id == *self.rec.id() {
                    recording.fetch_xor(true, Ordering::Relaxed);
                } else if e.id == *self.open.id() {
                    open_gui();
                } else if e.id == *self.quit.id() {
                    return true;
                }
            }
            false
        }
    }
}

pub fn run() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("optirust overlay")
            .with_inner_size([220.0, 200.0])
            .with_position([16.0, 16.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false),
        ..Default::default()
    };
    eframe::run_native("optirust-overlay", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
