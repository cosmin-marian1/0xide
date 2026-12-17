mod app;
mod ascii_viz;
mod browser;
mod theme;

pub use app::{EngineBridge, MockEngineBridge, OxideApp};

use audio_engine::Engine;
use shared::{ClipId, EngineCommand, MeterSnapshot, TrackId, WaveformPeaks};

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

    fn split_clip(&mut self, track: TrackId, clip_id: u64, at_sec: f32) -> Result<(), String> {
        self.0
            .send_command(EngineCommand::SplitClip {
                track,
                clip: ClipId(clip_id),
                at_sec,
            })
            .map_err(|error| error.to_string())
    }

    fn move_clip(
        &mut self,
        clip_id: u64,
        target_track: TrackId,
        start_sec: f32,
    ) -> Result<(), String> {
        self.0
            .send_command(EngineCommand::MoveClip {
                clip: ClipId(clip_id),
                target_track,
                start_sec,
            })
            .map_err(|error| error.to_string())
    }

    fn track_clips(&mut self, track: TrackId) -> Option<Vec<app::UiClip>> {
        Some(
            self.0
                .track_clips(track)
                .into_iter()
                .map(|c| app::UiClip {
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

    fn save_project(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.0
            .save_project(path)
            .map_err(|error| error.to_string())
    }

    fn load_project(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.0
            .load_project(path)
            .map_err(|error| error.to_string())
    }

    fn autosave_project(
        &mut self,
        path: &std::path::Path,
    ) -> Result<std::thread::JoinHandle<Result<(), String>>, String> {
        let handle = self
            .0
            .autosave_project(path)
            .map_err(|error| error.to_string())?;
        Ok(std::thread::spawn(move || {
            handle
                .join()
                .map_err(|_| "Autosave worker panic".to_owned())?
                .map_err(|error| error.to_string())
        }))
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
