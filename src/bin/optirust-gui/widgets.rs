//! Widgets « Liquid Glass »: boutons, interrupteurs, cartes, sélecteurs.
use super::*;

// ---------- Widgets « Liquid Glass » ----------

pub(crate) fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(FontFamily::Name("bold".into())).size(size)
}

pub(crate) fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(pal().text2).size(12.5)
}

pub(crate) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Formes d'un verre: fond translucide, reflet, liseré, lumière haute et basse.
pub(crate) fn glass_shapes(rect: Rect, r: f32, fill: Color32, hl: u8) -> Vec<Shape> {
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
pub(crate) fn paint_glass(ui: &Ui, rect: Rect, r: f32, fill: Color32, hl: u8) {
    ui.painter().extend(glass_shapes(rect, r, fill, hl));
}

/// Carte en verre.
pub(crate) fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_with(ui, 22.0, 18, add)
}

/// Carte de contenu en matériau épais (pas du verre liquide, réservé aux commandes):
/// assez couvrant pour garder un contraste de 4,5:1, avec un reflet discret en haut.
pub(crate) fn card_with<R>(ui: &mut Ui, r: f32, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal();
    let opaque = OPAQUE.load(Ordering::Relaxed);
    let r = r.min(18.0);
    let resp = Frame::new()
        .fill(p.card.gamma_multiply(if opaque { 1.0 } else { 0.74 }))
        .corner_radius(r)
        .inner_margin(Margin::same(margin))
        .stroke(Stroke::new(1.0, p.rim))
        .shadow(Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(p.shadow / 2 + 6) })
        .show(ui, |ui| {
            let idx = ui.painter().add(Shape::Noop);
            ui.set_width(ui.available_width());
            (idx, add(ui))
        });
    let rect = resp.response.rect;
    if !opaque {
        ui.painter().set(resp.inner.0, glass::highlight(rect, r, p.hl / 3));
    }
    ui.painter().add(glass::rim(rect, r, p.rim_top.gamma_multiply(0.7)));
    resp.inner.1
}

/// Panneau de verre flottant (barre latérale, barre du haut, fenêtres de confirmation).
pub(crate) fn glass_card<R>(ui: &mut Ui, r: f32, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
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
pub(crate) fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, r: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), r + 2.0, Stroke::new(2.0, pal().accent.gamma_multiply(0.7)), egui::StrokeKind::Outside);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Primary,
    Glass,
    Danger,
}

/// Bouton capsule.
pub(crate) fn pill(ui: &mut Ui, text: &str, kind: Kind) -> Response {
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
        // Désactivé: capsule neutre et texte secondaire, lisible mais clairement inactif.
        if !enabled {
            fill = p.fill;
        }
        if kind != Kind::Glass && enabled {
            ui.painter().rect_filled(rect.translate(vec2(0.0, 4.0)).shrink(3.0), 17.0, fill.gamma_multiply(0.35));
        }
        ui.painter().rect_filled(rect, 17.0, fill);
        ui.painter().add(glass::highlight(rect, 17.0, if kind == Kind::Glass { p.hl / 2 } else { 70 }));
        if kind == Kind::Glass {
            ui.painter().rect_stroke(rect, 17.0, Stroke::new(1.0, p.rim), egui::StrokeKind::Inside);
        }
        focus_ring(ui, &resp, rect, 17.0);
        let col = if enabled { txt_color } else { p.text2 };
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, col);
    }
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// Interrupteur: piste translucide, pastille de verre qui s'étire quand on appuie.
pub(crate) fn toggle(ui: &mut Ui, on: bool) -> Response {
    let p = pal();
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(resp.id, on);
    let mut bg = lerp_color(p.track, p.green, t);
    if !enabled {
        bg = lerp_color(p.fill, p.green.gamma_multiply(0.4), t);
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
pub(crate) fn segmented(ui: &mut Ui, id: &str, sel: &mut usize, items: &[&str], w: f32) -> bool {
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
pub(crate) fn paint_thumb(ui: &Ui, r: Rect) {
    let p = pal();
    let fill = if DARK.load(Ordering::Relaxed) { Color32::from_rgb(0x63, 0x63, 0x66) } else { Color32::WHITE };
    ui.painter().rect_filled(r.translate(vec2(0.0, 1.0)), 7.0, Color32::from_black_alpha(p.shadow + 10));
    ui.painter().rect_filled(r, 7.0, fill);
}

/// Puce de filtre.
pub(crate) fn chip(ui: &mut Ui, text: &str, on: bool) -> bool {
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
pub(crate) fn tabbar(ui: &mut Ui, id: Id, sel: &mut usize, items: &[String]) -> bool {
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

pub(crate) fn risk_badge(ui: &mut Ui, risk: u8) {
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
pub(crate) fn keycap(ui: &mut Ui, text: &str) {
    let p = pal();
    let galley = ui.painter().layout_no_wrap(text.into(), FontId::new(13.0, FontFamily::Name("bold".into())), p.text);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x.max(14.0) + 18.0, 28.0), Sense::hover());
    ui.painter().rect_filled(rect.translate(vec2(0.0, 2.0)), 8.0, Color32::from_black_alpha(p.shadow + 10));
    ui.painter().rect_filled(rect, 8.0, p.card);
    ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, p.sep), egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, p.text);
}


pub(crate) fn separator(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.left()..=r.right(), r.top(), Stroke::new(1.0, pal().sep));
    ui.add_space(1.0);
}

/// Libellé aligné à gauche dans une colonne de largeur fixe.
pub(crate) fn fixed(ui: &mut Ui, width: f32, text: RichText) {
    let w = ui.label(text).rect.width();
    ui.add_space((width - w).max(0.0));
}

/// Ligne de réglage: titre, sous-titre, contrôle à droite.
pub(crate) fn row(ui: &mut Ui, title: &str, sub: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) -> Response {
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

pub(crate) fn section(ui: &mut Ui, title: &str) {
    ui.add_space(20.0);
    ui.label(bold(title, 17.0));
    ui.add_space(6.0);
}

/// Tuile d'action rapide.
pub(crate) fn tile(ui: &mut Ui, icon: &str, tint: Color32, title: &str, sub: &str) -> bool {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::click());
    let lift = ui.ctx().animate_bool_responsive(resp.id, resp.hovered()) * 2.0;
    let rect = rect.translate(vec2(0.0, -lift));
    let a = if OPAQUE.load(Ordering::Relaxed) { 1.0 } else { 0.74 };
    ui.painter().rect_filled(rect.translate(vec2(0.0, 4.0 + lift)), 18.0, Color32::from_black_alpha(p.shadow / 2 + 6));
    ui.painter().rect_filled(rect, 18.0, p.card.gamma_multiply(a));
    ui.painter().add(glass::highlight(rect, 18.0, p.hl / 3));
    ui.painter().rect_stroke(rect, 18.0, Stroke::new(1.0, p.rim), egui::StrokeKind::Inside);
    focus_ring(ui, &resp, rect, 18.0);
    let ic = Rect::from_min_size(rect.min + vec2(16.0, 14.0), vec2(36.0, 36.0));
    ui.painter().rect_filled(ic, 10.0, tint);
    ui.painter().add(glass::highlight(ic, 10.0, 90));
    ui.painter().text(ic.center(), Align2::CENTER_CENTER, icon, FontId::proportional(19.0), Color32::WHITE);
    let tf = FontId::new(14.5, FontFamily::Name("bold".into()));
    ui.painter().text(rect.min + vec2(16.0, 62.0), Align2::LEFT_TOP, title, tf, p.text);
    ui.painter().text(rect.min + vec2(16.0, 81.0), Align2::LEFT_TOP, sub, FontId::proportional(12.0), p.text2);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(crate) fn metric(ui: &mut Ui, label: &str, before: Option<f64>, now: Option<f64>, unit: &str, dec: usize) {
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

pub(crate) fn paint_background(ui: &Ui) {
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

/// Pose l'icône de l'exe (ressource 1) sur la fenêtre: grande pour la barre des tâches, petite pour la barre de titre.
/// eframe ne le fait que si la fenêtre est déjà active, ce qui n'arrive pas toujours après l'invite UAC.
#[cfg(windows)]
pub(crate) fn set_window_icon(hwnd: isize) {
    use windows_sys::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};
    let hwnd = hwnd as windows_sys::Win32::Foundation::HWND;
    // SAFETY: hwnd est la fenêtre de l'application; l'icône vient des ressources de notre propre exe.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let size = GetSystemMetrics(metric);
            let icon = LoadImageW(module, 1 as _, IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
            if !icon.is_null() {
                SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
            }
        }
    }
}

/// Active le flou acrylique de Windows 11 derrière la fenêtre. Faux si indisponible.
#[cfg(windows)]
pub(crate) fn set_backdrop(hwnd: isize, on: bool, dark: bool) -> bool {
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
