use std::path::PathBuf;
use std::time::Instant;

use egui::{Align, CornerRadius, Frame, Layout, RichText, Stroke, Ui};
use shared::{EngineCommand, MeterSnapshot, TrackId, TrackKind};

use crate::theme;

use super::state::OxideApp;

impl OxideApp {
    pub(super) fn toggle_record(&mut self, is_recording: bool) {
        if is_recording {
            self.send_engine(
                EngineCommand::StopRecord,
                Some("Înregistrare oprită".to_owned()),
            );
        } else {
            let is_vocal = self
                .tracks
                .get(self.selected_track)
                .is_some_and(|t| t.kind == TrackKind::Vocal);
            if is_vocal {
                let idx = self.selected_track;
                let name = self.tracks[idx].name.clone();
                match self
                    .engine
                    .send(EngineCommand::StartTrackRecord(TrackId(idx as u32)))
                {
                    Ok(()) => {
                        self.tracks[idx].waveform.clear();
                        self.tracks[idx].clip_dur_sec = 0.0;
                        self.status_line = format!("Înregistrare activă pe {name}");
                    }
                    Err(err) => {
                        self.status_line = format!("Eroare engine: {err}");
                    }
                }
            } else {
                self.status_line =
                    "Selectează un track de tip VOC (sau comută AUD → VOC) pentru înregistrare."
                        .to_owned();
            }
        }
    }

    pub(super) fn set_tempo(&mut self, bpm: f32) {
        if !bpm.is_finite() {
            return;
        }
        let clamped = bpm.clamp(40.0, 240.0);
        self.bpm = clamped;
        self.send_engine(EngineCommand::SetTempo(clamped), None);
    }

    pub(super) fn handle_tap_tempo(&mut self) {
        let now = Instant::now();
        if self
            .tap_times
            .last()
            .is_some_and(|prev| now.duration_since(*prev).as_secs_f32() > 2.0)
        {
            self.tap_times.clear();
        }
        self.tap_times.push(now);
        if self.tap_times.len() > 5 {
            self.tap_times.remove(0);
        }
        if self.tap_times.len() >= 2 {
            let total = self
                .tap_times
                .last()
                .unwrap()
                .duration_since(self.tap_times[0])
                .as_secs_f32();
            let intervals = (self.tap_times.len() - 1) as f32;
            if total > 0.05 {
                let bpm = (60.0 * intervals / total).clamp(40.0, 240.0);
                let rounded = (bpm * 2.0).round() / 2.0;
                self.set_tempo(rounded);
                self.status_line = format!("Tap Tempo: {:.1} BPM", self.bpm);
            }
        }
    }


    pub(super) fn render_transport(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("0xide")
                    .strong()
                    .size(18.0)
                    .color(theme::ACCENT_LILAC),
            );
            ui.separator();

            let play_btn = egui::Button::new(if meters.is_playing {
                "▶ Playing"
            } else {
                "▶ Play"
            })
            .fill(if meters.is_playing {
                theme::METER_SAFE.gamma_multiply(0.3)
            } else {
                theme::BG_WIDGET
            });
            if ui
                .add(play_btn)
                .on_hover_text("Play / Pause (Space)")
                .clicked()
            {
                self.send_engine(EngineCommand::Play, Some("Redare pornită".to_owned()));
            }

            if ui
                .button("■ Stop")
                .on_hover_text("Stop (Space)")
                .clicked()
            {
                self.send_engine(EngineCommand::Stop, Some("Oprit".to_owned()));
            }

            let rec_btn = egui::Button::new(if meters.is_recording {
                "■ Stop Rec"
            } else {
                "● Record"
            })
            .fill(if meters.is_recording {
                theme::METER_HOT.gamma_multiply(0.35)
            } else {
                theme::BG_WIDGET
            });
            if ui
                .add(rec_btn)
                .on_hover_text("Record pe track-ul VOC selectat (R)")
                .clicked()
            {
                self.toggle_record(meters.is_recording);
            }

            let mon_label = if self.input_monitoring {
                "Monitor: ON"
            } else {
                "Monitor: OFF"
            };
            let mon_btn = egui::Button::new(mon_label).fill(if self.input_monitoring {
                theme::METER_WARN.gamma_multiply(0.35)
            } else {
                theme::BG_WIDGET
            });
            if ui
                .add(mon_btn)
                .on_hover_text(
                    "Monitorizare microfon în căști (implicit OFF — pornește doar cu căști izolate ca să eviți microfonia)",
                )
                .clicked()
            {
                self.input_monitoring = !self.input_monitoring;
                let on = self.input_monitoring;
                self.send_engine(
                    EngineCommand::SetInputMonitoring(on),
                    Some(if on {
                        "⚠ Input Monitor PORNIT (risc de microfonie fără căști izolate)".to_owned()
                    } else {
                        "Input Monitor oprit".to_owned()
                    }),
                );
            }

            ui.separator();
            ui.label(RichText::new("BPM").small().color(theme::TEXT_SECONDARY));
            let bpm_resp = ui.add(
                egui::DragValue::new(&mut self.bpm)
                    .range(40.0..=240.0)
                    .speed(0.5)
                    .max_decimals(1),
            );
            if bpm_resp.changed() {
                self.set_tempo(self.bpm);
            }
            if ui
                .small_button("Tap")
                .on_hover_text("Apasă ritmic de 2–4 ori pentru Tap Tempo")
                .clicked()
            {
                self.handle_tap_tempo();
            }

            ui.separator();
            let mins = (meters.playhead_sec / 60.0).floor() as u32;
            let secs = meters.playhead_sec % 60.0;
            let bar_beat = format_bar_beat(meters.playhead_sec, self.bpm);
            Frame::new()
                .fill(theme::BG_GLASS_DEEP)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 3))
                .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(bar_beat)
                                .monospace()
                                .strong()
                                .color(theme::ACCENT_LILAC),
                        );
                        ui.label(RichText::new("·").color(theme::TEXT_SECONDARY));
                        ui.label(
                            RichText::new(format!("{mins:02}:{secs:04.1}"))
                                .monospace()
                                .color(theme::TEXT_PRIMARY),
                        );
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ai_btn = egui::Button::new("✦ AI Engineer").fill(if self.ai_drawer_open {
                    theme::ACCENT_LILAC_DIM
                } else {
                    theme::BG_WIDGET
                });
                if ui.add(ai_btn).clicked() {
                    self.ai_drawer_open = !self.ai_drawer_open;
                }
                ui.separator();
                if ui.button("Export WAV").clicked() {
                    let path = PathBuf::from(self.export_path.trim());
                    let msg = format!("Export WAV -> {}", self.export_path);
                    self.send_engine(EngineCommand::ExportWav(path), Some(msg));
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.export_path)
                        .desired_width(132.0)
                        .hint_text("export.wav"),
                );
            });
        });
    }

}

pub(super) fn format_bar_beat(playhead_sec: f32, bpm: f32) -> String {
    let beats_per_sec = (bpm.max(20.0)) / 60.0;
    let total_beats = (playhead_sec.max(0.0) * beats_per_sec).floor() as u32;
    let bar = total_beats / 4 + 1;
    let beat = total_beats % 4 + 1;
    let sub = ((playhead_sec.max(0.0) * beats_per_sec).fract() * 4.0).floor() as u32 + 1;
    format!("{bar:02}:{beat}.{sub}")
}

