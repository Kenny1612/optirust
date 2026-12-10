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
            bg: Color32::from_rgb(0x0B, 0x0C, 0x10),
            text: Color32::from_rgb(0xF5, 0xF5, 0xF7),
            text2: Color32::from_rgb(0x98, 0x98, 0x9D),
            glass: c(40, 40, 48, 150),
            glass_hi: c(255, 255, 255, 34),
            rim: c(255, 255, 255, 30),
            rim_top: c(255, 255, 255, 70),
            sep: c(255, 255, 255, 20),
            track: Color32::from_rgb(0x39, 0x39, 0x3D),
            fill: c(118, 118, 128, 61),
            card: Color32::from_rgb(0x1C, 0x1C, 0x1E),
            shadow: 80,
            hl: 26,
            accent: Color32::from_rgb(0x0A, 0x84, 0xFF),
            green: Color32::from_rgb(0x30, 0xD1, 0x58),
            orange: Color32::from_rgb(0xFF, 0x9F, 0x0A),
            red: Color32::from_rgb(0xFF, 0x45, 0x3A),
            blobs: [c(10, 132, 255, 120), c(191, 90, 242, 105), c(100, 210, 255, 70), c(255, 55, 95, 65)],
        }
    } else {
        Pal {
            bg: Color32::from_rgb(0xF2, 0xF2, 0xF7),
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
            blobs: [c(0, 102, 204, 80), c(175, 82, 222, 55), c(90, 200, 250, 60), c(255, 55, 95, 30)],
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

// ---------- Widgets « Liquid Glass » ----------

fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(FontFamily::Name("bold".into())).size(size)
}

fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(pal().text2).size(12.5)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Formes d'un verre: fond translucide, reflet, liseré, lumière haute et basse.
fn glass_shapes(rect: Rect, r: f32, fill: Color32, hl: u8) -> Vec<Shape> {
    let p = pal();
    vec![
        Shape::rect_filled(rect, r, fill),
        glass::highlight(rect, r, hl),
        Shape::rect_stroke(rect, r, Stroke::new(1.0, p.rim), egui::StrokeKind::Inside),
        glass::rim(rect, r, p.rim_top),
        glass::rim_bottom(rect, r, p.rim_top.gamma_multiply(0.4)),
    ]
}

/// Peint un verre sur `rect`.
fn paint_glass(ui: &Ui, rect: Rect, r: f32, fill: Color32, hl: u8) {
    ui.painter().extend(glass_shapes(rect, r, fill, hl));
}

/// Carte en verre.
fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_with(ui, 22.0, 18, add)
}

/// Carte de contenu: opaque (le verre est réservé à la barre latérale, la barre du haut et les fenêtres).
fn card_with<R>(ui: &mut Ui, r: f32, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal();
    Frame::new()
        .fill(p.card)
        .corner_radius(r.min(16.0))
        .inner_margin(Margin::same(margin))
        .shadow(Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(p.shadow / 2 + 4) })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Panneau de verre flottant (barre latérale, barre du haut, fenêtres de confirmation).
fn glass_card<R>(ui: &mut Ui, r: f32, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal();
    let resp = Frame::new()
        .fill(p.glass)
        .corner_radius(r)
        .inner_margin(Margin::same(margin))
        .stroke(Stroke::new(1.0, p.rim))
        .shadow(Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(p.shadow) })
        .show(ui, |ui| {
            let idx = ui.painter().add(Shape::Noop);
            ui.set_width(ui.available_width());
            (idx, add(ui))
        });
    let rect = resp.response.rect;
    ui.painter().set(resp.inner.0, glass::highlight(rect, r, p.hl));
    ui.painter().add(glass::rim(rect, r, p.rim_top));
    ui.painter().add(glass::rim_bottom(rect, r, p.rim_top.gamma_multiply(0.4)));
    resp.inner.1
}

/// Contour visible quand on navigue au clavier (Tab).
fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, r: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), r + 2.0, Stroke::new(2.0, pal().accent.gamma_multiply(0.7)), egui::StrokeKind::Outside);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Primary,
    Glass,
    Danger,
}

/// Bouton capsule.
fn pill(ui: &mut Ui, text: &str, kind: Kind) -> Response {
    let p = pal();
    let enabled = ui.is_enabled();
    let txt_color = match kind {
        Kind::Glass => p.text,
        _ => Color32::WHITE,
    };
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(14.0), txt_color);
    let size = vec2(galley.size().x + 34.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let mut fill = match kind {
            Kind::Primary => p.accent,
            Kind::Danger => p.red,
            Kind::Glass => p.fill,
        };
        if resp.is_pointer_button_down_on() {
            fill = lerp_color(fill, Color32::BLACK, 0.12);
        } else if resp.hovered() {
            fill = if kind == Kind::Glass { lerp_color(fill, p.text, 0.08) } else { lerp_color(fill, Color32::WHITE, 0.12) };
        }
        if !enabled {
            fill = fill.gamma_multiply(0.45);
        }
        ui.painter().rect_filled(rect, 17.0, fill);
        focus_ring(ui, &resp, rect, 17.0);
        let col = if enabled { txt_color } else { txt_color.gamma_multiply(0.6) };
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, col);
    }
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// Interrupteur: piste translucide, pastille de verre qui s'étire quand on appuie.
fn toggle(ui: &mut Ui, on: bool) -> Response {
    let p = pal();
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(resp.id, on);
    let mut bg = lerp_color(p.track, p.green, t);
    if !enabled {
        bg = bg.gamma_multiply(0.45);
    }
    ui.painter().rect_filled(rect, 11.0, bg);
    focus_ring(ui, &resp, rect, 11.0);
    // Appuyée, la pastille grossit et devient une lentille de verre transparente.
    let press = ui.ctx().animate_bool_responsive(resp.id.with("press"), resp.is_pointer_button_down_on());
    let (kw, kh) = (18.0 + 10.0 * press, 18.0 + 6.0 * press);
    let x = egui::lerp(rect.left() + 2.0 + 9.0..=rect.right() - 2.0 - 9.0, t);
    let knob = Rect::from_center_size(pos2(x, rect.center().y), vec2(kw, kh));
    ui.painter().rect_filled(knob.translate(vec2(0.0, 1.5)), kh / 2.0, Color32::from_black_alpha((35.0 * (1.0 - press)) as u8));
    paint_glass(ui, knob, kh / 2.0, Color32::from_white_alpha((255.0 - 175.0 * press) as u8), 200);
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// Contrôle segmenté avec pastille de verre animée. Renvoie vrai si la sélection change.
fn segmented(ui: &mut Ui, id: &str, sel: &mut usize, items: &[&str], w: f32) -> bool {
    let p = pal();
    let mut changed = false;
    let (rect, _) = ui.allocate_exact_size(vec2(w * items.len() as f32 + 4.0, 32.0), Sense::hover());
    ui.painter().rect_filled(rect, 9.0, p.fill);
    let x = ui.ctx().animate_value_with_time(Id::unique(id), *sel as f32, 0.18);
    let thumb = Rect::from_min_size(pos2(rect.left() + 2.0 + w * x, rect.top() + 2.0), vec2(w, 28.0));
    paint_thumb(ui, thumb);
    for (i, item) in items.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + 2.0 + w * i as f32, rect.top() + 2.0), vec2(w, 28.0));
        let resp = ui.interact(r, ui.scope_id().with((id, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        focus_ring(ui, &resp, r, 7.0);
        if resp.clicked() && *sel != i {
            *sel = i;
            changed = true;
        }
        let font = if *sel == i { FontId::new(13.5, FontFamily::Name("bold".into())) } else { FontId::proportional(13.5) };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *item, font, p.text);
    }
    changed
}

/// Pastille blanche (sombre: grise) d'un contrôle segmenté.
fn paint_thumb(ui: &Ui, r: Rect) {
    let p = pal();
    let fill = if DARK.load(Ordering::Relaxed) { Color32::from_rgb(0x63, 0x63, 0x66) } else { Color32::WHITE };
    ui.painter().rect_filled(r.translate(vec2(0.0, 1.0)), 7.0, Color32::from_black_alpha(p.shadow + 10));
    ui.painter().rect_filled(r, 7.0, fill);
}

/// Puce de filtre.
fn chip(ui: &mut Ui, text: &str, on: bool) -> bool {
    let p = pal();
    let c = if on { Color32::WHITE } else { p.text };
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(13.0), c);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, 28.0), Sense::click());
    let fill = if on { p.accent } else if resp.hovered() { lerp_color(p.fill, p.text, 0.08) } else { p.fill };
    ui.painter().rect_filled(rect, 14.0, fill);
    focus_ring(ui, &resp, rect, 14.0);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, c);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Barre d'onglets: une capsule de verre, pastille qui glisse vers l'onglet choisi.
/// Passe à la ligne si elle est trop large. Renvoie vrai si la sélection change.
fn tabbar(ui: &mut Ui, id: Id, sel: &mut usize, items: &[String]) -> bool {
    let p = pal();
    let mut changed = false;
    let resp = Frame::new()
        .fill(p.fill)
        .corner_radius(9.0)
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            let thumb = ui.painter().add(Shape::Noop);
            let mut target = None;
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            ui.horizontal_wrapped(|ui| {
                for (i, t) in items.iter().enumerate() {
                    let on = *sel == i;
                    let font = if on { FontId::new(13.5, FontFamily::Name("bold".into())) } else { FontId::proportional(13.5) };
                    let galley = ui.painter().layout_no_wrap(t.clone(), font, if on { p.text } else { p.text2 });
                    let (r, resp) = ui.allocate_exact_size(vec2(galley.size().x + 26.0, 28.0), Sense::click());
                    if resp.hovered() && !on {
                        ui.painter().rect_filled(r, 7.0, p.fill);
                    }
                    focus_ring(ui, &resp, r, 7.0);
                    ui.painter().galley(r.center() - galley.size() / 2.0, galley, p.text);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !on {
                        *sel = i;
                        changed = true;
                    }
                    if on {
                        target = Some(r);
                    }
                }
            });
            (thumb, target)
        });
    let (thumb, target) = resp.inner;
    if let Some(r) = target {
        let a = |k: &str, v: f32| ui.ctx().animate_value_with_time(id.with(k), v, 0.22);
        let r = Rect::from_min_size(pos2(a("x", r.left()), a("y", r.top())), vec2(a("w", r.width()), r.height()));
        let fill = if DARK.load(Ordering::Relaxed) { Color32::from_rgb(0x63, 0x63, 0x66) } else { Color32::WHITE };
        let shadow = Shape::rect_filled(r.translate(vec2(0.0, 1.0)), 7.0, Color32::from_black_alpha(p.shadow + 10));
        ui.painter().set(thumb, Shape::Vec(vec![shadow, Shape::rect_filled(r, 7.0, fill)]));
    }
    changed
}

fn risk_badge(ui: &mut Ui, risk: u8) {
    let p = pal();
    let (txt, c) = match risk {
        0 => ("■ Préférence", p.accent),
        1 => ("● Sûr", p.green),
        2 => ("▲ Avancé", lerp_color(p.orange, p.text, 0.35)),
        _ => ("◆ Risqué", p.red),
    };
    let galley = ui.painter().layout_no_wrap(txt.into(), FontId::proportional(11.5), c);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(14.0, 4.0), Sense::hover());
    ui.painter().rect_filled(rect, 9.0, c.gamma_multiply(0.16));
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, c);
}

/// Touche de clavier dessinée (pour afficher un raccourci).
fn keycap(ui: &mut Ui, text: &str) {
    let p = pal();
    let galley = ui.painter().layout_no_wrap(text.into(), FontId::new(13.0, FontFamily::Name("bold".into())), p.text);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x.max(14.0) + 18.0, 28.0), Sense::hover());
    ui.painter().rect_filled(rect.translate(vec2(0.0, 2.0)), 8.0, Color32::from_black_alpha(p.shadow + 10));
    ui.painter().rect_filled(rect, 8.0, p.card);
    ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, p.sep), egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, p.text);
}

/// Anneau de progression façon « Activité ».
fn ring(ui: &mut Ui, frac: f32, size: f32) {
    let p = pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let (c, r, w) = (rect.center(), size / 2.0 - 10.0, 15.0);
    ui.painter().circle_stroke(c, r, Stroke::new(w, p.accent.gamma_multiply(0.18)));
    let n = 120;
    let pts: Vec<Pos2> = (0..=((n as f32 * frac.clamp(0.0, 1.0)) as usize))
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    if pts.len() > 1 {
        ui.painter().add(Shape::line(pts.clone(), Stroke::new(w, p.accent)));
        for q in [pts[0], *pts.last().unwrap()] {
            ui.painter().circle_filled(q, w / 2.0, p.accent);
        }
    }
    let big = FontId::new(28.0, FontFamily::Name("bold".into()));
    ui.painter().text(c - vec2(0.0, 6.0), Align2::CENTER_CENTER, format!("{:.0} %", frac * 100.0), big, p.text);
    ui.painter().text(c + vec2(0.0, 18.0), Align2::CENTER_CENTER, "optimisé", FontId::proportional(12.0), p.text2);
}

fn separator(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.left()..=r.right(), r.top(), Stroke::new(1.0, pal().sep));
    ui.add_space(1.0);
}

/// Libellé aligné à gauche dans une colonne de largeur fixe.
fn fixed(ui: &mut Ui, width: f32, text: RichText) {
    let w = ui.label(text).rect.width();
    ui.add_space((width - w).max(0.0));
}

/// Ligne de réglage: titre, sous-titre, contrôle à droite.
fn row(ui: &mut Ui, title: &str, sub: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) -> Response {
    ui.horizontal(|ui| {
        ui.set_min_height(46.0);
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(title).size(14.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                sub(ui)
            });
        });
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    })
    .response
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(16.0);
    ui.label(bold(title, 15.0));
    ui.add_space(4.0);
}

/// Tuile d'action rapide.
fn tile(ui: &mut Ui, icon: &str, title: &str, sub: &str) -> bool {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::click());
    let lift = ui.ctx().animate_bool_responsive(resp.id, resp.hovered()) * 2.0;
    let rect = rect.translate(vec2(0.0, -lift));
    ui.painter().rect_filled(rect.translate(vec2(0.0, 1.0)), 14.0, Color32::from_black_alpha(p.shadow / 2 + 4));
    ui.painter().rect_filled(rect, 14.0, p.card);
    focus_ring(ui, &resp, rect, 14.0);
    let ic = Rect::from_min_size(rect.min + vec2(16.0, 16.0), vec2(34.0, 34.0));
    ui.painter().text(ic.center(), Align2::CENTER_CENTER, icon, FontId::proportional(20.0), p.accent);
    let tf = FontId::new(14.5, FontFamily::Name("bold".into()));
    ui.painter().text(rect.min + vec2(16.0, 60.0), Align2::LEFT_TOP, title, tf, p.text);
    ui.painter().text(rect.min + vec2(16.0, 78.0), Align2::LEFT_TOP, sub, FontId::proportional(12.0), p.text2);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn metric(ui: &mut Ui, label: &str, before: Option<f64>, now: Option<f64>, unit: &str, dec: usize) {
    let p = pal();
    ui.label(muted(label));
    let fmt = |v: f64| format!("{v:.dec$}{unit}");
    ui.label(bold(now.map_or("…".into(), fmt), 26.0));
    match (before, now) {
        (Some(b), Some(n)) => {
            let d = n - b;
            let c = if d <= 0.0 { p.green } else { p.orange };
            let arrow = if d <= 0.0 { "▼ " } else { "▲ " };
            ui.label(RichText::new(format!("{arrow}{} depuis avant ({})", fmt(d.abs()), fmt(b))).size(12.0).color(c));
        }
        _ => {
            ui.label(muted("avant: —"));
        }
    }
}

fn paint_background(ui: &Ui) {
    let p = pal();
    let r = ui.max_rect();
    // Avec le flou natif, le fond laisse voir le bureau flouté par Windows.
    let k = if BLUR.load(Ordering::Relaxed) { 0.45 } else { 1.0 };
    ui.painter().rect_filled(r, 0.0, p.bg.gamma_multiply(k));
    let (w, h) = (r.width(), r.height());
    for (c, (fx, fy, fr)) in p.blobs.iter().zip([(0.12, 0.1, 0.55), (0.92, 0.22, 0.5), (0.55, 0.95, 0.6), (0.3, 0.6, 0.35)]) {
        ui.painter().add(glass::blob(r.min + vec2(w * fx, h * fy), w.max(h) * fr, c.gamma_multiply(k)));
    }
}

/// Active le flou acrylique de Windows 11 derrière la fenêtre. Faux si indisponible.
#[cfg(windows)]
fn set_backdrop(hwnd: isize, on: bool, dark: bool) -> bool {
    use windows_sys::Win32::{Graphics::Dwm::*, UI::Controls::MARGINS};
    let hwnd = hwnd as windows_sys::Win32::Foundation::HWND;
    let m = if on { -1 } else { 0 };
    let margins = MARGINS { cxLeftWidth: m, cxRightWidth: m, cyTopHeight: m, cyBottomHeight: m };
    let (dark, kind) = (dark as i32, if on { 3i32 } else { 1 }); // DWMSBT_TRANSIENTWINDOW (acrylique) / DWMSBT_NONE
    // SAFETY: hwnd est la fenêtre de l'application; pointeurs vers des locales de la taille annoncée.
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, (&dark as *const i32).cast(), 4); // DWMWA_USE_IMMERSIVE_DARK_MODE
        DwmExtendFrameIntoClientArea(hwnd, &margins);
        DwmSetWindowAttribute(hwnd, 38, (&kind as *const i32).cast(), 4) == 0 // DWMWA_SYSTEMBACKDROP_TYPE
    }
}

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
    Done(Option<String>),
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
                Msg::Ping(i, v) => self.ping[i] = Some(v),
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

// ---------- Pages ----------

impl App {
    fn page_home(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        let (ok, total) = self.applied();
        let overlay_on = self.overlay_running();
        // Réglages remis à leur valeur d'origine par Windows (souvent après une mise à jour).
        let saved: Vec<String> = backup_ids(&self.backup).into_iter().map(|x| x.0).collect();
        let reverted: Vec<String> = self.rows.iter().filter(|r| r.supported && r.ok < r.n && saved.contains(&r.id)).map(|r| r.id.clone()).collect();
        if !reverted.is_empty() {
            card_with(ui, 18.0, 14, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("⚠").size(20.0).color(p.orange));
                    ui.vertical(|ui| {
                        ui.label(bold(format!("{} réglage(s) ont été annulés par Windows", reverted.len()), 14.5));
                        ui.label(muted(format!("Souvent après une mise à jour. Concernés: {}", reverted.join(", "))));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Réappliquer", Kind::Primary).clicked() {
                            *act = Some(Act::Apply(reverted.clone()));
                        }
                    });
                });
            });
            ui.add_space(8.0);
        }
        ui.columns(4, |c| {
            if tile(&mut c[0], "⚡", "Optimiser", &format!("Profil {}", PROFILE_NAMES[self.profile])) {
                *act = Some(self.confirm_profile());
            }
            let sub = self.estimate.map_or("Temporaires et caches".into(), |e| format!("{:.0} Mo à libérer", e as f64 / 1e6));
            if tile(&mut c[1], "🗑", "Nettoyer", &sub) {
                self.page = Page::Clean;
                *act = Some(Act::Estimate);
            }
            if tile(&mut c[2], "🌐", "Tester le DNS", "Trouver le plus rapide") {
                self.page = Page::Network;
                *act = Some(Act::DnsTest);
            }
            let sub = if overlay_on { format!("Actif · {}", self.ocfg.hotkey) } else { "Désactivé".into() };
            if tile(&mut c[3], "📊", "Overlay", &sub) {
                *act = Some(Act::Overlay(!overlay_on));
            }
        });
        ui.add_space(8.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                ui.label(bold("Ce PC", 17.0));
                ui.add_space(6.0);
                let i = self.info.as_ref();
                let f = |s: Option<String>| s.unwrap_or("…".into());
                for (k, v) in [
                    ("Système", f(i.map(|i| i.os.clone()))),
                    ("Processeur", f(i.map(|i| i.cpu.clone()))),
                    ("Carte graphique", f(i.map(|i| i.gpu.clone()))),
                    ("Mémoire", f(i.map(|i| format!("{:.0} Go", i.ram_gb)))),
                    ("Alimentation", f(i.map(|i| i.plan.clone()))),
                ] {
                    ui.horizontal(|ui| {
                        fixed(ui, 118.0, muted(k));
                        ui.label(RichText::new(v).size(13.5));
                    });
                }
            });
            card(&mut cols[1], |ui| {
                ui.horizontal(|ui| {
                    ring(ui, if total > 0 { ok as f32 / total as f32 } else { 0.0 }, 156.0);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add_space(20.0);
                        ui.label(bold(format!("{ok} sur {total}"), 24.0));
                        ui.label(muted("réglages appliqués"));
                        ui.add_space(8.0);
                        ui.label(muted(format!("{} élément(s) sauvegardé(s)", backup_ids(&self.backup).len())));
                    });
                });
            });
        });

        section(ui, "Optimiser en un clic");
        card(ui, |ui| {
            segmented(ui, "profil", &mut self.profile, &PROFILE_NAMES, 132.0);
            ui.add_space(4.0);
            let (pname, _, _, desc) = tweaks::PROFILES[self.profile];
            ui.label(muted(format!("{} — {} réglages.", capitalize(desc), self.profile_count(pname))));
            ui.add_space(4.0);
            separator(ui);
            row(
                ui,
                "Créer un point de restauration Windows avant",
                |ui| {
                    ui.label(muted("Recommandé. Permet de tout annuler depuis Windows en cas de souci."));
                },
                |ui| {
                    if toggle(ui, self.restore_point).clicked() {
                        self.restore_point = !self.restore_point;
                    }
                },
            );
            separator(ui);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if pill(ui, "Optimiser", Kind::Primary).clicked() {
                    *act = Some(self.confirm_profile());
                }
                if pill(ui, "Tout restaurer", Kind::Glass).clicked() {
                    *act = Some(confirm_restore_all());
                }
            });
        });

        section(ui, "Avant / après (au repos)");
        card(ui, |ui| {
            let b = self.before.as_ref().map(|x| x.1);
            let now = self.now;
            ui.columns(3, |cols| {
                metric(&mut cols[0], "Processus", b.map(|m| m.processes as f64), now.map(|m| m.processes as f64), "", 0);
                metric(&mut cols[1], "Charge CPU", b.map(|m| m.cpu_pct as f64), now.map(|m| m.cpu_pct as f64), " %", 1);
                metric(&mut cols[2], "RAM utilisée", b.map(|m| m.ram_used_gb), now.map(|m| m.ram_used_gb), " Go", 1);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(muted(match &self.before {
                    Some((d, _)) => format!("« Avant » mesuré le {d}, juste avant la première optimisation."),
                    None => "La mesure « avant » sera prise automatiquement à la première optimisation.".into(),
                }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Mesurer", Kind::Glass).clicked() {
                        *act = Some(Act::Measure);
                    }
                });
            });
        });
    }

    /// Catégories dans l'ordre du catalogue.
    fn tweak_cats(&self) -> Vec<&'static str> {
        let mut cats: Vec<&'static str> = vec![];
        for r in &self.rows {
            let c = tweaks::category(&r.id);
            if !cats.contains(&c) {
                cats.push(c);
            }
        }
        cats
    }

    /// Onglets de la page Optimisations: « Tout », puis chaque catégorie avec réglages actifs / total.
    fn tweak_tabs(&self) -> Vec<String> {
        let count = |c: Option<&str>| {
            let rows = self.rows.iter().filter(|r| c.is_none_or(|c| tweaks::category(&r.id) == c));
            let (on, n) = rows.fold((0, 0), |(on, n), r| (on + (r.ok > 0) as usize, n + 1));
            format!("{on}/{n}")
        };
        let mut v = vec![format!("Tout  {}", count(None))];
        v.extend(self.tweak_cats().into_iter().map(|c| format!("{c}  {}", count(Some(c)))));
        v
    }

    /// Optimisations: colonne de catégories à gauche, réglages à droite.
    fn page_tweaks(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        let tabs = self.tweak_tabs();
        let mut tab = self.sub[Page::Tweaks as usize].min(tabs.len() - 1);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(210.0);
                card_with(ui, 14.0, 6, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (i, t) in tabs.iter().enumerate() {
                        let (label, count) = t.split_once("  ").unwrap_or((t, ""));
                        let sel = tab == i && self.search.is_empty();
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                        if sel {
                            ui.painter().rect_filled(r, 8.0, p.accent);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 8.0, p.fill);
                        }
                        focus_ring(ui, &resp, r, 8.0);
                        let c = if sel { Color32::WHITE } else { p.text };
                        let font = if sel { FontId::new(13.0, FontFamily::Name("bold".into())) } else { FontId::proportional(13.0) };
                        ui.painter().text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, label, font, c);
                        ui.painter().text(r.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, count, FontId::proportional(12.5), if sel { c } else { p.text2 });
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            tab = i;
                            self.search.clear();
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width() - 10.0); // marge pour la barre de défilement
                self.tweak_list(ui, act, tab)
            });
        });
        self.sub[Page::Tweaks as usize] = tab;
    }

    fn tweak_list(&mut self, ui: &mut Ui, act: &mut Option<Act>, tab: usize) {
        let p = pal();
        const FILTERS: [(Filter, &str); 6] = [
            (Filter::All, "Tous"),
            (Filter::On, "Actifs"),
            (Filter::Off, "Inactifs"),
            (Filter::Safe, "● Sûrs"),
            (Filter::Advanced, "▲ Avancés"),
            (Filter::Risky, "◆ Risqués"),
        ];
        let mut f = FILTERS.iter().position(|x| x.0 == self.filter).unwrap_or(0);
        let labels: Vec<String> = FILTERS.iter().map(|x| x.1.to_string()).collect();
        if tabbar(ui, Id::unique("tweak_filter"), &mut f, &labels) {
            self.filter = FILTERS[f].0;
        }
        let q = self.search.to_lowercase();
        let filter = self.filter;
        let keep = |r: &Row| {
            (q.is_empty() || r.name.to_lowercase().contains(&q) || r.id.to_lowercase().contains(&q))
                && match filter {
                    Filter::All => true,
                    Filter::On => r.ok > 0,
                    Filter::Off => r.ok == 0,
                    Filter::Safe => r.risk == 1,
                    Filter::Advanced => r.risk == 2,
                    Filter::Risky => r.risk >= 3,
                }
        };
        let mut cats = self.tweak_cats();
        if q.is_empty() && tab > 0 && tab <= cats.len() {
            cats = vec![cats[tab - 1]];
        }
        let mut shown = 0;
        for cat in cats {
            let rows: Vec<&Row> = self.rows.iter().filter(|r| tweaks::category(&r.id) == cat && keep(r)).collect();
            if rows.is_empty() {
                continue;
            }
            shown += rows.len();
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(bold(cat, 15.0));
                let off: Vec<String> = rows.iter().filter(|r| r.supported && r.ok < r.n && (1..3).contains(&r.risk)).map(|r| r.id.clone()).collect();
                if !off.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let l = ui
                            .add(egui::Label::new(RichText::new("Tout activer").size(12.5).color(p.accent)).sense(Sense::click()))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Active les réglages sûrs et avancés de cette catégorie (pas les risqués).");
                        if l.clicked() {
                            *act = Some(Act::Apply(off));
                        }
                    });
                }
            });
            card(ui, |ui| {
                for (i, r) in rows.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    let on = r.ok > 0;
                    let resp = row(
                        ui,
                        &r.name,
                        |ui| {
                            ui.label(muted(&r.id));
                            risk_badge(ui, r.risk);
                            if !r.supported {
                                ui.label(muted("non pris en charge par cette version de Windows"));
                            } else if on && r.ok < r.n {
                                ui.label(RichText::new(format!("partiel ({}/{})", r.ok, r.n)).size(12.0).color(p.orange));
                            }
                        },
                        |ui| {
                            ui.add_enabled_ui(r.supported, |ui| {
                                if toggle(ui, on).clicked() {
                                    let ids = vec![r.id.clone()];
                                    *act = Some(if on {
                                        Act::Restore(ids)
                                    } else if r.risk >= 3 {
                                        Act::Confirm(Confirm {
                                            title: "Réglage risqué".into(),
                                            body: format!(
                                                "« {} »\n\nCe réglage peut réduire la sécurité ou poser problème sur certains matériels. Continuer ?",
                                                r.name
                                            ),
                                            danger: true,
                                            then: Box::new(Act::Apply(ids)),
                                        })
                                    } else {
                                        Act::Apply(ids)
                                    });
                                }
                            });
                        },
                    );
                    resp.on_hover_text(RichText::new(&r.detail).monospace().size(11.5));
                }
            });
        }
        if shown == 0 {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(muted("Aucun réglage ne correspond.")));
        }
    }

    fn page_games(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Games as usize];
        if tab == 2 {
        let state = self.nvidia.clone();
        card(ui, |ui| {
            row(
                ui,
                "Carte graphique NVIDIA: latence faible et performances max",
                |ui| {
                    ui.label(muted(match &state {
                        None => "Vérification…".to_string(),
                        Some(Ok(_)) => "Profil global du pilote. Désactiver remet les valeurs par défaut du pilote.".to_string(),
                        Some(Err(e)) => format!("Indisponible: {e}. Cartes AMD et Intel: non prises en charge."),
                    }));
                },
                |ui| {
                    let on = matches!(state, Some(Ok(true)));
                    ui.add_enabled_ui(matches!(state, Some(Ok(_))), |ui| {
                        if toggle(ui, on).clicked() {
                            *act = Some(Act::Nvidia(!on));
                        }
                    });
                },
            );
        });
        }
        if tab == 0 {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold("Steam et Epic Games", 16.0));
                    ui.label(muted("Les jeux installés sont détectés automatiquement."));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Détecter les jeux", Kind::Primary).clicked() {
                        *act = Some(Act::Detect);
                    }
                });
            });
        });
        let ids: Vec<String> = backup_ids(&self.backup).into_iter().map(|x| x.0).collect();
        if let Some(games) = &self.games {
            section(ui, &format!("{} jeu(x) trouvé(s)", games.len()));
            card(ui, |ui| {
                if games.is_empty() {
                    ui.label(muted("Aucun jeu Steam ou Epic trouvé. Ajoutez un jeu manuellement ci-dessous."));
                }
                for (i, (name, exe)) in games.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    let id = game_id(exe);
                    let on = ids.contains(&id);
                    row(
                        ui,
                        name,
                        |ui| {
                            ui.label(muted(exe));
                        },
                        |ui| {
                            if toggle(ui, on).clicked() {
                                *act = Some(if on { Act::Restore(vec![id]) } else { Act::Game(exe.clone()) });
                            }
                            if pill(ui, "▶ Jouer", Kind::Primary).on_hover_text("Libère la mémoire, lance le jeu et lui donne la priorité haute").clicked() {
                                *act = Some(Act::Launch(name.clone(), exe.clone()));
                            }
                        },
                    );
                }
            });
        }
        let done: Vec<&String> = ids.iter().filter(|i| i.starts_with("JEU-")).collect();
        if !done.is_empty() {
            section(ui, "Jeux optimisés");
            card(ui, |ui| {
                for (i, id) in done.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    row(
                        ui,
                        id.trim_start_matches("JEU-"),
                        |ui| {
                            ui.label(muted("Priorité haute · GPU performance"));
                        },
                        |ui| {
                            if pill(ui, "Retirer", Kind::Glass).clicked() {
                                *act = Some(Act::Restore(vec![id.to_string()]));
                            }
                        },
                    );
                }
            });
        }
        section(ui, "Ajouter un jeu manuellement");
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.custom_exe)
                        .hint_text(r"C:\Jeux\MonJeu\MonJeu.exe")
                        .desired_width(ui.available_width() - 120.0)
                        .margin(vec2(12.0, 8.0)),
                );
                let path = self.custom_exe.trim().trim_matches('"').to_string();
                let valid = path.to_lowercase().ends_with(".exe") && path.contains('\\');
                if ui.add_enabled_ui(valid, |ui| pill(ui, "Ajouter", Kind::Primary)).inner.clicked() {
                    *act = Some(Act::Game(path));
                    self.custom_exe.clear();
                }
            });
            ui.label(muted("Astuce: clic droit sur le raccourci du jeu > Ouvrir l'emplacement du fichier, puis copiez le chemin de l'exe."));
        });
        }

        if tab == 1 {
        section(ui, "Mode jeu automatique");
        let p = pal();
        let running = self.overlay_running();
        card(ui, |ui| {
            row(
                ui,
                "Activer le mode jeu",
                |ui| {
                    ui.label(muted("Pendant le jeu: plan Performances élevées et applications fermées. Tout revient à la fermeture du jeu."));
                },
                |ui| {
                    if toggle(ui, self.ocfg.game_mode).clicked() {
                        self.ocfg.game_mode = !self.ocfg.game_mode;
                        if self.ocfg.game_mode && !running {
                            *act = Some(Act::Overlay(true)); // le mode jeu tourne dans la tâche de fond
                        }
                    }
                },
            );
            for (title, sub, v) in [
                ("Priorité haute pour le jeu", "Le processeur sert le jeu en premier (seulement pendant la partie).", &mut self.ocfg.boost),
                (
                    "Libérer la mémoire en attente",
                    "Si la mémoire libre passe sous 1 Go: vide le cache « en attente » de Windows (contre les saccades).",
                    &mut self.ocfg.purge_standby,
                ),
            ] {
                separator(ui);
                row(
                    ui,
                    title,
                    |ui| {
                        ui.label(muted(sub));
                    },
                    |ui| {
                        if toggle(ui, *v).clicked() {
                            *v = !*v;
                        }
                    },
                );
            }
            separator(ui);
            ui.add_space(4.0);
            ui.label("Applications à fermer pendant le jeu");
            ui.label(muted("Relancées automatiquement après. Rien n'est fermé si la liste est vide."));
            ui.horizontal_wrapped(|ui| {
                let mut remove = None;
                for (i, a) in self.ocfg.close_apps.iter().enumerate() {
                    if chip(ui, &format!("{a}  ✕"), true) {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove {
                    self.ocfg.close_apps.remove(i);
                }
                for sug in ["discord.exe", "chrome.exe", "msedge.exe", "onedrive.exe", "ms-teams.exe", "spotify.exe"] {
                    if !self.ocfg.close_apps.iter().any(|a| a == sug) && chip(ui, &format!("+ {sug}"), false) {
                        self.ocfg.close_apps.push(sug.into());
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.close_input).hint_text("autre.exe").desired_width(200.0).margin(vec2(12.0, 8.0)));
                let name = self.close_input.trim().to_lowercase();
                let valid = name.ends_with(".exe") && !name.contains(['\\', '/']) && !self.ocfg.close_apps.contains(&name);
                if ui.add_enabled_ui(valid, |ui| pill(ui, "Ajouter", Kind::Glass)).inner.clicked() {
                    self.ocfg.close_apps.push(name);
                    self.close_input.clear();
                }
            });
            separator(ui);
            ui.add_space(4.0);
            let n = self.ocfg.game_exes.len();
            let list = if n == 0 { "aucun: lancez « Détecter les jeux » ci-dessus.".to_string() } else { self.ocfg.game_exes.join(", ") };
            ui.label(muted(format!("Jeux surveillés ({n}): {list}")));
            if self.ocfg.game_mode && !running {
                ui.label(RichText::new("La tâche de fond est arrêtée: le mode jeu ne fonctionnera pas (page Overlay).").size(12.0).color(p.orange));
            }
        });
        }
    }

    fn onboarding(&mut self, ctx: &egui::Context, act: &mut Option<Act>) {
        let usage = self.onboard.as_ref().map_or(0, |o| o.usage);
        let profile = [1, 2, 0][usage.min(2)]; // compétition, streaming, polyvalent
        let count = self.profile_count(tweaks::PROFILES[profile].0);
        let logo = self.logo.id();
        let Some(ob) = &mut self.onboard else { return };
        let mut finish: Option<bool> = None;
        let modal = egui::Modal::new(Id::unique("onboard")).backdrop_color(Color32::from_black_alpha(110)).frame(Frame::new().fill(pal().card).corner_radius(22.0)).show(ctx, |ui| {
            ui.set_width(520.0);
            glass_card(ui, 22.0, 30, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new((logo, vec2(40.0, 40.0))));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(bold("Bienvenue dans optirust", 17.0));
                        ui.label(muted(format!("Étape {} sur 4", ob.step + 1)));
                    });
                });
                ui.add_space(12.0);
                let (title, items, sel): (&str, &[&str], Option<&mut usize>) = match ob.step {
                    0 => ("Vous jouez surtout…", &["En compétition", "En streaming", "Un peu de tout"], Some(&mut ob.usage)),
                    1 => ("Votre PC est…", &["Fixe", "Portable"], Some(&mut ob.laptop)),
                    2 => ("Afficher les performances en jeu ?", &["Oui, l'overlay", "Non"], Some(&mut ob.overlay)),
                    _ => ("C'est prêt", &[], None),
                };
                ui.label(bold(title, 19.0));
                ui.add_space(10.0);
                if let Some(sel) = sel {
                    segmented(ui, "onboard_seg", sel, items, 148.0);
                } else {
                    for line in [
                        format!("Profil recommandé: {} ({count} réglages).", PROFILE_NAMES[profile]),
                        format!("Overlay: {}.", if ob.overlay == 0 { "activé, Shift+F10 en jeu" } else { "désactivé" }),
                        "Mode jeu automatique: activé (priorité haute, mémoire libérée).".to_string(),
                        if ob.laptop == 1 { "Portable: branchez le chargeur pour jouer.".to_string() } else { String::new() },
                    ] {
                        if !line.is_empty() {
                            ui.label(RichText::new(line).size(14.0));
                        }
                    }
                    ui.label(muted("Chaque réglage est sauvegardé et annulable."));
                    ui.label(muted("Defender, Windows Update et le contrôle de compte ne sont jamais touchés."));
                }
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ob.step < 3 {
                        if pill(ui, "Continuer", Kind::Primary).clicked() {
                            ob.step += 1;
                        }
                    } else if pill(ui, "Appliquer le profil", Kind::Primary).clicked() {
                        finish = Some(true);
                    }
                    if pill(ui, if ob.step == 0 { "Plus tard" } else { "Retour" }, Kind::Glass).clicked() {
                        if ob.step == 0 {
                            finish = Some(false);
                        } else {
                            ob.step -= 1;
                        }
                    }
                    if ob.step == 3 && pill(ui, "Terminer sans appliquer", Kind::Glass).clicked() {
                        finish = Some(false);
                    }
                });
            });
        });
        if modal.should_close() && finish.is_none() {
            finish = Some(false);
        }
        let Some(apply) = finish else { return };
        let ob = self.onboard.take().unwrap_or_default();
        self.onboarded = true;
        self.save_prefs();
        if ob.step == 3 {
            self.profile = profile;
            self.ocfg.game_mode = true;
            self.run(Act::Detect);
            if ob.overlay == 0 && !self.overlay_running() {
                self.set_overlay(true);
            }
            if apply {
                *act = Some(self.confirm_profile());
            }
        }
    }

    /// Test de 60 s: réactivité + processeur (thread), puis fluidité d'une scène animée.
    fn bench_card(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        let history = bench::history();
        card(ui, |ui| {
            let Some(b) = &mut self.bench else {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(bold("Test de performance (60 s)", 16.0));
                        ui.label(muted("Sans jeu: réactivité, processeur et fluidité. Lancez-le avant puis après optimisation."));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Lancer le test", Kind::Primary).clicked() {
                            *act = Some(Act::Bench);
                        }
                    });
                });
                return;
            };
            let total = (bench::LATENCY_S + bench::CPU_S + bench::RENDER_S) as f32;
            let el = b.started.elapsed().as_secs_f32();
            ui.label(bold(
                match (&b.cpu, b.render_from) {
                    (None, _) if el < bench::LATENCY_S as f32 => "Test de réactivité… ne touchez à rien",
                    (None, _) => "Test du processeur (tous les cœurs)…",
                    _ => "Test de fluidité de l'affichage…",
                },
                16.0,
            ));
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            ui.painter().rect_filled(bar, 4.0, p.track);
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * (el / total).min(1.0), 8.0)), 4.0, p.accent);
            if b.cpu.is_some() {
                let start = *b.render_from.get_or_insert_with(Instant::now);
                let dt = ui.input(|i| i.unstable_dt);
                if start.elapsed() > Duration::from_millis(500) {
                    b.dts.push(dt); // la première demi-seconde sert de chauffe
                }
                // Scène animée chargée: 400 formes en mouvement.
                let (scene, _) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
                let t = start.elapsed().as_secs_f32();
                let painter = ui.painter().with_clip_rect(scene);
                painter.rect_filled(scene, 14.0, Color32::from_rgb(0x14, 0x1A, 0x28));
                for i in 0..400 {
                    let f = i as f32;
                    let c = scene.center() + vec2((t * 0.7 + f * 0.37).sin() * scene.width() * 0.45, (t * 1.1 + f * 0.61).cos() * scene.height() * 0.42);
                    let col = Color32::from_rgba_unmultiplied((40 + i % 200) as u8, (120 + i % 120) as u8, 255, 90);
                    painter.circle_filled(c, 4.0 + (f * 0.13).sin().abs() * 10.0, col);
                }
                ui.ctx().request_repaint();
                if start.elapsed() >= Duration::from_secs(bench::RENDER_S) {
                    let (fps_avg, fps_low1) = bench::frames(&b.dts);
                    let (latency_avg_us, latency_p99_us, cpu_score) = b.cpu.unwrap_or_default();
                    let r = bench::BenchResult { date: now_utc(), latency_avg_us, latency_p99_us, cpu_score, fps_avg, fps_low1 };
                    let _ = bench::save(&r);
                    self.bench = None;
                    self.notify(format!("Test terminé: {:.0} FPS, réactivité {:.0} µs, processeur {:.0}.", fps_avg, latency_avg_us, cpu_score));
                }
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            }
        });
        if history.is_empty() {
            return;
        }
        let before = self.before.as_ref().map(|(d, _)| d.clone());
        section(ui, "Résultats des tests");
        card(ui, |ui| {
            let first = &history[0];
            ui.horizontal(|ui| {
                for (h, w) in [("Date", 170.0), ("Réactivité", 150.0), ("Processeur", 150.0), ("FPS moy.", 130.0), ("1 % low", 110.0)] {
                    fixed(ui, w, muted(h));
                }
            });
            for r in history.iter().rev() {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(30.0);
                    let d = |now: f64, ref_: f64, higher: bool| {
                        if std::ptr::eq(r, first) || ref_.abs() < f64::EPSILON {
                            return RichText::new("");
                        }
                        let pct = (now - ref_) / ref_ * 100.0;
                        let c = if pct.abs() < 1.0 { p.text2 } else if (pct > 0.0) == higher { p.green } else { p.orange };
                        RichText::new(format!(" {}{pct:.0} %", if pct >= 0.0 { "+" } else { "" })).size(12.0).color(c)
                    };
                    let tag = if before.as_ref().is_some_and(|b| r.date < *b) { " · avant" } else { "" };
                    fixed(ui, 170.0, RichText::new(format!("{}{tag}", r.date.get(..16).unwrap_or(&r.date))).size(13.0));
                    for (txt, delta, w) in [
                        (format!("{:.0} µs", r.latency_avg_us), d(r.latency_avg_us, first.latency_avg_us, false), 150.0),
                        (format!("{:.0}", r.cpu_score), d(r.cpu_score, first.cpu_score, true), 150.0),
                        (format!("{:.0}", r.fps_avg), d(r.fps_avg, first.fps_avg, true), 130.0),
                        (format!("{:.0}", r.fps_low1), d(r.fps_low1, first.fps_low1, true), 110.0),
                    ] {
                        let start = ui.cursor().min.x;
                        ui.label(RichText::new(txt).size(14.0));
                        ui.label(delta);
                        let used = ui.cursor().min.x - start;
                        ui.add_space((w - used).max(0.0));
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(muted("Écarts calculés par rapport au premier test. Réactivité: plus bas = mieux."));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Exporter en image", Kind::Glass).clicked() {
                        *act = Some(Act::BenchImage);
                    }
                });
            });
            self.bench_rect = ui.min_rect().expand(18.0);
        });
    }

    fn page_sessions(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        self.bench_card(ui, act);
        ui.add_space(8.0);
        let sessions = self.sessions.get_or_insert_with(session::list).clone();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold("Enregistrer une partie", 16.0));
                    ui.label(muted(format!(
                        "Tâche de fond active (page Overlay), puis {} en jeu pour démarrer / arrêter.",
                        self.ocfg.record_hotkey
                    )));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Actualiser", Kind::Glass).clicked() {
                        self.sessions = None;
                    }
                });
            });
        });
        if sessions.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(muted("Aucune session enregistrée pour le moment.")));
            return;
        }
        let before_opt = self.before.as_ref().map(|(d, _)| d.replace([':', ' '], "-"));
        let label = |s: &session::Summary| format!("{} · {}", s.game, s.date.get(..16).unwrap_or(&s.date));
        if sessions.len() >= 2 {
            section(ui, "Comparatif");
            let (a, b) = (self.cmp.0.min(sessions.len() - 1), self.cmp.1.min(sessions.len() - 1));
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    for (title, slot, id) in [("Avant", &mut self.cmp.0, "cmp_a"), ("Après", &mut self.cmp.1, "cmp_b")] {
                        ui.label(muted(title));
                        egui::ComboBox::from_id_salt(id).width(240.0).selected_text(label(&sessions[(*slot).min(sessions.len() - 1)])).show_ui(ui, |ui| {
                            for (i, s) in sessions.iter().enumerate() {
                                ui.selectable_value(slot, i, label(s));
                            }
                        });
                        ui.add_space(12.0);
                    }
                });
                ui.add_space(6.0);
                let (sa, sb) = (&sessions[a], &sessions[b]);
                // (libellé, avant, après, unité, plus haut = mieux)
                let lines = [
                    ("FPS moyens", Some(sa.avg_fps), Some(sb.avg_fps), "", true),
                    ("1 % low", Some(sa.low1), Some(sb.low1), "", true),
                    ("Saccades", Some(sa.stutters as f32), Some(sb.stutters as f32), "", false),
                    ("CPU moyen", Some(sa.avg_cpu), Some(sb.avg_cpu), " %", false),
                    ("GPU moyen", sa.avg_gpu, sb.avg_gpu, " %", true),
                    ("Température GPU max", sa.max_gpu_temp, sb.max_gpu_temp, " °C", false),
                    ("Ping moyen", sa.avg_ping, sb.avg_ping, " ms", false),
                ];
                for (name, va, vb, unit, higher) in lines {
                    separator(ui);
                    ui.horizontal(|ui| {
                        ui.set_min_height(32.0);
                        fixed(ui, 200.0, RichText::new(name));
                        let f = |v: Option<f32>| v.map_or("—".into(), |v| format!("{v:.0}{unit}"));
                        fixed(ui, 110.0, muted(f(va)));
                        fixed(ui, 110.0, RichText::new(f(vb)).size(14.0));
                        if let (Some(x), Some(y)) = (va, vb)
                            && x.abs() > f32::EPSILON
                        {
                            let pct = (y - x) / x * 100.0;
                            let good = (pct >= 0.0) == higher;
                            let c = if pct.abs() < 1.0 { p.text2 } else if good { p.green } else { p.orange };
                            ui.label(RichText::new(format!("{}{pct:.0} %", if pct >= 0.0 { "+" } else { "" })).color(c));
                        }
                    });
                }
            });
        }
        section(ui, &format!("{} session(s)", sessions.len()));
        card(ui, |ui| {
            for (i, s) in sessions.iter().enumerate() {
                if i > 0 {
                    separator(ui);
                }
                row(
                    ui,
                    &label(s),
                    |ui| {
                        ui.label(muted(format!(
                            "{:.0} min · {:.0} FPS moy. · 1 % low {:.0} · {} saccade(s)",
                            s.duration_s / 60.0,
                            s.avg_fps,
                            s.low1,
                            s.stutters
                        )));
                        if before_opt.as_ref().is_some_and(|b| s.date.as_str() < b.as_str()) {
                            ui.label(RichText::new("avant optimisation").size(11.5).color(p.orange));
                        }
                    },
                    |ui| {
                        if pill(ui, "Ouvrir", Kind::Glass).on_hover_text(s.path.display().to_string()).clicked() {
                            let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
                            let _ = std::process::Command::new(opener).arg(&s.path).spawn();
                        }
                    },
                );
            }
        });
    }

    fn page_settings(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        section(ui, "Apparence");
        card(ui, |ui| {
            row(
                ui,
                "Thème",
                |ui| {
                    ui.label(muted("« Système » suit le mode clair ou sombre de Windows."));
                },
                |ui| {
                    let mut theme = THEME.load(Ordering::Relaxed) as usize;
                    if segmented(ui, "theme2", &mut theme, &["Système", "Clair", "Sombre"], 90.0) {
                        self.set_theme(theme as u8);
                    }
                },
            );
            separator(ui);
            let blur = BLUR.load(Ordering::Relaxed);
            row(
                ui,
                "Flou natif (Windows 11)",
                |ui| {
                    ui.label(muted("Le bureau transparaît, flouté par Windows, derrière la fenêtre."));
                },
                |ui| {
                    ui.add_enabled_ui(cfg!(windows), |ui| {
                        if toggle(ui, blur).clicked() && !self.set_blur(!blur) && !blur {
                            self.notify("Flou natif indisponible: nécessite Windows 11 22H2 ou plus récent.");
                        }
                    });
                },
            );
        });

        section(ui, "Démarrage");
        card(ui, |ui| {
            let on = self.autostart.unwrap_or(false);
            row(
                ui,
                "Lancer la tâche de fond avec Windows",
                |ui| {
                    ui.label(muted(match self.autostart {
                        None => "Vérification…",
                        Some(_) => "Overlay, raccourcis et mode jeu dès l'ouverture de session (icône près de l'horloge).",
                    }));
                },
                |ui| {
                    ui.add_enabled_ui(self.autostart.is_some() && cfg!(windows), |ui| {
                        if toggle(ui, on).clicked() {
                            *act = Some(Act::Autostart(!on));
                        }
                    });
                },
            );
        });

        section(ui, "Configuration");
        card(ui, |ui| {
            row(
                ui,
                "Exporter",
                |ui| {
                    ui.label(muted(format!("Réglages actifs, overlay et thème dans {}", export_path().display())));
                },
                |ui| {
                    if pill(ui, "Exporter", Kind::Glass).clicked() {
                        *act = Some(Act::Export);
                    }
                },
            );
            separator(ui);
            ui.add_space(4.0);
            ui.label("Importer");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.import_path).desired_width(ui.available_width() - 120.0).margin(vec2(12.0, 8.0)));
                if pill(ui, "Importer", Kind::Primary).clicked() {
                    *act = Some(Act::Import(PathBuf::from(self.import_path.trim().trim_matches('"'))));
                }
            });
            ui.label(muted("Astuce: glissez-déposez un fichier .json sur la fenêtre. Les réglages système demandent confirmation."));
        });

        section(ui, "Assistance");
        card(ui, |ui| {
            row(
                ui,
                "Rapport de diagnostic",
                |ui| {
                    ui.label(muted("Vérifie mesures, droits, pilote et réglages. Envoyez le fichier créé si quelque chose ne marche pas."));
                },
                |ui| {
                    if pill(ui, "Créer", Kind::Glass).clicked() {
                        *act = Some(Act::Diagnostic);
                    }
                },
            );
            separator(ui);
            row(
                ui,
                "Assistant de démarrage",
                |ui| {
                    ui.label(muted("Les 3 questions du premier lancement."));
                },
                |ui| {
                    if pill(ui, "Relancer", Kind::Glass).clicked() {
                        self.onboard = Some(Onboard::default());
                    }
                },
            );
            separator(ui);
            row(
                ui,
                "Signaler un problème",
                |ui| {
                    ui.label(muted("Ouvre un ticket GitHub prérempli avec la version et crash.txt (écrit à côté de l'exe en cas de plantage)."));
                },
                |ui| {
                    if pill(ui, "Signaler", Kind::Glass).clicked() {
                        *act = Some(Act::Report);
                    }
                },
            );
        });

    }

    fn page_updates(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold(format!("optirust {}", env!("CARGO_PKG_VERSION")), 17.0));
                    match &self.update {
                        None if self.restart_ready => ui.label(RichText::new("Changement installé: redémarrez optirust.").color(p.green)),
                        None => ui.label(muted("Depuis les versions publiées sur GitHub.")),
                        Some(Ok(None)) => ui.label(RichText::new("✔ Vous avez la dernière version.").color(p.green)),
                        Some(Ok(Some(r))) => ui.label(
                            RichText::new(format!("Version {} disponible{}.", r.tag, if r.prerelease { " (bêta)" } else { "" })).color(p.accent),
                        ),
                        Some(Err(e)) => ui.label(RichText::new(e).size(12.5).color(p.orange)),
                    };
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.restart_ready {
                        if pill(ui, "Redémarrer", Kind::Primary).clicked() {
                            if let Ok(exe) = std::env::current_exe() {
                                let _ = std::process::Command::new(exe).spawn();
                            }
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    } else if let Some(Ok(Some(r))) = &self.update {
                        if pill(ui, &format!("Installer {}", r.tag), Kind::Primary).clicked() {
                            *act = Some(Act::InstallUpdate(r.clone()));
                        }
                    } else if pill(ui, "Rechercher", Kind::Glass).clicked() {
                        *act = Some(Act::CheckUpdate);
                    }
                });
            });
        });

        if let Some(Ok(Some(r))) = &self.update {
            section(ui, &format!("Nouveautés de {}", r.tag));
            card(ui, |ui| {
                let notes = r.notes.trim();
                ui.label(if notes.is_empty() { muted("Pas de notes pour cette version.") } else { RichText::new(notes).size(13.5) });
            });
        }

        section(ui, "Options");
        card(ui, |ui| {
            let mut changed = false;
            for (n, (title, sub, v)) in [
                ("Vérifier au démarrage", "Une notification signale chaque nouvelle version. Rien n'est installé sans votre clic.", &mut self.auto_check),
                ("Canal bêta", "Recevoir aussi les versions de test, avant tout le monde. Moins stables.", &mut self.beta),
            ]
            .into_iter()
            .enumerate()
            {
                if n > 0 {
                    separator(ui);
                }
                row(
                    ui,
                    title,
                    |ui| {
                        ui.label(muted(sub));
                    },
                    |ui| {
                        if toggle(ui, *v).clicked() {
                            *v = !*v;
                            changed = true;
                        }
                    },
                );
            }
            if changed {
                self.update = None;
                self.save_prefs();
            }
        });

        section(ui, "Version précédente");
        card(ui, |ui| {
            let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).unwrap_or_default();
            let has = agent::has_backup(&dir);
            row(
                ui,
                "Revenir en arrière",
                |ui| {
                    ui.label(muted(if has {
                        "Remet la version d'avant la dernière mise à jour. Recliquez pour revenir à la nouvelle."
                    } else {
                        "Disponible après une première mise à jour."
                    }));
                },
                |ui| {
                    ui.add_enabled_ui(has && !self.restart_ready, |ui| {
                        if pill(ui, "Revenir", Kind::Glass).clicked() {
                            *act = Some(Act::Confirm(Confirm {
                                title: "Revenir à la version précédente ?".into(),
                                body: "optirust devra redémarrer. Vos réglages et sauvegardes sont conservés.".into(),
                                danger: false,
                                then: Box::new(Act::Rollback),
                            }));
                        }
                    });
                },
            );
        });
        ui.label(muted("Publier: montez `version` dans Cargo.toml et envoyez sur main, GitHub publie seul. Version « 0.3.0-beta » = canal bêta."));
    }

    fn page_overlay(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Overlay as usize];
        let p = pal();
        let running = self.overlay_running();
        let full = ui.available_width();
        let left_w = (full * 0.52).clamp(420.0, (full - 300.0).max(420.0));
        let mut preview = OverlayCfg::default();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                if tab == 0 {
                card(ui, |ui| {
                    row(
                        ui,
                        "Overlay et tâche de fond",
                        |ui| {
                            let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4.0, if running { p.green } else { p.text2 });
                            ui.label(muted(if running { "Actif (icône près de l'horloge)" } else { "Arrêté" }));
                        },
                        |ui| {
                            if toggle(ui, running).clicked() {
                                *act = Some(Act::Overlay(!running));
                            }
                        },
                    );
                    for (slot, title, sub) in [
                        (0u8, "Raccourci afficher / masquer", "Fonctionne même quand le jeu a le focus."),
                        (1, "Raccourci enregistrer une session", "Pastille rouge pendant l'enregistrement."),
                        (2, "Raccourci boost", "Libère la mémoire en attente en jeu, sans ouvrir optirust."),
                    ] {
                        separator(ui);
                        ui.horizontal(|ui| {
                            ui.set_min_height(46.0);
                            ui.vertical(|ui| {
                                ui.add_space(4.0);
                                ui.label(title);
                                ui.label(muted(sub));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if self.capturing == Some(slot) {
                                    if pill(ui, "Annuler", Kind::Glass).clicked() {
                                        self.capturing = None;
                                    }
                                    ui.label(RichText::new("Appuyez sur la combinaison…").color(p.accent));
                                } else {
                                    if pill(ui, "Modifier", Kind::Glass).clicked() {
                                        self.capturing = Some(slot);
                                        self.hotkey_error = None;
                                    }
                                    let keys = self.ocfg.hotkey_slot(slot).clone();
                                    for k in keys.split('+').collect::<Vec<_>>().iter().rev() {
                                        keycap(ui, k);
                                    }
                                }
                            });
                        });
                    }
                    if let Some(e) = &self.hotkey_error {
                        ui.label(RichText::new(e).size(12.0).color(p.red));
                    }
                    separator(ui);
                    row(
                        ui,
                        "Seulement en jeu",
                        |ui| {
                            ui.label(muted("Masqué hors des jeux détectés (page Jeux) ou ayant un profil."));
                        },
                        |ui| {
                            if toggle(ui, self.ocfg.only_in_game).clicked() {
                                self.ocfg.only_in_game = !self.ocfg.only_in_game;
                            }
                        },
                    );
                    ui.horizontal(|ui| {
                        fixed(ui, 140.0, RichText::new("Rafraîchissement"));
                        ui.add(egui::Slider::new(&mut self.ocfg.interval_ms, 100..=2000).suffix(" ms"));
                    });
                    separator(ui);
                    let placing = self.ocfg.place_mode;
                    row(
                        ui,
                        "Placer à la souris",
                        |ui| {
                            ui.label(muted(if placing {
                                "Glissez l'overlay à l'écran, puis clic droit dessus (ou Valider)."
                            } else {
                                "Déplacez l'overlay directement à l'écran."
                            }));
                        },
                        |ui| {
                            let label = if self.ocfg.place_mode { "Valider" } else { "Placer" };
                            if pill(ui, label, if self.ocfg.place_mode { Kind::Primary } else { Kind::Glass }).clicked() {
                                self.ocfg.place_mode = !self.ocfg.place_mode;
                                if self.ocfg.place_mode && !running {
                                    *act = Some(Act::Overlay(true));
                                }
                            }
                        },
                    );
                });
                }

                if tab == 3 {
                section(ui, "Lecture en cours (Spotify, navigateur…)");
                card(ui, |ui| {
                    row(
                        ui,
                        "Afficher le morceau quand il change",
                        |ui| {
                            ui.label(muted("Pochette, titre, artiste, boutons précédent / pause / suivant et progression. Fonctionne avec la tâche de fond active."));
                        },
                        |ui| {
                            if toggle(ui, self.ocfg.media_flyout).clicked() {
                                self.ocfg.media_flyout = !self.ocfg.media_flyout;
                                if self.ocfg.media_flyout && !self.overlay_running() {
                                    *act = Some(Act::Overlay(true));
                                }
                            }
                        },
                    );
                    separator(ui);
                    ui.add_enabled_ui(self.ocfg.media_flyout, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Position");
                            for (i, label) in ["Haut gauche", "Haut centre", "Haut droite", "Bas gauche", "Bas centre", "Bas droite"].iter().enumerate() {
                                if chip(ui, label, self.ocfg.media_pos == i as u8) {
                                    self.ocfg.media_pos = i as u8;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Durée");
                            ui.add(egui::Slider::new(&mut self.ocfg.media_secs, 2..=15).suffix(" s"));
                        });
                    });
                });
                }

                if tab == 1 || tab == 2 {
                section(ui, "Profil");
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if chip(ui, "Global", self.oprofile.is_none()) {
                            self.oprofile = None;
                        }
                        for k in self.ocfg.games.keys().cloned().collect::<Vec<_>>() {
                            if chip(ui, k.trim_end_matches(".exe"), self.oprofile.as_ref() == Some(&k)) {
                                self.oprofile = Some(k);
                            }
                        }
                    });
                    let free: Vec<String> = self.ocfg.game_exes.iter().filter(|g| !self.ocfg.games.contains_key(*g)).cloned().collect();
                    ui.horizontal(|ui| {
                        if free.is_empty() {
                            ui.label(muted("Détectez vos jeux (page Jeux) pour créer un profil par jeu."));
                        } else {
                            egui::ComboBox::from_id_salt("add_profile").selected_text("＋ Profil pour un jeu…").width(220.0).show_ui(ui, |ui| {
                                for g in &free {
                                    if ui.selectable_label(false, g).clicked() {
                                        let mut prof = self.ocfg.clone();
                                        (prof.games, prof.game_exes, prof.close_apps) = Default::default();
                                        self.ocfg.games.insert(g.clone(), prof);
                                        self.oprofile = Some(g.clone());
                                    }
                                }
                            });
                        }
                        if let Some(k) = self.oprofile.clone() {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pill(ui, "Supprimer ce profil", Kind::Glass).clicked() {
                                    self.ocfg.games.remove(&k);
                                    self.oprofile = None;
                                }
                            });
                        }
                    });
                    ui.label(muted(match &self.oprofile {
                        None => "Réglages ci-dessous utilisés pour tous les jeux sans profil.".to_string(),
                        Some(k) => format!("Réglages ci-dessous utilisés quand {k} est au premier plan."),
                    }));
                });
                }
                let oc = match self.oprofile.as_ref().filter(|k| self.ocfg.games.contains_key(*k)) {
                    Some(k) => self.ocfg.games.get_mut(k).expect("profil vérifié"),
                    None => &mut self.ocfg,
                };
                if (tab == 1 || tab == 2)
                    && let Some(k) = &self.oprofile
                {
                    section(ui, &format!("Mode jeu pour {}", k.trim_end_matches(".exe")));
                    card(ui, |ui| {
                        for (n, (title, v)) in [("Priorité haute", &mut oc.boost), ("Libérer la mémoire en attente", &mut oc.purge_standby)].into_iter().enumerate() {
                            if n > 0 {
                                separator(ui);
                            }
                            row(ui, title, |ui| {
                                ui.label(muted("Appliqué automatiquement quand ce jeu se lance (mode jeu activé)."));
                            }, |ui| {
                                if toggle(ui, *v).clicked() {
                                    *v = !*v;
                                }
                            });
                        }
                    });
                }

                if tab == 1 {
                section(ui, "Position");
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        // Mini écran: un clic sur un coin place l'overlay.
                        let (scr, _) = ui.allocate_exact_size(vec2(150.0, 86.0), Sense::hover());
                        paint_glass(ui, scr, 10.0, p.glass_hi, p.hl);
                        for c in 0..4u8 {
                            let x = if c % 2 == 0 { scr.left() + 22.0 } else { scr.right() - 22.0 };
                            let y = if c < 2 { scr.top() + 18.0 } else { scr.bottom() - 18.0 };
                            let r = Rect::from_center_size(pos2(x, y), vec2(30.0, 20.0));
                            let resp = ui.interact(r, ui.scope_id().with(("corner", c)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                            let fill = if oc.corner == c {
                                p.accent
                            } else if resp.hovered() {
                                p.accent.gamma_multiply(0.4)
                            } else {
                                p.track
                            };
                            ui.painter().rect_filled(r, 5.0, fill);
                            if resp.clicked() {
                                oc.corner = c;
                            }
                        }
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.label(muted("Décalage horizontal"));
                            ui.add(egui::Slider::new(&mut oc.offset[0], 0.0..=400.0).suffix(" px"));
                            ui.label(muted("Décalage vertical"));
                            ui.add(egui::Slider::new(&mut oc.offset[1], 0.0..=400.0).suffix(" px"));
                        });
                    });
                });

                section(ui, "Apparence");
                card(ui, |ui| {
                    let mut layout = oc.horizontal as usize;
                    if segmented(ui, "disposition", &mut layout, &["Vertical", "Horizontal"], 120.0) {
                        oc.horizontal = layout == 1;
                    }
                    ui.add_space(4.0);
                    let slider = |ui: &mut Ui, label: &str, w: egui::Slider| {
                        ui.horizontal(|ui| {
                            fixed(ui, 140.0, RichText::new(label));
                            ui.add(w);
                        });
                    };
                    slider(ui, "Taille", egui::Slider::new(&mut oc.scale, 0.6..=2.5).fixed_decimals(2).suffix("×"));
                    slider(ui, "Arrondi", egui::Slider::new(&mut oc.radius, 0.0..=30.0).suffix(" px"));
                    let mut opacity = oc.bg[3] as f32 / 2.55;
                    slider(ui, "Opacité du fond", egui::Slider::new(&mut opacity, 0.0..=100.0).fixed_decimals(0).suffix(" %"));
                    oc.bg[3] = (opacity * 2.55).round() as u8;
                    slider(ui, "Objectif FPS", egui::Slider::new(&mut oc.fps_target, 30..=360).suffix(" FPS"));
                    slider(ui, "Alerte GPU (0 = jamais)", egui::Slider::new(&mut oc.alert_temp, 0..=100).suffix(" °C"));
                    ui.horizontal(|ui| {
                        fixed(ui, 140.0, RichText::new("Couleurs"));
                        let mut bg = [oc.bg[0], oc.bg[1], oc.bg[2]];
                        egui::color_picker::color_edit_button_srgb(ui, &mut bg).on_hover_text("Fond");
                        oc.bg[..3].copy_from_slice(&bg);
                        egui::color_picker::color_edit_button_srgb(ui, &mut oc.text).on_hover_text("Texte");
                        egui::color_picker::color_edit_button_srgb(ui, &mut oc.accent).on_hover_text("Graphique");
                        ui.label(muted("fond · texte · graphique"));
                    });
                    separator(ui);
                    for (label, sub, v) in [
                        ("Effet verre", "Reflet et liseré lumineux", &mut oc.glass),
                        ("Étiquettes", "FPS, CPU, GPU… devant chaque valeur", &mut oc.labels),
                        ("Graphique des temps d'image", "Repère les saccades d'un coup d'œil", &mut oc.graph),
                        ("Graphique des températures", "GPU (sinon processeur) sur la dernière minute, avec le seuil d'alerte", &mut oc.temp_graph),
                        ("Couleur selon les FPS", "Vert si l'objectif est atteint, puis orange, puis rouge", &mut oc.color_fps),
                        ("Alerte chute de FPS", "Cadre rouge clignotant sous la moitié de l'objectif", &mut oc.alert_fps),
                    ] {
                        row(
                            ui,
                            label,
                            |ui| {
                                ui.label(muted(sub));
                            },
                            |ui| {
                                if toggle(ui, *v).clicked() {
                                    *v = !*v;
                                }
                            },
                        );
                    }
                });
                }

                if tab == 2 {
                section(ui, "Mesures affichées");
                card(ui, |ui| {
                    let n = oc.metrics.len();
                    let mut swap = None;
                    for i in 0..n {
                        if i > 0 {
                            separator(ui);
                        }
                        let (m, on) = oc.metrics[i];
                        row(
                            ui,
                            m.title(),
                            |ui| {
                                ui.label(muted(m.label()));
                            },
                            |ui| {
                                if toggle(ui, on).clicked() {
                                    oc.metrics[i].1 = !on;
                                }
                                ui.add_space(6.0);
                                if ui.add_enabled(i + 1 < n, egui::Button::new("↓").frame(false)).on_hover_text("Descendre").clicked() {
                                    swap = Some((i, i + 1));
                                }
                                if ui.add_enabled(i > 0, egui::Button::new("↑").frame(false)).on_hover_text("Monter").clicked() {
                                    swap = Some((i, i - 1));
                                }
                            },
                        );
                    }
                    if let Some((a, b)) = swap {
                        oc.metrics.swap(a, b);
                    }
                });
                }
                if tab == 0 {
                ui.add_space(10.0);
                if pill(ui, "Réinitialiser l'overlay", Kind::Glass).clicked() {
                    oc.reset_look();
                }
                }
                preview = oc.clone();
            });

            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.label(bold("Aperçu", 15.0));
                let w = ui.available_width();
                let (screen, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0), Sense::hover());
                // Scène de jeu factice derrière l'overlay.
                ui.painter().rect_filled(screen, 14.0, Color32::from_rgb(0x1A, 0x22, 0x33));
                let clip = ui.painter().with_clip_rect(screen.shrink(2.0));
                clip.add(glass::blob(screen.left_bottom() + vec2(w * 0.2, -10.0), w * 0.55, Color32::from_rgba_unmultiplied(255, 120, 40, 120)));
                clip.add(glass::blob(screen.right_top() + vec2(-w * 0.25, 20.0), w * 0.5, Color32::from_rgba_unmultiplied(40, 120, 255, 130)));
                clip.add(glass::blob(screen.center(), w * 0.3, Color32::from_rgba_unmultiplied(120, 220, 160, 60)));
                ui.painter().rect_stroke(screen, 14.0, Stroke::new(1.0, p.rim), egui::StrokeKind::Inside);
                ui.painter().text(screen.right_bottom() + vec2(-14.0, -12.0), Align2::RIGHT_BOTTOM, "Aperçu en direct", FontId::proportional(12.0), Color32::from_white_alpha(200));
                // Aperçu à l'échelle d'un écran 1920 px de large (agrandi pour rester lisible).
                let k = (w / 1920.0 * 2.2).clamp(0.45, 1.0);
                let mut cfg = preview.clone();
                cfg.scale *= k;
                let off = vec2(cfg.offset[0], cfg.offset[1]) * w / 1920.0 + vec2(10.0, 10.0);
                let size = self.preview_size;
                let x = if cfg.corner.is_multiple_of(2) { screen.left() + off.x } else { screen.right() - off.x - size.x };
                let y = if cfg.corner < 2 { screen.top() + off.y } else { screen.bottom() - off.y - size.y };
                let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, y), vec2(600.0, 600.0))));
                child.set_clip_rect(screen);
                self.preview_size = overlay::draw(&mut child, &cfg, &Sample::demo(self.started.elapsed().as_secs_f64()));
                ui.ctx().request_repaint_after(Duration::from_millis(cfg.interval_ms as u64));
                ui.add_space(8.0);
                card_with(ui, 18.0, 14, |ui| {
                    ui.label(bold("Bon à savoir", 14.0));
                    for t in [
                        "Jeu en mode « plein écran fenêtré » (borderless) ou fenêtré: un jeu en plein écran exclusif passe au-dessus de toute fenêtre.",
                        "Le réglage GAME-04 force le plein écran exclusif: désactivez-le si l'overlay n'apparaît pas.",
                        "FPS mesurés sans injection, via les événements graphiques de Windows (DirectX, Vulkan, OpenGL): aucun risque avec les anti-triche.",
                        "Ping: vers le serveur avec lequel le jeu échange le plus, sinon 1.1.1.1 (certains serveurs ne répondent pas au ping).",
                        "Température CPU: capteur ACPI de Windows, approximative et absente sur certains PC.",
                    ] {
                        ui.label(muted(format!("• {t}")));
                    }
                });
            });
        });
    }

    fn page_network(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Network as usize];
        let p = pal();
        let active = |ip: &str| self.backup.keys().any(|k| k.starts_with("DNS-01|cmd|") && k.contains(&format!("'{ip}'")));
        let best = self.dns.iter().enumerate().filter_map(|(i, v)| v.flatten().map(|ms| (i, ms))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
        let max = self.dns.iter().filter_map(|v| v.flatten()).fold(1.0_f64, f64::max);
        if tab == 0 {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold("Test des serveurs DNS", 16.0));
                    ui.label(muted("Temps de connexion mesuré depuis ce PC (meilleur de 3 essais)."));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Lancer le test", Kind::Primary).clicked() {
                        *act = Some(Act::DnsTest);
                    }
                });
            });
            ui.add_space(6.0);
            for (i, (name, ip, _)) in sys::DNS.iter().enumerate() {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(44.0);
                    fixed(ui, 110.0, RichText::new(*name).size(14.0));
                    fixed(ui, 120.0, muted(*ip));
                    let (rect, _) = ui.allocate_exact_size(vec2(200.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(rect, 4.0, p.track);
                    let txt = match self.dns[i] {
                        Some(Some(ms)) => {
                            let w = rect.width() * (ms / max) as f32;
                            let c = if Some(i) == best { p.green } else { p.accent };
                            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(w.max(8.0), 8.0)), 4.0, c);
                            format!("{ms:.1} ms")
                        }
                        Some(None) => "injoignable".into(),
                        None => "—".into(),
                    };
                    fixed(ui, 80.0, RichText::new(txt).size(13.0));
                    if Some(i) == best {
                        ui.label(RichText::new("Le plus rapide").size(12.0).color(p.green));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if active(ip) {
                            ui.label(RichText::new("✔ Actif").color(p.green));
                        } else if pill(ui, "Utiliser", Kind::Glass).clicked() {
                            *act = Some(Act::DnsSet(i));
                        }
                    });
                });
            }
        });
        section(ui, "DNS automatique");
        card(ui, |ui| {
            row(
                ui,
                "Revenir au DNS fourni par votre box",
                |ui| {
                    ui.label(muted("Rétablit la configuration automatique (DHCP) des cartes réseau."));
                },
                |ui| {
                    if pill(ui, "Rétablir", Kind::Glass).clicked() {
                        *act = Some(Act::Restore(vec!["DNS-01".into()]));
                    }
                },
            );
        });
        }
        if tab == 2 {
        section(ui, "Profil de connexion");
        card(ui, |ui| {
            for (i, (title, sub, ..)) in TOOLS.iter().enumerate().filter(|(_, t)| t.4 == 2) {
                if title == &NET_DL {
                    separator(ui);
                }
                row(
                    ui,
                    title,
                    |ui| {
                        ui.label(muted(*sub));
                    },
                    |ui| {
                        if pill(ui, "Appliquer", Kind::Glass).clicked() {
                            *act = Some(Act::Tool(i));
                        }
                    },
                );
            }
        });
        }
        if tab == 0 {
        ui.add_space(6.0);
        ui.label(muted("Les réglages réseau (Nagle, carte réseau, NetBIOS…) sont dans Optimisations > Réseau."));
        }
    if tab == 1 { self.net_ping(ui, act); } else if tab == 3 { self.net_wifi(ui); }
    }

    fn page_clean(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Clean as usize];
        if tab == 0 {
        card(ui, |ui| {
            ui.label(bold("Fichiers temporaires et caches de shaders", 16.0));
            ui.label(muted("Dossiers temporaires de Windows, caches DirectX, NVIDIA et AMD. Les fichiers en cours d'utilisation sont ignorés."));
            ui.add_space(4.0);
            separator(ui);
            row(
                ui,
                "Nettoyage approfondi",
                |ui| {
                    ui.label(muted("Ajoute mises à jour téléchargées, rapports de plantage et miniatures."));
                },
                |ui| {
                    if toggle(ui, self.extended).clicked() {
                        self.extended = !self.extended;
                        self.estimate = None;
                    }
                },
            );
            separator(ui);
            let on = self.clean_sched.unwrap_or(false);
            row(
                ui,
                "Chaque semaine automatiquement",
                |ui| {
                    ui.label(muted("Dimanche à 12 h (ou au démarrage suivant si le PC était éteint). Nettoyage normal, sans l'approfondi."));
                },
                |ui| {
                    ui.add_enabled_ui(self.clean_sched.is_some() && cfg!(windows), |ui| {
                        if toggle(ui, on).clicked() {
                            *act = Some(Act::CleanSched(!on));
                        }
                    });
                },
            );
            separator(ui);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if pill(ui, "Analyser", Kind::Glass).clicked() {
                    *act = Some(Act::Estimate);
                }
                if pill(ui, "Nettoyer", Kind::Primary).clicked() {
                    *act = Some(Act::Confirm(Confirm {
                        title: "Supprimer ces fichiers ?".into(),
                        body: "Les fichiers supprimés ne peuvent pas être récupérés. Les caches de shaders se reconstruisent au prochain lancement des jeux (premier lancement un peu plus long).".into(),
                        danger: true,
                        then: Box::new(Act::Clean),
                    }));
                }
                if let Some(e) = self.estimate {
                    ui.add_space(8.0);
                    ui.label(bold(format!("{:.0} Mo", e as f64 / 1e6), 17.0));
                    ui.label(muted(if e == 0 { "rien à libérer" } else { "à libérer" }));
                }
            });
        });
        }
        if tab == 1 {
        section(ui, "Raccourcis cassés");
        card(ui, |ui| {
            row(
                ui,
                "Bureau et menu Démarrer",
                |ui| {
                    ui.label(muted("Raccourcis vers des programmes qui n'existent plus."));
                },
                |ui| {
                    if pill(ui, "Rechercher", Kind::Glass).clicked() {
                        *act = Some(Act::ScanShortcuts);
                    }
                },
            );
            if let Some(v) = &self.shortcuts {
                if v.is_empty() {
                    ui.label(muted("Aucun raccourci cassé (ou recherche en cours)."));
                } else {
                    for path in v {
                        separator(ui);
                        ui.label(muted(path.display().to_string()));
                    }
                    ui.add_space(4.0);
                    if pill(ui, &format!("Mettre {} raccourci(s) à la corbeille", v.len()), Kind::Danger).clicked() {
                        *act = Some(Act::Trash(v.clone()));
                    }
                }
            }
        });
        }
        if tab == 2 {
        section(ui, "Applications préinstallées");
        card(ui, |ui| {
            ui.label(muted("Suppression pour votre compte uniquement. Réinstallables depuis le Microsoft Store."));
            ui.add_space(4.0);
            for (i, (_, label)) in sys::BLOAT.iter().enumerate() {
                separator(ui);
                row(ui, label, |_| {}, |ui| {
                    if toggle(ui, self.bloat[i]).clicked() {
                        self.bloat[i] = !self.bloat[i];
                    }
                });
            }
            separator(ui);
            ui.add_space(6.0);
            let pkgs: Vec<&'static str> = sys::BLOAT.iter().zip(&self.bloat).filter(|x| *x.1).map(|x| x.0.0).collect();
            let n = pkgs.len();
            if ui.add_enabled_ui(n > 0, |ui| pill(ui, &format!("Supprimer la sélection ({n})"), Kind::Danger)).inner.clicked() {
                *act = Some(Act::Confirm(Confirm {
                    title: format!("Supprimer {n} application(s) ?"),
                    body: "Cette action ne peut pas être annulée par optirust. Il faudra les réinstaller depuis le Microsoft Store.".into(),
                    danger: true,
                    then: Box::new(Act::Debloat(pkgs)),
                }));
            }
        });
        }
    }

    fn page_apps(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Apps as usize];
        if self.startup.is_none() && !self.apps_loading {
            *act = Some(Act::LoadApps);
        }
        if tab <= 1 || tab == 4 || tab == 5 {
        card(ui, |ui| {
            row(
                ui,
                "Programmes de ce PC",
                |ui| {
                    ui.label(muted(if self.apps_loading { "Chargement…" } else { "Lus dans le registre et les dossiers Démarrage de Windows." }));
                },
                |ui| {
                    if pill(ui, "Actualiser", Kind::Glass).clicked() {
                        *act = Some(Act::LoadApps);
                    }
                },
            );
        });
        }

        if tab == 0 {
        section(ui, "Démarrage de Windows");
        card(ui, |ui| {
            ui.label(muted("Désactiver un programme l'empêche seulement de se lancer avec Windows, comme dans le Gestionnaire des tâches. Réactivable à tout moment."));
            let list = self.startup.as_deref().unwrap_or_default();
            if list.is_empty() && !self.apps_loading {
                ui.label(muted("Aucun programme au démarrage."));
            }
            for (i, it) in list.iter().enumerate() {
                separator(ui);
                let cmd: String = it.command.chars().take(90).collect();
                let more = if it.command.chars().count() > 90 { "…" } else { "" };
                row(
                    ui,
                    &it.name,
                    |ui| {
                        ui.label(muted(format!("{} · {cmd}{more}", it.location)));
                    },
                    |ui| {
                        if toggle(ui, it.enabled).clicked() {
                            *act = Some(Act::Startup(i, !it.enabled));
                        }
                    },
                );
            }
        });
        }

        if tab == 1 {
        section(ui, "Programmes installés");
        card(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.prog_filter).hint_text("🔍  Filtrer par nom ou éditeur").desired_width(300.0).margin(vec2(12.0, 8.0)));
            let f = self.prog_filter.to_lowercase();
            let list = self.programs.as_deref().unwrap_or_default();
            for (i, pr) in list.iter().enumerate().filter(|(_, pr)| f.is_empty() || pr.name.to_lowercase().contains(&f) || pr.publisher.to_lowercase().contains(&f)) {
                separator(ui);
                let size = match pr.size_mb {
                    Some(mb) if mb >= 1024.0 => format!(" · {:.1} Go", mb / 1024.0),
                    Some(mb) => format!(" · {mb:.0} Mo"),
                    None => String::new(),
                };
                row(
                    ui,
                    &pr.name,
                    |ui| {
                        ui.label(muted(format!("{}{size}", pr.publisher)));
                    },
                    |ui| {
                        if pill(ui, "Désinstaller", Kind::Glass).clicked() {
                            *act = Some(Act::Confirm(Confirm {
                                title: format!("Désinstaller {} ?", pr.name),
                                body: "Le désinstalleur du programme va s'ouvrir: suivez ses étapes. optirust ne peut pas annuler une désinstallation.".into(),
                                danger: true,
                                then: Box::new(Act::Uninstall(i)),
                            }));
                        }
                    },
                );
            }
        });
        }

        if tab == 2 {
        section(ui, "Installer des applications");
        card(ui, |ui| {
            ui.label(muted("Téléchargées depuis les sources officielles avec winget, l'installateur de Windows. Cochez puis installez."));
            let mut cats: Vec<&str> = WINGET.iter().map(|w| w.0).collect();
            cats.dedup();
            for cat in cats {
                ui.add_space(6.0);
                ui.label(RichText::new(cat).size(12.5).color(pal().text2));
                ui.horizontal_wrapped(|ui| {
                    for (_, name, id) in WINGET.iter().filter(|w| w.0 == cat) {
                        let on = self.winget.iter().any(|x| x == id);
                        if chip(ui, name, on) {
                            if on {
                                self.winget.retain(|x| x != id);
                            } else {
                                self.winget.push(id.to_string());
                            }
                        }
                    }
                });
            }
            let custom: Vec<String> = self.winget.iter().filter(|x| !WINGET.iter().any(|w| w.2 == x.as_str())).cloned().collect();
            ui.add_space(6.0);
            ui.label(RichText::new("Autre application (identifiant winget, ex: Mozilla.Firefox)").size(12.5).color(pal().text2));
            ui.horizontal_wrapped(|ui| {
                for id in custom {
                    if chip(ui, &format!("{id}  ✕"), true) {
                        self.winget.retain(|x| *x != id);
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut self.winget_id).desired_width(220.0).hint_text("Éditeur.Application"));
                let id = self.winget_id.trim().to_string();
                if pill(ui, "Ajouter", Kind::Glass).clicked() && extra::winget_id_ok(&id) && !self.winget.contains(&id) {
                    self.winget.push(id);
                    self.winget_id.clear();
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let n = self.winget.len();
                ui.add_enabled_ui(n > 0, |ui| {
                    if pill(ui, &format!("Installer ({n})"), Kind::Primary).clicked() {
                        *act = Some(Act::Winget(true));
                    }
                    if pill(ui, &format!("Désinstaller ({n})"), Kind::Glass).clicked() {
                        *act = Some(Act::Confirm(Confirm {
                            title: format!("Désinstaller {n} application(s) ?"),
                            body: "Les applications cochées seront désinstallées avec winget.".into(),
                            danger: true,
                            then: Box::new(Act::Winget(false)),
                        }));
                    }
                });
            });
        });
        }
    match tab { 3 => self.apps_upgrades(ui, act), 6 => self.apps_services(ui, act), 4 | 5 => self.page_apps_extra(ui, act, tab), _ => {} }
    }

    fn page_apps_extra(&mut self, ui: &mut Ui, act: &mut Option<Act>, tab: usize) {
        let p = pal();
        if tab == 4 {
        section(ui, "Pilotes");
        card(ui, |ui| {
            ui.label(muted("Carte graphique, réseau, son et Bluetooth. Plus de 2 ans: vérifiez s'il existe une version plus récente chez le fabricant."));
            let today = now_utc();
            let list = self.drivers.as_deref().unwrap_or_default();
            if list.is_empty() {
                ui.label(muted(if self.apps_loading { "Lecture des pilotes…" } else { "Aucun pilote trouvé." }));
            }
            for d in list {
                separator(ui);
                let old = d.old(&today);
                row(
                    ui,
                    &d.device,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.label(muted(format!("{} · {} · version {} du {}", d.class, d.maker, d.version, d.date)));
                            if old {
                                ui.label(RichText::new("ancien").size(12.0).color(p.orange));
                            }
                        });
                    },
                    |ui| {
                        if pill(ui, "Mettre à jour", if old { Kind::Primary } else { Kind::Glass }).clicked() {
                            *act = Some(Act::Open(d.update_url().into()));
                        }
                    },
                );
            }
        });
        }

        if tab == 5 {
        section(ui, "Tâches planifiées");
        card(ui, |ui| {
            ui.label(muted("Tâches ajoutées par vos logiciels (mises à jour, lanceurs…). Celles de Windows ne sont pas montrées. Réactivables à tout moment."));
            for (i, t) in self.tasks.as_deref().unwrap_or_default().iter().enumerate() {
                separator(ui);
                row(
                    ui,
                    &t.name,
                    |ui| {
                        ui.label(muted(format!("Dossier {}", t.path)));
                    },
                    |ui| {
                        if toggle(ui, t.enabled).clicked() {
                            *act = Some(Act::Task(i, !t.enabled));
                        }
                    },
                );
            }
        });
        }
    }

    /// Contrôleur de disque: disques, analyse, navigation dans les dossiers, extensions et types.
    fn disk_space(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        if self.drives.is_none() {
            self.drives = Some(vec![]);
            self.bg(|| Msg::Drives(disk::drives()));
        }
        let busy = self.disk_prog.is_some();
        section(ui, "Contrôleur de disque");
        card(ui, |ui| {
            for d in self.drives.as_deref().unwrap_or_default() {
                let used = d.total.saturating_sub(d.free);
                let frac = if d.total > 0 { used as f32 / d.total as f32 } else { 0.0 };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("💽").size(20.0));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(bold(format!("{} ({})", d.label, d.root.trim_end_matches('\\')), 14.5));
                        ui.label(muted(format!("{} libres sur {} · {}", human(d.free), human(d.total), d.fs)));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !busy && pill(ui, "Analyser", Kind::Primary).clicked() {
                            *act = Some(Act::Analyze(d.root.clone()));
                        }
                        ui.label(RichText::new(format!("{:.0} %", frac * 100.0)).size(13.0));
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(320.0) - 10.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(r, 5.0, p.track);
                        let c = if frac > 0.9 { p.red } else if frac > 0.75 { p.orange } else { p.accent };
                        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * frac, r.height())), 5.0, c);
                    });
                });
                separator(ui);
            }
            ui.horizontal(|ui| {
                ui.label("Un dossier");
                ui.add(egui::TextEdit::singleline(&mut self.disk_root).desired_width(ui.available_width() - 120.0).margin(vec2(12.0, 8.0)));
                if !busy && pill(ui, "Analyser", Kind::Glass).clicked() {
                    *act = Some(Act::Analyze(self.disk_root.clone()));
                }
            });
        });

        if let Some(prog) = &self.disk_prog {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(bold(
                        format!("Analyse… {} fichiers · {}", prog.files.load(Ordering::Relaxed), human(prog.bytes.load(Ordering::Relaxed))),
                        14.5,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Arrêter", Kind::Glass).clicked() {
                            *act = Some(Act::StopScan);
                        }
                    });
                });
            });
            ui.ctx().request_repaint_after(Duration::from_millis(200));
            return;
        }
        let Some(sc) = &self.disk_scan else { return };
        ui.add_space(10.0);
        let mut tabs = vec!["Dossiers", "Extensions"];
        tabs.extend(disk::KINDS);
        segmented(ui, "disk_tab", &mut self.disk_tab, &tabs, 102.0);
        ui.add_space(8.0);
        let cur = &sc.nodes[self.disk_cur.min(sc.nodes.len() - 1)];
        let total = sc.nodes[0].size.max(1);
        let bar = |ui: &mut Ui, frac: f32, w: f32| {
            let (r, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
            ui.painter().rect_filled(r, 4.5, p.track);
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * frac.clamp(0.0, 1.0), r.height())), 4.5, p.accent);
        };
        card(ui, |ui| match self.disk_tab {
            0 => {
                ui.horizontal(|ui| {
                    if self.disk_cur != 0 && pill(ui, "◀ Retour", Kind::Glass).clicked() {
                        *act = Some(Act::Nav(cur.parent));
                    }
                    ui.label(bold(sc.path(self.disk_cur).display().to_string(), 14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Explorateur", Kind::Glass).clicked() {
                            *act = Some(Act::Open(sc.path(self.disk_cur).display().to_string()));
                        }
                    });
                });
                // Sous-dossiers et fichiers mélangés, du plus gros au plus petit.
                let mut rows: Vec<(String, u64, Option<usize>)> = cur.children.iter().map(|&c| (sc.nodes[c].name.clone(), sc.nodes[c].size, Some(c))).collect();
                rows.extend(self.disk_files.iter().map(|e| (e.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e.size, None)));
                rows.sort_by_key(|r| std::cmp::Reverse(r.1));
                let here = cur.size.max(1);
                let w = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w * 0.62);
                        for (name, size, node) in rows.iter().take(300) {
                            separator(ui);
                            ui.horizontal(|ui| {
                                let icon = if node.is_some() { "📁" } else { "📄" };
                                let label = egui::Label::new(RichText::new(format!("{icon} {name}")).size(13.5)).truncate().sense(Sense::click());
                                let r = ui.allocate_ui_with_layout(vec2(w * 0.62 - 250.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                                    ui.set_min_width(w * 0.62 - 250.0);
                                    ui.add(label)
                                }).inner;
                                if let Some(n) = node
                                    && r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Ouvrir ce dossier").clicked()
                                {
                                    *act = Some(Act::Nav(*n));
                                }
                                fixed(ui, 80.0, RichText::new(human(*size)).size(13.0));
                                bar(ui, *size as f32 / here as f32, 90.0);
                                ui.label(muted(format!("{:.0} %", *size as f32 * 100.0 / here as f32)));
                            });
                        }
                    });
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        let mut slices: Vec<(String, u64)> = rows.iter().take(8).map(|r| (r.0.clone(), r.1)).collect();
                        let rest = here.saturating_sub(slices.iter().map(|x| x.1).sum());
                        if rest > 0 {
                            slices.push(("Autres".into(), rest));
                        }
                        let colors = PIE;
                        let side = (w * 0.34).min(260.0);
                        let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                        pie(ui, r, &slices.iter().enumerate().map(|(i, x)| (x.1 as f32 / here as f32, colors[i % colors.len()])).collect::<Vec<_>>());
                        ui.add_space(8.0);
                        for (i, (name, size)) in slices.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let (sw, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                ui.painter().rect_filled(sw, 3.0, colors[i % colors.len()]);
                                ui.add(egui::Label::new(RichText::new(format!("{:.0} %  {name}", *size as f32 * 100.0 / here as f32)).size(12.5)).truncate());
                            });
                        }
                    });
                });
            }
            1 => {
                for (ext, n, size) in sc.exts.iter().take(100) {
                    separator(ui);
                    ui.horizontal(|ui| {
                        fixed(ui, 200.0, RichText::new(if ext.is_empty() { "(sans extension)".to_string() } else { format!(".{ext}") }).size(13.5));
                        fixed(ui, 130.0, muted(format!("{n} fichier(s)")));
                        fixed(ui, 90.0, RichText::new(human(*size)).size(13.0));
                        bar(ui, *size as f32 / total as f32, 160.0);
                        ui.label(muted(format!("{:.1} %", *size as f32 * 100.0 / total as f32)));
                    });
                }
            }
            t => {
                let k = &sc.kinds[t - 2];
                ui.label(bold(format!("{} · {} fichier(s) · {}", disk::KINDS[t - 2], k.count, human(k.size)), 14.5));
                ui.label(muted(format!("Les {} plus gros.", k.top.len())));
                for e in &k.top {
                    separator(ui);
                    row(
                        ui,
                        &e.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                        |ui| {
                            ui.label(muted(format!("{} · {}", human(e.size), e.path.parent().map(|d| d.display().to_string()).unwrap_or_default())));
                        },
                        |ui| {
                            if pill(ui, "Afficher", Kind::Glass).clicked() {
                                *act = Some(Act::Open(e.path.display().to_string()));
                            }
                        },
                    );
                }
            }
        });
        let r = &sc.nodes[0];
        let drive = self.drives.as_deref().unwrap_or_default().iter().find(|d| sc.root.as_os_str().eq_ignore_ascii_case(d.root.as_str()));
        ui.label(muted(format!(
            "{} analysés · {} fichiers · {} dossiers{}{}",
            human(r.size),
            r.files,
            r.dirs,
            drive.map(|d| format!(" · disque: {} utilisés, {} libres", human(d.total - d.free), human(d.free))).unwrap_or_default(),
            if sc.stopped { " · analyse arrêtée avant la fin" } else { "" }
        )));
    }

    fn page_disk(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Disk as usize];
        let p = pal();
        let scanning = self.scanning.is_some();
        let size = |b: u64| if b >= 1 << 30 { format!("{:.1} Go", b as f64 / (1u64 << 30) as f64) } else { format!("{:.0} Mo", b as f64 / (1u64 << 20) as f64) };
        if tab == 0 {
        self.disk_space(ui, act);
        }

        if tab == 1 {
        section(ui, "Fichiers en double");
        card(ui, |ui| {
            row(
                ui,
                "Bureau, Documents, Téléchargements, Images, Vidéos, Musique",
                |ui| {
                    ui.label(muted("Fichiers de plus de 1 Mo au contenu identique. Le premier de chaque groupe est gardé, les copies cochées vont à la corbeille."));
                },
                |ui| {
                    if !scanning && pill(ui, "Rechercher", Kind::Primary).clicked() {
                        *act = Some(Act::FindDups);
                    }
                },
            );
            let Some(groups) = &mut self.dups else { return };
            if groups.is_empty() {
                ui.label(RichText::new("✔ Aucun doublon.").color(p.green));
                return;
            }
            let picked: Vec<PathBuf> = groups.iter().flat_map(|(_, f)| f.iter().filter(|x| x.1).map(|x| x.0.clone())).collect();
            let waste: u64 = groups.iter().map(|(s, f)| s * f.iter().filter(|x| x.1).count() as u64).sum();
            for (sz, files) in groups.iter_mut().take(40) {
                separator(ui);
                ui.label(bold(format!("{} × {}", files.len(), size(*sz)), 13.5));
                for (path, on) in files.iter_mut() {
                    ui.horizontal(|ui| {
                        ui.checkbox(on, "");
                        ui.label(muted(path.display().to_string()));
                    });
                }
            }
            separator(ui);
            ui.add_space(4.0);
            let n = picked.len();
            if ui.add_enabled_ui(n > 0, |ui| pill(ui, &format!("Mettre {n} fichier(s) à la corbeille ({})", size(waste)), Kind::Danger)).inner.clicked() {
                *act = Some(Act::Confirm(Confirm {
                    title: format!("Mettre {n} fichier(s) à la corbeille ?"),
                    body: "Ils restent récupérables depuis la corbeille tant qu'elle n'est pas vidée.".into(),
                    danger: true,
                    then: Box::new(Act::Trash(picked)),
                }));
            }
        });
        }

        if tab == 2 {
        section(ui, "Santé des disques");
        card(ui, |ui| {
            let Some(list) = &self.health else {
                row(ui, "État SMART", |ui| {
                    ui.label(muted("Santé, température, usure (SSD) et heures de fonctionnement."));
                }, |ui| {
                    if pill(ui, "Vérifier", Kind::Primary).clicked() {
                        *act = Some(Act::Health);
                    }
                });
                return;
            };
            if list.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(muted("Lecture…"));
                });
            }
            for (i, d) in list.iter().enumerate() {
                if i > 0 {
                    separator(ui);
                }
                let ok = d.status.eq_ignore_ascii_case("healthy");
                row(
                    ui,
                    &format!("{} · {} Go", d.name, d.size_gb),
                    |ui| {
                        let mut parts = vec![d.media.clone()];
                        parts.extend(d.temp.map(|t| format!("{t} °C")));
                        parts.extend(d.wear.map(|w| format!("usure {w} %")));
                        parts.extend(d.hours.map(|h| format!("{h} h de fonctionnement")));
                        ui.label(muted(parts.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")));
                    },
                    |ui| {
                        ui.label(RichText::new(if ok { "✔ Bon état" } else { "⚠ À surveiller" }).color(if ok { p.green } else { p.orange }));
                    },
                );
            }
        });
        }
    }

    fn page_tools(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        match self.sub[Page::Tools as usize] {
            0 => tool_list(ui, act, 0),
            1 => tool_list(ui, act, 1),
            2 => self.pc_card(ui),
            3 => self.hosts_card(ui, act),
            _ => {
                card(ui, |ui| {
                    ui.label(muted("Ouvre directement les anciens panneaux de configuration de Windows."));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for (name, cmd) in PANELS {
                            if chip(ui, name, false) {
                                open_panel(cmd);
                            }
                        }
                    });
                });
            }
        }
    }

    fn page_monitor(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if self.sub[Page::Monitor as usize] == 1 {
            return self.monitor_procs(ui, act);
        }
        self.procs_view = None; // arrête la lecture des processus hors de l'onglet
        let p = pal();
        let (mon, last) = self.mon.get_or_insert_with(|| (perf::Monitor::named("optirust-moniteur"), Instant::now() - Duration::from_secs(2)));
        if last.elapsed() >= Duration::from_secs(1) {
            *last = Instant::now();
            self.mon_hist.push(mon.sample());
            let n = self.mon_hist.len().saturating_sub(120);
            self.mon_hist.drain(..n);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let h = &self.mon_hist;
        let Some(s) = h.last() else { return };
        let series = |f: &dyn Fn(&Sample) -> Option<f32>| h.iter().filter_map(f).collect::<Vec<f32>>();
        let top = |v: &[f32], min: f32| v.iter().copied().fold(min, f32::max) * 1.2;
        let opt = |v: Option<f32>, unit: &str| v.map_or("—".to_string(), |x| format!("{x:.0} {unit}"));
        let (vram, ping) = (series(&|x| x.vram_gb.map(|v| v as f32)), series(&|x| x.ping_ms.map(|v| v as f32)));
        let tiles = [
            ("Processeur", format!("{:.0} %", s.cpu), series(&|x| Some(x.cpu)), 100.0, p.accent),
            ("Carte graphique", opt(s.gpu, "%"), series(&|x| x.gpu), 100.0, p.green),
            (
                "Mémoire",
                format!("{:.1} / {:.0} Go", s.ram_used_gb, s.ram_total_gb),
                series(&|x| Some((x.ram_used_gb / x.ram_total_gb.max(0.1) * 100.0) as f32)),
                100.0,
                Color32::from_rgb(175, 82, 222),
            ),
            ("Mémoire vidéo", s.vram_gb.map_or("—".into(), |v| format!("{v:.1} Go")), vram.clone(), top(&vram, 1.0), Color32::from_rgb(90, 200, 250)),
            ("Température GPU", opt(s.gpu_temp, "°C"), series(&|x| x.gpu_temp), 100.0, p.orange),
            ("Température processeur", opt(s.cpu_temp, "°C"), series(&|x| x.cpu_temp), 100.0, p.red),
            ("Ping", s.ping_ms.map_or("—".into(), |v| format!("{v:.0} ms")), ping.clone(), top(&ping, 20.0), Color32::from_rgb(48, 176, 199)),
        ];
        ui.columns(2, |cols| {
            for (i, (title, value, v, max, color)) in tiles.iter().enumerate() {
                let ui = &mut cols[i % 2];
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(bold(*title, 14.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(bold(value, 17.0).color(*color)));
                    });
                    ui.add_space(6.0);
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
                    ui.painter().rect_filled(r, 10.0, p.track.gamma_multiply(0.5));
                    if v.len() > 1 {
                        // Fenêtre fixe de 2 minutes: la courbe se remplit depuis la droite.
                        let pts: Vec<Pos2> = v
                            .iter()
                            .enumerate()
                            .map(|(j, x)| pos2(r.right() - 4.0 - (r.width() - 8.0) * (v.len() - 1 - j) as f32 / 119.0, r.bottom() - 4.0 - (r.height() - 8.0) * (x / max).clamp(0.0, 1.0)))
                            .collect();
                        ui.painter().add(Shape::line(pts, Stroke::new(2.0, *color)));
                    }
                });
                ui.add_space(12.0);
            }
        });
        ui.label(muted("Sur les 2 dernières minutes, mesure chaque seconde. Températures: selon ce que le PC expose (certains processeurs n'en donnent pas)."));
    }

    fn page_backups(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Backups as usize];
        let ids = backup_ids(&self.backup);
        if tab == 0 {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold(format!("{} réglage(s) modifié(s)", ids.len()), 16.0));
                    ui.label(muted(backup_path().display().to_string()));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled_ui(!ids.is_empty(), |ui| pill(ui, "Tout restaurer", Kind::Primary)).inner.clicked() {
                        *act = Some(confirm_restore_all());
                    }
                });
            });
        });
        if !ids.is_empty() {
            section(ui, "Éléments sauvegardés");
            card(ui, |ui| {
                for (i, (id, n)) in ids.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    let name = match self.rows.iter().find(|r| &r.id == id) {
                        Some(r) => r.name.clone(),
                        None if id.starts_with("JEU-") => format!("Jeu: {}", &id[4..]),
                        None if id == "DNS-01" => "Serveur DNS personnalisé".into(),
                        None => id.clone(),
                    };
                    row(
                        ui,
                        &name,
                        |ui| {
                            ui.label(muted(format!("{id} · {n} valeur(s)")));
                        },
                        |ui| {
                            if pill(ui, "Restaurer", Kind::Glass).clicked() {
                                *act = Some(Act::Restore(vec![id.clone()]));
                            }
                        },
                    );
                }
            });
        }
        }
    match tab { 1 => self.backup_points(ui, act), 2 => tool_list(ui, act, 3), _ => {} }
    }

    fn page_log(&mut self, ui: &mut Ui) {
        ui.label(muted(data_dir().join("log.txt").display().to_string()));
        card(ui, |ui| {
            let text = self.log.lock().unwrap_or_else(|e| e.into_inner()).clone();
            egui::ScrollArea::vertical().max_height(ui.available_height().max(420.0)).stick_to_bottom(true).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if text.is_empty() {
                    ui.label(muted("Aucune opération pour le moment."));
                }
                ui.label(RichText::new(text).monospace().size(12.0));
            });
        });
    }
}

// ---------- Onglets ajoutés en 0.9 ----------
impl App {
    fn net_ping(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        let max = self.ping.iter().filter_map(|v| v.flatten()).map(|x| x.0).fold(1.0_f64, f64::max);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold("Latence vers les services de jeu", 16.0));
                    ui.label(muted("Temps de connexion depuis ce PC (meilleur de 5) et gigue. Au-delà de 60 ms ou 10 ms de gigue, la connexion est en cause."));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Lancer le test", Kind::Primary).clicked() {
                        *act = Some(Act::PingTest);
                    }
                });
            });
            for (i, (name, _)) in extra::GAME_HOSTS.iter().enumerate() {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(36.0);
                    fixed(ui, 130.0, RichText::new(*name).size(14.0));
                    let (rect, _) = ui.allocate_exact_size(vec2(220.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(rect, 4.0, p.track);
                    let txt = match self.ping[i] {
                        Some(Some((ms, jit))) => {
                            let c = if ms < 30.0 { p.green } else if ms < 60.0 { p.orange } else { p.red };
                            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2((rect.width() * (ms / max) as f32).max(8.0), 8.0)), 4.0, c);
                            format!("{ms:.0} ms · gigue {jit:.1} ms")
                        }
                        Some(None) => "injoignable".into(),
                        None => "—".into(),
                    };
                    ui.label(RichText::new(txt).size(13.0));
                });
            }
        });
    }

    fn net_wifi(&mut self, ui: &mut Ui) {
        if self.wifi.is_none() {
            self.lazy("wifi", || Msg::Wifi(extra::wifi()));
        }
        card(ui, |ui| {
            ui.label(muted("Réseaux Wi-Fi enregistrés sur ce PC et leur mot de passe, pour connecter un autre appareil."));
            let list = self.wifi.clone().unwrap_or_default();
            if list.is_empty() {
                ui.label(muted(if self.loading.contains("wifi") { "Lecture…" } else { "Aucun réseau Wi-Fi enregistré." }));
            }
            for (i, (name, key)) in list.iter().enumerate() {
                separator(ui);
                let shown = self.wifi_shown.contains(&i);
                row(
                    ui,
                    name,
                    |ui| {
                        ui.label(match key {
                            None => muted("Réseau ouvert ou mot de passe illisible"),
                            Some(k) if shown => RichText::new(k).monospace(),
                            Some(_) => muted("••••••••"),
                        });
                    },
                    |ui| {
                        if let Some(k) = key {
                            if pill(ui, "Copier", Kind::Glass).clicked() {
                                ui.ctx().copy_text(k.clone());
                                self.notify(format!("Mot de passe de {name} copié."));
                            }
                            if pill(ui, if shown { "Masquer" } else { "Afficher" }, Kind::Glass).clicked() {
                                if shown { self.wifi_shown.retain(|x| *x != i) } else { self.wifi_shown.push(i) }
                            }
                        }
                    },
                );
            }
        });
    }

    fn apps_upgrades(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if self.upgrades.is_none() {
            self.lazy("upgrades", || Msg::Upgrades(extra::upgrades()));
        }
        let list = self.upgrades.clone().unwrap_or_default();
        card(ui, |ui| {
            row(
                ui,
                "Mises à jour des applications",
                |ui| {
                    ui.label(muted(if self.loading.contains("upgrades") {
                        "Recherche avec winget…".to_string()
                    } else {
                        format!("{} mise(s) à jour disponible(s). Des logiciels à jour corrigent aussi des failles de sécurité.", list.len())
                    }));
                },
                |ui| {
                    if !list.is_empty() && pill(ui, "Tout mettre à jour", Kind::Primary).clicked() {
                        *act = Some(Act::Upgrade(None));
                    }
                    if pill(ui, "Actualiser", Kind::Glass).clicked() {
                        self.upgrades = None;
                    }
                },
            );
            for u in &list {
                separator(ui);
                row(
                    ui,
                    &u.name,
                    |ui| {
                        ui.label(muted(format!("{} · {} → {}", u.id, u.current, u.available)));
                    },
                    |ui| {
                        if pill(ui, "Mettre à jour", Kind::Glass).clicked() {
                            *act = Some(Act::Upgrade(Some(u.id.clone())));
                        }
                    },
                );
            }
        });
    }

    fn apps_services(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        if self.services.is_none() {
            self.lazy("services", || Msg::Services(extra::services()));
        }
        let changed: Vec<String> = backup_ids(&self.backup).into_iter().map(|x| x.0).filter(|i| i.starts_with("SRV-")).collect();
        card(ui, |ui| {
            ui.label(muted("Type de démarrage de chaque service. Les services essentiels de Windows (sécurité, mises à jour, réseau, son…) sont verrouillés. Chaque changement s'annule avec « Rétablir »."));
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.svc_q).hint_text("🔍  Filtrer les services").desired_width(280.0));
            let q = self.svc_q.to_lowercase();
            let list = self.services.clone().unwrap_or_default();
            if list.is_empty() {
                ui.label(muted(if self.loading.contains("services") { "Lecture des services…" } else { "Aucun service trouvé." }));
            }
            for sv in list.iter().filter(|s| q.is_empty() || s.display.to_lowercase().contains(&q) || s.name.to_lowercase().contains(&q)).take(80) {
                separator(ui);
                let locked = extra::protected(sv);
                let id = format!("SRV-{}", sv.name);
                row(
                    ui,
                    &sv.display,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.label(muted(&sv.name));
                            ui.label(RichText::new(if sv.running { "en cours" } else { "arrêté" }).size(12.0).color(if sv.running { p.green } else { p.text2 }));
                            if locked {
                                ui.label(muted("🔒 verrouillé"));
                            }
                        });
                    },
                    |ui| {
                        if changed.contains(&id) && pill(ui, "Rétablir", Kind::Glass).clicked() {
                            *act = Some(Act::Restore(vec![id.clone()]));
                        }
                        ui.add_enabled_ui(!locked, |ui| {
                            for (start, label) in [(4, "Désactivé"), (3, "Manuel"), (2, "Auto")] {
                                if chip(ui, label, sv.start == start) && sv.start != start {
                                    *act = Some(Act::Service(sv.name.clone(), start));
                                }
                            }
                        });
                    },
                );
            }
        });
    }

    fn monitor_procs(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if self.procs_view.is_none() {
            let Ok(sys) = sysinfo::System::new() else {
                card(ui, |ui| ui.label(muted("Liste des processus indisponible.")));
                return;
            };
            self.procs_view = Some((sys, Instant::now() - Duration::from_secs(5)));
        }
        let Some((sys, at)) = &mut self.procs_view else { return };
        if at.elapsed() >= Duration::from_secs(2) {
            *at = Instant::now();
            sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let mut list: Vec<(u32, String, f32, u64)> =
            sys.processes().values().map(|p| (p.pid().as_u32(), p.name().to_string_lossy().into_owned(), p.cpu_usage() / cores, p.memory())).collect();
        if self.proc_sort_ram { list.sort_by_key(|p| std::cmp::Reverse(p.3)) } else { list.sort_by(|a, b| b.2.total_cmp(&a.2)) }
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(muted("Trier par"));
                if chip(ui, "Processeur", !self.proc_sort_ram) {
                    self.proc_sort_ram = false;
                }
                if chip(ui, "Mémoire", self.proc_sort_ram) {
                    self.proc_sort_ram = true;
                }
            });
            for (pid, name, cpu, mem) in list.into_iter().take(25) {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(30.0);
                    fixed(ui, 260.0, RichText::new(&name).size(13.5));
                    fixed(ui, 90.0, muted(format!("{cpu:.1} %")));
                    fixed(ui, 110.0, muted(human(mem)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !critical_process(&name, pid) && pill(ui, "Fermer", Kind::Glass).clicked() {
                            *act = Some(Act::Confirm(Confirm {
                                title: format!("Fermer {name} ?"),
                                body: "Le programme est arrêté immédiatement: le travail non enregistré est perdu.".into(),
                                danger: true,
                                then: Box::new(Act::Kill(pid)),
                            }));
                        }
                    });
                });
            }
        });
    }

    fn pc_card(&mut self, ui: &mut Ui) {
        if self.pcinfo.is_none() {
            self.lazy("pcinfo", || Msg::PcInfo(extra::pc_info()));
        }
        let info = self.pcinfo.clone().unwrap_or_default();
        card(ui, |ui| {
            row(
                ui,
                "Fiche du PC",
                |ui| {
                    ui.label(muted(if info.is_empty() { "Lecture du matériel…" } else { "À copier pour un forum, un vendeur ou le service après-vente." }));
                },
                |ui| {
                    if !info.is_empty() && pill(ui, "Copier", Kind::Primary).clicked() {
                        let text: String = info.iter().map(|(k, v)| format!("{}: {v}\n", k.trim())).collect();
                        ui.ctx().copy_text(text);
                        self.notify("Fiche du PC copiée.");
                    }
                },
            );
            for (k, v) in &info {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    fixed(ui, 160.0, muted(k.as_str()));
                    ui.label(RichText::new(v).size(13.5));
                });
            }
        });
    }

    fn hosts_card(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let on = *self.hosts_on.get_or_insert_with(extra::hosts_blocked);
        card(ui, |ui| {
            row(
                ui,
                "Bloquer les régies publicitaires",
                |ui| {
                    ui.label(muted(format!(
                        "Ajoute {} régies et traceurs au fichier hosts de Windows: valable pour tous les navigateurs et applications. Certains liens « sponsorisés » ne s'ouvriront plus. Désactiver retire uniquement ces lignes.",
                        extra::AD_HOSTS.len()
                    )));
                },
                |ui| {
                    if toggle(ui, on).clicked() {
                        *act = Some(Act::Hosts(!on));
                    }
                },
            );
            separator(ui);
            ui.label(muted(format!("Fichier: {} (copie d'origine: hosts.optirust.bak)", extra::hosts_path().display())));
        });
    }

    fn backup_points(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if self.rpoints.is_none() {
            self.lazy("rpoints", || Msg::RestorePoints(extra::restore_points()));
        }
        let list = self.rpoints.clone().unwrap_or_default();
        card(ui, |ui| {
            row(
                ui,
                "Points de restauration Windows",
                |ui| {
                    ui.label(muted("Un point de restauration remet Windows (registre, pilotes, programmes) dans un état précédent. Vos fichiers ne sont pas touchés."));
                },
                |ui| {
                    if pill(ui, "Restaurer…", Kind::Glass).clicked() {
                        open_panel("rstrui.exe");
                    }
                    if pill(ui, "Créer", Kind::Primary).clicked() {
                        *act = Some(Act::RestorePoint);
                    }
                },
            );
            if list.is_empty() {
                separator(ui);
                ui.label(muted(if self.loading.contains("rpoints") { "Lecture…" } else { "Aucun point de restauration (protection du système peut-être désactivée)." }));
            }
            for (d, t) in &list {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    fixed(ui, 150.0, muted(t.as_str()));
                    ui.label(d);
                });
            }
            separator(ui);
            ui.label(muted(
                "En cas de problème au démarrage: Paramètres > Système > Récupération > Démarrage avancé > Dépannage > Restauration du système.",
            ));
        });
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
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                        if selected {
                            ui.painter().rect_filled(r, 10.0, p.accent.gamma_multiply(0.14));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 10.0, p.fill);
                        }
                        focus_ring(ui, &resp, r, 10.0);
                        ui.painter().text(r.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, *icon, FontId::proportional(15.0), p.accent);
                        let font = if selected { FontId::new(13.5, FontFamily::Name("bold".into())) } else { FontId::proportional(13.5) };
                        let color = if selected { p.accent } else { p.text };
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
            glass_card(ui, 18.0, 10, |ui| ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(bold(title, 21.0));
                    ui.label(RichText::new(sub).color(p.text2).size(12.5));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let te = egui::TextEdit::singleline(&mut self.search)
                        .id(Id::unique("search"))
                        .hint_text("🔍  Rechercher   Ctrl+F")
                        .desired_width(230.0)
                        .frame(Frame::new().fill(p.fill).corner_radius(16.0).inner_margin(Margin::symmetric(14, 7)));
                    if ui.add(te).changed() && !self.search.is_empty() {
                        self.page = Page::Tweaks;
                    }
                });
            }));
            ui.add_space(10.0);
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

/// Camembert: une part par (fraction, couleur), depuis midi dans le sens des aiguilles.
fn pie(ui: &Ui, rect: Rect, slices: &[(f32, Color32)]) {
    let (c, r) = (rect.center(), rect.width().min(rect.height()) / 2.0);
    let mut m = egui::epaint::Mesh::default();
    let mut a0 = -std::f32::consts::FRAC_PI_2;
    for (frac, color) in slices {
        let a1 = a0 + frac * std::f32::consts::TAU;
        let steps = ((frac * 120.0).ceil() as usize).max(1);
        let ci = m.vertices.len() as u32;
        m.colored_vertex(c, *color);
        for s in 0..=steps {
            let a = a0 + (a1 - a0) * s as f32 / steps as f32;
            m.colored_vertex(c + r * vec2(a.cos(), a.sin()), *color);
        }
        for s in 0..steps as u32 {
            m.add_triangle(ci, ci + 1 + s, ci + 2 + s);
        }
        a0 = a1;
    }
    ui.painter().add(Shape::mesh(m));
}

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
