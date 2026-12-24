//! TT+ midnight waterfront, shared by login and frosted panes.
pub mod snow;

use crate::theme::Palette;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Pos2, Rect, Shape};

fn v(pos: Pos2, color: Color32) -> Vertex {
    Vertex { pos, uv: WHITE_UV, color }
}

/// Additive light: premultiplied color with zero alpha adds to what is below.
fn glow(c: Color32, k: f32) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8, 0)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Deterministic pseudo-random in 0..1.
fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Vertical gradient quad.
fn gradient(mesh: &mut Mesh, r: Rect, top: Color32, bottom: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.vertices.push(v(r.left_top(), top));
    mesh.vertices.push(v(r.right_top(), top));
    mesh.vertices.push(v(r.right_bottom(), bottom));
    mesh.vertices.push(v(r.left_bottom(), bottom));
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

/// Paint the background over `rect`; `t` = time in seconds, `alpha` fades it,
/// `snow` (0–1, `snow::amount`) is how much it snows.
pub fn paint(painter: &egui::Painter, p: &Palette, rect: Rect, t: f32, alpha: f32, snow: f32) {
    painter.extend(shapes(p, rect, rect, t, alpha, false, snow));
}

/// Falling glyphs with cell-local chromatic noise.
pub fn glitch_overlay(painter: &egui::Painter, p: &Palette, rect: Rect, t: f32) {
    static DENSE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let dense = *DENSE.get_or_init(|| std::env::var("AURORA_LOGIN_SIGNAL").as_deref() != Ok("0"));
    let time = if painter.ctx().global_style().animation_time > 0.0 {
        t
    } else {
        17.0
    };
    let mut colors = [p.teal, p.indigo_light, p.violet_light, p.navy];
    if !dense {
        for c in &mut colors[..3] {
            *c = c.gamma_multiply(0.45);
        }
    }
    painter.add(aurora_render::digital_signal(rect, time, colors));
}
pub fn frosted(p: &Palette, rect: Rect, visible: Rect, t: f32, snow: f32) -> Vec<Shape> {
    shapes(p, rect, visible, t, 1.0, true, snow)
}

/// Shared login glass: a softened sky under the skin's lighter panel tint.
pub const LOGIN_TINT: f32 = 0.56;

/// The sky shown through a login card, with its own lights and panel tint.
pub fn frosted_pane(p: &Palette, screen: Rect, t: f32, pane: Rect, lights: Vec<Shape>, snow: f32) -> Vec<Shape> {
    let mut out = frosted(p, screen, pane, t, snow);
    out.extend(lights);
    let alpha = (f32::from(p.panel_alpha) * LOGIN_TINT) as u8;
    out.push(Shape::rect_filled(
        pane,
        0.0,
        Color32::from_rgba_unmultiplied(p.panel.r(), p.panel.g(), p.panel.b(), alpha),
    ));
    out
}

/// `visible`: the part of `rect` that will show (the flakes elsewhere are
/// skipped).
fn shapes(p: &Palette, rect: Rect, visible: Rect, t: f32, alpha: f32, soft: bool, snow: f32) -> Vec<Shape> {
    let mut out = Vec::new();
    let a = alpha.clamp(0.0, 1.0);
    // the flakes fade with the sky
    let snow = snow.clamp(0.0, 1.0) * a;
    let (w, h) = (rect.width(), rect.height());
    let fade = |c: Color32| c.gamma_multiply(a);

    let night = mix(p.navy, Color32::BLACK, 0.65);
    let at = |x: f32, y: f32| Pos2::new(rect.left() + w * x, rect.top() + h * y);
    let sea = 0.79;
    let mut m = Mesh::default();
    gradient(
        &mut m,
        Rect::from_min_max(rect.min, at(1., sea)),
        fade(night),
        fade(mix(p.navy, p.indigo, 0.58)),
    );
    gradient(&mut m, Rect::from_min_max(at(0., sea), rect.max), fade(p.navy), fade(night));
    out.push(Shape::mesh(m));
    for (x, c) in [(0.19, p.teal), (0.80, p.violet_light)] {
        out.push(radial_glow_shape(at(x, 0.68), h * 0.57, c, a * 0.35));
    }
    out.extend(snow::flakes(p, rect, visible, t, snow, snow::Depth::Far, soft));
    let mut city = Mesh::default();
    let mut block = |x: f32, y: f32, dx: f32, dy: f32, c: Color32, b: Color32| {
        let r = Rect::from_min_max(at(x, y), at(x + dx, y + dy));
        if visible.intersects(r) {
            gradient(&mut city, r, c, b);
        }
    };
    for layer in 0..2 {
        let n = if layer == 0 { 74 } else { 42 };
        let dx = 1. / n as f32;
        for i in 0..n {
            let seed = i + layer * 117;
            let x = i as f32 * dx;
            let height = (0.045 + 0.38 * hash(seed + 47).powi(2)) * (0.26 + (x - 0.5).abs() * 1.7);
            let y = sea - height;
            let ink = fade(mix(night, p.indigo, if layer == 0 { 0.20 } else { 0.045 }));
            block(x, y, dx, height, ink, fade(night));
            let c = if hash(seed + 22) > 0.5 { p.teal } else { p.violet_light };
            let light = glow(c, a * (0.24 + 0.16 * (t * 0.7 + seed as f32).sin()));
            block(x + dx * 0.12, y, dx * 0.045, height, light, glow(c, 0.));
            if snow > 0.0 {
                let frost = glow(p.ink, snow * snow::cap(height * 3.0) * 0.32);
                block(x, y, dx, 0.0015, frost, frost);
            }
            if height > 0.17 {
                block(x + dx * 0.4, y - 0.05, dx * 0.028, 0.05, light, ink);
                block(x + dx * 0.33, y - 0.05, dx * 0.15, 0.003, light, light);
            }
            if soft || layer == 0 {
                continue;
            }
            for j in 1..(height * 85.) as u32 {
                if hash(seed * 99 + j) > 0.49 {
                    block(x + dx * 0.3, y + j as f32 / 85., dx * 0.52, 0.002, light, light);
                }
            }
            for j in 0..9 {
                let d = hash(seed * 37 + j);
                let offset = (t * 1.3 + d * 91.).sin() * 0.004;
                let b = glow(c, a * 0.31 * (1. - d));
                block(x + dx * 0.2 + offset, sea + 0.20 * d, dx * (0.26 + d), 0.0018, b, b);
            }
        }
    }
    out.push(Shape::mesh(city));
    // Blend the skyline into its reflection before drawing the foreground rain.
    let mut haze = Mesh::default();
    let clear = p.navy.gamma_multiply(0.0);
    let horizon = fade(p.navy);
    gradient(&mut haze, Rect::from_min_max(at(0., sea - 0.085), at(1., sea)), clear, horizon);
    gradient(&mut haze, Rect::from_min_max(at(0., sea), at(1., sea + 0.085)), horizon, clear);
    out.push(Shape::mesh(haze));
    for depth in [snow::Depth::Middle, snow::Depth::Near] {
        out.extend(snow::flakes(p, rect, visible, t, snow, depth, soft));
    }
    out
}

/// Soft radial light (additive): `intensity` at the center fading to zero
/// at `radius`, smooth (no visible rings).
pub fn radial_glow(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32, intensity: f32) {
    painter.add(radial_glow_shape(center, radius, color, intensity));
}

/// `radial_glow` as a shape, for a caller that orders its own shapes.
pub fn radial_glow_shape(center: Pos2, radius: f32, color: Color32, intensity: f32) -> Shape {
    let mut m = Mesh::default();
    const SEG: usize = 48;
    const RINGS: [(f32, f32); 4] = [(0.0, 1.0), (0.35, 0.62), (0.7, 0.22), (1.0, 0.0)];
    for (r, k) in RINGS {
        for s in 0..SEG {
            let a = s as f32 / SEG as f32 * std::f32::consts::TAU;
            let pos = center + egui::vec2(a.cos(), a.sin()) * radius * r;
            m.vertices.push(v(pos, glow(color, intensity * k)));
        }
    }
    for ring in 0..RINGS.len() as u32 - 1 {
        for s in 0..SEG as u32 {
            let (a0, a1) = (ring * SEG as u32 + s, ring * SEG as u32 + (s + 1) % SEG as u32);
            let (b0, b1) = (a0 + SEG as u32, a1 + SEG as u32);
            m.add_triangle(a0, b0, b1);
            m.add_triangle(a0, b1, a1);
        }
    }
    Shape::mesh(m)
}
