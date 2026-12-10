//! Effet « Liquid Glass » dessiné avec egui: verre translucide, reflet spéculaire en haut,
//! liseré lumineux, et taches de couleur floues en arrière-plan (que le verre laisse deviner).
use eframe::egui::{Color32, Mesh, Pos2, Rect, Shape, Stroke, pos2};

/// Contour du haut d'un rectangle arrondi: du milieu gauche, par les deux coins, au milieu droit.
fn top_path(rect: Rect, r: f32, frac: f32) -> Vec<Pos2> {
    let r = r.min(rect.height() / 2.0).min(rect.width() / 2.0);
    let y_mid = (rect.top() + rect.height() * frac).max(rect.top() + r);
    let mut pts = vec![pos2(rect.left(), y_mid)];
    let arc = |c: Pos2, a0: f32, pts: &mut Vec<Pos2>| {
        for i in 0..=8 {
            let a = (a0 + 90.0 * i as f32 / 8.0).to_radians();
            pts.push(c + r * eframe::egui::vec2(a.cos(), a.sin()));
        }
    };
    arc(pos2(rect.left() + r, rect.top() + r), 180.0, &mut pts);
    arc(pos2(rect.right() - r, rect.top() + r), 270.0, &mut pts);
    pts.push(pos2(rect.right(), y_mid));
    pts
}

/// Reflet doux qui s'estompe vers le bas (dégradé dans la moitié haute).
pub fn highlight(rect: Rect, r: f32, alpha: u8) -> Shape {
    let frac = 0.55;
    let pts = top_path(rect, r, frac);
    let bottom = pts[0].y;
    let h = (bottom - rect.top()).max(1.0);
    let mut m = Mesh::default();
    m.colored_vertex(pos2(rect.center().x, bottom), Color32::TRANSPARENT);
    for p in &pts {
        let t = ((p.y - rect.top()) / h).clamp(0.0, 1.0);
        m.colored_vertex(*p, Color32::from_white_alpha((alpha as f32 * (1.0 - t).powi(2)) as u8));
    }
    for i in 1..pts.len() as u32 {
        m.add_triangle(0, i, i + 1);
    }
    Shape::mesh(m)
}

/// Liseré spéculaire le long du bord supérieur.
pub fn rim(rect: Rect, r: f32, color: Color32) -> Shape {
    Shape::line(top_path(rect.shrink(0.5), r, 0.5), Stroke::new(1.0, color))
}

/// Liseré du bas (lumière réfractée, plus discrète): le contour du haut retourné.
pub fn rim_bottom(rect: Rect, r: f32, color: Color32) -> Shape {
    let rect = rect.shrink(0.5);
    let pts = top_path(rect, r, 0.5).into_iter().map(|p| pos2(p.x, rect.top() + rect.bottom() - p.y)).collect();
    Shape::line(pts, Stroke::new(1.0, color))
}

/// Tache de couleur floue (dégradé radial).
pub fn blob(center: Pos2, radius: f32, color: Color32) -> Shape {
    let mut m = Mesh::default();
    m.colored_vertex(center, color);
    let n = 64;
    for i in 0..=n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        m.colored_vertex(center + radius * eframe::egui::vec2(a.cos(), a.sin()), Color32::TRANSPARENT);
    }
    // Anneau intermédiaire pour un fondu plus doux qu'un simple dégradé linéaire.
    let mid = Color32::from_rgba_premultiplied(color.r() / 3, color.g() / 3, color.b() / 3, color.a() / 3);
    let base = m.vertices.len() as u32;
    for i in 0..=n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        m.colored_vertex(center + radius * 0.55 * eframe::egui::vec2(a.cos(), a.sin()), mid);
    }
    for i in 0..n as u32 {
        let (o0, o1, i0, i1) = (1 + i, 2 + i, base + i, base + i + 1);
        m.add_triangle(0, i0, i1);
        m.add_triangle(i0, o0, o1);
        m.add_triangle(i0, o1, i1);
    }
    Shape::mesh(m)
}

/// Police Segoe UI (Windows), avec une famille « bold » pour les titres et les valeurs.
pub fn fonts(ctx: &eframe::egui::Context) {
    let mut fonts = eframe::egui::FontDefinitions::default();
    let mut bold = fonts.families[&eframe::egui::FontFamily::Proportional].clone();
    for (name, paths, family) in [
        ("ui", [r"C:\Windows\Fonts\segoeui.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"], false),
        ("bold", [r"C:\Windows\Fonts\seguisb.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"], true),
    ] {
        if let Some(b) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts.font_data.insert(name.into(), std::sync::Arc::new(eframe::egui::FontData::from_owned(b)));
            if family {
                bold.insert(0, name.into());
            } else {
                fonts.families.get_mut(&eframe::egui::FontFamily::Proportional).unwrap().insert(0, name.into());
            }
        }
    }
    fonts.families.insert(eframe::egui::FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_stay_inside_rect() {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), eframe::egui::vec2(200.0, 40.0));
        let pts = top_path(rect, 20.0, 0.5);
        assert!(pts.iter().all(|p| rect.expand(0.01).contains(*p)));
        if let Shape::Mesh(m) = highlight(rect, 20.0, 80) {
            assert!(m.vertices.iter().all(|v| rect.expand(0.01).contains(v.pos)));
        } else {
            panic!("mesh attendu");
        }
    }
}
