//! Window icon rendered procedurally (a tiny arc reactor), no image files needed.

use eframe::egui::IconData;

pub fn reactor_icon(size: u32) -> IconData {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let c = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let d = (dx * dx + dy * dy).sqrt() / c; // 0 centre .. 1 edge
            let ang = dy.atan2(dx);
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0, 0.0, 0.0);
            let mut add = |cr: f32, cg: f32, cb: f32, ca: f32| {
                r = r * (1.0 - ca) + cr * ca;
                g = g * (1.0 - ca) + cg * ca;
                b = b * (1.0 - ca) + cb * ca;
                a = a + ca * (1.0 - a);
            };
            if d <= 1.0 {
                add(4.0, 14.0, 24.0, 1.0); // dark disc
            }
            if (0.86..0.96).contains(&d) {
                add(0.0, 200.0, 255.0, 1.0); // outer ring
            }
            if (0.55..0.75).contains(&d) {
                let seg = ((ang / std::f32::consts::TAU * 10.0).rem_euclid(1.0)) < 0.7;
                if seg {
                    add(0.0, 170.0, 230.0, 0.9);
                }
            }
            if d < 0.42 {
                let glow = 1.0 - d / 0.42;
                add(120.0 + 135.0 * glow, 230.0 + 25.0 * glow, 255.0, 0.35 + 0.65 * glow);
            }
            let i = ((y * size + x) * 4) as usize;
            rgba[i] = r as u8;
            rgba[i + 1] = g as u8;
            rgba[i + 2] = b as u8;
            rgba[i + 3] = (a * 255.0) as u8;
        }
    }
    IconData { rgba, width: size, height: size }
}
