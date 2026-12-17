use std::sync::mpsc;
use std::thread;

use ai_mixer::{AiConfig, AiMixer};
use egui::{Align, Layout, RichText, Ui, Vec2};
use shared::{AiEngineerRequest, AiEngineerResponse, Provider};

use crate::theme;

use super::state::{panel_frame, OxideApp};

impl OxideApp {
    pub(super) fn trigger_ai_mix(&mut self) {
        if self.ai_busy {
            return;
        }
        let sel_idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        let sel_tid = self.track_id_at(sel_idx);
        let (sample_rate, samples) = match self.engine.analysis_input(sel_tid) {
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
        let current_params = self.current_params();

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
            let _ = tx.send((sel_idx, result));
        });
    }

    pub(super) fn poll_ai_result(&mut self) {
        let Some(rx) = &self.ai_rx else {
            return;
        };
        if let Ok((target_idx, result)) = rx.try_recv() {
            self.ai_busy = false;
            self.ai_rx = None;
            match result {
                Ok(resp) => {
                    if let Some(track) = self.tracks.get_mut(target_idx) {
                        track.params = resp.suggested_params;
                        self.push_track_params(target_idx);
                        self.ai_explanation = resp.explanation;
                        self.status_line = "Parametrii AI au fost aplicați".to_owned();
                    } else {
                        self.status_line = "Pista țintă pentru AI nu mai există.".to_owned();
                    }
                }
                Err(err) => {
                    self.ai_explanation = format!("Eroare AI: {err}");
                    self.status_line = format!("Eroare AI: {err}");
                }
            }
        }
    }


    pub(super) fn render_ai_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("AI Engineer")
                    .strong()
                    .size(15.0)
                    .color(theme::ACCENT_LILAC),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(egui_phosphor::regular::X).clicked() {
                    self.ai_drawer_open = false;
                }
            });
        });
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
        let analyze_btn =
            egui::Button::new(RichText::new(btn_text).strong().color(theme::BG_CANVAS))
                .fill(theme::ACCENT_LILAC)
                .min_size(Vec2::new(ui.available_width(), 34.0));
        if ui.add_enabled(!self.ai_busy, analyze_btn).clicked() {
            self.trigger_ai_mix();
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Explicație").strong());
        panel_frame().show(ui, |ui| {
            ui.label(RichText::new(&self.ai_explanation).color(theme::TEXT_SECONDARY));
        });
    }
}
