use egui::{Color32, FontId, Stroke, TextStyle, Visuals};
use fed_config::Settings;

pub const BORDER: Color32 = Color32::from_rgb(49, 49, 51);
pub const TEXT: Color32 = Color32::from_rgb(220, 219, 216);
pub const MUTED: Color32 = Color32::from_rgb(145, 144, 141);

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub current_line: Color32,
    pub selection: Color32,
    pub scrollbar: Color32,
}

pub fn palette(settings: &Settings) -> Palette {
    if settings.theme == "Midnight" {
        Palette {
            background: Color32::from_rgb(19, 22, 30),
            surface: Color32::from_rgb(24, 28, 38),
            raised: Color32::from_rgb(31, 36, 49),
            current_line: Color32::from_rgb(27, 33, 46),
            selection: Color32::from_rgb(46, 62, 99),
            scrollbar: Color32::from_rgb(65, 75, 99),
        }
    } else {
        Palette {
            background: Color32::from_rgb(23, 23, 24),
            surface: Color32::from_rgb(28, 28, 29),
            raised: Color32::from_rgb(36, 36, 38),
            current_line: Color32::from_rgb(31, 31, 33),
            selection: Color32::from_rgb(62, 58, 51),
            scrollbar: Color32::from_rgb(77, 77, 79),
        }
    }
}

pub fn apply(ctx: &egui::Context, settings: &Settings) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let palette = palette(settings);
    let mut visuals = Visuals::dark();
    visuals.panel_fill = palette.surface;
    visuals.window_fill = palette.raised;
    visuals.extreme_bg_color = palette.background;
    visuals.faint_bg_color = palette.raised;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = Stroke::new(
        1.0,
        Color32::from_rgb(settings.accent[0], settings.accent[1], settings.accent[2]),
    );
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.weak_bg_fill = palette.surface;
    visuals.widgets.inactive.bg_fill = palette.raised;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.hovered.weak_bg_fill = palette.raised;
    visuals.widgets.hovered.bg_fill = palette.raised.gamma_multiply(1.2);
    visuals.widgets.active.bg_fill = palette.raised.gamma_multiply(1.4);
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
