//! Overlay de performance: réglages (enregistrés en JSON) et dessin, partagé entre
//! l'exe overlay et l'aperçu de l'interface.
use crate::{data_dir, glass, perf::Sample};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, RichText, Sense, Shape, Stroke, Ui, vec2};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Metric {
    Fps,
    FrameTime,
    Low1,
    Cpu,
    Gpu,
    Vram,
    Ram,
    Ping,
    Clock,
    App,
    GpuTemp,
    CpuTemp,
}

impl Metric {
    pub const ALL: [Metric; 12] = [
        Metric::Fps,
        Metric::FrameTime,
        Metric::Low1,
        Metric::Cpu,
        Metric::Gpu,
        Metric::Vram,
        Metric::Ram,
        Metric::Ping,
        Metric::Clock,
        Metric::App,
        Metric::GpuTemp,
        Metric::CpuTemp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Metric::Fps => "FPS",
            Metric::FrameTime => "FRAME",
            Metric::Low1 => "1% LOW",
            Metric::Cpu => "CPU",
            Metric::Gpu => "GPU",
            Metric::Vram => "VRAM",
            Metric::Ram => "RAM",
            Metric::Ping => "PING",
            Metric::Clock => "HEURE",
            Metric::App => "JEU",
            Metric::GpuTemp => "GPU °C",
            Metric::CpuTemp => "CPU °C",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Metric::Fps => "Images par seconde",
            Metric::FrameTime => "Temps d'image",
            Metric::Low1 => "1 % low (saccades)",
            Metric::Cpu => "Processeur",
            Metric::Gpu => "Carte graphique",
            Metric::Vram => "Mémoire vidéo",
            Metric::Ram => "Mémoire vive",
            Metric::Ping => "Ping (serveur du jeu, sinon 1.1.1.1)",
            Metric::Clock => "Heure",
            Metric::App => "Jeu au premier plan",
            Metric::GpuTemp => "Température GPU",
            Metric::CpuTemp => "Température CPU (capteur ACPI, approximative)",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct OverlayCfg {
    /// Raccourci global, format « Shift+F10 », « Ctrl+Alt+O ».
    pub hotkey: String,
    /// Coin de l'écran: 0 haut gauche, 1 haut droite, 2 bas gauche, 3 bas droite.
    pub corner: u8,
    pub offset: [f32; 2],
    pub scale: f32,
    pub horizontal: bool,
    pub bg: [u8; 4],
    pub text: [u8; 3],
    pub accent: [u8; 3],
    pub radius: f32,
    pub glass: bool,
    pub labels: bool,
    pub graph: bool,
    /// Graphique des températures (GPU, sinon CPU) sous celui des temps d'image.
    pub temp_graph: bool,
    pub color_fps: bool,
    pub fps_target: u32,
    pub interval_ms: u32,
    /// Ordre d'affichage et activation de chaque mesure.
    pub metrics: Vec<(Metric, bool)>,
    /// Raccourci global pour démarrer / arrêter l'enregistrement d'une session.
    pub record_hotkey: String,
    /// Raccourci global « boost »: libère la mémoire en attente sans ouvrir optirust.
    pub boost_hotkey: String,
    /// N'afficher l'overlay que lorsqu'un jeu connu est au premier plan.
    pub only_in_game: bool,
    /// Mode jeu automatique: plan Performances élevées et fermeture d'applications pendant le jeu.
    pub game_mode: bool,
    /// Exe des jeux connus, en minuscules (« cs2.exe »).
    pub game_exes: Vec<String>,
    /// Applications à fermer pendant le jeu, en minuscules (« discord.exe »).
    pub close_apps: Vec<String>,
    /// Mode jeu: priorité haute pour le jeu et vidage de la mémoire « en attente » si elle manque.
    pub boost: bool,
    pub purge_standby: bool,
    /// Alertes: cadre rouge clignotant si la température GPU atteint ce seuil (0 = jamais)…
    pub alert_temp: u32,
    /// … ou si les FPS tombent sous la moitié de l'objectif.
    pub alert_fps: bool,
    /// Mode placement: l'overlay se déplace à la souris (clic droit pour valider).
    pub place_mode: bool,
    /// Fenêtre « lecture en cours » quand le morceau change (Spotify, navigateur…).
    pub media_flyout: bool,
    /// Position: 0 haut gauche, 1 haut centre, 2 haut droite, 3 bas gauche, 4 bas centre, 5 bas droite.
    pub media_pos: u8,
    /// Durée d'affichage en secondes.
    pub media_secs: u32,
    /// Profils par jeu (clé: exe en minuscules). Les raccourcis restent ceux du profil global.
    pub games: BTreeMap<String, OverlayCfg>,
}

impl OverlayCfg {
    /// Raccourcis globaux par emplacement: 0 afficher, 1 enregistrer, 2 boost.
    pub fn hotkey_slot(&mut self, slot: u8) -> &mut String {
        match slot {
            0 => &mut self.hotkey,
            1 => &mut self.record_hotkey,
            _ => &mut self.boost_hotkey,
        }
    }
}

impl Default for OverlayCfg {
    fn default() -> Self {
        let on = [Metric::Fps, Metric::FrameTime, Metric::Low1, Metric::Cpu, Metric::Gpu, Metric::Ram];
        OverlayCfg {
            hotkey: "Shift+F10".into(),
            corner: 0,
            offset: [16.0, 16.0],
            scale: 1.0,
            horizontal: false,
            bg: [18, 18, 24, 150],
            text: [245, 245, 247],
            accent: [10, 132, 255],
            radius: 16.0,
            glass: true,
            labels: true,
            graph: true,
            temp_graph: false,
            media_flyout: true,
            media_pos: 1,
            media_secs: 4,
            color_fps: true,
            fps_target: 60,
            interval_ms: 500,
            metrics: Metric::ALL.iter().map(|m| (*m, on.contains(m))).collect(),
            record_hotkey: "Shift+F11".into(),
            boost_hotkey: "Shift+F9".into(),
            only_in_game: false,
            game_mode: false,
            game_exes: vec![],
            close_apps: vec![],
            boost: true,
            purge_standby: true,
            alert_temp: 85,
            alert_fps: false,
            place_mode: false,
            games: BTreeMap::new(),
        }
    }
}

impl OverlayCfg {
    /// Complète la liste des mesures si le fichier vient d'une version plus ancienne.
    pub fn normalized(mut self) -> Self {
        for m in Metric::ALL {
            if !self.metrics.iter().any(|x| x.0 == m) {
                self.metrics.push((m, false));
            }
        }
        self.scale = self.scale.clamp(0.6, 2.5);
        self.interval_ms = self.interval_ms.clamp(100, 5000);
        self.games = std::mem::take(&mut self.games).into_iter().map(|(k, v)| (k.to_lowercase(), v.normalized())).collect();
        self
    }

    /// Remet l'apparence par défaut (garde raccourcis, listes de jeux et profils).
    pub fn reset_look(&mut self) {
        let d = OverlayCfg::default();
        let keep = (self.hotkey.clone(), self.record_hotkey.clone(), self.only_in_game, self.game_mode, self.interval_ms, self.boost, self.purge_standby);
        let lists = (std::mem::take(&mut self.game_exes), std::mem::take(&mut self.close_apps), std::mem::take(&mut self.games));
        *self = d;
        (self.hotkey, self.record_hotkey, self.only_in_game, self.game_mode, self.interval_ms, self.boost, self.purge_standby) = keep;
        (self.game_exes, self.close_apps, self.games) = lists;
    }

    /// Réglages à utiliser pour ce jeu (profil du jeu s'il existe, sinon global).
    pub fn for_app(&self, app: &str) -> &OverlayCfg {
        self.games.get(&app.to_lowercase()).unwrap_or(self)
    }

    /// Jeu connu (liste des jeux ou profil dédié).
    pub fn is_game(&self, app: &str) -> bool {
        let a = app.to_lowercase();
        !a.is_empty() && (self.game_exes.contains(&a) || self.games.contains_key(&a))
    }
}

pub fn cfg_path() -> PathBuf {
    data_dir().join("overlay.json")
}

pub fn load() -> OverlayCfg {
    fs::read_to_string(cfg_path()).ok().and_then(|s| serde_json::from_str::<OverlayCfg>(&s).ok()).unwrap_or_default().normalized()
}

pub fn save(cfg: &OverlayCfg) -> std::io::Result<()> {
    fs::create_dir_all(data_dir())?;
    fs::write(cfg_path(), serde_json::to_string_pretty(cfg)?)
}

/// Vrai si le raccourci est valide pour l'enregistrement global.
pub fn hotkey_valid(s: &str) -> bool {
    s.parse::<global_hotkey::hotkey::HotKey>().is_ok()
}

/// Heure locale HH:MM.
pub fn clock() -> String {
    #[cfg(windows)]
    {
        // SAFETY: GetLocalTime remplit la structure passée.
        let t = unsafe {
            let mut t = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        format!("{:02}:{:02}", t.wHour, t.wMinute)
    }
    #[cfg(not(windows))]
    crate::now_utc()[11..16].to_string()
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn value(m: Metric, s: &Sample) -> Option<String> {
    Some(match m {
        Metric::Fps => format!("{:.0}", s.fps?),
        Metric::FrameTime => format!("{:.1} ms", s.frametime_ms?),
        Metric::Low1 => format!("{:.0}", s.low1?),
        Metric::Cpu => format!("{:.0} %", s.cpu),
        Metric::Gpu => format!("{:.0} %", s.gpu?),
        Metric::Vram => format!("{:.1} Go", s.vram_gb?),
        Metric::Ram => format!("{:.1} / {:.0} Go", s.ram_used_gb, s.ram_total_gb),
        Metric::Ping => format!("{:.0} ms", s.ping_ms?),
        Metric::GpuTemp => format!("{:.0} °C", s.gpu_temp?),
        Metric::CpuTemp => format!("{:.0} °C", s.cpu_temp?),
        Metric::Clock => clock(),
        Metric::App => {
            if s.app.is_empty() {
                return None;
            }
            s.app.trim_end_matches(".exe").to_string()
        }
    })
}

/// Vert si l'objectif d'images est atteint, orange au-dessus de la moitié, rouge en dessous.
fn fps_color(cfg: &OverlayCfg, fps: f32) -> Color32 {
    let t = cfg.fps_target as f32;
    if fps >= t {
        Color32::from_rgb(48, 209, 88)
    } else if fps >= t / 2.0 {
        Color32::from_rgb(255, 159, 10)
    } else {
        Color32::from_rgb(255, 69, 58)
    }
}

/// Dessine l'overlay. Renvoie la taille occupée.
pub fn draw(ui: &mut Ui, cfg: &OverlayCfg, s: &Sample) -> egui::Vec2 {
    let k = cfg.scale;
    let text = rgb(cfg.text);
    let muted = text.gamma_multiply(0.62);
    let bg = Color32::from_rgba_unmultiplied(cfg.bg[0], cfg.bg[1], cfg.bg[2], cfg.bg[3]);
    let r = cfg.radius * k;
    let resp = Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::from(r))
        .inner_margin(Margin::symmetric((12.0 * k) as i8, (9.0 * k) as i8))
        .stroke(if cfg.glass { Stroke::new(1.0, Color32::from_white_alpha(40)) } else { Stroke::NONE })
        .show(ui, |ui| {
            let hl = ui.painter().add(Shape::Noop);
            ui.spacing_mut().item_spacing = vec2(12.0 * k, 3.0 * k);
            let items: Vec<(Metric, String)> =
                cfg.metrics.iter().filter(|(_, on)| *on).map(|(m, _)| (*m, value(*m, s).unwrap_or("—".into()))).collect();
            let label_w = 50.0 * k;
            let cell = |ui: &mut Ui, m: Metric, v: &str| {
                let color = match (m, cfg.color_fps) {
                    (Metric::Fps, true) => s.fps.map_or(text, |f| fps_color(cfg, f)),
                    (Metric::Low1, true) => s.low1.map_or(text, |f| fps_color(cfg, f)),
                    _ => text,
                };
                let big = m == Metric::Fps;
                if cfg.labels {
                    let l = ui.label(RichText::new(m.label()).font(FontId::proportional(10.5 * k)).color(muted));
                    if !cfg.horizontal {
                        ui.add_space((label_w - l.rect.width()).max(0.0));
                    }
                }
                ui.label(RichText::new(v).font(FontId::new(if big { 17.0 } else { 13.5 } * k, FontFamily::Name("bold".into()))).color(color));
            };
            if cfg.horizontal {
                ui.horizontal(|ui| {
                    for (i, (m, v)) in items.iter().enumerate() {
                        if i > 0 {
                            let (dot, _) = ui.allocate_exact_size(vec2(3.0 * k, 3.0 * k), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 1.5 * k, muted);
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0 * k;
                            cell(ui, *m, v)
                        });
                    }
                });
            } else {
                for (m, v) in &items {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0 * k;
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| cell(ui, *m, v));
                    });
                }
            }
            if cfg.graph && !s.frametimes.is_empty() {
                ui.add_space(3.0 * k);
                let w = if cfg.horizontal { ui.min_rect().width().max(120.0 * k) } else { 150.0 * k };
                let (rect, _) = ui.allocate_exact_size(vec2(w, 26.0 * k), Sense::hover());
                let max = s.frametimes.iter().copied().fold(2000.0 / cfg.fps_target.max(1) as f32, f32::max);
                let n = s.frametimes.len().max(2) as f32 - 1.0;
                let pts: Vec<egui::Pos2> = s
                    .frametimes
                    .iter()
                    .enumerate()
                    .map(|(i, ft)| egui::pos2(rect.left() + rect.width() * i as f32 / n, rect.bottom() - rect.height() * (ft / max).min(1.0)))
                    .collect();
                ui.painter().rect_filled(rect, 4.0 * k, Color32::from_white_alpha(10));
                ui.painter().add(Shape::line(pts, Stroke::new(1.5 * k, rgb(cfg.accent))));
            }
            if cfg.temp_graph && s.temps.len() > 1 {
                ui.add_space(3.0 * k);
                let w = if cfg.horizontal { ui.min_rect().width().max(120.0 * k) } else { 150.0 * k };
                let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0 * k), Sense::hover());
                // Échelle fixe 30-100 °C: la courbe ne « saute » pas quand la température varie peu.
                let y = |t: f32| rect.bottom() - rect.height() * ((t - 30.0) / 70.0).clamp(0.0, 1.0);
                let n = s.temps.len() as f32 - 1.0;
                let pts = s.temps.iter().enumerate().map(|(i, t)| egui::pos2(rect.left() + rect.width() * i as f32 / n, y(*t))).collect();
                ui.painter().rect_filled(rect, 4.0 * k, Color32::from_white_alpha(10));
                if cfg.alert_temp > 0 {
                    let a = y(cfg.alert_temp as f32);
                    ui.painter().hline(rect.x_range(), a, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 59, 48, 120)));
                }
                ui.painter().add(Shape::line(pts, Stroke::new(1.5 * k, Color32::from_rgb(255, 159, 10))));
                let last = s.temps.last().copied().unwrap_or_default();
                ui.painter().text(rect.right_top() + vec2(-3.0 * k, 2.0 * k), Align2::RIGHT_TOP, format!("{last:.0} °C"), FontId::proportional(9.5 * k), muted);
            }
            hl
        });
    let fps_drop = cfg.alert_fps && s.fps.is_some_and(|f| f < cfg.fps_target as f32 / 2.0);
    let too_hot = cfg.alert_temp > 0 && [s.gpu_temp, s.cpu_temp].iter().flatten().any(|t| *t >= cfg.alert_temp as f32);
    if fps_drop || too_hot {
        let rect = resp.response.rect;
        let on = (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
        if on {
            ui.painter().rect_stroke(rect, r, Stroke::new(2.5 * k, Color32::from_rgb(255, 59, 48)), egui::StrokeKind::Outside);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    if s.rec {
        let rect = resp.response.rect;
        ui.painter().circle_filled(rect.right_top() + vec2(-9.0 * k, 9.0 * k), 4.0 * k, Color32::from_rgb(255, 59, 48));
    }
    if cfg.glass {
        let rect = resp.response.rect;
        ui.painter().set(resp.inner, glass::highlight(rect, r, 46));
        ui.painter().add(glass::rim(rect, r, Color32::from_white_alpha(90)));
    }
    resp.response.rect.size()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_and_upgrade() {
        let mut c = OverlayCfg { hotkey: "Ctrl+Alt+O".into(), game_exes: vec!["cs2.exe".into()], ..Default::default() };
        c.games.insert("valorant.exe".into(), OverlayCfg { corner: 3, ..Default::default() });
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<OverlayCfg>(&json).unwrap(), c);
        // Ancien fichier sans certains champs: valeurs par défaut + toutes les mesures présentes.
        let old: OverlayCfg = serde_json::from_str(r#"{"hotkey":"F9","metrics":[["Fps",true]],"scale":9}"#).unwrap();
        let old = old.normalized();
        assert_eq!(old.metrics.len(), Metric::ALL.len());
        assert_eq!(old.scale, 2.5);
        assert_eq!(c.for_app("VALORANT.exe").corner, 3);
        assert_eq!(c.for_app("cs2.exe").corner, 0);
        assert!(c.is_game("CS2.exe") && c.is_game("valorant.exe") && !c.is_game("chrome.exe") && !c.is_game(""));
        assert!(hotkey_valid("Shift+F10") && hotkey_valid("Ctrl+Alt+O") && !hotkey_valid("Ctrl+Truc"));
    }
}
