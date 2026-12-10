//! Graphiques et scènes 3D dessinés avec le peintre d'egui (aucune dépendance en plus).
use super::*;
use egui::Mesh;

/// Assombrit une couleur opaque (k < 1) ou l'éclaircit vers le blanc (k > 1).
pub(crate) fn shade(c: Color32, k: f32) -> Color32 {
    if k <= 1.0 {
        let f = |x: u8| (x as f32 * k) as u8;
        Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), c.a())
    } else {
        lerp_color(c, Color32::WHITE, (k - 1.0).min(1.0))
    }
}

/// Valeur animée qui part de 0 au premier affichage, puis glisse vers chaque nouvelle cible.
pub(crate) fn count_up(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, target: f32, secs: f32) -> f32 {
    let id = ui.scope_id().with(("count_up", id));
    let ctx = ui.ctx();
    if ctx.data(|d| d.get_temp::<bool>(id).is_none()) {
        ctx.data_mut(|d| d.insert_temp(id, true));
        ctx.animate_value_with_time(id.with(0), 0.0, secs);
    }
    ctx.animate_value_with_time(id.with(0), target, secs)
}

fn quad(mesh: &mut Mesh, pts: [Pos2; 4], color: Color32) {
    let i = mesh.vertices.len() as u32;
    for p in pts {
        mesh.colored_vertex(p, color);
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

/// Petite étiquette sur fond de verre (survol des graphiques, noms dans la 3D).
fn tag(painter: &egui::Painter, at: Pos2, anchor: Align2, text: String) {
    let p = pal();
    let g = painter.layout_no_wrap(text, FontId::proportional(12.0), p.text);
    let r = anchor.anchor_size(at, g.size()).expand2(vec2(7.0, 3.0));
    painter.rect(r, 7.0, p.card, Stroke::new(1.0, p.sep), egui::StrokeKind::Inside);
    painter.galley(r.min + vec2(7.0, 3.0), g, p.text);
}

/// Courbe remplie d'un dégradé, avec la valeur sous la souris.
/// `values`: du plus ancien au plus récent, une mesure par seconde; `window`: secondes affichées.
pub(crate) fn area_chart(ui: &mut Ui, h: f32, values: &[f32], max: f32, window: usize, color: Color32, fmt: &dyn Fn(f32) -> String) {
    let p = pal();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 10.0, p.track.gamma_multiply(0.35));
    for k in 1..4 {
        painter.hline(r.left() + 6.0..=r.right() - 6.0, r.top() + r.height() * k as f32 / 4.0, Stroke::new(1.0, p.sep.gamma_multiply(0.7)));
    }
    let n = values.len().min(window);
    if n < 2 {
        return;
    }
    let v = &values[values.len() - n..];
    let step = (r.width() - 8.0) / (window.max(2) - 1) as f32;
    let pt = |j: usize| pos2(r.right() - 4.0 - step * (n - 1 - j) as f32, r.bottom() - 4.0 - (r.height() - 8.0) * (v[j] / max).clamp(0.0, 1.0));
    let pts: Vec<Pos2> = (0..n).map(pt).collect();
    // Dégradé: couleur sous la courbe, transparente en bas.
    let mut mesh = Mesh::default();
    let (top, bottom) = (color.gamma_multiply(0.38), color.gamma_multiply(0.0));
    for (j, q) in pts.iter().enumerate() {
        mesh.colored_vertex(*q, top);
        mesh.colored_vertex(pos2(q.x, r.bottom()), bottom);
        if j > 0 {
            let i = (j * 2) as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    painter.add(mesh);
    painter.add(Shape::line(pts.clone(), Stroke::new(2.0, color)));
    if let Some(m) = resp.hover_pos() {
        let j = (n - 1).saturating_sub(((r.right() - 4.0 - m.x) / step).round().max(0.0) as usize);
        let q = pts[j];
        painter.vline(q.x, r.top() + 4.0..=r.bottom() - 4.0, Stroke::new(1.0, p.text2.gamma_multiply(0.5)));
        painter.circle(q, 4.0, color, Stroke::new(2.0, p.card));
        let ago = n - 1 - j;
        let when = if ago == 0 { "maintenant".to_string() } else { format!("il y a {ago} s") };
        let anchor = if q.x > r.center().x { Align2::RIGHT_BOTTOM } else { Align2::LEFT_BOTTOM };
        tag(&painter, q + vec2(if q.x > r.center().x { -8.0 } else { 8.0 }, -8.0), anchor, format!("{} · {when}", fmt(v[j])));
    }
}

/// Couleur d'une charge 0-100: vert, orange puis rouge.
pub(crate) fn load_color(load: f32) -> Color32 {
    let p = pal();
    let t = (load / 100.0).clamp(0.0, 1.0);
    if t < 0.6 { lerp_color(p.green, p.orange, t / 0.6) } else { lerp_color(p.orange, p.red, (t - 0.6) / 0.4) }
}

/// Grille de chaleur: une case par cœur logique, colorée selon sa charge.
pub(crate) fn heat_grid(ui: &mut Ui, loads: &[f32]) {
    let p = pal();
    let (cw, ch, gap) = (58.0, 40.0, 6.0);
    let cols = ((ui.available_width() + gap) / (cw + gap)).floor().max(1.0) as usize;
    let rows = loads.len().div_ceil(cols);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (ch + gap) - gap), Sense::hover());
    for (i, l) in loads.iter().enumerate() {
        let l = count_up(ui, ("coeur", i), *l, 0.6);
        let cell = Rect::from_min_size(r.min + vec2((i % cols) as f32 * (cw + gap), (i / cols) as f32 * (ch + gap)), vec2(cw, ch));
        let c = lerp_color(p.track.gamma_multiply(0.6), load_color(l), (l / 40.0).clamp(0.15, 1.0));
        ui.painter().rect_filled(cell, 8.0, c);
        let txt = if l > 30.0 { Color32::WHITE } else { p.text };
        ui.painter().text(cell.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, format!("{l:.0} %"), FontId::proportional(13.0), txt);
        ui.painter().text(cell.center() + vec2(0.0, 9.0), Align2::CENTER_CENTER, format!("cœur {}", i + 1), FontId::proportional(10.0), txt);
    }
}

/// Anneau de score en relief, incliné (se redresse au survol), rempli en animation.
pub(crate) fn score_3d(ui: &mut Ui, score: f32, size: f32) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size * 0.82), Sense::hover());
    let f = count_up(ui, "score", score.clamp(0.0, 100.0), 1.2) / 100.0;
    let tilt = ui.ctx().animate_value_with_time(resp.id.with("tilt"), if resp.hovered() { 0.7 } else { 0.48 }, 0.35);
    let (c, rad, w, depth) = (rect.center() - vec2(0.0, size * 0.06), size * 0.38, size * 0.1, size * 0.07);
    let at = |a: f32, rr: f32, dz: f32| pos2(c.x + rr * a.cos(), c.y + rr * a.sin() * tilt + dz);
    let painter = ui.painter();
    painter.add(Shape::ellipse_filled(c + vec2(0.0, rad * tilt + depth + 6.0), vec2(rad * 0.9, rad * tilt * 0.25), Color32::from_black_alpha(28)));
    let n = 180;
    let (lit, dim) = (shade(p.accent, 1.35), p.accent);
    let color = |i: usize| if (i as f32) < f * n as f32 { lerp_color(lit, dim, i as f32 / n as f32) } else { p.track };
    let (mut walls, mut tops) = (Mesh::default(), Mesh::default());
    for i in 0..n {
        let (a0, a1) = (-FRAC_PI_2 + TAU * i as f32 / n as f32, -FRAC_PI_2 + TAU * (i + 1) as f32 / n as f32);
        let col = color(i);
        let mid = (a0 + a1) / 2.0;
        // Paroi extérieure visible devant, paroi intérieure visible derrière.
        if mid.sin() > 0.0 {
            quad(&mut walls, [at(a0, rad + w / 2.0, 0.0), at(a1, rad + w / 2.0, 0.0), at(a1, rad + w / 2.0, depth), at(a0, rad + w / 2.0, depth)], shade(col, 0.72));
        } else {
            quad(&mut walls, [at(a0, rad - w / 2.0, 0.0), at(a1, rad - w / 2.0, 0.0), at(a1, rad - w / 2.0, depth), at(a0, rad - w / 2.0, depth)], shade(col, 0.6));
        }
        let light = 1.0 + 0.12 * (-mid.sin()).max(0.0);
        quad(&mut tops, [at(a0, rad + w / 2.0, 0.0), at(a1, rad + w / 2.0, 0.0), at(a1, rad - w / 2.0, 0.0), at(a0, rad - w / 2.0, 0.0)], shade(col, light));
    }
    painter.add(walls);
    painter.add(tops);
    let big = FontId::new(size * 0.17, FontFamily::Name("bold".into()));
    painter.text(c - vec2(0.0, size * 0.02), Align2::CENTER_CENTER, format!("{:.0}", f * 100.0), big, p.text);
    painter.text(c + vec2(0.0, size * 0.11), Align2::CENTER_CENTER, "sur 100", FontId::proportional(12.0), p.text2);
}

/// Carte « en blocs » (treemap): chaque rectangle a une aire proportionnelle à sa taille.
/// Renvoie l'index de l'élément cliqué.
pub(crate) fn treemap(ui: &mut Ui, h: f32, items: &[(String, u64)], fmt: &dyn Fn(u64) -> String) -> Option<usize> {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let total: u64 = items.iter().map(|x| x.1).sum();
    if total == 0 {
        return None;
    }
    let rects = squarify(items.iter().map(|x| x.1 as f64 / total as f64 * (r.width() * r.height()) as f64).collect(), r);
    let painter = ui.painter_at(r);
    let mut clicked = None;
    for (i, cell) in rects.iter().enumerate() {
        let cell = cell.shrink(1.5);
        let base = PIE[i % PIE.len()];
        let hover = resp.hover_pos().is_some_and(|m| cell.contains(m));
        painter.rect_filled(cell, 6.0, if hover { shade(base, 1.15) } else { base });
        if cell.width() > 60.0 && cell.height() > 34.0 {
            let clip = painter.with_clip_rect(cell.shrink(6.0));
            clip.text(cell.min + vec2(8.0, 7.0), Align2::LEFT_TOP, &items[i].0, FontId::proportional(12.5), Color32::WHITE);
            clip.text(cell.min + vec2(8.0, 23.0), Align2::LEFT_TOP, fmt(items[i].1), FontId::proportional(11.0), Color32::from_white_alpha(210));
        }
        if hover {
            if resp.clicked() {
                clicked = Some(i);
            }
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    clicked
}

/// Découpe « squarified » (Bruls et al.): des blocs proches du carré, triés du plus grand au plus petit.
fn squarify(areas: Vec<f64>, r: Rect) -> Vec<Rect> {
    let mut out = vec![Rect::NOTHING; areas.len()];
    let mut order: Vec<usize> = (0..areas.len()).collect();
    order.sort_by(|a, b| areas[*b].total_cmp(&areas[*a]));
    let mut free = r;
    let mut i = 0;
    while i < order.len() {
        let side = free.width().min(free.height()) as f64;
        let worst = |row: &[usize]| {
            let s: f64 = row.iter().map(|k| areas[*k]).sum();
            let (mx, mn) = row.iter().fold((0.0_f64, f64::MAX), |(a, b), k| (a.max(areas[*k]), b.min(areas[*k])));
            (side * side * mx / (s * s)).max(s * s / (side * side * mn.max(1e-9)))
        };
        let mut j = i + 1;
        while j < order.len() && worst(&order[i..=j]) <= worst(&order[i..j]) {
            j += 1;
        }
        let row = &order[i..j];
        let s: f64 = row.iter().map(|k| areas[*k]).sum();
        let thick = (s / side) as f32;
        let mut off = 0.0;
        for k in row {
            let len = (areas[*k] / s * side) as f32;
            out[*k] = if free.width() >= free.height() {
                Rect::from_min_size(free.min + vec2(0.0, off), vec2(thick, len))
            } else {
                Rect::from_min_size(free.min + vec2(off, 0.0), vec2(len, thick))
            };
            off += len;
        }
        free = if free.width() >= free.height() { Rect::from_min_max(free.min + vec2(thick, 0.0), free.max) } else { Rect::from_min_max(free.min + vec2(0.0, thick), free.max) };
        i = j;
    }
    out
}

/// Bloc d'une scène 3D: centre de la face du bas, dimensions (x, y vers le haut, z), couleur, étiquette.
pub(crate) struct Block {
    pub pos: [f32; 3],
    pub size: [f32; 3],
    pub color: Color32,
    pub label: Option<String>,
}

/// Scène 3D simple (blocs), tournée à la souris. Le premier bloc est le socle, dessiné en premier;
/// les autres sont dessinés du plus lointain au plus proche.
pub(crate) fn scene_3d(ui: &mut Ui, h: f32, blocks: &[Block]) {
    let p = pal();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::drag());
    let id = resp.id.with("angles");
    let mut ang: Vec2 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(vec2(0.65, 0.55));
    if resp.dragged() {
        ang += resp.drag_delta() * 0.008;
        ang.y = ang.y.clamp(0.12, 1.35);
        ui.ctx().data_mut(|d| d.insert_temp(id, ang));
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(if resp.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
    }
    let (sy, cy) = ang.x.sin_cos();
    let (sp, cp) = ang.y.sin_cos();
    let rot = |v: [f32; 3]| {
        let (x, z) = (v[0] * cy - v[2] * sy, v[0] * sy + v[2] * cy);
        [x, v[1] * cp - z * sp, v[1] * sp + z * cp]
    };
    let scale = r.height() / 270.0;
    let center = r.center();
    let proj = |v: [f32; 3]| {
        let q = rot(v);
        let k = 900.0 / (900.0 - q[2]);
        center + vec2(q[0], -q[1]) * scale * k
    };
    let light = {
        let l = [0.35_f32, 0.85, 0.4];
        let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        [l[0] / n, l[1] / n, l[2] / n]
    };
    // (bloc, profondeur du bloc, profondeur de la face, coins, couleur)
    let mut faces: Vec<(usize, f32, f32, [Pos2; 4], Color32)> = vec![];
    for (bi, b) in blocks.iter().enumerate() {
        let ([x, y, z], [w, hh, d]) = (b.pos, b.size);
        let c = |i: usize| [x + if i & 1 == 0 { -w / 2.0 } else { w / 2.0 }, y + if i & 2 == 0 { 0.0 } else { hh }, z + if i & 4 == 0 { -d / 2.0 } else { d / 2.0 }];
        // (coins, normale)
        let sides: [([usize; 4], [f32; 3]); 6] = [
            ([2, 3, 7, 6], [0.0, 1.0, 0.0]),
            ([0, 4, 5, 1], [0.0, -1.0, 0.0]),
            ([0, 2, 6, 4], [-1.0, 0.0, 0.0]),
            ([1, 5, 7, 3], [1.0, 0.0, 0.0]),
            ([0, 1, 3, 2], [0.0, 0.0, -1.0]),
            ([4, 6, 7, 5], [0.0, 0.0, 1.0]),
        ];
        let block_depth = if bi == 0 { f32::MIN } else { rot([x, y + hh / 2.0, z])[2] };
        for (idx, n) in sides {
            if rot(n)[2] <= 0.0 {
                continue; // face tournée vers l'arrière
            }
            let lum = 0.55 + 0.5 * (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).max(0.0);
            let depth = idx.iter().map(|i| rot(c(*i))[2]).sum::<f32>() / 4.0;
            faces.push((bi, block_depth, depth, idx.map(|i| proj(c(i))), shade(b.color, lum)));
        }
    }
    faces.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)).then(a.2.total_cmp(&b.2)));
    let painter = ui.painter_at(r);
    let mut mesh = Mesh::default();
    for (.., pts, col) in &faces {
        quad(&mut mesh, *pts, *col);
    }
    painter.add(mesh);
    for (.., pts, _) in &faces {
        painter.add(Shape::closed_line(pts.to_vec(), Stroke::new(0.6, Color32::from_black_alpha(40))));
    }
    // Pastilles numérotées sur les blocs, légende en dessous (les noms ne se chevauchent pas).
    let labeled: Vec<&Block> = blocks.iter().filter(|b| b.label.is_some()).collect();
    for (k, b) in labeled.iter().enumerate() {
        let top = proj([b.pos[0], b.pos[1] + b.size[1], b.pos[2]]);
        painter.circle(top, 10.0, p.card, Stroke::new(2.0, b.color));
        painter.text(top, Align2::CENTER_CENTER, format!("{}", k + 1), FontId::proportional(11.5), p.text);
    }
    painter.text(r.left_bottom() + vec2(10.0, -8.0), Align2::LEFT_BOTTOM, "Faites glisser pour tourner", FontId::proportional(11.5), p.text2);
    ui.horizontal_wrapped(|ui| {
        for (k, b) in labeled.iter().enumerate() {
            let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
            ui.painter().rect_filled(dot, 3.0, b.color);
            ui.label(RichText::new(format!("{}  {}", k + 1, b.label.as_deref().unwrap_or_default())).size(12.5));
            ui.add_space(14.0);
        }
    });
}

/// Barres horizontales groupées « avant / après » pour une mesure.
pub(crate) fn compare_bars(ui: &mut Ui, label: &str, a: f32, b: f32, unit: &str) {
    let p = pal();
    let max = a.max(b).max(1e-3);
    ui.horizontal(|ui| {
        fixed(ui, 150.0, RichText::new(label).size(13.5));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for (v, col, who) in [(a, p.text2, "avant"), (b, p.accent, "après")] {
                ui.horizontal(|ui| {
                    let w = ui.available_width() - 130.0;
                    let (r, _) = ui.allocate_exact_size(vec2(w, 12.0), Sense::hover());
                    ui.painter().rect_filled(r, 6.0, p.track.gamma_multiply(0.5));
                    let shown = count_up(ui, (label, who), v, 0.8);
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * (shown / max).clamp(0.0, 1.0), r.height())), 6.0, col);
                    ui.label(RichText::new(format!("{shown:.0}{unit} {who}")).size(12.0).color(p.text2));
                });
            }
        });
    });
}

/// Histogramme de deux distributions superposées (temps d'image, 1 ms par case).
pub(crate) fn histogram(ui: &mut Ui, h: f32, a: &[u32], b: &[u32]) {
    let p = pal();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 10.0, p.track.gamma_multiply(0.35));
    let norm = |v: &[u32]| {
        let s = v.iter().sum::<u32>().max(1) as f32;
        v.iter().map(|x| *x as f32 / s).collect::<Vec<f32>>()
    };
    let (na, nb) = (norm(a), norm(b));
    let n = a.len().max(b.len()).max(1);
    let max = na.iter().chain(&nb).copied().fold(0.01, f32::max);
    let bw = (r.width() - 16.0) / n as f32;
    let plot = r.shrink2(vec2(8.0, 18.0));
    for (v, col, off) in [(&na, p.text2.gamma_multiply(0.55), 0.0), (&nb, p.accent, bw * 0.35)] {
        for (i, x) in v.iter().enumerate() {
            let hh = plot.height() * x / max;
            let x0 = plot.left() + i as f32 * bw + off;
            painter.rect_filled(Rect::from_min_max(pos2(x0, plot.bottom() - hh), pos2(x0 + bw * 0.6, plot.bottom())), 2.0, col);
        }
    }
    for ms in (0..=n).step_by(10) {
        let anchor = if ms == 0 { Align2::LEFT_BOTTOM } else if ms == n { Align2::RIGHT_BOTTOM } else { Align2::CENTER_BOTTOM };
        painter.text(pos2(plot.left() + ms as f32 * bw, r.bottom() - 3.0), anchor, format!("{ms} ms"), FontId::proportional(10.0), p.text2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squarify_couvre_tout() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0));
        let areas = vec![40000.0, 20000.0, 10000.0, 6000.0, 4000.0];
        let rects = squarify(areas.clone(), r);
        for (a, q) in areas.iter().zip(&rects) {
            assert!((q.area() as f64 - a).abs() < 1.0, "{q:?} {a}");
            assert!(r.expand(0.01).contains_rect(*q));
        }
    }
}
