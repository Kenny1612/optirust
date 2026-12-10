//! Overlay de performance et tâche de fond d'optirust, lancé par `optirust-gui.exe --overlay`
//! (processus séparé, qui continue quand l'interface est fermée): petite fenêtre transparente, toujours au
//! premier plan, que la souris traverse. Raccourcis globaux (réglables dans optirust) pour
//! l'afficher / la masquer et pour enregistrer une session. Gère aussi le mode jeu automatique et
//! l'icône dans la zone de notification.
//! Fonctionne avec les jeux en mode fenêtré ou « plein écran fenêtré » (borderless); un jeu en
//! plein écran exclusif passe au-dessus de toute fenêtre.
use eframe::egui::{self, Color32, Frame, Pos2, Vec2, ViewportCommand, WindowLevel, vec2};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use crate::{
    agent::GameMode,
    media::{Cmd, Media, Track},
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

/// Pochette: (numéro de version, RGBA, largeur, hauteur).
type Cover = (u64, Vec<u8>, u32, u32);

/// État partagé entre la fenêtre, le thread de mesure, les raccourcis et le mode jeu.
#[derive(Default)]
struct Shared {
    visible: AtomicBool,
    recording: AtomicBool,
    show_id: AtomicU32,
    rec_id: AtomicU32,
    boost_id: AtomicU32,
    boost_at: Mutex<Option<(Instant, String)>>,
    interval: AtomicU32,
    cfg: Mutex<OverlayCfg>,
    sample: Mutex<Sample>,
    /// Morceau en cours, pochette (numéro de version, RGBA, largeur, hauteur), dernier changement.
    media: Mutex<Option<Track>>,
    cover: Mutex<Option<Cover>>,
    media_pop: Mutex<Option<Instant>>,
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
    media_tx: std::sync::mpsc::Sender<Cmd>,
    cover: Option<(u64, egui::TextureHandle)>,
    flyout_hover: bool,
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

        // Lecture en cours: le flyout s'affiche quand le morceau change ou passe en pause / lecture.
        let (media_tx, rx) = std::sync::mpsc::channel::<Cmd>();
        let (sh, ctx) = (shared.clone(), cc.egui_ctx.clone());
        std::thread::spawn(move || {
            let Some(m) = Media::new() else { return };
            let (mut last, mut first, mut version) = (None, true, 0u64);
            loop {
                if let Ok(c) = rx.recv_timeout(Duration::from_millis(400)) {
                    m.send(c);
                }
                let t = m.current().filter(|t| !t.title.is_empty());
                let key = t.as_ref().map(|t| (t.title.clone(), t.artist.clone(), t.playing));
                if key != last {
                    let song = |k: &Option<(String, String, bool)>| k.as_ref().map(|k| (k.0.clone(), k.1.clone()));
                    if song(&key) != song(&last) && t.is_some() {
                        version += 1;
                        *lock(&sh.cover) = m.cover().map(|(px, w, h)| (version, px, w, h));
                    }
                    if t.is_some() && !first {
                        *lock(&sh.media_pop) = Some(Instant::now()); // pas au démarrage d'optirust
                    }
                    last = key;
                    ctx.request_repaint();
                }
                *lock(&sh.media) = t;
                first = false;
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
                } else if e.id == sh.boost_id.load(Ordering::Relaxed) {
                    let before = crate::tune::free_mb();
                    let msg = match (crate::tune::purge_standby(), before, crate::tune::free_mb()) {
                        (Ok(()), Some(a), Some(b)) => format!("⚡ Boost: {:.0} Mo libérés", (b - a).max(0.0)),
                        (Ok(()), ..) => "⚡ Boost: mémoire libérée".into(),
                        (Err(e), ..) => format!("Boost impossible: {e}"),
                    };
                    *lock(&sh.boost_at) = Some((Instant::now(), msg));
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
            media_tx,
            cover: None,
            flyout_hover: false,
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
        for (text, slot) in [
            (&self.cfg.hotkey, &self.shared.show_id),
            (&self.cfg.record_hotkey, &self.shared.rec_id),
            (&self.cfg.boost_hotkey, &self.shared.boost_id),
        ] {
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

    /// Fenêtre « lecture en cours », à part de l'overlay: cliquable, fermée hors affichage.
    fn media_flyout(&mut self, ctx: &egui::Context) {
        let pop = *lock(&self.shared.media_pop);
        let Some(at) = pop.filter(|_| self.cfg.media_flyout) else { return };
        if !self.flyout_hover && at.elapsed() > Duration::from_secs(self.cfg.media_secs.max(1) as u64) {
            return;
        }
        let Some(t) = lock(&self.shared.media).clone() else { return };
        if let Some((v, px, w, h)) = lock(&self.shared.cover).as_ref()
            && self.cover.as_ref().map(|c| c.0) != Some(*v)
        {
            let img = egui::ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], px);
            self.cover = Some((*v, ctx.load_texture("cover", img, egui::TextureOptions::LINEAR)));
        }
        let size = vec2(340.0, 128.0);
        let screen = ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1920.0, 1080.0));
        let p = self.cfg.media_pos.min(5);
        let x = match p % 3 {
            0 => 16.0,
            1 => (screen.x - size.x) / 2.0,
            _ => screen.x - size.x - 16.0,
        };
        let y = if p < 3 { 16.0 } else { screen.y - size.y - 64.0 }; // au-dessus de la barre des tâches
        let (tx, tex) = (self.media_tx.clone(), self.cover.as_ref().map(|c| c.1.clone()));
        let builder = egui::ViewportBuilder::default()
            .with_title("optirust musique")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_taskbar(false)
            .with_active(false)
            .with_inner_size(size)
            .with_position(egui::pos2(x.round(), y.round()));
        let hover = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("optirust-media"), builder, |ui, _| {
            egui::CentralPanel::default().frame(Frame::NONE).show(ui, |ui| flyout(ui, &t, tex.as_ref(), &tx));
            ui.ctx().input(|i| i.pointer.hover_pos().is_some())
        });
        if hover {
            *lock(&self.shared.media_pop) = Some(Instant::now()); // reste affiché sous la souris
        }
        self.flyout_hover = hover;
        ctx.request_repaint_after(Duration::from_millis(250));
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
            let hotkeys_changed = (&new.hotkey, &new.record_hotkey, &new.boost_hotkey) != (&self.cfg.hotkey, &self.cfg.record_hotkey, &self.cfg.boost_hotkey);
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
        self.media_flyout(&ctx);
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
            // Retour du raccourci boost, visible 3 s même overlay masqué.
            if let Some((at, msg)) = lock(&self.shared.boost_at).clone()
                && at.elapsed() < Duration::from_secs(3)
            {
                let r = ui.label(egui::RichText::new(msg).color(Color32::WHITE).size(14.0).background_color(Color32::from_black_alpha(200))).rect;
                size = egui::vec2(size.x.max(r.width()), if show { size.y + r.height() + 4.0 } else { r.height() });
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

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Bouton dessiné (pas de police d'icônes): 0 précédent, 1 lecture, 2 pause, 3 suivant.
fn media_button(ui: &mut egui::Ui, kind: u8) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.circle_filled(r.center(), 16.0, Color32::from_white_alpha(28));
    }
    let (c, w) = (r.center(), Color32::WHITE);
    let tri = |pts: Vec<Pos2>| egui::Shape::convex_polygon(pts, w, egui::Stroke::NONE);
    match kind {
        1 => {
            p.add(tri(vec![c + vec2(-5.0, -7.0), c + vec2(7.0, 0.0), c + vec2(-5.0, 7.0)]));
        }
        2 => {
            for dx in [-4.5, 2.0] {
                p.rect_filled(egui::Rect::from_min_size(c + vec2(dx, -7.0), vec2(3.0, 14.0)), 1.0, w);
            }
        }
        _ => {
            let s = if kind == 0 { -1.0 } else { 1.0 };
            p.add(tri(vec![c + vec2(-5.0 * s, -6.0), c + vec2(4.0 * s, 0.0), c + vec2(-5.0 * s, 6.0)]));
            p.rect_filled(egui::Rect::from_center_size(c + vec2(5.5 * s, 0.0), vec2(2.5, 12.0)), 1.0, w);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Carte « lecture en cours »: pochette, titre, artiste, commandes et progression (cliquable).
fn flyout(ui: &mut egui::Ui, t: &Track, cover: Option<&egui::TextureHandle>, tx: &std::sync::mpsc::Sender<Cmd>) {
    let gray = Color32::from_rgb(170, 170, 178);
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(22, 22, 28, 240))
        .corner_radius(18.0)
        .stroke(egui::Stroke::new(1.0, Color32::from_white_alpha(32)))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rc, _) = ui.allocate_exact_size(vec2(72.0, 72.0), egui::Sense::hover());
                match cover {
                    Some(tex) => egui::Image::new(tex).corner_radius(10.0).paint_at(ui, rc),
                    None => {
                        ui.painter().rect_filled(rc, 10.0, Color32::from_white_alpha(20));
                        ui.painter().text(rc.center(), egui::Align2::CENTER_CENTER, "♪", egui::FontId::proportional(28.0), gray);
                    }
                }
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let bold = egui::FontId::new(15.0, egui::FontFamily::Name("bold".into()));
                    ui.add(egui::Label::new(egui::RichText::new(&t.title).font(bold).color(Color32::WHITE)).truncate());
                    ui.add(egui::Label::new(egui::RichText::new(&t.artist).size(13.0).color(gray)).truncate());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (kind, cmd) in [(0, Cmd::Prev), (if t.playing { 2 } else { 1 }, Cmd::Toggle), (3, Cmd::Next)] {
                            if media_button(ui, kind).clicked() {
                                let _ = tx.send(cmd);
                            }
                        }
                        ui.add_space(8.0);
                        let c = if t.app == "Spotify" { Color32::from_rgb(30, 215, 96) } else { gray };
                        ui.label(egui::RichText::new(&t.app).size(12.0).color(c));
                    });
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(clock(t.position)).size(11.5).color(gray));
                let (bar, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 40.0, 14.0), egui::Sense::click());
                let track = egui::Rect::from_center_size(bar.center(), vec2(bar.width(), 4.0));
                ui.painter().rect_filled(track, 2.0, Color32::from_white_alpha(40));
                let frac = if t.duration > 0.0 { (t.position / t.duration) as f32 } else { 0.0 };
                let x = track.left() + track.width() * frac.clamp(0.0, 1.0);
                ui.painter().rect_filled(egui::Rect::from_min_max(track.min, egui::pos2(x, track.max.y)), 2.0, Color32::WHITE);
                ui.painter().circle_filled(egui::pos2(x, track.center().y), if resp.hovered() { 6.0 } else { 4.5 }, Color32::WHITE);
                if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.clicked() && t.duration > 0.0) {
                    let _ = tx.send(Cmd::Seek(((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64 * t.duration));
                }
                ui.label(egui::RichText::new(clock(t.duration)).size(11.5).color(gray));
            });
        });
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
