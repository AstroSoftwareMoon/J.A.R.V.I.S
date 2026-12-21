//! HUD look & feel: palette, fonts and egui visuals.

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

static ORBITRON: &[u8] = include_bytes!("../../../../assets/fonts/Orbitron.ttf");
static RAJDHANI: &[u8] = include_bytes!("../../../../assets/fonts/Rajdhani-Medium.ttf");

#[derive(Clone, Copy)]
pub struct Palette {
    pub accent: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub green: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub white: Color32,
}

impl Palette {
    pub fn from_hue(hue_deg: f32) -> Self {
        let accent: Color32 = egui::ecolor::Hsva::new(hue_deg / 360.0, 1.0, 1.0, 1.0).into();
        Self {
            accent,
            amber: Color32::from_rgb(255, 176, 0),
            red: Color32::from_rgb(255, 72, 72),
            green: Color32::from_rgb(60, 255, 170),
            text: Color32::from_rgb(196, 236, 255),
            text_dim: Color32::from_rgb(105, 140, 165),
            white: Color32::from_rgb(235, 250, 255),
        }
    }

    /// Accent with alpha (0..1).
    /// (Gamma-space premultiplication, so stacked glows add up as expected.)
    pub fn a(&self, c: Color32, alpha: f32) -> Color32 {
        c.gamma_multiply(alpha.clamp(0.0, 1.0))
    }
}

pub fn orbitron(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("orbitron".into()))
}

pub fn install(ctx: &egui::Context, pal: &Palette) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("orbitron".into(), Arc::new(FontData::from_static(ORBITRON)));
    fonts.font_data.insert("rajdhani".into(), Arc::new(FontData::from_static(RAJDHANI)));
    let mut orbitron_family = vec!["orbitron".to_string()];
    orbitron_family.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    fonts.families.insert(FontFamily::Name("orbitron".into()), orbitron_family);
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "rajdhani".into());
        // Hack covers ● ▸ ◆ ↓ ↑ that the UI fonts lack.
        prop.push("Hack".into());
    }
    if let Some(orb) = fonts.families.get_mut(&FontFamily::Name("orbitron".into())) {
        orb.push("Hack".into());
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, FontFamily::Name("orbitron".into()))),
        (TextStyle::Body, FontId::new(17.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(16.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(13.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;
    style.spacing.interact_size.y = 26.0;

    let mut v = egui::Visuals::dark();
    // Panels are transparent: the animated backdrop shows through glass cards.
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = Color32::from_rgb(6, 15, 27);
    v.extreme_bg_color = Color32::from_rgba_premultiplied(2, 7, 13, 230);
    v.faint_bg_color = Color32::from_rgb(9, 18, 30);
    v.code_bg_color = Color32::from_rgb(4, 14, 24);
    v.override_text_color = Some(pal.text);
    v.hyperlink_color = pal.accent;
    v.selection.bg_fill = pal.a(pal.accent, 0.35);
    v.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    v.window_stroke = Stroke::new(1.0_f32, pal.a(pal.accent, 0.45));
    v.window_corner_radius = egui::CornerRadius::same(16);
    v.window_shadow = egui::epaint::Shadow { offset: [0, 10], blur: 60, spread: 4, color: pal.a(pal.accent, 0.22) };
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(160) };
    v.menu_corner_radius = egui::CornerRadius::same(10);

    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.a(pal.accent, 0.14));
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    w.inactive.bg_fill = Color32::from_rgba_premultiplied(9, 24, 40, 220);
    w.inactive.weak_bg_fill = Color32::from_rgba_premultiplied(9, 24, 40, 220);
    w.inactive.bg_stroke = Stroke::new(1.0_f32, pal.a(pal.accent, 0.25));
    w.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    w.hovered.bg_fill = Color32::from_rgb(12, 44, 66);
    w.hovered.weak_bg_fill = Color32::from_rgb(12, 44, 66);
    w.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    w.hovered.fg_stroke = Stroke::new(1.5_f32, pal.white);
    w.active.bg_fill = pal.a(pal.accent, 0.45);
    w.active.weak_bg_fill = pal.a(pal.accent, 0.45);
    w.active.bg_stroke = Stroke::new(1.5_f32, pal.accent);
    w.active.fg_stroke = Stroke::new(1.5_f32, pal.white);
    w.open = w.hovered;
    for wv in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        wv.corner_radius = egui::CornerRadius::same(8);
        wv.expansion = 0.0;
    }
    style.visuals = v;
    ctx.set_style(style);
}
