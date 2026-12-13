#![allow(dead_code)]

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Ui, Vec2};
use shared::MeterSnapshot;

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsciiVizMode {
    Planet,
    Spectrum,
    Off,
}

const SHADE_RAMP: &[u8] = b" .:-=+*#%@";

pub struct AsciiVisualizer {
    pub mode: AsciiVizMode,
    phase: f32,
    smooth_energy: f32,
}

impl Default for AsciiVisualizer {
    fn default() -> Self {
        Self {
            mode: AsciiVizMode::Planet,
            phase: 0.0,
            smooth_energy: 0.0,
        }
    }
}

impl AsciiVisualizer {
    pub fn is_active(&self) -> bool {
        self.mode != AsciiVizMode::Off
    }

    pub fn ui(&mut self, ui: &mut Ui, meters: MeterSnapshot, bpm: f32, dt: f32) {
        let peak = meters
            .vocal_peak_l
            .max(meters.vocal_peak_r)
            .max(meters.beat_peak_l)
            .max(meters.beat_peak_r)
            .clamp(0.0, 1.0);
        let target_energy = if meters.is_playing {
            peak.max(0.18)
        } else {
            0.08
        };
        self.smooth_energy += (target_energy - self.smooth_energy) * (dt * 8.0).clamp(0.05, 1.0);
        let speed = (bpm / 120.0).clamp(0.5, 2.5) * (0.45 + self.smooth_energy * 1.4);
        self.phase = (self.phase + dt * speed) % std::f32::consts::TAU;

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Visualizer")
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.selectable_value(&mut self.mode, AsciiVizMode::Planet, "ASCII Planet");
            ui.selectable_value(&mut self.mode, AsciiVizMode::Spectrum, "ASCII Wave");
            ui.selectable_value(&mut self.mode, AsciiVizMode::Off, "Off");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("Energy {:>3.0}%", self.smooth_energy * 100.0))
                        .monospace()
                        .small()
                        .color(theme::TEXT_SECONDARY),
                );
            });
        });

        if self.mode == AsciiVizMode::Off {
            return;
        }

        ui.add_space(4.0);
        let width = ui.available_width().max(320.0);
        let height = 112.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
        let painter = ui.painter_at(rect);

        // Liquid glass recessed viewport
        painter.rect_filled(rect, CornerRadius::same(8), theme::BG_GLASS_DEEP);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, theme::GLASS_RIM),
            egui::StrokeKind::Inside,
        );
        // Subtle top specular highlight
        painter.line_segment(
            [
                Pos2::new(rect.left() + 10.0, rect.top() + 1.0),
                Pos2::new(rect.right() - 10.0, rect.top() + 1.0),
            ],
            Stroke::new(1.0_f32, theme::GLASS_SPECULAR),
        );

        match self.mode {
            AsciiVizMode::Planet => self.paint_planet(&painter, rect, meters),
            AsciiVizMode::Spectrum => self.paint_spectrum(&painter, rect, meters),
            AsciiVizMode::Off => {}
        }
    }

    fn paint_planet(&self, painter: &egui::Painter, rect: Rect, meters: MeterSnapshot) {
        let cols = 44usize;
        let rows = 9usize;
        let pulse = 1.0 + self.smooth_energy * 0.16;
        let light_x = self.phase.cos();
        let light_z = self.phase.sin();
        let light_y = -0.35_f32;

        let mut lines = String::with_capacity((cols + 1) * rows);
        for r in 0..rows {
            let ny = (r as f32 / (rows - 1) as f32) * 2.0 - 1.0;
            for c in 0..cols {
                let nx = ((c as f32 / (cols - 1) as f32) * 2.0 - 1.0) * 2.2;
                let dist2 = nx * nx + ny * ny;
                let radius = 0.72 * pulse;
                let ch = if dist2 <= radius * radius {
                    let nz = (radius * radius - dist2).sqrt() / radius;
                    let sx = nx / radius;
                    let sy = ny / radius;
                    let lambert = (sx * light_x + sy * light_y + nz * light_z).clamp(0.0, 1.0);
                    let idx = ((lambert * (SHADE_RAMP.len() - 1) as f32).round() as usize)
                        .min(SHADE_RAMP.len() - 1);
                    SHADE_RAMP[idx] as char
                } else {
                    // Tilted orbital ring reacting to beat/vocal energy
                    let rx = nx * 0.92 + ny * 0.38;
                    let ry = -nx * 0.38 + ny * 0.92;
                    let ring_r = (rx * rx + (ry * 3.2) * (ry * 3.2)).sqrt();
                    let ring_target = 1.18 + self.smooth_energy * 0.22;
                    if (ring_r - ring_target).abs() < 0.11 {
                        let shimmer = (rx * 5.0 + self.phase * 2.0).sin() * 0.5 + 0.5;
                        if shimmer > 0.65 {
                            '*'
                        } else if shimmer > 0.3 {
                            '-'
                        } else {
                            '.'
                        }
                    } else if ((c * 19 + r * 37) % 53) == 0 {
                        '.'
                    } else {
                        ' '
                    }
                };
                lines.push(ch);
            }
            if r + 1 < rows {
                lines.push('\n');
            }
        }

        let font = FontId::monospace(11.0);
        let planet_color = if meters.is_recording {
            theme::METER_HOT
        } else {
            theme::ACCENT_LILAC
        };
        painter.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 8.0),
            egui::Align2::LEFT_TOP,
            lines,
            font.clone(),
            planet_color,
        );

        // Right-side compact audio-reactive ASCII bar readout
        let right_x = rect.left() + 340.0;
        if right_x + 120.0 < rect.right() {
            let vocal = meters.vocal_peak_l.max(meters.vocal_peak_r);
            let beat = meters.beat_peak_l.max(meters.beat_peak_r);
            let gr = (meters.comp_gr_db.abs() / 12.0).clamp(0.0, 1.0);
            let readout = format!(
                "VOCAL  {}\nBEAT   {}\nCOMP   {}\nPHASE  {:>4.2} rad",
                ascii_bar(vocal, 16),
                ascii_bar(beat, 16),
                ascii_bar(gr, 16),
                self.phase
            );
            painter.text(
                Pos2::new(right_x, rect.top() + 20.0),
                egui::Align2::LEFT_TOP,
                readout,
                font,
                theme::TEXT_SECONDARY,
            );
        }
    }

    fn paint_spectrum(&self, painter: &egui::Painter, rect: Rect, meters: MeterSnapshot) {
        let cols = ((rect.width() - 28.0) / 7.0).clamp(24.0, 88.0) as usize;
        let rows = 8usize;
        let mut grid = String::with_capacity((cols + 1) * rows);

        for r in 0..rows {
            let threshold = 1.0 - (r as f32 / (rows - 1) as f32);
            for c in 0..cols {
                let t = c as f32 / cols as f32;
                let wave = ((t * 14.0 + self.phase * 2.0).sin() * 0.5 + 0.5)
                    * (0.35 + self.smooth_energy * 0.65)
                    + ((t * 29.0 - self.phase * 3.0).cos() * 0.5 + 0.5)
                        * (meters.vocal_peak_l.max(meters.beat_peak_l) * 0.4);
                let ch = if wave >= threshold {
                    if threshold > 0.78 {
                        '#'
                    } else if threshold > 0.45 {
                        '='
                    } else {
                        ':'
                    }
                } else {
                    ' '
                };
                grid.push(ch);
            }
            if r + 1 < rows {
                grid.push('\n');
            }
        }

        let color = if meters.is_recording {
            theme::METER_HOT
        } else {
            Color32::from_rgb(0xD8, 0xBE, 0xFF)
        };
        painter.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 10.0),
            egui::Align2::LEFT_TOP,
            grid,
            FontId::monospace(11.0),
            color,
        );
    }
}

fn ascii_bar(level: f32, width: usize) -> String {
    let filled = ((level.clamp(0.0, 1.0) * width as f32).round() as usize).min(width);
    let mut s = String::with_capacity(width + 2);
    s.push('[');
    for i in 0..width {
        s.push(if i < filled { '#' } else { '.' });
    }
    s.push(']');
    s
}
