//! Look & feel: aurora palette, fonts and egui visuals.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

static DISPLAY: &[u8] = include_bytes!("../../../../assets/fonts/Michroma-Regular.ttf");
static REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/BeVietnamPro-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../../../../assets/fonts/BeVietnamPro-Medium.ttf");
static STRONG: &[u8] = include_bytes!("../../../../assets/fonts/BeVietnamPro-SemiBold.ttf");

pub const INK: Color32 = Color32::from_rgb(9, 13, 19);

#[derive(Clone, Copy)]
pub struct Palette {
    /// Main aurora colour (mint by default) and its two companions.
    pub accent: Color32,
    pub sky: Color32,
    pub lilac: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub green: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub white: Color32,
}

fn hsv(h: f32, s: f32, v: f32) -> Color32 {
    egui::ecolor::Hsva::new((h / 360.0).rem_euclid(1.0), s, v, 1.0).into()
}

impl Palette {
    pub fn from_hue(hue: f32) -> Self {
        Self {
            accent: hsv(hue, 0.84, 0.92),
            sky: hsv(hue + 50.0, 0.88, 1.0),
            lilac: hsv(hue + 104.0, 0.76, 1.0),
            amber: Color32::from_rgb(255, 194, 112),
            red: Color32::from_rgb(255, 118, 122),
            green: Color32::from_rgb(126, 231, 168),
            text: Color32::from_rgb(222, 229, 235),
            text_dim: Color32::from_rgb(139, 152, 165),
            white: Color32::from_rgb(248, 251, 253),
        }
    }
}

/// White veil used for glass surfaces and hairlines.
pub fn veil(a: f32) -> Color32 {
    Color32::WHITE.gamma_multiply(a)
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

pub fn install(ctx: &egui::Context, pal: &Palette) {
    let mut fonts = FontDefinitions::default();
    // egui's bundled fonts stay as fallback for symbols and emoji.
    let mut fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fallback.push("Hack".into());
    for (name, bytes) in [("display", DISPLAY), ("regular", REGULAR), ("medium", MEDIUM), ("strong", STRONG)] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let mut family = vec![name.to_string()];
        if name == "display" {
            family.push("medium".into());
        }
        family.extend(fallback.iter().cloned());
        let key = if name == "regular" { FontFamily::Proportional } else { FontFamily::Name(name.into()) };
        fonts.families.insert(key, family);
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Heading, strong(20.0)),
        (TextStyle::Body, FontId::proportional(14.5)),
        (TextStyle::Button, medium(13.5)),
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Monospace, FontId::monospace(12.5)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;

    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT; // the backdrop shows through
    v.window_fill = Color32::from_rgb(17, 23, 31);
    v.extreme_bg_color = Color32::from_rgb(11, 16, 22);
    v.faint_bg_color = veil(0.03);
    v.code_bg_color = Color32::from_rgb(11, 16, 22);
    v.hyperlink_color = pal.sky;
    v.selection.bg_fill = pal.accent.gamma_multiply(0.28);
    v.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    v.window_stroke = Stroke::new(1.0_f32, veil(0.09));
    v.window_corner_radius = CornerRadius::same(18);
    v.menu_corner_radius = CornerRadius::same(12);
    v.window_shadow = egui::epaint::Shadow { offset: [0, 18], blur: 60, spread: 0, color: Color32::from_black_alpha(150) };
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(130) };

    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, veil(0.07));
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    for (wv, fill, line) in
        [(&mut w.inactive, 0.06, 0.09), (&mut w.hovered, 0.10, 0.16), (&mut w.active, 0.15, 0.22), (&mut w.open, 0.10, 0.16)]
    {
        // `bg_fill` paints checkboxes and slider rails, which need more contrast.
        wv.bg_fill = veil(fill * 2.0);
        wv.weak_bg_fill = veil(fill);
        wv.bg_stroke = Stroke::new(1.0_f32, veil(line));
        wv.fg_stroke = Stroke::new(1.2_f32, pal.text);
        wv.expansion = 0.0;
    }
    for wv in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        wv.corner_radius = CornerRadius::same(10);
    }
    style.visuals = v;
    ctx.set_style(style);
}
