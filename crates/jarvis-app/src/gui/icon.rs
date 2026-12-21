//! Window icon rendered procedurally: a small aurora sphere, no image files needed.

use eframe::egui::IconData;

pub fn aurora_icon(size: u32) -> IconData {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let c = size as f32 / 2.0;
    let stops = [[108.0, 240.0, 196.0], [96.0, 184.0, 255.0], [190.0, 140.0, 255.0]];
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = ((x as f32 + 0.5 - c) / c, (y as f32 + 0.5 - c) / c);
            let d = (dx * dx + dy * dy).sqrt();
            // Diagonal mint → sky → lilac blend, bent into soft bands.
            let k = (0.5 - dx * 0.35 + dy * 0.35 + (dx * 4.0 + dy * 3.0).sin() * 0.12).clamp(0.0, 1.0) * 2.0;
            let i = (k as usize).min(1);
            let f = k - i as f32;
            let light = 1.0 - (((dx + 0.3).powi(2) + (dy + 0.35).powi(2)).sqrt() * 0.55).min(0.75);
            let edge = ((0.94 - d) * c).clamp(0.0, 1.0);
            for ch in 0..3 {
                let v = stops[i][ch] * (1.0 - f) + stops[i + 1][ch] * f;
                rgba.push((v * light + 60.0 * (light - 0.6).max(0.0)).min(255.0) as u8);
            }
            rgba.push((edge * 255.0) as u8);
        }
    }
    IconData { rgba, width: size, height: size }
}
