//! Procedural HUD graphics: arc reactor with bloom, gradients, particles,
//! glass cards, gauges and sparklines. Everything is vector-drawn, so it stays
//! crisp at any resolution.

use super::theme::{orbitron, Palette};
use eframe::egui::{
    self, epaint::TextShape, pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Response, RichText, Sense,
    Shape, Stroke, Ui,
};
use std::f32::consts::TAU;

pub fn polar(c: Pos2, r: f32, a: f32) -> Pos2 {
    pos2(c.x + r * a.cos(), c.y + r * a.sin())
}

fn alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

/// Pseudo-random 0..1 from an integer (stable between frames).
fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x % 10_000) as f32 / 10_000.0
}

// ---------------------------------------------------------------- primitives

pub fn arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
    let n = (((a1 - a0).abs() * r) / 3.0).clamp(6.0, 240.0) as usize;
    let pts: Vec<Pos2> = (0..=n).map(|i| polar(c, r, a0 + (a1 - a0) * i as f32 / n as f32)).collect();
    p.add(Shape::line(pts, stroke));
}

/// Arc drawn three times: wide faint halo, mid glow and a crisp core line.
pub fn glow_arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, width: f32, color: Color32) {
    arc(p, c, r, a0, a1, Stroke::new(width * 4.0, alpha(color, 0.10)));
    arc(p, c, r, a0, a1, Stroke::new(width * 2.0, alpha(color, 0.22)));
    arc(p, c, r, a0, a1, Stroke::new(width, color));
}

/// Annulus whose colour fades from `inner` (at r0) to `outer` (at r1).
pub fn ring_gradient(p: &Painter, c: Pos2, r0: f32, r1: f32, inner: Color32, outer: Color32) {
    let n = ((r1.max(r0) * 0.6) as usize).clamp(32, 160);
    let mut m = Mesh::default();
    for i in 0..=n {
        let a = i as f32 / n as f32 * TAU;
        m.colored_vertex(polar(c, r0, a), inner);
        m.colored_vertex(polar(c, r1, a), outer);
    }
    for i in 0..n as u32 {
        let k = i * 2;
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 3, k + 2);
    }
    p.add(Shape::mesh(m));
}

/// Soft radial glow: `color` at the centre fading to transparent at `r`.
pub fn bloom(p: &Painter, c: Pos2, r: f32, color: Color32) {
    // Two-stage falloff looks closer to real light than a linear ramp.
    ring_gradient(p, c, 0.0, r * 0.35, color, alpha(color, 0.45));
    ring_gradient(p, c, r * 0.35, r, alpha(color, 0.45), Color32::TRANSPARENT);
}

/// Sector of an annulus with a fading tail (radar sweep).
fn sweep(p: &Painter, c: Pos2, r0: f32, r1: f32, head: f32, length: f32, color: Color32) {
    let n = 48;
    let mut m = Mesh::default();
    for i in 0..=n {
        let f = i as f32 / n as f32; // 0 = tail, 1 = head
        let a = head - length * (1.0 - f);
        let col = alpha(color, f * f);
        m.colored_vertex(polar(c, r0, a), col);
        m.colored_vertex(polar(c, r1, a), col);
    }
    for i in 0..n as u32 {
        let k = i * 2;
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 3, k + 2);
    }
    p.add(Shape::mesh(m));
}

pub fn vgradient(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.left_bottom(), bottom);
    m.colored_vertex(rect.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(Shape::mesh(m));
}

/// Horizontal line that fades out at both ends.
pub fn hline_fade(p: &Painter, x0: f32, x1: f32, y: f32, thickness: f32, color: Color32) {
    let mid = (x0 + x1) / 2.0;
    let mut m = Mesh::default();
    let h = thickness / 2.0;
    for (x, col) in [(x0, Color32::TRANSPARENT), (mid, color), (x1, Color32::TRANSPARENT)] {
        m.colored_vertex(pos2(x, y - h), col);
        m.colored_vertex(pos2(x, y + h), col);
    }
    for k in [0u32, 2] {
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 3, k + 2);
    }
    p.add(Shape::mesh(m));
}

/// Text laid out along a circle, centred on angle `mid`.
pub fn arc_text(p: &Painter, c: Pos2, r: f32, mid: f32, text: &str, font: FontId, color: Color32) {
    let glyphs: Vec<_> = text.chars().map(|ch| p.layout_no_wrap(ch.to_string(), font.clone(), color)).collect();
    let total: f32 = glyphs.iter().map(|g| g.size().x + 1.5).sum();
    let mut a = mid - total / r / 2.0;
    for g in glyphs {
        let w = g.size().x + 1.5;
        let ac = a + w / 2.0 / r;
        let rot = ac + TAU / 4.0;
        let half = vec2(g.size().x / 2.0, g.size().y / 2.0);
        let (s, co) = rot.sin_cos();
        let offset = vec2(half.x * co - half.y * s, half.x * s + half.y * co);
        let pos = polar(c, r, ac) - offset;
        p.add(Shape::Text(TextShape::new(pos, g, color).with_angle(rot)));
        a += w / r;
    }
}

// ---------------------------------------------------------------- scenery

/// Full-window backdrop: deep gradient, glow, hex lattice, drifting particles, vignette.
pub fn backdrop(p: &Painter, rect: Rect, pal: &Palette, t: f32, focus: Pos2) {
    vgradient(p, rect, Color32::from_rgb(5, 13, 25), Color32::from_rgb(1, 3, 8));
    bloom(p, focus, rect.width().max(rect.height()) * 0.55, alpha(pal.accent, 0.10));

    // Hexagon lattice, very faint.
    let s = 34.0;
    let h = s * 3f32.sqrt() / 2.0;
    let col = alpha(pal.accent, 0.035);
    let mut row = 0;
    let mut y = rect.top();
    while y < rect.bottom() + h {
        let off = if row % 2 == 0 { 0.0 } else { s * 1.5 };
        let mut x = rect.left() - s + off;
        while x < rect.right() + s {
            let pts: Vec<Pos2> = (0..6).map(|k| polar(pos2(x, y), s * 0.5, k as f32 * TAU / 6.0)).collect();
            p.add(Shape::closed_line(pts, Stroke::new(0.6_f32, col)));
            x += s * 3.0;
        }
        y += h / 2.0;
        row += 1;
    }

    // Particles drifting upwards.
    for i in 0..90u32 {
        let speed = 6.0 + hash(i * 7 + 1) * 18.0;
        let x = rect.left() + hash(i * 13 + 3) * rect.width() + (t * 0.3 + i as f32).sin() * 6.0;
        let y = rect.bottom() - ((hash(i * 31 + 5) * rect.height() + t * speed) % rect.height());
        let tw = 0.35 + 0.65 * (0.5 + 0.5 * (t * (0.6 + hash(i) * 1.6) + i as f32).sin());
        let size = 0.6 + hash(i * 17 + 11) * 1.6;
        p.circle_filled(pos2(x, y), size, alpha(pal.accent, 0.35 * tw));
    }

    // Vignette.
    let c = rect.center();
    let d = rect.size().length() / 2.0;
    ring_gradient(p, c, d * 0.55, d * 1.05, Color32::TRANSPARENT, Color32::from_black_alpha(200));
}

/// The arc reactor. `energy` 0..1 drives glow and pulse, `spin` rotation speed.
#[allow(clippy::too_many_arguments)]
pub fn reactor(p: &Painter, c: Pos2, r: f32, t: f32, color: Color32, energy: f32, spin: f32, caption: Option<&str>) {
    let e = energy.clamp(0.0, 1.0);
    let ts = t * spin;
    let white = Color32::from_rgb(225, 250, 255);

    // Bloom.
    bloom(p, c, r * 2.1, alpha(color, 0.16 + 0.14 * e));
    bloom(p, c, r * 1.05, alpha(color, 0.10 + 0.12 * e));

    // Orbiting caption.
    if let Some(text) = caption {
        arc_text(p, c, r * 1.22, -TAU / 4.0 + ts * 0.05, text, orbitron((r * 0.075).clamp(8.0, 13.0)), alpha(color, 0.75));
        arc(p, c, r * 1.30, 0.0, TAU, Stroke::new(0.6_f32, alpha(color, 0.25)));
    }

    // Outer dashed ring (slow) and frame rings.
    for i in 0..48 {
        let a0 = i as f32 / 48.0 * TAU - ts * 0.04;
        arc(p, c, r * 1.12, a0, a0 + TAU / 48.0 * 0.55, Stroke::new(1.2_f32, alpha(color, 0.35)));
    }
    p.circle_stroke(c, r, Stroke::new(1.4_f32, alpha(color, 0.75)));
    p.circle_stroke(c, r * 1.035, Stroke::new(0.7_f32, alpha(color, 0.35)));

    // Orbiting satellites.
    for k in 0..3 {
        let a = ts * (0.5 + 0.15 * k as f32) + k as f32 * TAU / 3.0;
        let pt = polar(c, r * 1.12, a);
        bloom(p, pt, r * 0.06, alpha(color, 0.9));
        p.circle_filled(pt, (r * 0.012).max(1.5), white);
    }

    // Tick ring.
    for i in 0..120 {
        let a = i as f32 / 120.0 * TAU + ts * 0.06;
        let long = i % 10 == 0;
        let r0 = r * 0.955;
        let r1 = r0 - if long { r * 0.065 } else { r * 0.028 };
        p.line_segment(
            [polar(c, r0, a), polar(c, r1, a)],
            Stroke::new(if long { 1.6_f32 } else { 0.8 }, alpha(color, if long { 0.95 } else { 0.4 })),
        );
    }

    // Radar sweep.
    sweep(p, c, r * 0.47, r * 0.86, ts * 1.4, 1.1, alpha(color, 0.30 + 0.25 * e));

    // Three glowing arcs.
    for k in 0..3 {
        let a0 = ts * 0.7 + k as f32 * TAU / 3.0;
        glow_arc(p, c, r * 0.84, a0, a0 + TAU / 3.0 * 0.62, (r * 0.018).max(1.8), alpha(color, 0.95));
        arc(p, c, r * 0.795, -a0 * 1.3, -a0 * 1.3 + 0.42, Stroke::new(1.5_f32, alpha(color, 0.6)));
    }

    // Coil blocks (counter-rotating) with a lit inner edge.
    let segs = 10;
    for i in 0..segs {
        let a0 = i as f32 / segs as f32 * TAU - ts * 0.3;
        let a1 = a0 + TAU / segs as f32 * 0.74;
        let (r0, r1) = (r * 0.53, r * 0.72);
        let pulse = 0.5 + 0.5 * (t * 3.2 + i as f32 * 0.7).sin();
        let lit = alpha(color, 0.35 + 0.35 * e * pulse);
        let dark = alpha(color, 0.06);
        let mut m = Mesh::default();
        m.colored_vertex(polar(c, r0, a0), lit);
        m.colored_vertex(polar(c, r1, a0 - 0.015), dark);
        m.colored_vertex(polar(c, r1, a1 + 0.015), dark);
        m.colored_vertex(polar(c, r0, a1), lit);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(Shape::mesh(m));
        let outline = vec![polar(c, r0, a0), polar(c, r1, a0 - 0.015), polar(c, r1, a1 + 0.015), polar(c, r0, a1)];
        p.add(Shape::closed_line(outline, Stroke::new(1.0_f32, alpha(color, 0.8))));
    }

    // Inner ring glow.
    ring_gradient(p, c, r * 0.40, r * 0.47, alpha(color, 0.05), alpha(color, 0.5));
    for i in 0..30 {
        let a0 = i as f32 / 30.0 * TAU + ts * 1.1;
        arc(p, c, r * 0.455, a0, a0 + TAU / 30.0 * 0.45, Stroke::new(1.6_f32, alpha(white, 0.55)));
    }

    // Triangle.
    let tri: Vec<Pos2> = (0..3).map(|i| polar(c, r * 0.38, -TAU / 4.0 + i as f32 * TAU / 3.0 + ts * 0.12)).collect();
    p.add(Shape::closed_line(tri.clone(), Stroke::new(5.0_f32, alpha(color, 0.18))));
    p.add(Shape::closed_line(tri, Stroke::new(1.8_f32, alpha(color, 0.9))));

    // Core.
    let core = r * 0.2 * (1.0 + 0.10 * e * (t * 6.0).sin());
    bloom(p, c, core * 2.6, alpha(color, 0.85));
    bloom(p, c, core * 1.3, alpha(white, 0.9));
    p.circle_stroke(c, core * 1.15, Stroke::new(1.5_f32, alpha(white, 0.7)));
    p.circle_filled(c, core * 0.45, white);
}

/// HUD callout line from the reactor to a label.
pub fn callout(p: &Painter, from: Pos2, elbow: Pos2, to: Pos2, color: Color32) {
    p.line_segment([from, elbow], Stroke::new(1.0_f32, alpha(color, 0.55)));
    p.line_segment([elbow, to], Stroke::new(1.0_f32, alpha(color, 0.55)));
    p.circle_filled(from, 2.5, color);
    p.circle_stroke(from, 5.0, Stroke::new(0.8_f32, alpha(color, 0.5)));
}

/// Audio level ring drawn around the reactor while listening/speaking.
pub fn level_ring(p: &Painter, c: Pos2, r: f32, t: f32, level: f32, color: Color32) {
    let n = 96;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let wobble = ((t * 7.0 + i as f32 * 0.45).sin() * 0.5 + 0.5) * ((t * 3.1 + i as f32 * 0.13).sin() * 0.5 + 0.5);
        let len = r * 0.02 + r * 0.22 * level * wobble;
        p.line_segment([polar(c, r * 1.05, a), polar(c, r * 1.05 + len, a)], Stroke::new(2.0_f32, alpha(color, 0.3 + 0.6 * level)));
    }
}

// ---------------------------------------------------------------- widgets

/// Glass card with a title, soft shadow and a highlighted top edge.
pub fn card<R>(ui: &mut Ui, pal: &Palette, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    // Fix the width up-front so wide content can never stretch the card.
    let content_w = (ui.available_width() - 30.0).max(60.0);
    let inner = egui::Frame::new()
        .fill(Color32::from_rgba_premultiplied(7, 18, 31, 205))
        .stroke(Stroke::new(1.0_f32, alpha(pal.accent, 0.20)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin { left: 14, right: 14, top: 12, bottom: 14 })
        .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 26, spread: 0, color: Color32::from_black_alpha(140) })
        .show(ui, |ui| {
            ui.set_width(content_w);
            if !title.is_empty() {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                    bloom(ui.painter(), dot.center(), 9.0, alpha(pal.accent, 0.6));
                    ui.painter().circle_filled(dot.center(), 3.0, pal.accent);
                    ui.label(RichText::new(title).font(orbitron(10.5)).color(pal.accent).extra_letter_spacing(2.0));
                });
                ui.add_space(6.0);
            }
            add(ui)
        });
    let r = inner.response.rect;
    hline_fade(ui.painter(), r.left() + 18.0, r.right() - 18.0, r.top() + 0.5, 1.5, alpha(pal.accent, 0.8));
    ui.add_space(12.0);
    inner.inner
}

/// Circular gauge 0..1 with glowing value arc.
pub fn gauge(ui: &mut Ui, pal: &Palette, size: f32, frac: f32, label: &str, value: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size + 16.0), Sense::hover());
    let p = ui.painter_at(rect.expand(8.0));
    let c = pos2(rect.center().x, rect.top() + size / 2.0);
    let r = size * 0.40;
    let start = TAU * 0.375;
    let sweep_a = TAU * 0.75;
    let frac = frac.clamp(0.0, 1.0);
    let col = if frac > 0.9 {
        pal.red
    } else if frac > 0.75 {
        pal.amber
    } else {
        pal.accent
    };
    bloom(&p, c, r * 1.1, alpha(col, 0.10));
    arc(&p, c, r, start, start + sweep_a, Stroke::new(4.0_f32, alpha(pal.accent, 0.10)));
    if frac > 0.002 {
        glow_arc(&p, c, r, start, start + sweep_a * frac, 3.5, col);
        let end = polar(c, r, start + sweep_a * frac);
        bloom(&p, end, 9.0, alpha(col, 0.8));
        p.circle_filled(end, 2.6, Color32::WHITE);
    }
    for i in 0..=20 {
        let a = start + sweep_a * i as f32 / 20.0;
        let long = i % 5 == 0;
        p.line_segment(
            [polar(c, r * 0.72, a), polar(c, r * if long { 0.82 } else { 0.78 }, a)],
            Stroke::new(1.0_f32, alpha(pal.accent, if long { 0.6 } else { 0.25 })),
        );
    }
    p.text(c, Align2::CENTER_CENTER, value, orbitron(size * 0.17), pal.white);
    p.text(pos2(c.x, rect.bottom() - 6.0), Align2::CENTER_CENTER, label, orbitron(9.0), pal.text_dim);
}

pub fn sparkline(ui: &mut Ui, pal: &Palette, data: &[f32], height: f32, max: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let p = ui.painter_at(rect.expand(4.0));
    for i in 1..4 {
        let y = rect.top() + rect.height() * i as f32 / 4.0;
        hline_fade(&p, rect.left(), rect.right(), y, 0.6, alpha(pal.accent, 0.12));
    }
    if data.len() < 2 {
        return;
    }
    let n = data.len();
    let pts: Vec<Pos2> = data
        .iter()
        .enumerate()
        .map(|(i, v)| {
            pos2(
                rect.left() + rect.width() * i as f32 / (n - 1) as f32,
                rect.bottom() - (v / max).clamp(0.0, 1.0) * (rect.height() - 4.0) - 2.0,
            )
        })
        .collect();
    let mut m = Mesh::default();
    for pt in &pts {
        m.colored_vertex(*pt, alpha(pal.accent, 0.35));
        m.colored_vertex(pos2(pt.x, rect.bottom()), Color32::TRANSPARENT);
    }
    for i in 0..(n as u32 - 1) {
        let k = i * 2;
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 3, k + 2);
    }
    p.add(Shape::mesh(m));
    p.add(Shape::line(pts.clone(), Stroke::new(4.0_f32, alpha(pal.accent, 0.15))));
    p.add(Shape::line(pts.clone(), Stroke::new(1.6_f32, pal.accent)));
    if let Some(last) = pts.last() {
        bloom(&p, *last, 8.0, alpha(pal.accent, 0.9));
        p.circle_filled(*last, 2.2, Color32::WHITE);
    }
}

/// Rounded bar meter.
pub fn bar(ui: &mut Ui, pal: &Palette, frac: f32, height: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let p = ui.painter_at(rect.expand(3.0));
    p.rect_filled(rect, height / 2.0, alpha(pal.accent, 0.08));
    let frac = frac.clamp(0.0, 1.0);
    if frac <= 0.0 {
        return;
    }
    let col = if frac > 0.9 {
        pal.red
    } else if frac > 0.75 {
        pal.amber
    } else {
        pal.accent
    };
    let mut fill = rect;
    fill.set_width((rect.width() * frac).max(height));
    p.rect_filled(fill.expand(1.5), height, alpha(col, 0.15));
    p.rect_filled(fill, height / 2.0, alpha(col, 0.85));
}

/// Round icon button (ghost style); `active` lights it up and pulses.
#[allow(clippy::too_many_arguments)]
pub fn round_button(ui: &mut Ui, pal: &Palette, icon: &str, size: f32, active: bool, color: Color32, t: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = ui.painter_at(rect.expand(12.0));
    let c = rect.center();
    let r = size / 2.0;
    let hover = resp.hovered();
    if active {
        let pulse = 0.5 + 0.5 * (t * 4.0).sin();
        bloom(&p, c, r * 2.0, alpha(color, 0.35 + 0.2 * pulse));
        p.circle_stroke(c, r + 3.0 + 4.0 * pulse, Stroke::new(1.0_f32, alpha(color, 0.5 * (1.0 - pulse) + 0.2)));
    } else if hover {
        bloom(&p, c, r * 1.8, alpha(color, 0.25));
    }
    p.circle_filled(c, r, if active { alpha(color, 0.28) } else { Color32::from_rgba_premultiplied(9, 24, 40, 230) });
    p.circle_stroke(c, r, Stroke::new(1.2_f32, alpha(color, if hover || active { 0.95 } else { 0.45 })));
    p.text(
        c,
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(size * 0.42),
        if active || hover { Color32::WHITE } else { alpha(pal.text, 0.9) },
    );
    resp
}
