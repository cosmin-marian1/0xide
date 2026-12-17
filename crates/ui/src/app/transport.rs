use std::path::PathBuf;
use std::time::Instant;

use egui::{Align, CornerRadius, Frame, Layout, RichText, Stroke, Ui};
use shared::{EngineCommand, MeterSnapshot, TrackKind};

use crate::theme;

use super::state::{BottomMode, OxideApp, SnapMode};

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
                let tid = self.track_id_at(idx);
                match self.engine.send(EngineCommand::StartTrackRecord(tid)) {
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


    pub(super) fn render_menu_bar(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Project:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.project_path).desired_width(140.0),
                    );
                });
                if ui
                    .button(format!(
                        "{} Open Project (.0x) (Ctrl+O)",
                        egui_phosphor::regular::FOLDER_OPEN
                    ))
                    .clicked()
                {
                    let path = PathBuf::from(self.project_path.trim());
                    self.load_project_from(&path);
                    ui.close_menu();
                }
                if ui
                    .button(format!(
                        "{} Save Project (.0x) (Ctrl+S)",
                        egui_phosphor::regular::FLOPPY_DISK
                    ))
                    .clicked()
                {
                    let path = PathBuf::from(self.project_path.trim());
                    self.save_project_to(&path);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Export Mix WAV").clicked() {
                    let path = PathBuf::from(self.export_path.trim());
                    self.send_engine(
                        EngineCommand::ExportWav(path.clone()),
                        Some(format!("Exportat: {}", path.display())),
                    );
                    ui.close_menu();
                }
                if ui.button("Toggle Files Browser").clicked() {
                    self.sidebar_open = !self.sidebar_open;
                    ui.close_menu();
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui.button("Undo (Ctrl+Z)").clicked() {
                    self.undo();
                    ui.close_menu();
                }
                if ui.button("Redo (Ctrl+Y)").clicked() {
                    self.redo();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Split Clip at Playhead").clicked() {
                    self.split_clip_at_playhead(meters.playhead_sec);
                    ui.close_menu();
                }
                let has_sel = self
                    .clip_selection
                    .is_some_and(|(_, a, b)| b - a > 0.01);
                if ui
                    .add_enabled(has_sel, egui::Button::new("Cut Selected Range (Del)"))
                    .clicked()
                {
                    self.delete_selected_range();
                    ui.close_menu();
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("Trim to Selection"))
                    .clicked()
                {
                    self.trim_selected_range();
                    ui.close_menu();
                }
                if ui.button("Clear Selected Track Clip").clicked() {
                    self.clear_selected_clip();
                    ui.close_menu();
                }
            });

            ui.menu_button("Track", |ui| {
                let can_add = self.tracks.len() < shared::MAX_TRACKS;
                if ui
                    .add_enabled(can_add, egui::Button::new("Add Audio Track"))
                    .clicked()
                {
                    self.add_audio_track();
                    ui.close_menu();
                }
                if ui.button("Toggle Mute (M)").clicked() {
                    if let Some(t) = self.tracks.get_mut(self.selected_track) {
                        t.muted = !t.muted;
                        self.sync_track_gains();
                    }
                    ui.close_menu();
                }
                if ui.button("Toggle Solo (S)").clicked() {
                    if let Some(t) = self.tracks.get_mut(self.selected_track) {
                        t.solo = !t.solo;
                        self.sync_track_gains();
                    }
                    ui.close_menu();
                }
                if ui.button("Toggle Record (R)").clicked() {
                    self.toggle_record(meters.is_recording);
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .add_enabled(!self.ai_busy, egui::Button::new("AI Auto-Mix Selected Track"))
                    .clicked()
                {
                    self.trigger_ai_mix();
                    ui.close_menu();
                }
            });

            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.sidebar_open, "Files Sidebar");
                ui.checkbox(&mut self.rack_open, "Bottom Rack / Mixer");
                ui.checkbox(&mut self.ai_drawer_open, "AI Engineer Panel");
                ui.separator();
                if ui.button("Rack: Chain Mode").clicked() {
                    self.bottom_mode = BottomMode::Chain;
                    self.rack_open = true;
                    ui.close_menu();
                }
                if ui.button("Rack: Mixer Mode").clicked() {
                    self.bottom_mode = BottomMode::Mixer;
                    self.rack_open = true;
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button(format!("Snap ({})", self.snap_mode.label()), |ui| {
                    for mode in SnapMode::ALL {
                        if ui
                            .selectable_label(self.snap_mode == mode, mode.label())
                            .clicked()
                        {
                            self.snap_mode = mode;
                            ui.close_menu();
                        }
                    }
                });
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Keyboard Shortcuts").clicked() {
                    self.shortcuts_help_open = true;
                    ui.close_menu();
                }
                if ui.button("About 0xide").clicked() {
                    self.status_line = "0xide — Rust DAW + AI Sound Engineer".to_owned();
                    ui.close_menu();
                }
            });
        });
    }

    pub(super) fn render_shortcuts_help_window(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_help_open {
            return;
        }
        let mut open = self.shortcuts_help_open;
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                egui::Grid::new("shortcuts_help_grid")
                    .striped(true)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        for (key, desc) in [
                            ("Ctrl + Z", "Undo"),
                            ("Ctrl + Y / Ctrl + Shift + Z", "Redo"),
                            ("Space", "Play / Stop"),
                            ("R", "Record on selected VOC track"),
                            ("M", "Mute selected track"),
                            ("S", "Solo selected track"),
                            ("B", "Bypass FX chain"),
                            ("Delete", "Cut selected range"),
                            ("Esc", "Clear selection"),
                            ("Alt + Drag", "Bypass snap while moving clip"),
                        ] {
                            ui.label(RichText::new(key).monospace().strong());
                            ui.label(desc);
                            ui.end_row();
                        }
                    });
            });
        self.shortcuts_help_open = open;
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
                format!("{} Playing", egui_phosphor::regular::PLAY)
            } else {
                format!("{} Play", egui_phosphor::regular::PLAY)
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
                .button(format!("{} Stop", egui_phosphor::regular::STOP))
                .on_hover_text("Stop (Space)")
                .clicked()
            {
                self.send_engine(EngineCommand::Stop, Some("Oprit".to_owned()));
            }

            let rec_btn = egui::Button::new(if meters.is_recording {
                format!("{} Stop Rec", egui_phosphor::regular::STOP)
            } else {
                format!("{} Record", egui_phosphor::regular::RECORD)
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
                        format!(
                            "{} Input Monitor PORNIT (risc de microfonie fără căști izolate)",
                            egui_phosphor::regular::WARNING
                        )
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
                let ai_btn = egui::Button::new(format!(
                "{} AI Engineer",
                egui_phosphor::regular::SPARKLE
            ))
            .fill(if self.ai_drawer_open {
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

