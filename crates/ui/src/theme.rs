use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

pub const BG_CANVAS: Color32 = Color32::from_rgb(0x0B, 0x09, 0x10);
pub const BG_PANEL: Color32 = Color32::from_rgb(0x13, 0x10, 0x1B);
pub const BG_WIDGET: Color32 = Color32::from_rgb(0x1B, 0x17, 0x26);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x2A, 0x23, 0x3B);

pub const ACCENT_LILAC: Color32 = Color32::from_rgb(0xC9, 0xA7, 0xFF);
pub const ACCENT_LILAC_DIM: Color32 = Color32::from_rgb(0x6D, 0x4C, 0xA8);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF5, 0xF3, 0xFA);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xB4, 0xAC, 0xC8);

pub const METER_SAFE: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99);
pub const METER_WARN: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const METER_HOT: Color32 = Color32::from_rgb(0xFB, 0x71, 0x85);

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_PANEL;
    visuals.extreme_bg_color = BG_CANVAS;
    visuals.faint_bg_color = BG_WIDGET;

    visuals.selection.bg_fill = ACCENT_LILAC_DIM;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_LILAC);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.inactive.bg_fill = BG_WIDGET;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x24, 0x1E, 0x34);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_LILAC);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = ACCENT_LILAC_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_LILAC);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    ctx.set_style(style);
}
