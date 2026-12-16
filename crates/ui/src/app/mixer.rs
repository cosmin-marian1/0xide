use egui::{Color32, CornerRadius, Frame, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use shared::{AuxBus, EngineCommand, MeterSnapshot, TrackId};

use crate::theme;

use super::state::{ChainDevice, OxideApp};

impl OxideApp {
    pub(super) fn render_mixer_mode(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        let mut gain_changed = false;
        let mut send_changes: Vec<(usize, AuxBus, f32)> = Vec::new();
        let count = self.tracks.len();
        egui::ScrollArea::horizontal()
            .id_salt("mixer_strips_scroll")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for idx in 0..count {
                        let is_selected = self.selected_track == idx;
                        let (peak_l, peak_r) = track_meter_peaks(meters, idx);
                        let track = &mut self.tracks[idx];
                        Frame::new()
                            .fill(if is_selected {
                                Color32::from_rgba_premultiplied(0x28, 0x20, 0x3D, 0xEC)
                            } else {
                                theme::BG_WIDGET
                            })
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(8))
                            .stroke(Stroke::new(
                                1.0_f32,
                                if is_selected {
                                    theme::ACCENT_LILAC
                                } else {
                                    theme::BORDER_SUBTLE
                                },
                            ))
                            .show(ui, |ui| {
                                ui.set_width(96.0);
                                ui.vertical_centered(|ui| {
                                    if ui
                                        .selectable_label(
                                            is_selected,
                                            RichText::new(format!("Trk {}", track.id)).strong(),
                                        )
                                        .clicked()
                                    {
                                        self.selected_track = idx;
                                    }
                                    ui.add(
                                        egui::Slider::new(&mut track.gain_db, -48.0..=12.0)
                                            .vertical()
                                            .show_value(false),
                                    );
                                    ui.label(
                                        RichText::new(format!("{:+.1} dB", track.gain_db))
                                            .small()
                                            .monospace(),
                                    );
                                    render_stereo_meter(ui, peak_l, peak_r);
                                    ui.horizontal(|ui| {
                                        if ui.toggle_value(&mut track.muted, "M").changed() {
                                            gain_changed = true;
                                        }
                                        if ui.toggle_value(&mut track.solo, "S").changed() {
                                            gain_changed = true;
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        let mut rev_pct = track.reverb_send * 100.0;
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut rev_pct)
                                                    .range(0.0..=100.0)
                                                    .speed(1.0)
                                                    .prefix("R ")
                                                    .suffix("%")
                                                    .max_decimals(0),
                                            )
                                            .on_hover_text("Reverb Aux Send (0–100%)")
                                            .changed()
                                        {
                                            send_changes.push((idx, AuxBus::Reverb, rev_pct / 100.0));
                                        }
                                        let mut dly_pct = track.delay_send * 100.0;
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut dly_pct)
                                                    .range(0.0..=100.0)
                                                    .speed(1.0)
                                                    .prefix("D ")
                                                    .suffix("%")
                                                    .max_decimals(0),
                                            )
                                            .on_hover_text("Delay Aux Send (0–100%)")
                                            .changed()
                                        {
                                            send_changes.push((idx, AuxBus::Delay, dly_pct / 100.0));
                                        }
                                    });
                                });
                            });
                    }

                    ui.separator();

                    // Plugin slots rack for the selected track (click to open floating pop-up)
                    Frame::new()
                        .fill(theme::BG_WIDGET)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(8))
                        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM))
                        .show(ui, |ui| {
                            ui.set_min_width(190.0);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Plugin Slots")
                                            .strong()
                                            .color(theme::ACCENT_LILAC),
                                    );
                                    let sel_idx =
                                        self.selected_track.min(self.tracks.len().saturating_sub(1));
                                    ui.menu_button("+ Add", |ui| {
                                        for dev in [
                                            ChainDevice::Hpf,
                                            ChainDevice::Gate,
                                            ChainDevice::Eq,
                                            ChainDevice::DeEsser,
                                            ChainDevice::Comp,
                                            ChainDevice::Sat,
                                            ChainDevice::Limiter,
                                        ] {
                                            if !self.tracks[sel_idx].active_plugins.contains(&dev)
                                                && ui.button(dev.label()).clicked()
                                            {
                                                self.tracks[sel_idx].active_plugins.push(dev);
                                                let mut mask = [false; 7];
                                                for d in &self.tracks[sel_idx].active_plugins {
                                                    mask[d.mask_index()] = true;
                                                }
                                                self.send_engine(
                                                    EngineCommand::SetTrackDeviceEnabled(
                                                        TrackId(sel_idx as u32),
                                                        mask,
                                                    ),
                                                    None,
                                                );
                                                self.open_plugin_popup(
                                                    TrackId(sel_idx as u32),
                                                    dev,
                                                );
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                });
                                ui.add_space(4.0);
                                let mut remove_idx = None;
                                let sel_idx =
                                    self.selected_track.min(self.tracks.len().saturating_sub(1));
                                let sel_tid = TrackId(sel_idx as u32);
                                let plugins = self.tracks[sel_idx].active_plugins.clone();
                                egui::ScrollArea::vertical()
                                    .id_salt("mixer_plugin_slots")
                                    .max_height(115.0)
                                    .show(ui, |ui| {
                                        for (slot_idx, dev) in plugins.into_iter().enumerate() {
                                            let is_open =
                                                self.open_plugin_windows.contains(&(sel_tid, dev));
                                            ui.horizontal(|ui| {
                                                let btn = egui::Button::new(
                                                    RichText::new(format!(
                                                        "{}. {}",
                                                        slot_idx + 1,
                                                        dev.label()
                                                    ))
                                                    .color(if is_open {
                                                        theme::ACCENT_LILAC
                                                    } else {
                                                        theme::TEXT_PRIMARY
                                                    }),
                                                )
                                                .min_size(Vec2::new(135.0, 22.0));
                                                if ui
                                                    .add(btn)
                                                    .on_hover_text("Click pentru pop-up plugin")
                                                    .clicked()
                                                {
                                                    self.open_plugin_popup(sel_tid, dev);
                                                }
                                                if ui
                                                    .small_button("✕")
                                                    .on_hover_text("Scoate plugin din slot")
                                                    .clicked()
                                                {
                                                    remove_idx = Some(slot_idx);
                                                }
                                            });
                                        }
                                    });
                                if let Some(idx) = remove_idx {
                                    let removed = self.tracks[sel_idx].active_plugins.remove(idx);
                                    self.open_plugin_windows
                                        .retain(|&key| key != (sel_tid, removed));
                                    let mut mask = [false; 7];
                                    for d in &self.tracks[sel_idx].active_plugins {
                                        mask[d.mask_index()] = true;
                                    }
                                    self.send_engine(
                                        EngineCommand::SetTrackDeviceEnabled(
                                            TrackId(sel_idx as u32),
                                            mask,
                                        ),
                                        None,
                                    );
                                }
                            });
                        });
                });
            });
        if gain_changed {
            self.sync_track_gains();
        }
        for (idx, bus, level) in send_changes {
            self.set_track_send(idx, bus, level);
        }
    }

}

pub(super) fn track_meter_peaks(meters: MeterSnapshot, idx: usize) -> (f32, f32) {
    let tid = TrackId(idx as u32);
    let count = (meters.track_count as usize).min(meters.tracks.len());
    if let Some(tm) = meters.tracks[..count].iter().find(|tm| tm.id == tid) {
        return (tm.peak_l, tm.peak_r);
    }
    match idx {
        0 => (meters.beat_peak_l, meters.beat_peak_r),
        1 => (meters.vocal_peak_l, meters.vocal_peak_r),
        _ => (0.0, 0.0),
    }
}


pub(super) fn render_stereo_meter(ui: &mut Ui, peak_l: f32, peak_r: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(76.0, 28.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, theme::BG_CANVAS);

    for (idx, level) in [peak_l, peak_r].into_iter().enumerate() {
        let clamped = level.clamp(0.0, 1.0);
        let y = rect.top() + 4.0 + idx as f32 * 11.0;
        let bar_bg = Rect::from_min_size(Pos2::new(rect.left() + 4.0, y), Vec2::new(68.0, 8.0));
        painter.rect_filled(bar_bg, 2.0, theme::BG_WIDGET);

        let fill_w = bar_bg.width() * clamped;
        let color = if clamped > 0.9 {
            theme::METER_HOT
        } else if clamped > 0.7 {
            theme::METER_WARN
        } else {
            theme::METER_SAFE
        };
        let bar_fg = Rect::from_min_size(bar_bg.min, Vec2::new(fill_w, 8.0));
        painter.rect_filled(bar_fg, 2.0, color);
    }
}

