use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use ai_mixer::{AiConfig, AiError, AiMixer};
use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui,
    Vec2,
};
use shared::{
    AiEngineerRequest, AiEngineerResponse, EngineCommand, MeterSnapshot, Provider,
    VocalChainParams,
};

use crate::ascii_viz::AsciiVisualizer;
use crate::theme;

pub trait EngineBridge {
    fn send(&mut self, cmd: EngineCommand) -> Result<(), String>;
    fn meters(&mut self) -> MeterSnapshot;
    fn analysis_input(&mut self) -> Result<(u32, Vec<f32>), String>;
}

#[derive(Default)]
pub struct MockEngineBridge {
    is_playing: bool,
    is_recording: bool,
    playhead_sec: f32,
    beat_gain_db: f32,
    vocal_gain_db: f32,
}

impl EngineBridge for MockEngineBridge {
    fn send(&mut self, cmd: EngineCommand) -> Result<(), String> {
        match cmd {
            EngineCommand::Play => self.is_playing = true,
            EngineCommand::Stop => {
                self.is_playing = false;
                self.is_recording = false;
                self.playhead_sec = 0.0;
            }
            EngineCommand::StartRecord => {
                self.is_playing = true;
                self.is_recording = true;
            }
            EngineCommand::StopRecord => self.is_recording = false,
            EngineCommand::SetBeatGainDb(db) => self.beat_gain_db = db,
            EngineCommand::SetVocalGainDb(db) => self.vocal_gain_db = db,
            EngineCommand::LoadBeat(_)
            | EngineCommand::UpdateVocalParams(_)
            | EngineCommand::ExportWav(_) => {}
        }
        Ok(())
    }

    fn meters(&mut self) -> MeterSnapshot {
        let base = if self.is_playing { 0.45 } else { 0.0 };
        let beat_scale = db_to_lin(self.beat_gain_db).min(1.0);
        let vocal_scale = db_to_lin(self.vocal_gain_db).min(1.0);
        MeterSnapshot {
            vocal_peak_l: (base * 0.85 * vocal_scale).clamp(0.0, 1.0),
            vocal_peak_r: (base * 0.82 * vocal_scale).clamp(0.0, 1.0),
            beat_peak_l: (base * beat_scale).clamp(0.0, 1.0),
            beat_peak_r: (base * 0.96 * beat_scale).clamp(0.0, 1.0),
            comp_gr_db: if self.is_playing { -3.2 } else { 0.0 },
            playhead_sec: self.playhead_sec,
            is_playing: self.is_playing,
            is_recording: self.is_recording,
        }
    }

    fn analysis_input(&mut self) -> Result<(u32, Vec<f32>), String> {
        let sr = 48_000u32;
        let len = sr as usize;
        let mut buf = Vec::with_capacity(len);
        for i in 0..len {
            let t = i as f32 / sr as f32;
            let s = 0.2 * (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.08 * (std::f32::consts::TAU * 3_000.0 * t).sin();
            buf.push(s);
        }
        Ok((sr, buf))
    }
}

pub struct OxideApp {
    engine: Box<dyn EngineBridge>,
    bpm: f32,
    beat_path: String,
    export_path: String,
    beat_gain_db: f32,
    vocal_gain_db: f32,
    beat_mute: bool,
    beat_solo: bool,
    vocal_mute: bool,
    vocal_solo: bool,
    params: VocalChainParams,
    selected_eq_band: usize,
    provider: Provider,
    model: String,
    base_url: String,
    ai_prompt: String,
    ai_explanation: String,
    ai_busy: bool,
    ai_rx: Option<Receiver<Result<AiEngineerResponse, AiError>>>,
    status_line: String,
    visualizer: AsciiVisualizer,
}

impl OxideApp {
    pub fn new(engine: Box<dyn EngineBridge>) -> Self {
        let mut app = Self {
            engine,
            bpm: 128.0,
            beat_path: "beat.wav".to_owned(),
            export_path: "export_mix.wav".to_owned(),
            beat_gain_db: 0.0,
            vocal_gain_db: 0.0,
            beat_mute: false,
            beat_solo: false,
            vocal_mute: false,
            vocal_solo: false,
            params: dsp::vocal(),
            selected_eq_band: 0,
            provider: Provider::Ollama,
            model: "llama3.2".to_owned(),
            base_url: String::new(),
            ai_prompt: "pop curat, voce clară în față".to_owned(),
            ai_explanation: "Apasă Analyze & Mix pentru o propunere de lanț vocal.".to_owned(),
            ai_busy: false,
            ai_rx: None,
            status_line: "Pregătit (preset Vocal)".to_owned(),
            visualizer: AsciiVisualizer::default(),
        };
        app.push_vocal_params();
        app
    }

    fn send_engine(&mut self, cmd: EngineCommand, ok_status: Option<String>) {
        match self.engine.send(cmd) {
            Ok(()) => {
                if let Some(msg) = ok_status {
                    self.status_line = msg;
                }
            }
            Err(err) => {
                self.status_line = format!("Eroare engine: {err}");
            }
        }
    }

    fn push_vocal_params(&mut self) {
        AiMixer::sanitize_params(&mut self.params);
        self.send_engine(EngineCommand::UpdateVocalParams(self.params), None);
    }

    fn effective_gain(&self, gain_db: f32, muted: bool, soloed: bool, other_soloed: bool) -> f32 {
        if muted || (other_soloed && !soloed) {
            -96.0
        } else {
            gain_db
        }
    }

    fn sync_track_gains(&mut self) {
        let beat_db =
            self.effective_gain(self.beat_gain_db, self.beat_mute, self.beat_solo, self.vocal_solo);
        let vocal_db = self.effective_gain(
            self.vocal_gain_db,
            self.vocal_mute,
            self.vocal_solo,
            self.beat_solo,
        );
        self.send_engine(EngineCommand::SetBeatGainDb(beat_db), None);
        self.send_engine(EngineCommand::SetVocalGainDb(vocal_db), None);
    }

    fn trigger_ai_mix(&mut self) {
        if self.ai_busy {
            return;
        }
        let (sample_rate, samples) = match self.engine.analysis_input() {
            Ok(data) if !data.1.is_empty() => data,
            Ok(_) => {
                let msg = "Nu există audio vocal înregistrat pentru analiză.".to_owned();
                self.ai_explanation = msg.clone();
                self.status_line = msg;
                return;
            }
            Err(err) => {
                self.ai_explanation = format!("Eroare analiză: {err}");
                self.status_line = format!("Eroare analiză: {err}");
                return;
            }
        };

        let provider = self.provider;
        let base_url = if self.base_url.trim().is_empty() {
            None
        } else {
            Some(self.base_url.trim().to_owned())
        };
        let model = self.model.trim().to_owned();
        let user_prompt = self.ai_prompt.trim().to_owned();
        let current_params = self.params;

        let (tx, rx) = mpsc::channel();
        self.ai_busy = true;
        self.status_line = "AI Engineer analizează vocea...".to_owned();
        self.ai_rx = Some(rx);

        thread::spawn(move || {
            let analysis = dsp::Analyzer::new(sample_rate).analyze(&samples);
            let req = AiEngineerRequest {
                provider,
                base_url,
                api_key: None,
                model,
                user_prompt,
                current_params,
                analysis: analysis.clone(),
            };
            let mixer = AiMixer::new(AiConfig::from_env());
            let result = match mixer.suggest(&req) {
                Ok(resp) => Ok(resp),
                Err(err) => Ok(AiEngineerResponse {
                    suggested_params: AiMixer::fallback(&analysis),
                    explanation: format!("Fallback offline aplicat pe analiza reală ({err})."),
                }),
            };
            let _ = tx.send(result);
        });
    }

    fn poll_ai_result(&mut self) {
        let Some(rx) = &self.ai_rx else {
            return;
        };
        if let Ok(result) = rx.try_recv() {
            self.ai_busy = false;
            self.ai_rx = None;
            match result {
                Ok(resp) => {
                    self.params = resp.suggested_params;
                    self.push_vocal_params();
                    self.ai_explanation = resp.explanation;
                    self.status_line = "Parametrii AI au fost aplicați".to_owned();
                }
                Err(err) => {
                    self.ai_explanation = format!("Eroare AI: {err}");
                    self.status_line = format!("Eroare AI: {err}");
                }
            }
        }
    }

    fn render_transport(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("0xide")
                    .strong()
                    .size(18.0)
                    .color(theme::ACCENT_LILAC),
            );
            ui.separator();

            let play_btn = egui::Button::new(if meters.is_playing { "Playing" } else { "Play" })
                .fill(if meters.is_playing {
                    theme::METER_SAFE.gamma_multiply(0.3)
                } else {
                    theme::BG_WIDGET
                });
            if ui.add(play_btn).clicked() {
                self.send_engine(EngineCommand::Play, Some("Redare pornită".to_owned()));
            }

            if ui.button("Stop").clicked() {
                self.send_engine(EngineCommand::Stop, Some("Oprit".to_owned()));
            }

            let rec_btn = egui::Button::new(if meters.is_recording {
                "Stop Rec"
            } else {
                "Record"
            })
            .fill(if meters.is_recording {
                theme::METER_HOT.gamma_multiply(0.35)
            } else {
                theme::BG_WIDGET
            });
            if ui.add(rec_btn).clicked() {
                if meters.is_recording {
                    self.send_engine(
                        EngineCommand::StopRecord,
                        Some("Înregistrare oprită".to_owned()),
                    );
                } else {
                    self.send_engine(
                        EngineCommand::StartRecord,
                        Some("Înregistrare activă".to_owned()),
                    );
                }
            }

            ui.separator();
            ui.label(RichText::new("BPM").color(theme::TEXT_SECONDARY));
            ui.add(
                egui::DragValue::new(&mut self.bpm)
                    .range(40.0..=240.0)
                    .speed(0.5)
                    .max_decimals(1),
            );

            ui.separator();
            let mins = (meters.playhead_sec / 60.0).floor() as u32;
            let secs = meters.playhead_sec % 60.0;
            ui.label(
                RichText::new(format!("{mins:02}:{secs:04.1}"))
                    .monospace()
                    .color(theme::TEXT_PRIMARY),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Export WAV").clicked() {
                    let path = PathBuf::from(self.export_path.trim());
                    let msg = format!("Export WAV -> {}", self.export_path);
                    self.send_engine(EngineCommand::ExportWav(path), Some(msg));
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.export_path)
                        .desired_width(140.0)
                        .hint_text("export.wav"),
                );
                if ui.button("Load Beat").clicked() {
                    let path = PathBuf::from(self.beat_path.trim());
                    let msg = format!("Beat încărcat: {}", self.beat_path);
                    self.send_engine(EngineCommand::LoadBeat(path), Some(msg));
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.beat_path)
                        .desired_width(140.0)
                        .hint_text("beat.wav"),
                );
            });
        });
    }

    fn render_tracks(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        let mut gain_changed = false;
        panel_frame().show(ui, |ui| {
            ui.label(RichText::new("Tracks").strong().color(theme::TEXT_PRIMARY));
            ui.add_space(4.0);

            gain_changed |= render_track_row(
                ui,
                "Beat",
                &mut self.beat_gain_db,
                &mut self.beat_mute,
                &mut self.beat_solo,
                meters.beat_peak_l,
                meters.beat_peak_r,
                theme::ACCENT_LILAC_DIM,
            );
            ui.add_space(4.0);
            gain_changed |= render_track_row(
                ui,
                "Vocal",
                &mut self.vocal_gain_db,
                &mut self.vocal_mute,
                &mut self.vocal_solo,
                meters.vocal_peak_l,
                meters.vocal_peak_r,
                theme::ACCENT_LILAC,
            );
        });
        if gain_changed {
            self.sync_track_gains();
        }
    }

    fn render_vocal_chain(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        let mut changed = false;

        panel_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Vocal Chain")
                        .strong()
                        .size(15.0)
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Neutral").clicked() {
                        self.params = dsp::neutral();
                        self.status_line = "Preset Neutral aplicat".to_owned();
                        changed = true;
                    }
                    if ui.button("Vocal").clicked() {
                        self.params = dsp::vocal();
                        self.status_line = "Preset Vocal aplicat".to_owned();
                        changed = true;
                    }
                    let bypass_label = if self.params.bypass {
                        "A/B Bypass: ON"
                    } else {
                        "A/B Bypass: OFF"
                    };
                    let bypass_btn = egui::Button::new(bypass_label).fill(if self.params.bypass {
                        theme::METER_WARN.gamma_multiply(0.3)
                    } else {
                        theme::BG_WIDGET
                    });
                    if ui.add(bypass_btn).clicked() {
                        self.params.bypass = !self.params.bypass;
                        changed = true;
                    }
                });
            });

            ui.add_space(6.0);
            changed |= render_eq_curve(ui, &mut self.params, &mut self.selected_eq_band);
            ui.add_space(8.0);

            ui.columns(3, |cols| {
                // Column 1: Gate + HPF + Selected EQ Band
                cols[0].group(|ui| {
                    ui.label(RichText::new("Gate & HPF").strong());
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.hpf_hz, 20.0..=250.0)
                                .logarithmic(true)
                                .text("HPF (Hz)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.gate_thresh_db, -80.0..=-10.0)
                                .text("Gate (dB)"),
                        )
                        .changed();

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("EQ Band").strong());
                        for idx in 0..self.params.eq_bands.len() {
                            if ui
                                .selectable_label(self.selected_eq_band == idx, format!("{}", idx + 1))
                                .clicked()
                            {
                                self.selected_eq_band = idx;
                            }
                        }
                    });
                    let band = &mut self.params.eq_bands[self.selected_eq_band];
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
                        .add(egui::Slider::new(&mut band.q, 0.3..=12.0).text("Q"))
                        .changed();
                });

                // Column 2: De-Esser + Compressor
                cols[1].group(|ui| {
                    ui.label(RichText::new("De-Esser").strong());
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.deess_freq_hz, 4_000.0..=10_000.0)
                                .text("Freq (Hz)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.deess_thresh_db, -40.0..=0.0)
                                .text("Thresh (dB)"),
                        )
                        .changed();

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Compressor").strong());
                        ui.label(
                            RichText::new(format!("GR: {:.1} dB", meters.comp_gr_db))
                                .monospace()
                                .color(theme::METER_WARN),
                        );
                    });
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.comp_thresh_db, -48.0..=0.0)
                                .text("Thresh (dB)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.comp_ratio, 1.0..=12.0)
                                .text("Ratio"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.comp_attack_ms, 1.0..=100.0)
                                .text("Attack (ms)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.comp_release_ms, 20.0..=500.0)
                                .text("Release (ms)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.comp_makeup_db, -6.0..=18.0)
                                .text("Makeup (dB)"),
                        )
                        .changed();
                });

                // Column 3: Saturation + Limiter
                cols[2].group(|ui| {
                    ui.label(RichText::new("Saturation").strong());
                    changed |= ui
                        .add(egui::Slider::new(&mut self.params.sat_drive, 0.0..=1.0).text("Drive"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut self.params.sat_mix, 0.0..=1.0).text("Mix"))
                        .changed();

                    ui.separator();
                    ui.label(RichText::new("Limiter").strong());
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.params.limiter_ceiling_db, -6.0..=-0.1)
                                .text("Ceiling (dB)"),
                        )
                        .changed();
                });
            });
        });

        if changed {
            self.push_vocal_params();
        }
    }

    fn render_ai_panel(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("AI Engineer")
                .strong()
                .size(16.0)
                .color(theme::ACCENT_LILAC),
        );
        ui.label(
            RichText::new("Analizează vocea și propune parametri DSP editabili.")
                .small()
                .color(theme::TEXT_SECONDARY),
        );
        ui.add_space(8.0);

        ui.label("Provider");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.provider, Provider::Ollama, "Ollama (local)");
            ui.selectable_value(
                &mut self.provider,
                Provider::OpenAiCompatible,
                "OpenAI-compatible",
            );
        });

        ui.add_space(6.0);
        ui.label("Model");
        ui.text_edit_singleline(&mut self.model);

        ui.add_space(4.0);
        ui.label("Base URL (opțional)");
        ui.add(
            egui::TextEdit::singleline(&mut self.base_url)
                .hint_text("http://localhost:11434/v1"),
        );

        ui.add_space(8.0);
        ui.label("Stil / Prompt");
        ui.horizontal_wrapped(|ui| {
            for preset in ["trap agresiv", "pop curat", "podcast"] {
                if ui.small_button(preset).clicked() {
                    self.ai_prompt = preset.to_owned();
                }
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.ai_prompt)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );

        ui.add_space(8.0);
        let btn_text = if self.ai_busy {
            "Analyzing..."
        } else {
            "Analyze & Mix"
        };
        let analyze_btn = egui::Button::new(RichText::new(btn_text).strong().color(theme::BG_CANVAS))
            .fill(theme::ACCENT_LILAC)
            .min_size(Vec2::new(ui.available_width(), 34.0));
        if ui.add_enabled(!self.ai_busy, analyze_btn).clicked() {
            self.trigger_ai_mix();
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Explicație").strong());
        panel_frame().show(ui, |ui| {
            ui.label(
                RichText::new(&self.ai_explanation)
                    .color(theme::TEXT_SECONDARY),
            );
        });

        ui.add_space(8.0);
        ui.label(
            RichText::new("API key se citește doar din OXIDE_AI_API_KEY.")
                .small()
                .color(theme::TEXT_SECONDARY),
        );
    }
}

impl eframe::App for OxideApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_ai_result();
        let meters = self.engine.meters();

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
                ui.label(
                    RichText::new(&self.status_line)
                        .small()
                        .color(theme::TEXT_SECONDARY),
                );
            });

        egui::SidePanel::right("ai_engineer_panel")
            .default_width(300.0)
            .min_width(260.0)
            .frame(
                Frame::new()
                    .fill(theme::BG_PANEL)
                    .inner_margin(egui::Margin::same(12))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.render_ai_panel(ui);
                });
            });

        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.1);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG_CANVAS).inner_margin(egui::Margin::same(12)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    panel_frame().show(ui, |ui| {
                        self.visualizer.ui(ui, meters, self.bpm, dt);
                    });
                    ui.add_space(10.0);
                    self.render_tracks(ui, meters);
                    ui.add_space(10.0);
                    self.render_vocal_chain(ui, meters);
                });
            });

        if meters.is_playing || self.ai_busy || self.visualizer.is_active() {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}

fn panel_frame() -> Frame {
    Frame::new()
        .fill(theme::BG_PANEL)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM))
}

#[allow(clippy::too_many_arguments)]
fn render_track_row(
    ui: &mut Ui,
    name: &str,
    gain_db: &mut f32,
    mute: &mut bool,
    solo: &mut bool,
    peak_l: f32,
    peak_r: f32,
    wave_color: Color32,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(170.0, 44.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new(name).strong().color(theme::TEXT_PRIMARY));
                if ui.toggle_value(mute, "M").changed() {
                    changed = true;
                }
                if ui.toggle_value(solo, "S").changed() {
                    changed = true;
                }
                changed |= ui
                    .add(
                        egui::DragValue::new(gain_db)
                            .range(-48.0..=12.0)
                            .speed(0.2)
                            .suffix(" dB"),
                    )
                    .changed();
            },
        );

        let wave_width = (ui.available_width() - 120.0).max(120.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(wave_width, 40.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, theme::BG_CANVAS);
        painter.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
            egui::StrokeKind::Inside,
        );
        let mid_y = rect.center().y;
        let bars = 48;
        for i in 0..bars {
            let t = i as f32 / bars as f32;
            let amp = ((t * 17.0).sin().abs() * 0.65 + (t * 7.0).cos().abs() * 0.25)
                * rect.height()
                * 0.42;
            let x = rect.left() + t * rect.width();
            painter.line_segment(
                [Pos2::new(x, mid_y - amp), Pos2::new(x, mid_y + amp)],
                Stroke::new(2.0_f32, wave_color.gamma_multiply(0.75)),
            );
        }

        render_stereo_meter(ui, peak_l, peak_r);
    });
    changed
}

fn render_stereo_meter(ui: &mut Ui, peak_l: f32, peak_r: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(104.0, 40.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, theme::BG_CANVAS);

    for (idx, level) in [peak_l, peak_r].into_iter().enumerate() {
        let clamped = level.clamp(0.0, 1.0);
        let y = rect.top() + 6.0 + idx as f32 * 16.0;
        let bar_bg = Rect::from_min_size(Pos2::new(rect.left() + 6.0, y), Vec2::new(92.0, 10.0));
        painter.rect_filled(bar_bg, 2.0, theme::BG_WIDGET);

        let fill_w = bar_bg.width() * clamped;
        let color = if clamped > 0.9 {
            theme::METER_HOT
        } else if clamped > 0.7 {
            theme::METER_WARN
        } else {
            theme::METER_SAFE
        };
        let bar_fg = Rect::from_min_size(bar_bg.min, Vec2::new(fill_w, 10.0));
        painter.rect_filled(bar_fg, 2.0, color);
    }
}

fn render_eq_curve(
    ui: &mut Ui,
    params: &mut VocalChainParams,
    selected_band: &mut usize,
) -> bool {
    let mut changed = false;
    let width = ui.available_width().max(320.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 160.0), Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 6.0, theme::BG_CANVAS);
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );

    // 0 dB center line
    let mid_y = rect.center().y;
    painter.line_segment(
        [Pos2::new(rect.left(), mid_y), Pos2::new(rect.right(), mid_y)],
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
    );

    // HPF vertical guide
    let hpf_x = freq_to_x(params.hpf_hz, rect);
    painter.line_segment(
        [Pos2::new(hpf_x, rect.top()), Pos2::new(hpf_x, rect.bottom())],
        Stroke::new(1.0_f32, theme::METER_WARN.gamma_multiply(0.6)),
    );

    // Composite EQ curve preview
    let steps = 96;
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
    painter.add(Shape::line(points, Stroke::new(2.0_f32, theme::ACCENT_LILAC)));

    // Interactive band handles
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
            if is_selected { 7.0 } else { 5.5 },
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

fn db_to_lin(db: f32) -> f32 {
    if db <= -90.0 {
        0.0
    } else {
        10.0_f32.powf(db / 20.0)
    }
}
