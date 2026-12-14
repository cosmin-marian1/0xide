mod app;
mod ascii_viz;
mod browser;
mod theme;

pub use app::{EngineBridge, MockEngineBridge, OxideApp};

use audio_engine::Engine;
use shared::{EngineCommand, MeterSnapshot, TrackId, WaveformPeaks};

struct AudioEngineBridge(Engine);

impl EngineBridge for AudioEngineBridge {
    fn send(&mut self, command: EngineCommand) -> Result<(), String> {
        self.0
            .send_command(command)
            .map_err(|error| error.to_string())
    }

    fn meters(&mut self) -> MeterSnapshot {
        self.0.meter_snapshot()
    }

    fn live_waveform(&mut self) -> Option<WaveformPeaks> {
        self.0.live_waveform()
    }

    fn analysis_input(&mut self, track: TrackId) -> Result<(u32, Vec<f32>), String> {
        self.0
            .analysis_input(track)
            .map_err(|error| error.to_string())
    }

    fn live_spectrum(&mut self) -> [f32; audio_engine::SPECTRUM_BINS] {
        self.0.live_spectrum()
    }

    fn clip_waveform(&mut self, track: TrackId) -> Option<(f32, Vec<f32>)> {
        self.0.clip_waveform(track)
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("0xide — Vocal Studio")
            .with_inner_size([1400.0, 860.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "0xide",
        options,
        Box::new(|cc| {
            theme::apply_theme(&cc.egui_ctx);
            Ok(Box::new(OxideApp::new(Box::new(AudioEngineBridge(
                Engine::new(),
            )))))
        }),
    )
}
