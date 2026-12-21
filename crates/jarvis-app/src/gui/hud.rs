//! Procedural graphics: the Aurora core (a living particle sphere wrapped in
//! ribbons of light), backdrop, vector icons and small widgets.

use super::theme::{medium, strong, veil, Palette, INK};
use eframe::egui::{
    self, lerp, pos2, vec2, Align2, Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui,
};
use std::f32::consts::TAU;

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| lerp(x as f32..=y as f32, t) as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

fn polar(c: Pos2, r: f32, a: f32) -> Pos2 {
    pos2(c.x + r * a.cos(), c.y + r * a.sin())
}

pub fn arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
    let n = (((a1 - a0).abs() * r) / 2.5).clamp(6.0, 200.0) as usize;
    p.add(Shape::line((0..=n).map(|i| polar(c, r, a0 + (a1 - a0) * i as f32 / n as f32)).collect(), stroke));
}

/// Soft radial light with a smooth (bell-shaped) falloff.
pub fn glow(p: &Painter, c: Pos2, r: f32, color: Color32) {
    const RINGS: u32 = 12;
    const N: u32 = 48;
    let mut m = Mesh::default();
    m.colored_vertex(c, color);
    for k in 1..=RINGS {
        let x = k as f32 / RINGS as f32;
        let col = color.gamma_multiply((1.0 - x * x).powi(2));
        for i in 0..N {
            m.colored_vertex(polar(c, r * x, i as f32 / N as f32 * TAU), col);
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        m.add_triangle(0, 1 + i, 1 + j);
        for k in 0..RINGS - 1 {
            let (a, b) = (1 + k * N, 1 + (k + 1) * N);
            m.add_triangle(a + i, b + i, b + j);
            m.add_triangle(a + i, b + j, a + j);
        }
    }
    p.add(Shape::mesh(m));
}

// ------------------------------------------------------------ Aurora core

/// Smoothly animated state of the core. Everything eases towards its target,
/// so changing mood never makes it jump.
#[derive(Clone, Copy)]
pub struct Aurora {
    pub colors: [Color32; 3],
    pub energy: f32,
    angle: f32,
    flow: f32,
}

impl Aurora {
    pub fn new(colors: [Color32; 3]) -> Self {
        Self { colors, energy: 0.2, angle: 0.0, flow: 0.0 }
    }

    pub fn step(&mut self, dt: f32, colors: [Color32; 3], energy: f32, speed: f32) {
        let k = 1.0 - (-dt * 5.0).exp();
        for (c, target) in self.colors.iter_mut().zip(colors) {
            // At least one unit per channel, otherwise rounding stalls the fade.
            let near = |a: u8, b: u8| {
                let d = (b as f32 - a as f32) * k;
                let d = if d.abs() < 1.0 { (b as f32 - a as f32).clamp(-1.0, 1.0) } else { d };
                (a as f32 + d).round() as u8
            };
            *c = Color32::from_rgb(near(c.r(), target.r()), near(c.g(), target.g()), near(c.b(), target.b()));
        }
        self.energy += (energy - self.energy) * (1.0 - (-dt * 7.0).exp());
        self.angle += dt * speed * 0.35;
        self.flow += dt * (0.5 + speed * 0.7);
    }

    fn color(&self, x: f32) -> Color32 {
        let x = x.clamp(0.0, 1.0) * 2.0;
        if x < 1.0 {
            mix(self.colors[0], self.colors[1], x)
        } else {
            mix(self.colors[1], self.colors[2], x - 1.0)
        }
    }

    /// Paint the core. `form` 0..1 gathers the particles into the sphere.
    pub fn paint(&self, p: &Painter, c: Pos2, r: f32, form: f32) {
        let (t, e) = (self.flow, self.energy.clamp(0.0, 1.3));
        let big = r > 40.0;
        let ease = form * form * (3.0 - 2.0 * form);
        glow(p, c, r * 2.3, self.colors[1].gamma_multiply((0.17 + 0.12 * e) * ease));
        glow(p, c + vec2(-r * 0.35, r * 0.25), r * 1.5, self.colors[0].gamma_multiply((0.20 + 0.14 * e) * ease));
        glow(p, c + vec2(r * 0.4, -r * 0.3), r * 1.3, self.colors[2].gamma_multiply((0.20 + 0.14 * e) * ease));

        let (sa, ca) = self.angle.sin_cos();
        let (st, ct) = 0.42f32.sin_cos();
        // Rotate, tilt and project a unit-sphere point. Returns position and depth 0..1.
        let project = |x: f32, y: f32, z: f32| {
            let (x, z) = (x * ca + z * sa, z * ca - x * sa);
            let (y, z) = (y * ct - z * st, y * st + z * ct);
            let k = 1.0 / (1.0 - z * 0.22);
            (pos2(c.x + x * k * r, c.y + y * k * r), ((z + 1.25) / 2.5).clamp(0.0, 1.0))
        };

        let ribbon = |front: bool| {
            for k in 0..if big { 4 } else { 2 } {
                let kf = k as f32;
                let (sk, ck) = (0.5 + kf * 0.78 + (t * 0.13 + kf).sin() * 0.25).sin_cos();
                let n = if big { 150u32 } else { 48 };
                let mut m = Mesh::default();
                for i in 0..=n {
                    let a = i as f32 / n as f32 * TAU;
                    let wave = (a * 3.0 + t * 1.3 + kf * 2.0).sin() * (0.05 + 0.13 * e) + (a * 5.0 - t * 0.9).sin() * 0.03;
                    let rad = 1.16 + kf * 0.045 + wave;
                    let half = (0.022 + 0.062 * (0.5 + 0.5 * (a * 2.0 - t * 0.8 + kf).sin())) * (1.0 + e);
                    let light = 0.25 + 0.75 * (0.5 + 0.5 * (a + t * 0.5 + kf * 1.7).sin());
                    let mut visible = 0.0;
                    for (side, fade) in [(half, 0.0), (-half * 0.2, 1.0)] {
                        let (x, y) = ((rad + side) * a.cos(), (rad + side) * a.sin());
                        let (pt, depth) = project(x, y * ck, y * sk);
                        if fade == 0.0 {
                            visible = if front == (depth > 0.5) { 0.12 + 0.75 * depth } else { 0.0 };
                        }
                        let col = self.color(0.5 + 0.5 * (a + kf + t * 0.2).sin());
                        m.colored_vertex(pt, col.gamma_multiply(visible * light * fade * ease));
                    }
                }
                for i in 0..n {
                    let q = i * 2;
                    m.add_triangle(q, q + 1, q + 2);
                    m.add_triangle(q + 1, q + 3, q + 2);
                }
                p.add(Shape::mesh(m));
            }
        };

        ribbon(false);
        let n = if big { 1700 } else { 170 };
        let dot = if big { (r / 130.0).clamp(0.75, 1.5) } else { 0.62 };
        let mut m = Mesh::default();
        for i in 0..n {
            let f = i as f32 + 0.5;
            let y = 1.0 - 2.0 * f / n as f32;
            let ring = (1.0 - y * y).sqrt();
            let (s, co) = (f * 2.399_963).sin_cos();
            let (x, z) = (ring * co, ring * s);
            let wave = ((x * 2.6 + t * 0.9).sin() + (y * 3.1 - t * 1.1 + 1.3).sin() + (z * 2.8 + t * 0.7 + x * 1.7).sin()) / 3.0;
            let scatter = 1.0 + (1.0 - ease) * (0.6 + 2.2 * (f * 0.754_877).fract());
            let d = (0.94 + wave * (0.05 + 0.20 * e)) * scatter;
            let (pt, depth) = project(x * d, y * d, z * d);
            let col = self.color(0.5 - y * 0.42 + wave * 0.35);
            let col = mix(col, Color32::WHITE, (depth - 0.72).max(0.0) * (0.8 + wave));
            let a = (0.16 + 1.05 * depth.powf(1.7)) * (0.75 + 0.25 * wave) * ease.max(form * 0.8);
            let size = (0.75 + 2.0 * depth * depth) * dot;
            let base = m.vertices.len() as u32;
            m.colored_vertex(pt, col.gamma_multiply(a.clamp(0.0, 1.0)));
            for k in 0..6 {
                m.colored_vertex(polar(pt, size * 1.5, k as f32 * TAU / 6.0), Color32::TRANSPARENT);
            }
            for k in 0..6 {
                m.add_triangle(base, base + 1 + k, base + 1 + (k + 1) % 6);
            }
        }
        p.add(Shape::mesh(m));
        ribbon(true);
    }
}

/// Calm backdrop: deep ink with two slow aurora lights.
pub fn backdrop(p: &Painter, rect: Rect, colors: &[Color32; 3], t: f32) {
    p.rect_filled(rect, 0.0, INK);
    let w = rect.width();
    let drift = |k: f32| (t * 0.07 + k).sin();
    glow(p, pos2(rect.left() + w * (0.12 + 0.05 * drift(0.0)), rect.top() - 40.0), w * 0.42, colors[0].gamma_multiply(0.10));
    glow(p, pos2(rect.right() - w * (0.10 + 0.05 * drift(2.0)), rect.top() + 20.0), w * 0.38, colors[2].gamma_multiply(0.11));
    glow(p, pos2(rect.center().x + w * 0.08 * drift(4.0), rect.bottom() + 120.0), w * 0.45, colors[1].gamma_multiply(0.07));
}

// ------------------------------------------------------------ vector icons

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Mic,
    Waves,
    Camera,
    Gear,
    Plus,
    Speaker,
    Muted,
    Send,
    Stop,
    Panels,
    Close,
    Check,
    Shield,
    Play,
    Bolt,
}

/// Line icons drawn on a 24-unit grid.
pub fn icon(p: &Painter, kind: Icon, c: Pos2, size: f32, color: Color32) {
    let u = size / 24.0;
    let at = |x: f32, y: f32| pos2(c.x + (x - 12.0) * u, c.y + (y - 12.0) * u);
    let s = Stroke::new((1.7 * u).max(1.2), color);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), s));
    };
    let boxed = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        p.rect_stroke(Rect::from_min_max(at(x0, y0), at(x1, y1)), r * u, s, egui::StrokeKind::Middle);
    };
    match kind {
        Icon::Mic => {
            boxed(9.0, 3.0, 15.0, 14.0, 3.0);
            arc(p, at(12.0, 11.0), 6.5 * u, 0.1, TAU / 2.0 - 0.1, s);
            line(&[(12.0, 17.5), (12.0, 21.0)]);
        }
        Icon::Waves => {
            for (x, h) in [(4.0, 2.5), (8.0, 6.0), (12.0, 9.0), (16.0, 5.0), (20.0, 2.0)] {
                line(&[(x, 12.0 - h), (x, 12.0 + h)]);
            }
        }
        Icon::Camera => {
            boxed(3.0, 7.0, 21.0, 19.5, 3.0);
            p.circle_stroke(at(12.0, 13.2), 3.6 * u, s);
            line(&[(8.5, 7.0), (10.0, 4.5), (14.0, 4.5), (15.5, 7.0)]);
        }
        Icon::Gear => {
            // Two sliders: "adjust".
            line(&[(4.0, 8.0), (12.0, 8.0)]);
            line(&[(18.0, 8.0), (20.0, 8.0)]);
            p.circle_stroke(at(15.0, 8.0), 2.7 * u, s);
            line(&[(4.0, 16.0), (6.0, 16.0)]);
            line(&[(12.0, 16.0), (20.0, 16.0)]);
            p.circle_stroke(at(9.0, 16.0), 2.7 * u, s);
        }
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icon::Speaker | Icon::Muted => {
            line(&[(11.0, 5.0), (7.0, 9.0), (3.5, 9.0), (3.5, 15.0), (7.0, 15.0), (11.0, 19.0), (11.0, 5.0)]);
            if kind == Icon::Speaker {
                arc(p, at(12.0, 12.0), 4.0 * u, -0.8, 0.8, s);
                arc(p, at(12.0, 12.0), 7.8 * u, -0.8, 0.8, s);
            } else {
                line(&[(15.0, 9.5), (20.0, 14.5)]);
                line(&[(20.0, 9.5), (15.0, 14.5)]);
            }
        }
        Icon::Send => {
            line(&[(12.0, 19.0), (12.0, 5.5)]);
            line(&[(6.0, 11.0), (12.0, 5.0), (18.0, 11.0)]);
        }
        Icon::Stop => {
            p.rect_filled(Rect::from_min_max(at(7.0, 7.0), at(17.0, 17.0)), 2.5 * u, color);
        }
        Icon::Panels => {
            boxed(3.5, 5.0, 20.5, 19.0, 3.0);
            line(&[(9.0, 5.0), (9.0, 19.0)]);
        }
        Icon::Close => {
            line(&[(7.0, 7.0), (17.0, 17.0)]);
            line(&[(17.0, 7.0), (7.0, 17.0)]);
        }
        Icon::Check => line(&[(5.5, 12.5), (10.0, 17.0), (18.5, 7.5)]),
        Icon::Shield => {
            line(&[(12.0, 3.5), (19.0, 6.0), (19.0, 12.0), (16.5, 17.0), (12.0, 20.5), (7.5, 17.0), (5.0, 12.0), (5.0, 6.0), (12.0, 3.5)]);
            line(&[(9.0, 12.0), (11.3, 14.3), (15.2, 9.8)]);
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(vec![at(8.5, 6.0), at(18.0, 12.0), at(8.5, 18.0)], color, Stroke::NONE));
        }
        Icon::Bolt => line(&[(13.0, 3.5), (6.0, 13.5), (12.0, 13.5), (11.0, 20.5), (18.0, 10.5), (12.0, 10.5), (13.0, 3.5)]),
    }
}

// ------------------------------------------------------------ widgets

/// Quiet glass card with an optional title.
pub fn card<R>(ui: &mut Ui, pal: &Palette, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    // Fix the width up-front so wide content can never stretch the card.
    let content_w = (ui.available_width() - 34.0).max(60.0);
    let r = egui::Frame::new()
        .fill(veil(0.035))
        .stroke(Stroke::new(1.0_f32, veil(0.06)))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(egui::Margin { left: 16, right: 16, top: 14, bottom: 16 })
        .show(ui, |ui| {
            ui.set_width(content_w);
            if !title.is_empty() {
                ui.label(RichText::new(title).font(strong(13.0)).color(pal.white));
                ui.add_space(4.0);
            }
            add(ui)
        })
        .inner;
    ui.add_space(4.0);
    r
}

/// Thin ring gauge with the value in the middle.
pub fn gauge(ui: &mut Ui, pal: &Palette, size: f32, frac: f32, label: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size + 20.0), Sense::hover());
    let p = ui.painter_at(rect.expand(6.0));
    let c = pos2(rect.center().x, rect.top() + size / 2.0);
    let r = size * 0.41;
    let frac = ui.ctx().animate_value_with_time(ui.id().with(("gauge", label)), frac.clamp(0.0, 1.0), 0.8);
    let col = if frac > 0.9 { pal.red } else { color };
    p.circle_stroke(c, r, Stroke::new(4.0_f32, veil(0.07)));
    if frac > 0.003 {
        let end = -TAU / 4.0 + TAU * frac;
        arc(&p, c, r, -TAU / 4.0, end, Stroke::new(4.0_f32, col));
        p.circle_filled(polar(c, r, -TAU / 4.0), 2.0, col);
        p.circle_filled(polar(c, r, end), 2.0, col);
    }
    p.text(c, Align2::CENTER_CENTER, format!("{:.0}%", frac * 100.0), strong(size * 0.19), pal.white);
    p.text(pos2(c.x, rect.bottom() - 7.0), Align2::CENTER_CENTER, label, medium(11.5), pal.text_dim);
}

pub fn sparkline(ui: &mut Ui, color: Color32, data: &[f32], height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if data.len() < 2 {
        return;
    }
    let p = ui.painter_at(rect.expand(4.0));
    // Scale to the visible peak so a quiet machine still shows a living line.
    let max = data.iter().fold(20f32, |m, v| m.max(*v)) * 1.15;
    let n = data.len() - 1;
    let pts: Vec<Pos2> = data
        .iter()
        .enumerate()
        .map(|(i, v)| pos2(rect.left() + rect.width() * i as f32 / n as f32, rect.bottom() - (v / max).clamp(0.0, 1.0) * rect.height()))
        .collect();
    let mut m = Mesh::default();
    for pt in &pts {
        m.colored_vertex(*pt, color.gamma_multiply(0.26));
        m.colored_vertex(pos2(pt.x, rect.bottom()), Color32::TRANSPARENT);
    }
    for i in 0..n as u32 {
        let k = i * 2;
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 3, k + 2);
    }
    p.add(Shape::mesh(m));
    let last = pts[n];
    p.add(Shape::line(pts, Stroke::new(1.8_f32, color)));
    p.circle_filled(last, 3.0, color);
}

/// Borderless round icon button; `active` tints it.
pub fn icon_button(ui: &mut Ui, pal: &Palette, kind: Icon, size: f32, active: bool, color: Color32, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hover = ui.ctx().animate_bool(resp.id, resp.hovered() || resp.has_focus());
    let (p, c, r) = (ui.painter(), rect.center(), size / 2.0);
    if active {
        p.circle_filled(c, r, color.gamma_multiply(0.18 + 0.08 * hover));
    } else {
        p.circle_filled(c, r, veil(0.085 * hover));
    }
    icon(p, kind, c, size * 0.50, if active { color } else { mix(pal.text_dim, pal.white, hover) });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip)
}
