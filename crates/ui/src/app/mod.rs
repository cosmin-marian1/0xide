mod ai;
mod mixer;
mod playlist;
mod rack;
mod shortcuts;
mod state;
mod transport;

pub use state::{EngineBridge, MockEngineBridge, OxideApp, UiClip};

use std::path::PathBuf;

use egui::{Align, Frame, Layout, RichText, Stroke};
use shared::TrackKind;

use crate::theme;


impl eframe::App for OxideApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_ai_result();
        let raw_meters = self.engine.meters();
        let (meters, meters_active) = self.smooth_meters(raw_meters);
        if meters.is_playing || meters.is_recording {
            let spec = self.engine.live_spectrum();
            self.spectrum_history.push_front(spec);
            if self.spectrum_history.len() > 40 {
                self.spectrum_history.pop_back();
            }
        }
        self.handle_shortcuts(ctx, meters);

        // Pull live recording waveform from engine (#3 / C3)
        if let Some(live) = self.engine.live_waveform() {
            let tid = live.track.0 as usize;
            if let Some(track) = self.tracks.get_mut(tid) {
                let count = live.len.min(live.peaks.len());
                track.waveform.clear();
                track.waveform.extend_from_slice(&live.peaks[..count]);
                if live.sample_rate > 0 {
                    track.clip_dur_sec = live.frame_count as f32 / live.sample_rate as f32;
                }
            }
        } else if meters.is_recording {
            let idx = self.selected_track;
            if let Some(track) = self
                .tracks
                .get_mut(idx)
                .filter(|t| t.kind == TrackKind::Vocal)
            {
                let peak = meters.vocal_peak_l.max(meters.vocal_peak_r).clamp(0.02, 1.0);
                track.waveform.push(peak);
                if track.waveform.len() > 2048 {
                    track.waveform.remove(0);
                }
            }
        }

        // Handle OS drag & drop WAV files onto selected track
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            self.load_wav_into_track(self.selected_track, path);
        }

        // Auto-collapse sidebar under 1024px
        if ctx.screen_rect().width() < 1024.0 {
            self.sidebar_open = false;
        }

        self.poll_autosave();

        egui::TopBottomPanel::top("menu_bar")
            .frame(
                Frame::new()
                    .fill(theme::BG_GLASS_DEEP)
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                self.render_menu_bar(ui, meters);
            });

        if self.recovery_available {
            egui::TopBottomPanel::top("recovery_banner")
                .frame(
                    Frame::new()
                        .fill(theme::BG_WIDGET)
                        .inner_margin(egui::Margin::symmetric(12, 4))
                        .stroke(Stroke::new(1.0_f32, theme::ACCENT_LILAC)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} Copie de recuperare disponibilă ({})",
                                egui_phosphor::regular::WARNING,
                                self.autosave_path.display()
                            ))
                            .small()
                            .color(theme::ACCENT_LILAC),
                        );
                        if ui.small_button("Recuperează").clicked() {
                            let path = self.autosave_path.clone();
                            self.load_project_from(&path);
                        }
                        if ui.small_button("Ignoră").clicked() {
                            self.recovery_available = false;
                        }
                    });
                });
        }

        egui::TopBottomPanel::top("transport_bar")
            .frame(
                Frame::new()
                    .fill(theme::BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                self.render_transport(ui, meters);
            });

        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(theme::BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 4))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&self.status_line)
                            .small()
                            .color(theme::TEXT_SECONDARY),
                    );
                    if meters.recording_truncated {
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "{} Recording truncated (buffer plin)",
                                egui_phosphor::regular::WARNING
                            ))
                                .small()
                                .strong()
                                .color(theme::METER_HOT),
                        );
                    }
                    if !self.rack_open {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                            .small_button(format!(
                                "{} Show Rack / Mixer",
                                egui_phosphor::regular::CARET_UP
                            ))
                            .clicked()
                        {
                                self.rack_open = true;
                            }
                        });
                    }
                });
            });

        if self.rack_open {
            egui::TopBottomPanel::bottom("rack_dock")
                .resizable(true)
                .default_height(210.0)
                .min_height(150.0)
                .frame(
                    Frame::new()
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::same(10))
                        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM)),
                )
                .show(ctx, |ui| {
                    self.render_bottom_rack(ui, meters);
                });
        }

        if self.sidebar_open {
            let mut chosen_audio = None;
            let mut open = self.sidebar_open;
            egui::SidePanel::left("file_browser")
                .resizable(true)
                .default_width(250.0)
                .min_width(190.0)
                .max_width(320.0)
                .frame(
                    Frame::new()
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::same(10))
                        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM)),
                )
                .show(ctx, |ui| {
                    chosen_audio = self.browser.ui(ui, &mut open);
                });
            self.sidebar_open = open;
            if let Some(path) = chosen_audio {
                self.load_wav_into_track(self.selected_track, path);
            }
        }

        if self.ai_drawer_open {
            egui::SidePanel::right("ai_engineer_panel")
                .default_width(290.0)
                .min_width(250.0)
                .frame(
                    Frame::new()
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::same(12))
                        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM)),
                )
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        self.render_ai_panel(ui);
                    });
                });
        }

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BG_CANVAS)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                self.render_playlist(ui, meters);
            });

        self.render_plugin_popups(ctx);
        self.render_shortcuts_help_window(ctx);

        if meters.is_playing || meters.is_recording || self.ai_busy || meters_active {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use ai_mixer::AiMixer;
    use shared::{AiEngineerResponse, AuxBus, EngineCommand, MeterSnapshot, TrackId};
    use super::state::{parse_wav_preview, podcast_preset, smooth_meter_val, ChainDevice, TrackView};
    use super::transport::format_bar_beat;

    fn make_wav(audio_format: u16, channels: u16, sample_rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(44 + data.len());
        let byte_rate = sample_rate * channels as u32 * (bits as u32 / 8);
        let block_align = channels * (bits / 8);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&audio_format.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn wav_preview_short_header_returns_empty() {
        let (dur, peaks) = parse_wav_preview(&[0u8; 44]);
        assert_eq!(dur, 0.0);
        assert!(peaks.is_empty());
    }

    #[test]
    fn wav_preview_24bit_pcm() {
        // 48000 samples @ 48kHz mono = 1.0s, amplitude 0.5
        let val: i32 = 4_194_304; // 0.5 * 2^23
        let mut data = Vec::with_capacity(48000 * 3);
        for _ in 0..48000 {
            data.push((val & 0xFF) as u8);
            data.push(((val >> 8) & 0xFF) as u8);
            data.push(((val >> 16) & 0xFF) as u8);
        }
        let wav = make_wav(1, 1, 48000, 24, &data);
        let (dur, peaks) = parse_wav_preview(&wav);
        assert!((dur - 1.0).abs() < 0.01);
        assert!(!peaks.is_empty());
        assert!((peaks[0] - 0.5).abs() < 0.02);
    }

    #[test]
    fn wav_preview_32bit_float() {
        let mut data = Vec::with_capacity(48000 * 4);
        for _ in 0..48000 {
            data.extend_from_slice(&0.75_f32.to_le_bytes());
        }
        let wav = make_wav(3, 1, 48000, 32, &data);
        let (dur, peaks) = parse_wav_preview(&wav);
        assert!((dur - 1.0).abs() < 0.01);
        assert!(!peaks.is_empty());
        assert!((peaks[0] - 0.75).abs() < 0.02);
    }

    #[test]
    fn meter_smoothing_attacks_fast_and_releases_smoothly() {
        let risen = smooth_meter_val(0.0, 1.0);
        assert!(risen > 0.6);
        let decayed = smooth_meter_val(1.0, 0.0);
        assert!(decayed > 0.7 && decayed < 0.9);
    }

    #[test]
    fn bar_beat_formatting_matches_bpm() {
        assert_eq!(format_bar_beat(0.0, 120.0), "01:1.1");
        assert_eq!(format_bar_beat(2.0, 120.0), "02:1.1");
    }

    struct SpyEngine {
        sent: Vec<EngineCommand>,
        last_analysis_track: Option<TrackId>,
    }

    impl SpyEngine {
        fn new() -> Self {
            Self {
                sent: Vec::new(),
                last_analysis_track: None,
            }
        }
    }

    impl EngineBridge for SpyEngine {
        fn send(&mut self, cmd: EngineCommand) -> Result<(), String> {
            self.sent.push(cmd);
            Ok(())
        }
        fn meters(&mut self) -> MeterSnapshot {
            MeterSnapshot::default()
        }
        fn analysis_input(&mut self, track: TrackId) -> Result<(u32, Vec<f32>), String> {
            self.last_analysis_track = Some(track);
            Err("spy-stop".to_owned())
        }
    }

    #[test]
    fn plugin_popup_keys_isolate_tracks() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.open_plugin_popup(TrackId(0), ChainDevice::Eq);
        app.open_plugin_popup(TrackId(1), ChainDevice::Eq);
        assert_eq!(app.open_plugin_windows.len(), 2);
        assert!(app.open_plugin_windows.contains(&(TrackId(0), ChainDevice::Eq)));
        assert!(app.open_plugin_windows.contains(&(TrackId(1), ChainDevice::Eq)));
    }

    #[test]
    fn trigger_ai_mix_passes_selected_track_id() {
        let spy = SpyEngine::new();
        let mut app = OxideApp::new(Box::new(spy));
        app.tracks.push(TrackView::new(3, "Track 3 (Lead)"));
        app.selected_track = 2;
        app.trigger_ai_mix();
        assert!(app.status_line.contains("spy-stop"));
    }

    #[test]
    fn poll_ai_result_applies_to_original_target_track_after_selection_change() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.tracks.push(TrackView::new(3, "Track 3 (Lead)"));
        let original_track_0_params = app.tracks[0].params;
        let original_track_2_params = app.tracks[2].params;

        let mut suggested = podcast_preset();
        AiMixer::sanitize_params(&mut suggested);
        assert_ne!(suggested, original_track_2_params);

        let (tx, rx) = mpsc::channel();
        app.ai_busy = true;
        app.ai_rx = Some(rx);
        app.selected_track = 0; // utilizatorul schimbă selecția în timpul cererii AI pentru pista 2

        tx.send((
            2,
            Ok(AiEngineerResponse {
                suggested_params: suggested,
                explanation: "test".to_owned(),
            }),
        ))
        .unwrap();

        app.poll_ai_result();

        assert!(!app.ai_busy);
        assert_eq!(app.tracks[2].params, suggested);
        assert_eq!(app.tracks[0].params, original_track_0_params);
    }

    #[test]
    fn toggle_record_requires_vocal_track() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.selected_track = 0; // Beat (Audio)
        app.toggle_record(false);
        assert!(app.status_line.contains("VOC"));

        app.selected_track = 1; // Vocal
        app.toggle_record(false);
        assert!(app.status_line.contains("Înregistrare activă"));
    }

    #[test]
    fn podcast_preset_is_within_safe_bounds() {
        let p = podcast_preset();
        let mut clamped = p;
        AiMixer::sanitize_params(&mut clamped);
        assert_eq!(p, clamped);
    }

    #[test]
    fn set_track_send_clamps_values() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.set_track_send(1, AuxBus::Reverb, 1.5);
        app.set_track_send(1, AuxBus::Delay, -0.2);
        assert_eq!(app.tracks[1].reverb_send, 1.0);
        assert_eq!(app.tracks[1].delay_send, 0.0);
    }

    #[test]
    fn split_clip_at_playhead_creates_two_adjacent_clips() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.selected_track = 0;
        app.tracks[0].clips.push(UiClip {
            id: 42,
            start_sec: 1.0,
            dur_sec: 4.0,
            peaks: vec![0.2, 0.4, 0.6, 0.8],
            name: "beat.mp3".to_owned(),
        });
        assert!(app.split_clip_at_playhead(3.0));
        assert_eq!(app.tracks[0].clips.len(), 2);
        assert!((app.tracks[0].clips[0].start_sec - 1.0).abs() < 1e-4);
        assert!((app.tracks[0].clips[0].dur_sec - 2.0).abs() < 1e-4);
        assert!((app.tracks[0].clips[1].start_sec - 3.0).abs() < 1e-4);
        assert!((app.tracks[0].clips[1].dur_sec - 2.0).abs() < 1e-4);
        assert_ne!(app.tracks[0].clips[0].id, app.tracks[0].clips[1].id);
    }

    #[test]
    fn move_clip_transfers_between_tracks_and_updates_start_sec() {
        let mut app = OxideApp::new(Box::new(SpyEngine::new()));
        app.tracks[0].clips.push(UiClip {
            id: 7,
            start_sec: 0.0,
            dur_sec: 3.0,
            peaks: vec![0.5; 4],
            name: "clip.mp3".to_owned(),
        });
        assert!(app.move_clip_to_track(7, 0, 1, 5.5));
        assert!(app.tracks[0].clips.is_empty());
        assert_eq!(app.tracks[1].clips.len(), 1);
        assert_eq!(app.tracks[1].clips[0].id, 7);
        assert!((app.tracks[1].clips[0].start_sec - 5.5).abs() < 1e-4);
    }

    #[test]
    fn project_snapshot_syncs_tempo_and_engine_clip_ids_after_split_and_move() {
        struct RealEngineBridge(audio_engine::Engine);
        impl EngineBridge for RealEngineBridge {
            fn send(&mut self, cmd: EngineCommand) -> Result<(), String> {
                self.0.send_command(cmd).map_err(|e| e.to_string())
            }
            fn meters(&mut self) -> MeterSnapshot {
                self.0.meter_snapshot()
            }
            fn analysis_input(&mut self, track: TrackId) -> Result<(u32, Vec<f32>), String> {
                self.0.analysis_input(track).map_err(|e| e.to_string())
            }
            fn split_clip(&mut self, track: TrackId, clip_id: u64, at_sec: f32) -> Result<(), String> {
                self.0
                    .send_command(EngineCommand::SplitClip {
                        track,
                        clip: shared::ClipId(clip_id),
                        at_sec,
                    })
                    .map_err(|e| e.to_string())
            }
            fn move_clip(
                &mut self,
                clip_id: u64,
                target_track: TrackId,
                start_sec: f32,
            ) -> Result<(), String> {
                self.0
                    .send_command(EngineCommand::MoveClip {
                        clip: shared::ClipId(clip_id),
                        target_track,
                        start_sec,
                    })
                    .map_err(|e| e.to_string())
            }
            fn track_clips(&mut self, track: TrackId) -> Option<Vec<UiClip>> {
                Some(
                    self.0
                        .track_clips(track)
                        .into_iter()
                        .map(|c| UiClip {
                            id: c.id.0,
                            start_sec: c.start_sec,
                            dur_sec: c.dur_sec,
                            peaks: c.peaks,
                            name: c.name,
                        })
                        .collect(),
                )
            }
            fn project_snapshot(&mut self) -> Option<audio_engine::ProjectSnapshot> {
                Some(self.0.project_snapshot())
            }
        }

        let mut app = OxideApp::new(Box::new(RealEngineBridge(audio_engine::Engine::new())));
        assert!((app.bpm - 128.0).abs() < 1e-4);

        app.set_tempo(142.5);
        app.sync_from_project_snapshot();
        assert!((app.bpm - 142.5).abs() < 1e-4);

        app.undo();
        assert!((app.bpm - 128.0).abs() < 1e-4);
        app.redo();
        assert!((app.bpm - 142.5).abs() < 1e-4);

        let wav_path = std::env::temp_dir().join("oxide_f03_ui_test.wav");
        let data = vec![0u8; 48000 * 4 * 2]; // 2 seconds stereo 16-bit PCM
        let wav = make_wav(1, 2, 48000, 16, &data);
        std::fs::write(&wav_path, wav).unwrap();

        app.load_wav_into_track(0, wav_path.clone());
        let _ = std::fs::remove_file(&wav_path);

        app.sync_from_project_snapshot();
        assert_eq!(app.tracks[0].clips.len(), 1);
        let snap0 = app.engine.project_snapshot().unwrap();
        assert_eq!(app.tracks[0].clips[0].id, snap0.tracks[0].clips[0].id.0);

        app.selected_track = 0;
        assert!(app.split_clip_at_playhead(1.0));
        let snap1 = app.engine.project_snapshot().unwrap();
        let ui_ids: Vec<u64> = app.tracks[0].clips.iter().map(|c| c.id).collect();
        let eng_ids: Vec<u64> = snap1.tracks[0].clips.iter().map(|c| c.id.0).collect();
        assert_eq!(ui_ids, eng_ids);
        assert_eq!(ui_ids.len(), 2);

        let right_id = ui_ids[1];
        assert!(app.move_clip_to_track(right_id, 0, 1, 2.5));
        let snap2 = app.engine.project_snapshot().unwrap();
        assert_eq!(app.tracks[0].clips.len(), 1);
        assert_eq!(app.tracks[1].clips.len(), 1);
        assert_eq!(app.tracks[1].clips[0].id, snap2.tracks[1].clips[0].id.0);
        assert_eq!(app.tracks[1].clips[0].id, right_id);
    }

    #[test]
    fn project_snapshot_matches_non_contiguous_track_ids_removes_deleted_and_syncs_chain() {
        struct SnapshotBridge {
            snapshot: audio_engine::ProjectSnapshot,
        }
        impl EngineBridge for SnapshotBridge {
            fn send(&mut self, _cmd: EngineCommand) -> Result<(), String> {
                Ok(())
            }
            fn meters(&mut self) -> MeterSnapshot {
                MeterSnapshot::default()
            }
            fn analysis_input(&mut self, _track: TrackId) -> Result<(u32, Vec<f32>), String> {
                Err("unused".to_owned())
            }
            fn project_snapshot(&mut self) -> Option<audio_engine::ProjectSnapshot> {
                Some(audio_engine::ProjectSnapshot {
                    bpm: self.snapshot.bpm,
                    tracks: self
                        .snapshot
                        .tracks
                        .iter()
                        .map(|t| audio_engine::TrackSnapshot {
                            id: t.id,
                            name: t.name.clone(),
                            kind: t.kind,
                            clips: Vec::new(),
                            params: t.params,
                            order: t.order,
                            device_enabled: t.device_enabled,
                            gain: t.gain,
                            reverb_send: t.reverb_send,
                            delay_send: t.delay_send,
                            enabled: t.enabled,
                            mute: t.mute,
                            solo: t.solo,
                        })
                        .collect(),
                })
            }
        }

        let bridge = SnapshotBridge {
            snapshot: audio_engine::ProjectSnapshot {
                bpm: 135.0,
                tracks: vec![
                    audio_engine::TrackSnapshot {
                        id: TrackId(0),
                        name: "Beat".to_owned(),
                        kind: TrackKind::Audio,
                        clips: Vec::new(),
                        params: dsp::neutral(),
                        order: [0, 1, 2, 3, 4],
                        device_enabled: [true, false, true, false, false, false, true],
                        gain: 1.0,
                        reverb_send: 0.0,
                        delay_send: 0.0,
                        enabled: true,
                        mute: false,
                        solo: false,
                    },
                    audio_engine::TrackSnapshot {
                        id: TrackId(5),
                        name: "Lead 5".to_owned(),
                        kind: TrackKind::Vocal,
                        clips: Vec::new(),
                        params: dsp::vocal(),
                        order: [2, 0, 4, 1, 3],
                        device_enabled: [true, false, true, false, true, true, false],
                        gain: 1.0,
                        reverb_send: 0.2,
                        delay_send: 0.1,
                        enabled: true,
                        mute: false,
                        solo: false,
                    },
                ],
            },
        };

        let app = OxideApp::new(Box::new(bridge));
        // Initial sync should have removed default TrackId(1) and kept TrackId(0) + TrackId(5)
        assert_eq!(app.tracks.len(), 2);
        assert_eq!(app.tracks[0].engine_id, TrackId(0));
        assert_eq!(app.tracks[1].engine_id, TrackId(5));
        assert_eq!(app.tracks[1].name, "Lead 5");
        assert_eq!(
            app.tracks[1].chain_order,
            [
                ChainDevice::Eq,
                ChainDevice::Hpf,
                ChainDevice::Comp,
                ChainDevice::Gate,
                ChainDevice::DeEsser,
            ]
        );
        assert_eq!(
            app.tracks[1].active_plugins,
            vec![
                ChainDevice::Eq,
                ChainDevice::Hpf,
                ChainDevice::Comp,
                ChainDevice::Sat,
            ]
        );
    }

    #[test]
    fn snap_mode_quantizes_positions_to_bar_beat_subdivisions() {
        use super::state::SnapMode;
        // At 120 BPM: 1 beat = 0.5s, 1 bar = 2.0s, 1/8 = 0.25s, 1/16 = 0.125s
        assert!((SnapMode::Off.snap_sec(1.37, 120.0) - 1.37).abs() < 1e-5);
        assert!((SnapMode::Bar.snap_sec(1.37, 120.0) - 2.0).abs() < 1e-5);
        assert!((SnapMode::Beat.snap_sec(1.37, 120.0) - 1.5).abs() < 1e-5);
        assert!((SnapMode::Eighth.snap_sec(1.37, 120.0) - 1.25).abs() < 1e-5);
        assert!((SnapMode::Sixteenth.snap_sec(1.37, 120.0) - 1.375).abs() < 1e-5);
        assert_eq!(SnapMode::Beat.snap_sec(-0.4, 120.0), 0.0);
    }

    #[test]
    fn zoom_at_cursor_keeps_time_point_anchored() {
        let old_zoom = 1.0;
        let new_zoom = 2.0;
        let old_scroll = 96.0; // 2.0s at 48 px/s
        let cursor_rel_x = 144.0; // +3.0s -> t = 5.0s under cursor
        let new_scroll = super::playlist::zoom_scroll_offset(old_zoom, new_zoom, old_scroll, cursor_rel_x);
        // At new_zoom = 2.0 (96 px/s), t = 5.0s is at 480 px; 480 - 144 = 336 px
        assert!((new_scroll - 336.0).abs() < 1e-4);
    }

    #[test]
    fn track_meter_peaks_matches_non_contiguous_track_id() {
        let mut meters = MeterSnapshot {
            track_count: 2,
            ..Default::default()
        };
        meters.tracks[0] = shared::TrackMeter {
            id: TrackId(0),
            peak_l: 0.1,
            peak_r: 0.2,
            ..Default::default()
        };
        meters.tracks[1] = shared::TrackMeter {
            id: TrackId(5),
            peak_l: 0.75,
            peak_r: 0.85,
            ..Default::default()
        };
        let (l, r) = super::mixer::track_meter_peaks(meters, TrackId(5));
        assert!((l - 0.75).abs() < 1e-5);
        assert!((r - 0.85).abs() < 1e-5);
    }

    #[test]
    fn add_audio_track_uses_max_engine_id_plus_one_after_gap() {
        let mut app = OxideApp::new(Box::new(MockEngineBridge::default()));
        app.tracks[1].engine_id = TrackId(5);
        let new_tid = app.add_audio_track().expect("track added");
        assert_eq!(new_tid, TrackId(6));
        assert_eq!(app.tracks.last().unwrap().engine_id, TrackId(6));
    }

    #[test]
    fn plugin_popup_resolves_non_contiguous_track_id() {
        let mut app = OxideApp::new(Box::new(MockEngineBridge::default()));
        app.tracks[1].engine_id = TrackId(5);
        app.open_plugin_popup(TrackId(5), ChainDevice::Eq);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.render_plugin_popups(ctx);
        });
        assert!(
            app.open_plugin_windows
                .contains(&(TrackId(5), ChainDevice::Eq)),
            "popup for TrackId(5) must remain open"
        );
    }

    #[test]
    fn push_track_params_does_not_send_legacy_update_vocal_params() {
        use std::sync::{Arc, Mutex};

        struct RecordingBridge(Arc<Mutex<Vec<EngineCommand>>>);
        impl EngineBridge for RecordingBridge {
            fn send(&mut self, command: EngineCommand) -> Result<(), String> {
                self.0.lock().unwrap().push(command);
                Ok(())
            }
            fn meters(&mut self) -> MeterSnapshot {
                MeterSnapshot::default()
            }
            fn live_waveform(&mut self) -> Option<shared::WaveformPeaks> {
                None
            }
            fn analysis_input(&mut self, _track: TrackId) -> Result<(u32, Vec<f32>), String> {
                Err("none".to_owned())
            }
        }

        let cmds = Arc::new(Mutex::new(Vec::new()));
        let mut app = OxideApp::new(Box::new(RecordingBridge(Arc::clone(&cmds))));
        cmds.lock().unwrap().clear();

        app.push_track_params(1);
        let recorded = cmds.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert!(matches!(recorded[0], EngineCommand::SetTrackParams(TrackId(1), _)));
    }

    #[test]
    fn save_load_and_autosave_clear_dirty_and_limit_worker() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        use std::time::{Duration, Instant};

        struct PersistenceBridge {
            saves: Arc<AtomicUsize>,
            loads: Arc<AtomicUsize>,
            autosaves: Arc<AtomicUsize>,
        }

        impl EngineBridge for PersistenceBridge {
            fn send(&mut self, _cmd: EngineCommand) -> Result<(), String> {
                Ok(())
            }
            fn meters(&mut self) -> MeterSnapshot {
                MeterSnapshot::default()
            }
            fn analysis_input(&mut self, _track: TrackId) -> Result<(u32, Vec<f32>), String> {
                Err("none".to_owned())
            }
            fn save_project(&mut self, _path: &std::path::Path) -> Result<(), String> {
                self.saves.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            fn load_project(&mut self, _path: &std::path::Path) -> Result<(), String> {
                self.loads.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            fn autosave_project(
                &mut self,
                _path: &std::path::Path,
            ) -> Result<std::thread::JoinHandle<Result<(), String>>, String> {
                self.autosaves.fetch_add(1, Ordering::SeqCst);
                Ok(std::thread::spawn(|| Ok(())))
            }
        }

        let saves = Arc::new(AtomicUsize::new(0));
        let loads = Arc::new(AtomicUsize::new(0));
        let autosaves = Arc::new(AtomicUsize::new(0));
        let mut app = OxideApp::new(Box::new(PersistenceBridge {
            saves: Arc::clone(&saves),
            loads: Arc::clone(&loads),
            autosaves: Arc::clone(&autosaves),
        }));

        app.send_engine(EngineCommand::SetTempo(132.0), None);
        assert!(app.project_dirty);
        app.last_autosave = Instant::now() - Duration::from_secs(65);
        app.poll_autosave();
        assert_eq!(autosaves.load(Ordering::SeqCst), 1);

        let p = std::path::PathBuf::from("test.0x");
        app.save_project_to(&p);
        assert_eq!(saves.load(Ordering::SeqCst), 1);
        assert!(!app.project_dirty);

        app.load_project_from(&p);
        assert_eq!(loads.load(Ordering::SeqCst), 1);
        assert!(!app.project_dirty);
    }
}
