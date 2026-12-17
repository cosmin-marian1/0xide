use std::collections::VecDeque;

use audio_engine::SPECTRUM_BINS;
use egui::{Align, CornerRadius, Frame, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use shared::{EngineCommand, MeterSnapshot, TrackId, VocalChainParams};

use crate::theme;

use super::state::{podcast_preset, BottomMode, ChainDevice, OxideApp};

impl OxideApp {
    pub(super) fn render_bottom_rack(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        let mut params_changed = false;
        let track_name = self
            .tracks
            .get(self.selected_track)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "Track".to_owned());

        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.bottom_mode, BottomMode::Chain, "Chain");
            ui.selectable_value(&mut self.bottom_mode, BottomMode::Mixer, "Mixer");
            ui.separator();
            ui.label(
                RichText::new(&track_name)
                    .strong()
                    .color(theme::ACCENT_LILAC),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                .small_button(format!("{} Hide", egui_phosphor::regular::CARET_DOWN))
                .clicked()
            {
                    self.rack_open = false;
                }
                if self.bottom_mode == BottomMode::Chain {
                    if ui
                        .small_button("Podcast")
                        .on_hover_text("Preset broadcast/podcast: voce caldă, compresie 3:1, gate strâns")
                        .clicked()
                    {
                        *self.current_params_mut() = podcast_preset();
                        self.status_line = "Preset Podcast aplicat".to_owned();
                        params_changed = true;
                    }
                    if ui.small_button("Neutral").clicked() {
                        *self.current_params_mut() = dsp::neutral();
                        self.status_line = "Preset Neutral aplicat".to_owned();
                        params_changed = true;
                    }
                    if ui.small_button("Vocal").clicked() {
                        *self.current_params_mut() = dsp::vocal();
                        self.status_line = "Preset Vocal aplicat".to_owned();
                        params_changed = true;
                    }
                    let is_bypassed = self.current_params().bypass;
                    let bypass_label = if is_bypassed {
                        "A/B Bypass: ON"
                    } else {
                        "A/B Bypass: OFF"
                    };
                    let bypass_btn = egui::Button::new(bypass_label).fill(if is_bypassed {
                        theme::METER_WARN.gamma_multiply(0.3)
                    } else {
                        theme::BG_WIDGET
                    });
                    if ui.add(bypass_btn).clicked() {
                        let p = self.current_params_mut();
                        p.bypass = !p.bypass;
                        params_changed = true;
                    }
                }
            });
        });

        ui.separator();

        match self.bottom_mode {
            BottomMode::Chain => {
                params_changed |= self.render_chain_mode(ui, meters);
            }
            BottomMode::Mixer => {
                self.render_mixer_mode(ui, meters);
            }
        }

        if params_changed {
            self.push_vocal_params();
        }
    }

    pub(super) fn render_chain_mode(&mut self, ui: &mut Ui, meters: MeterSnapshot) -> bool {
        let mut changed = false;

        // Horizontal reorderable device strip (Ableton-style)
        let mut swap: Option<(usize, usize)> = None;
        egui::ScrollArea::horizontal()
            .id_salt("chain_slots_strip")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let sel_idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
                    let sel_tid = self.track_id_at(sel_idx);
                    let chain_order = self.tracks[sel_idx].chain_order;
                    for (idx, dev) in chain_order.into_iter().enumerate() {
                        let selected = self.selected_device == (sel_tid, dev);
                        let frame = Frame::new()
                            .fill(if selected {
                                theme::ACCENT_LILAC_DIM.gamma_multiply(0.55)
                            } else {
                                theme::BG_WIDGET
                            })
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .stroke(Stroke::new(
                                1.0_f32,
                                if selected {
                                    theme::ACCENT_LILAC
                                } else {
                                    theme::BORDER_SUBTLE
                                },
                            ));
                        frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if dev.is_reorderable()
                                    && idx > 0
                                    && ui
                                        .small_button(egui_phosphor::regular::CARET_LEFT)
                                        .clicked()
                                {
                                    swap = Some((idx, idx - 1));
                                }
                                if ui
                                    .selectable_label(
                                        selected,
                                        RichText::new(format!("{}. {}", idx + 1, dev.label()))
                                            .strong(),
                                    )
                                    .clicked()
                                {
                                    self.selected_device = (sel_tid, dev);
                                }
                                if ui
                                    .small_button(egui_phosphor::regular::ARROW_UP_RIGHT)
                                    .on_hover_text("Deschide plugin în fereastră pop-up")
                                    .clicked()
                                {
                                    self.open_plugin_popup(sel_tid, dev);
                                }
                                if dev.is_reorderable()
                                    && idx + 1 < chain_order.len()
                                    && ui
                                        .small_button(egui_phosphor::regular::CARET_RIGHT)
                                        .clicked()
                                {
                                    swap = Some((idx, idx + 1));
                                }
                            });
                        });
                    }
                    ui.separator();
                    for fixed in [ChainDevice::Sat, ChainDevice::Limiter] {
                        let selected = self.selected_device == (sel_tid, fixed);
                        if ui
                            .selectable_label(selected, RichText::new(fixed.label()).strong())
                            .clicked()
                        {
                            self.selected_device = (sel_tid, fixed);
                        }
                        if ui
                            .small_button("↗")
                            .on_hover_text("Deschide plugin în fereastră pop-up")
                            .clicked()
                        {
                            self.open_plugin_popup(sel_tid, fixed);
                        }
                    }
                });
            });

        if let Some((a, b)) = swap {
            let sel_idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
            self.tracks[sel_idx].chain_order.swap(a, b);
            let order = self.tracks[sel_idx].chain_order;
            let order_ids = order.map(|d| d.mask_index() as u8);
            let sel_tid = self.track_id_at(sel_idx);
            self.send_engine(
                EngineCommand::SetTrackOrder(sel_tid, order_ids),
                Some(format!(
                    "Ordine lanț: {}",
                    order.map(ChainDevice::label).join(" → ")
                )),
            );
        }

        ui.add_space(6.0);

        // Focused single-device editor (per-track params)
        let sel_idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        let sel_tid = self.track_id_at(sel_idx);
        let dev = if self.selected_device.0 == sel_tid {
            self.selected_device.1
        } else {
            ChainDevice::Eq
        };
        let _ = meters;
        changed |= self.render_device_controls(ui, sel_idx, dev);

        changed
    }


    pub(super) fn open_plugin_popup(&mut self, tid: TrackId, dev: ChainDevice) {
        let key = (tid, dev);
        if !self.open_plugin_windows.contains(&key) {
            self.open_plugin_windows.push(key);
        }
        self.selected_device = key;
    }

    pub(super) fn render_plugin_popups(&mut self, ctx: &egui::Context) {
        let open_list = self.open_plugin_windows.clone();
        let mut to_close = Vec::new();
        let mut changed_tracks = Vec::new();
        for (tid, dev) in open_list {
            let Some(track_idx) = self.tracks.iter().position(|t| t.engine_id == tid) else {
                to_close.push((tid, dev));
                continue;
            };
            let track_name = self.tracks[track_idx].name.clone();
            let mut open = true;
            let mut changed = false;
            egui::Window::new(format!("{track_name} — {}", dev.label()))
                .id(egui::Id::new(("plugin_popup", tid.0, dev as usize)))
                .open(&mut open)
                .resizable(true)
                .default_width(420.0)
                .show(ctx, |ui| {
                    changed |= self.render_device_controls(ui, track_idx, dev);
                });
            if changed && !changed_tracks.contains(&track_idx) {
                changed_tracks.push(track_idx);
            }
            if !open {
                to_close.push((tid, dev));
            }
        }
        for track_idx in changed_tracks {
            self.push_track_params(track_idx);
        }
        if !to_close.is_empty() {
            self.open_plugin_windows
                .retain(|key| !to_close.contains(key));
        }
    }

    pub(super) fn render_device_controls(&mut self, ui: &mut Ui, track_idx: usize, dev: ChainDevice) -> bool {
        let mut changed = false;
        let idx = track_idx.min(self.tracks.len().saturating_sub(1));
        let params = &mut self.tracks[idx].params;
        match dev {
            ChainDevice::Hpf => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.hpf_hz, 20.0..=250.0)
                            .logarithmic(true)
                            .text("HPF Cutoff (Hz)"),
                    )
                    .changed();
            }
            ChainDevice::Gate => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.gate_thresh_db, -80.0..=-10.0)
                            .text("Threshold (dB)"),
                    )
                    .changed();
            }
            ChainDevice::Eq => {
                changed |= render_eq_curve(
                    ui,
                    params,
                    &mut self.selected_eq_band,
                    &self.spectrum_history,
                );
                ui.horizontal(|ui| {
                    for idx in 0..params.eq_bands.len() {
                        if ui
                            .selectable_label(self.selected_eq_band == idx, format!("B{}", idx + 1))
                            .clicked()
                        {
                            self.selected_eq_band = idx;
                        }
                    }
                });
                let band = &mut params.eq_bands[self.selected_eq_band];
                changed |= ui.checkbox(&mut band.enabled, "Enabled").changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut band.freq_hz, 20.0..=20_000.0)
                            .logarithmic(true)
                            .text("Freq (Hz)"),
                    )
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut band.gain_db, -18.0..=18.0).text("Gain (dB)"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut band.q, 0.3..=10.0).text("Q"))
                    .changed();
            }
            ChainDevice::DeEsser => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.deess_freq_hz, 4_000.0..=10_000.0)
                            .text("Freq (Hz)"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.deess_thresh_db, -40.0..=0.0)
                            .text("Threshold (dB)"),
                    )
                    .changed();
            }
            ChainDevice::Comp => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.comp_thresh_db, -40.0..=0.0)
                            .text("Threshold (dB)"),
                    )
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut params.comp_ratio, 1.0..=12.0).text("Ratio"))
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.comp_attack_ms, 0.5..=80.0)
                            .text("Attack (ms)"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.comp_release_ms, 20.0..=500.0)
                            .text("Release (ms)"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.comp_makeup_db, -6.0..=18.0)
                            .text("Makeup (dB)"),
                    )
                    .changed();
            }
            ChainDevice::Sat => {
                changed |= ui
                    .add(egui::Slider::new(&mut params.sat_drive, 0.0..=1.0).text("Drive"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut params.sat_mix, 0.0..=1.0).text("Mix"))
                    .changed();
            }
            ChainDevice::Limiter => {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut params.limiter_ceiling_db, -6.0..=-0.1)
                            .text("True-Peak Ceiling (dB)"),
                    )
                    .changed();
            }
        }
        changed
    }

}

fn render_eq_curve(
    ui: &mut Ui,
    params: &mut VocalChainParams,
    selected_band: &mut usize,
    spectrum_history: &VecDeque<[f32; SPECTRUM_BINS]>,
) -> bool {
    let mut changed = false;
    let width = ui.available_width().max(260.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 115.0), Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 6.0, theme::BG_CANVAS);

    // Rolling spectrogram heatmap behind EQ curve (newest row at top)
    if !spectrum_history.is_empty() {
        let rows = spectrum_history.len();
        let row_h = (rect.height() / rows as f32).max(1.0);
        let bin_w = rect.width() / SPECTRUM_BINS as f32;
        for (r_idx, frame) in spectrum_history.iter().enumerate() {
            let y0 = rect.top() + r_idx as f32 * row_h;
            let age_fade = 1.0 - (r_idx as f32 / rows as f32) * 0.65;
            for (b_idx, &mag) in frame.iter().enumerate() {
                if mag < 0.03 {
                    continue;
                }
                let x0 = rect.left() + b_idx as f32 * bin_w;
                let base = if mag > 0.75 {
                    theme::METER_WARN
                } else if mag > 0.4 {
                    theme::METER_SAFE
                } else {
                    theme::ACCENT_LILAC
                };
                let alpha = (mag * 0.55 * age_fade).clamp(0.02, 0.55);
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(bin_w + 0.5, row_h + 0.5)),
                    0.0,
                    base.gamma_multiply(alpha),
                );
            }
        }
    }

    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );

    let mid_y = rect.center().y;
    // Subtle dB gridlines (-12, -6, +6, +12 dB)
    for db in [-12.0_f32, -6.0, 6.0, 12.0] {
        let gy = gain_to_y(db, rect);
        painter.line_segment(
            [Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)],
            Stroke::new(0.5_f32, theme::BORDER_SUBTLE.gamma_multiply(0.45)),
        );
    }
    // Subtle frequency gridlines (100Hz, 1kHz, 10kHz)
    for (hz, label) in [(100.0_f32, "100"), (1_000.0, "1k"), (10_000.0, "10k")] {
        let gx = freq_to_x(hz, rect);
        painter.line_segment(
            [Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())],
            Stroke::new(0.5_f32, theme::BORDER_SUBTLE.gamma_multiply(0.45)),
        );
        painter.text(
            Pos2::new(gx + 3.0, rect.bottom() - 3.0),
            egui::Align2::LEFT_BOTTOM,
            label,
            egui::FontId::monospace(9.0),
            theme::TEXT_SECONDARY.gamma_multiply(0.6),
        );
    }
    painter.line_segment(
        [Pos2::new(rect.left(), mid_y), Pos2::new(rect.right(), mid_y)],
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
    );

    let hpf_x = freq_to_x(params.hpf_hz, rect);
    painter.line_segment(
        [Pos2::new(hpf_x, rect.top()), Pos2::new(hpf_x, rect.bottom())],
        Stroke::new(1.0_f32, theme::METER_WARN.gamma_multiply(0.6)),
    );

    let steps = 80;
    let mut points = Vec::with_capacity(steps);
    for i in 0..steps {
        let frac = i as f32 / (steps - 1) as f32;
        let freq = 20.0 * (1000.0_f32).powf(frac);
        let mut gain_db = 0.0_f32;
        if freq < params.hpf_hz {
            let octaves = (params.hpf_hz / freq).log2();
            gain_db -= (octaves * 12.0).min(18.0);
        }
        for band in &params.eq_bands {
            if !band.enabled {
                continue;
            }
            let dist = (freq / band.freq_hz).log2() * band.q;
            gain_db += band.gain_db / (1.0 + dist * dist * 4.0);
        }
        let x = rect.left() + frac * rect.width();
        let y = gain_to_y(gain_db.clamp(-18.0, 18.0), rect);
        points.push(Pos2::new(x, y));
    }
    // Translucent lilac area fill under curve relative to 0 dB
    let mut fill_pts = Vec::with_capacity(points.len() + 2);
    fill_pts.push(Pos2::new(rect.left(), mid_y));
    fill_pts.extend_from_slice(&points);
    fill_pts.push(Pos2::new(rect.right(), mid_y));
    painter.add(Shape::convex_polygon(
        fill_pts,
        theme::ACCENT_LILAC.gamma_multiply(0.10),
        Stroke::NONE,
    ));
    painter.add(Shape::line(points, Stroke::new(2.0_f32, theme::ACCENT_LILAC)));

    // Selected band numeric readout badge in top-right corner
    if let Some(sb) = params.eq_bands.get(*selected_band) {
        let hz_str = if sb.freq_hz >= 1000.0 {
            format!("{:.2} kHz", sb.freq_hz / 1000.0)
        } else {
            format!("{:.0} Hz", sb.freq_hz)
        };
        painter.text(
            Pos2::new(rect.right() - 6.0, rect.top() + 5.0),
            egui::Align2::RIGHT_TOP,
            format!("B{} · {hz_str} · {:+.1} dB · Q {:.1}", *selected_band + 1, sb.gain_db, sb.q),
            egui::FontId::monospace(10.0),
            theme::TEXT_SECONDARY,
        );
    }

    if let Some(pointer) = response.interact_pointer_pos() {
        if response.clicked() || response.drag_started() {
            let mut best_idx = *selected_band;
            let mut best_dist = f32::MAX;
            for (idx, band) in params.eq_bands.iter().enumerate() {
                let pos = Pos2::new(freq_to_x(band.freq_hz, rect), gain_to_y(band.gain_db, rect));
                let dist = pos.distance(pointer);
                if dist < best_dist {
                    best_dist = dist;
                    best_idx = idx;
                }
            }
            if best_dist < 28.0 {
                *selected_band = best_idx;
            }
        }
        if response.dragged() {
            let band = &mut params.eq_bands[*selected_band];
            band.freq_hz = x_to_freq(pointer.x, rect);
            band.gain_db = y_to_gain(pointer.y, rect);
            changed = true;
        }
    }

    for (idx, band) in params.eq_bands.iter().enumerate() {
        let pos = Pos2::new(freq_to_x(band.freq_hz, rect), gain_to_y(band.gain_db, rect));
        let is_selected = idx == *selected_band;
        let fill = if !band.enabled {
            theme::TEXT_SECONDARY
        } else if is_selected {
            theme::ACCENT_LILAC
        } else {
            theme::BG_WIDGET
        };
        painter.circle(
            pos,
            if is_selected { 6.5 } else { 5.0 },
            fill,
            Stroke::new(1.5_f32, theme::ACCENT_LILAC),
        );
    }

    changed
}


fn freq_to_x(freq_hz: f32, rect: Rect) -> f32 {
    let norm = (freq_hz.clamp(20.0, 20_000.0) / 20.0).log10() / 3.0;
    rect.left() + norm * rect.width()
}

fn x_to_freq(x: f32, rect: Rect) -> f32 {
    let norm = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    20.0 * 1000.0_f32.powf(norm)
}

fn gain_to_y(gain_db: f32, rect: Rect) -> f32 {
    let norm = 1.0 - ((gain_db.clamp(-18.0, 18.0) + 18.0) / 36.0);
    rect.top() + norm * rect.height()
}

fn y_to_gain(y: f32, rect: Rect) -> f32 {
    let norm = 1.0 - ((y - rect.top()) / rect.height()).clamp(0.0, 1.0);
    norm * 36.0 - 18.0
}

