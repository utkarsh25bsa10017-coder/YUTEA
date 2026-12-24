//! Colours, corners and fonts.

use crate::app::{ACCENT, ACCENT_DARK};
use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub const CARD: Color32 = Color32::from_rgb(34, 37, 42);
pub const LINE: Color32 = Color32::from_rgb(52, 56, 63);
/// Secondary text. egui's own "weak" text is too dark to read comfortably.
pub const MUTED: Color32 = Color32::from_rgb(158, 164, 174);

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // The Mac's own interface font, in front of egui's.
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
        fonts.font_data.insert("system".into(), egui::FontData::from_owned(bytes).into());
        if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            f.insert(0, "system".into());
        }
    }
    // egui's text font has no → ● ⋯; its monospace font (Hack) does, so use it
    // as a fallback instead of drawing empty boxes.
    if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        f.push("Hack".into());
    }
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(24, 26, 30);
    v.window_fill = Color32::from_rgb(30, 33, 38);
    v.window_stroke = Stroke::new(1.0_f32, LINE);
    v.extreme_bg_color = Color32::from_rgb(16, 18, 21);
    v.faint_bg_color = CARD;
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.selection.bg_fill = ACCENT_DARK;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(222, 225, 230));
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(222, 225, 230));
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(46, 50, 57);
    v.widgets.inactive.bg_fill = Color32::from_rgb(46, 50, 57);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(60, 65, 74);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(7);
    }
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
        s.spacing.item_spacing = egui::vec2(8.0, 7.0);
        s.spacing.button_padding = egui::vec2(11.0, 6.0);
    });
}
