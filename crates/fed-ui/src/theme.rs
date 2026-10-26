use egui::{Color32, FontId, Stroke, TextStyle, Visuals};
use fed_config::Settings;

pub const BACKGROUND: Color32 = Color32::from_rgb(19, 22, 30);
pub const SURFACE: Color32 = Color32::from_rgb(24, 28, 38);
pub const RAISED: Color32 = Color32::from_rgb(31, 36, 49);
pub const BORDER: Color32 = Color32::from_rgb(43, 49, 64);
pub const TEXT: Color32 = Color32::from_rgb(217, 223, 239);
pub const MUTED: Color32 = Color32::from_rgb(128, 141, 165);

pub fn apply(ctx: &egui::Context, settings: &Settings) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut visuals = Visuals::dark();
    visuals.panel_fill = SURFACE;
    visuals.window_fill = RAISED;
    visuals.extreme_bg_color = BACKGROUND;
    visuals.faint_bg_color = RAISED;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = Color32::from_rgb(51, 68, 112);
    visuals.selection.stroke = Stroke::new(
        1.0,
        Color32::from_rgb(settings.accent[0], settings.accent[1], settings.accent[2]),
    );
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.bg_fill = RAISED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.hovered.weak_bg_fill = RAISED;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 51, 71);
    visuals.widgets.active.bg_fill = Color32::from_rgb(51, 64, 92);
    if settings.theme == "Graphite" {
        visuals.panel_fill = Color32::from_rgb(28, 28, 31);
        visuals.extreme_bg_color = Color32::from_rgb(21, 21, 24);
    }
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(9.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(settings.font_size));
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}
