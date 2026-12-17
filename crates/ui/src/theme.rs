use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

pub const BG_CANVAS: Color32 = Color32::from_rgb(0x0B, 0x09, 0x10);
pub const BG_PANEL: Color32 = Color32::from_rgba_premultiplied(0x16, 0x12, 0x22, 0xE6);
pub const BG_GLASS_DEEP: Color32 = Color32::from_rgba_premultiplied(0x0E, 0x0B, 0x17, 0xF0);
pub const BG_WIDGET: Color32 = Color32::from_rgba_premultiplied(0x21, 0x1B, 0x31, 0xDC);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgba_premultiplied(0x3B, 0x31, 0x54, 0xCC);
pub const GLASS_RIM: Color32 = Color32::from_rgba_premultiplied(0x52, 0x43, 0x76, 0xD8);
pub const GLASS_SPECULAR: Color32 = Color32::from_rgba_premultiplied(0xC9, 0xA7, 0xFF, 0x55);

pub const ACCENT_LILAC: Color32 = Color32::from_rgb(0xC9, 0xA7, 0xFF);
pub const ACCENT_LILAC_DIM: Color32 = Color32::from_rgb(0x6D, 0x4C, 0xA8);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF5, 0xF3, 0xFA);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xB4, 0xAC, 0xC8);

pub const METER_SAFE: Color32 = Color32::from_rgb(0x34, 0xD3, 0x99);
pub const METER_WARN: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const METER_HOT: Color32 = Color32::from_rgb(0xFB, 0x71, 0x85);

pub fn apply_theme(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);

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

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, GLASS_RIM);
    visuals.slider_trailing_fill = true;

    let mut style = Style {
        visuals,
        animation_time: 0.14,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.slider_width = 120.0;
    ctx.set_style(style);
}
