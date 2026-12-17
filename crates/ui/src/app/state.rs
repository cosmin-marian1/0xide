use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use ai_mixer::{AiError, AiMixer};
use audio_engine::SPECTRUM_BINS;
use egui::{CornerRadius, Frame, Stroke};
use shared::{
    AiEngineerResponse, AuxBus, EngineCommand, MeterSnapshot, Provider, TrackId, TrackKind,
    VocalChainParams, WaveformPeaks, MAX_TRACKS,
};

use crate::browser::FileBrowser;
use crate::theme;

#[derive(Debug, Clone)]
pub struct UiClip {
    pub id: u64,
    pub start_sec: f32,
    pub dur_sec: f32,
    pub peaks: Vec<f32>,
    pub name: String,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct DraggingClip {
    pub(super) clip_id: u64,
    pub(super) source_track_idx: usize,
    pub(super) grab_offset_sec: f32,
    pub(super) current_track_idx: usize,
    pub(super) current_start_sec: f32,
}

pub trait EngineBridge {
    fn send(&mut self, cmd: EngineCommand) -> Result<(), String>;
    fn meters(&mut self) -> MeterSnapshot;
    fn live_waveform(&mut self) -> Option<WaveformPeaks> {
        None
    }
    fn analysis_input(&mut self, track: TrackId) -> Result<(u32, Vec<f32>), String>;
    fn live_spectrum(&mut self) -> [f32; SPECTRUM_BINS] {
        [0.0; SPECTRUM_BINS]
    }
    fn clip_waveform(&mut self, _track: TrackId) -> Option<(f32, Vec<f32>)> {
        None
    }
    fn split_clip(&mut self, _track: TrackId, _clip_id: u64, _at_sec: f32) -> Result<(), String> {
        Ok(())
    }
    fn move_clip(
        &mut self,
        _clip_id: u64,
        _target_track: TrackId,
        _start_sec: f32,
    ) -> Result<(), String> {
        Ok(())
    }
    fn track_clips(&mut self, _track: TrackId) -> Option<Vec<UiClip>> {
        None
    }
    fn project_snapshot(&mut self) -> Option<audio_engine::ProjectSnapshot> {
        None
    }
    fn save_project(&mut self, _path: &std::path::Path) -> Result<(), String> {
        Err("Save project indisponibil".to_owned())
    }
    fn load_project(&mut self, _path: &std::path::Path) -> Result<(), String> {
        Err("Load project indisponibil".to_owned())
    }
    fn autosave_project(
        &mut self,
        _path: &std::path::Path,
    ) -> Result<std::thread::JoinHandle<Result<(), String>>, String> {
        Err("Autosave indisponibil".to_owned())
    }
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
            EngineCommand::StartRecord | EngineCommand::StartTrackRecord(_) => {
                self.is_playing = true;
                self.is_recording = true;
            }
            EngineCommand::StopRecord => self.is_recording = false,
            EngineCommand::SetBeatGainDb(db) => self.beat_gain_db = db,
            EngineCommand::SetVocalGainDb(db) => self.vocal_gain_db = db,
            EngineCommand::LoadBeat(_)
            | EngineCommand::UpdateVocalParams(_)
            | EngineCommand::ExportWav(_)
            | EngineCommand::AddTrack { .. }
            | EngineCommand::RemoveTrack(_)
            | EngineCommand::LoadClip(_, _)
            | EngineCommand::SetTrackEnabled(_, _)
            | EngineCommand::SetTrackGainDb(_, _)
            | EngineCommand::SetTrackMute(_, _)
            | EngineCommand::SetTrackSolo(_, _)
            | EngineCommand::SetTrackParams(_, _)
            | EngineCommand::SetTrackOrder(_, _)
            | EngineCommand::SetTrackDeviceEnabled(_, _)
            | EngineCommand::SetTrackKind(_, _)
            | EngineCommand::SetInputMonitoring(_)
            | EngineCommand::SetTrackSend(_, _, _)
            | EngineCommand::Seek(_)
            | EngineCommand::ClearClip(_)
            | EngineCommand::SetClipTrim(_, _, _)
            | EngineCommand::DeleteClipRange(_, _, _)
            | EngineCommand::SplitClip { .. }
            | EngineCommand::MoveClip { .. }
            | EngineCommand::SetTempo(_)
            | EngineCommand::Undo
            | EngineCommand::Redo => {}
        }
        Ok(())
    }

    fn meters(&mut self) -> MeterSnapshot {
        if self.is_playing {
            self.playhead_sec += 1.0 / 30.0;
        }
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
            ..MeterSnapshot::default()
        }
    }

    fn analysis_input(&mut self, _track: TrackId) -> Result<(u32, Vec<f32>), String> {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SnapMode {
    Off,
    Bar,
    Beat,
    Eighth,
    Sixteenth,
}

impl SnapMode {
    pub(super) const ALL: [Self; 5] = [
        Self::Off,
        Self::Bar,
        Self::Beat,
        Self::Eighth,
        Self::Sixteenth,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Bar => "Bar",
            Self::Beat => "Beat",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
        }
    }

    pub(super) fn step_sec(self, bpm: f32) -> Option<f32> {
        let beat_sec = 60.0 / bpm.clamp(40.0, 240.0);
        match self {
            Self::Off => None,
            Self::Bar => Some(beat_sec * 4.0),
            Self::Beat => Some(beat_sec),
            Self::Eighth => Some(beat_sec * 0.5),
            Self::Sixteenth => Some(beat_sec * 0.25),
        }
    }

    pub(super) fn snap_sec(self, sec: f32, bpm: f32) -> f32 {
        let clamped = sec.max(0.0);
        match self.step_sec(bpm) {
            Some(step) if step > 0.0 => (clamped / step).round() * step,
            _ => clamped,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BottomMode {
    Chain,
    Mixer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChainDevice {
    Hpf,
    Gate,
    Eq,
    DeEsser,
    Comp,
    Sat,
    Limiter,
}

impl ChainDevice {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Hpf => "HPF",
            Self::Gate => "Gate",
            Self::Eq => "EQ 6-Band",
            Self::DeEsser => "De-Esser",
            Self::Comp => "Compressor",
            Self::Sat => "Saturation",
            Self::Limiter => "Limiter",
        }
    }

    pub(super) fn is_reorderable(self) -> bool {
        !matches!(self, Self::Sat | Self::Limiter)
    }

    pub(super) fn mask_index(self) -> usize {
        match self {
            Self::Hpf => 0,
            Self::Gate => 1,
            Self::Eq => 2,
            Self::DeEsser => 3,
            Self::Comp => 4,
            Self::Sat => 5,
            Self::Limiter => 6,
        }
    }

    pub(super) fn from_mask_index(idx: u8) -> Option<Self> {
        match idx {
            0 => Some(Self::Hpf),
            1 => Some(Self::Gate),
            2 => Some(Self::Eq),
            3 => Some(Self::DeEsser),
            4 => Some(Self::Comp),
            5 => Some(Self::Sat),
            6 => Some(Self::Limiter),
            _ => None,
        }
    }
}

pub(super) fn track_kind_label(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Audio => "AUD",
        TrackKind::Vocal => "VOC",
    }
}

#[derive(Debug, Clone)]
pub(super) struct TrackView {
    pub(super) id: usize,
    pub(super) engine_id: TrackId,
    pub(super) name: String,
    pub(super) kind: TrackKind,
    pub(super) enabled: bool,
    pub(super) gain_db: f32,
    pub(super) muted: bool,
    pub(super) solo: bool,
    pub(super) reverb_send: f32,
    pub(super) delay_send: f32,
    pub(super) clip_path: Option<PathBuf>,
    pub(super) clip_dur_sec: f32,
    pub(super) waveform: Vec<f32>,
    pub(super) clips: Vec<UiClip>,
    pub(super) params: VocalChainParams,
    pub(super) chain_order: [ChainDevice; 5],
    pub(super) active_plugins: Vec<ChainDevice>,
}

impl TrackView {
    pub(super) fn new(id: usize, name: impl Into<String>) -> Self {
        let kind = if id == 2 {
            TrackKind::Vocal
        } else {
            TrackKind::Audio
        };
        Self {
            id,
            engine_id: TrackId(id.saturating_sub(1) as u32),
            name: name.into(),
            kind,
            enabled: true,
            gain_db: 0.0,
            muted: false,
            solo: false,
            reverb_send: 0.0,
            delay_send: 0.0,
            clip_path: None,
            clip_dur_sec: 0.0,
            waveform: Vec::new(),
            clips: Vec::new(),
            params: if id == 2 { dsp::vocal() } else { dsp::neutral() },
            chain_order: [
                ChainDevice::Hpf,
                ChainDevice::Gate,
                ChainDevice::Eq,
                ChainDevice::DeEsser,
                ChainDevice::Comp,
            ],
            active_plugins: vec![
                ChainDevice::Hpf,
                ChainDevice::Gate,
                ChainDevice::Eq,
                ChainDevice::DeEsser,
                ChainDevice::Comp,
                ChainDevice::Sat,
                ChainDevice::Limiter,
            ],
        }
    }
}

pub struct OxideApp {
    pub(super) engine: Box<dyn EngineBridge>,
    pub(super) bpm: f32,
    pub(super) input_monitoring: bool,
    pub(super) export_path: String,
    pub(super) project_path: String,
    pub(super) autosave_path: PathBuf,
    pub(super) project_dirty: bool,
    pub(super) last_autosave: Instant,
    pub(super) autosave_worker: Option<std::thread::JoinHandle<Result<(), String>>>,
    pub(super) recovery_available: bool,
    pub(super) tracks: Vec<TrackView>,
    pub(super) selected_track: usize,
    pub(super) timeline_zoom: f32,
    pub(super) timeline_scroll_x: f32,
    pub(super) follow_playhead: bool,
    pub(super) snap_mode: SnapMode,
    pub(super) sidebar_open: bool,
    pub(super) shortcuts_help_open: bool,
    pub(super) ai_drawer_open: bool,
    pub(super) rack_open: bool,
    pub(super) bottom_mode: BottomMode,
    pub(super) selected_device: (TrackId, ChainDevice),
    pub(super) open_plugin_windows: Vec<(TrackId, ChainDevice)>,
    pub(super) browser: FileBrowser,
    pub(super) selected_eq_band: usize,
    pub(super) provider: Provider,
    pub(super) model: String,
    pub(super) base_url: String,
    pub(super) ai_prompt: String,
    pub(super) ai_explanation: String,
    pub(super) ai_busy: bool,
    pub(super) ai_rx: Option<Receiver<(usize, Result<AiEngineerResponse, AiError>)>>,
    pub(super) status_line: String,
    pub(super) smoothed_meters: MeterSnapshot,
    pub(super) tap_times: Vec<Instant>,
    pub(super) renaming_track: Option<usize>,
    pub(super) rename_buf: String,
    pub(super) spectrum_history: VecDeque<[f32; SPECTRUM_BINS]>,
    pub(super) clip_selection: Option<(usize, f32, f32)>,
    pub(super) drag_anchor: Option<(usize, f32)>,
    pub(super) next_local_clip_id: u64,
    pub(super) dragging_clip: Option<DraggingClip>,
}

impl OxideApp {
    pub fn new(engine: Box<dyn EngineBridge>) -> Self {
        let autosave_path = PathBuf::from("0xide-autosave.0x");
        let recovery_available = autosave_path.exists();
        let mut app = Self {
            engine,
            bpm: 128.0,
            input_monitoring: false,
            export_path: "export_mix.wav".to_owned(),
            project_path: "project.0x".to_owned(),
            autosave_path,
            project_dirty: false,
            last_autosave: Instant::now(),
            autosave_worker: None,
            recovery_available,
            tracks: vec![
                TrackView::new(1, "Track 1 (Beat)"),
                TrackView::new(2, "Track 2 (Vocal)"),
            ],
            selected_track: 1,
            timeline_zoom: 1.0,
            timeline_scroll_x: 0.0,
            follow_playhead: true,
            snap_mode: SnapMode::Beat,
            sidebar_open: false,
            shortcuts_help_open: false,
            ai_drawer_open: false,
            rack_open: true,
            bottom_mode: BottomMode::Chain,
            selected_device: (TrackId(1), ChainDevice::Eq),
            open_plugin_windows: Vec::new(),
            browser: FileBrowser::default(),
            selected_eq_band: 0,
            provider: Provider::Ollama,
            model: "llama3.2".to_owned(),
            base_url: String::new(),
            ai_prompt: "pop curat, voce clară în față".to_owned(),
            ai_explanation: "Apasă Analyze & Mix pentru o propunere de lanț vocal.".to_owned(),
            ai_busy: false,
            ai_rx: None,
            status_line: "Pregătit — Space: Play/Stop · R: Rec · M/S/B: Mute/Solo/Bypass".to_owned(),
            smoothed_meters: MeterSnapshot::default(),
            tap_times: Vec::new(),
            renaming_track: None,
            rename_buf: String::new(),
            spectrum_history: VecDeque::with_capacity(40),
            clip_selection: None,
            drag_anchor: None,
            next_local_clip_id: 1,
            dragging_clip: None,
        };
        app.push_vocal_params();
        app.sync_from_project_snapshot();
        app
    }

    pub(super) fn sync_from_project_snapshot(&mut self) {
        let Some(snapshot) = self.engine.project_snapshot() else {
            return;
        };
        if snapshot.bpm.is_finite() {
            self.bpm = snapshot.bpm.clamp(40.0, 240.0);
        }

        let mut existing = std::mem::take(&mut self.tracks);
        let mut synced = Vec::with_capacity(snapshot.tracks.len());

        for snap_track in &snapshot.tracks {
            let mut track = if let Some(pos) =
                existing.iter().position(|t| t.engine_id == snap_track.id)
            {
                existing.remove(pos)
            } else {
                let mut created =
                    TrackView::new(snap_track.id.0 as usize + 1, snap_track.name.clone());
                created.engine_id = snap_track.id;
                created
            };

            track.engine_id = snap_track.id;
            track.id = snap_track.id.0 as usize + 1;
            track.name = snap_track.name.clone();
            track.kind = snap_track.kind;
            track.params = snap_track.params;
            track.gain_db = if snap_track.gain > 0.0001 {
                (20.0 * snap_track.gain.log10()).clamp(-36.0, 12.0)
            } else {
                -36.0
            };
            track.reverb_send = snap_track.reverb_send;
            track.delay_send = snap_track.delay_send;
            track.enabled = snap_track.enabled;
            track.muted = snap_track.mute;
            track.solo = snap_track.solo;

            let mut chain_order = track.chain_order;
            for (slot, &dev_id) in snap_track.order.iter().enumerate() {
                if let Some(dev) = ChainDevice::from_mask_index(dev_id) {
                    chain_order[slot] = dev;
                }
            }
            track.chain_order = chain_order;

            let mut active_plugins = Vec::with_capacity(7);
            for dev in chain_order {
                if snap_track.device_enabled[dev.mask_index()] {
                    active_plugins.push(dev);
                }
            }
            for dev in [ChainDevice::Sat, ChainDevice::Limiter] {
                if snap_track.device_enabled[dev.mask_index()] {
                    active_plugins.push(dev);
                }
            }
            track.active_plugins = active_plugins;

            let clips_match = track.clips.len() == snap_track.clips.len()
                && track
                    .clips
                    .iter()
                    .zip(snap_track.clips.iter())
                    .all(|(ui_c, eng_c)| {
                        ui_c.id == eng_c.id.0
                            && ui_c.name == eng_c.name
                            && (ui_c.start_sec - eng_c.start_sec).abs() < 0.001
                            && (ui_c.dur_sec - eng_c.dur_sec).abs() < 0.001
                            && (!ui_c.peaks.is_empty() || eng_c.dur_sec <= 0.001)
                    });
            if !clips_match {
                if let Some(clips) = self.engine.track_clips(snap_track.id) {
                    track.clips = clips;
                } else {
                    track.clips = snap_track
                        .clips
                        .iter()
                        .map(|c| UiClip {
                            id: c.id.0,
                            start_sec: c.start_sec,
                            dur_sec: c.dur_sec,
                            peaks: Vec::new(),
                            name: c.name.clone(),
                        })
                        .collect();
                }
                track.clip_dur_sec = track
                    .clips
                    .iter()
                    .map(|c| c.start_sec + c.dur_sec)
                    .fold(0.0_f32, f32::max);
            }

            synced.push(track);
        }

        self.tracks = synced;
        if !self.tracks.is_empty() && self.selected_track >= self.tracks.len() {
            self.selected_track = self.tracks.len() - 1;
        }
    }

    pub(super) fn send_engine(&mut self, cmd: EngineCommand, ok_status: Option<String>) {
        let mutates = !matches!(
            cmd,
            EngineCommand::Play
                | EngineCommand::Stop
                | EngineCommand::Seek(_)
                | EngineCommand::ExportWav(_)
                | EngineCommand::SetInputMonitoring(_)
        );
        match self.engine.send(cmd) {
            Ok(()) => {
                if mutates {
                    self.project_dirty = true;
                }
                if let Some(msg) = ok_status {
                    self.status_line = msg;
                }
            }
            Err(err) => {
                self.status_line = format!("Eroare engine: {err}");
            }
        }
    }

    pub(super) fn save_project_to(&mut self, path: &std::path::Path) {
        match self.engine.save_project(path) {
            Ok(()) => {
                self.project_dirty = false;
                self.last_autosave = Instant::now();
                self.status_line = format!("Proiect salvat: {}", path.display());
            }
            Err(err) => {
                self.status_line = format!("Eroare salvare proiect: {err}");
            }
        }
    }

    pub(super) fn load_project_from(&mut self, path: &std::path::Path) {
        match self.engine.load_project(path) {
            Ok(()) => {
                self.clip_selection = None;
                self.open_plugin_windows.clear();
                self.sync_from_project_snapshot();
                self.selected_track = 0;
                self.project_dirty = false;
                self.recovery_available = false;
                self.last_autosave = Instant::now();
                self.status_line = format!("Proiect încărcat: {}", path.display());
            }
            Err(err) => {
                self.status_line = format!("Eroare încărcare proiect: {err}");
            }
        }
    }

    pub(super) fn poll_autosave(&mut self) {
        if let Some(handle) = self.autosave_worker.take() {
            if handle.is_finished() {
                match handle.join() {
                    Ok(Ok(())) => {}
                    Ok(Err(err)) => {
                        self.status_line = format!("Eroare autosave: {err}");
                    }
                    Err(_) => {
                        self.status_line = "Eroare autosave: worker întrerupt".to_owned();
                    }
                }
            } else {
                self.autosave_worker = Some(handle);
                return;
            }
        }

        if self.project_dirty && self.last_autosave.elapsed().as_secs() >= 60 {
            self.last_autosave = Instant::now();
            match self.engine.autosave_project(&self.autosave_path) {
                Ok(handle) => {
                    self.autosave_worker = Some(handle);
                }
                Err(err) => {
                    self.status_line = format!("Eroare pornire autosave: {err}");
                }
            }
        }
    }

    pub(super) fn current_params(&self) -> VocalChainParams {
        self.tracks
            .get(self.selected_track)
            .map(|t| t.params)
            .unwrap_or_else(dsp::neutral)
    }

    pub(super) fn current_params_mut(&mut self) -> &mut VocalChainParams {
        let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        &mut self.tracks[idx].params
    }

    pub(super) fn undo(&mut self) {
        self.send_engine(EngineCommand::Undo, Some("Undo".to_owned()));
        self.sync_from_project_snapshot();
    }

    pub(super) fn redo(&mut self) {
        self.send_engine(EngineCommand::Redo, Some("Redo".to_owned()));
        self.sync_from_project_snapshot();
    }

    pub(super) fn track_id_at(&self, idx: usize) -> TrackId {
        self.tracks
            .get(idx)
            .map(|t| t.engine_id)
            .unwrap_or(TrackId(idx as u32))
    }

    pub(super) fn add_audio_track(&mut self) -> Option<TrackId> {
        if self.tracks.len() >= shared::MAX_TRACKS {
            return None;
        }
        let next_engine_id = self
            .tracks
            .iter()
            .map(|t| t.engine_id.0)
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);
        let tid = TrackId(next_engine_id);
        let next_display = next_engine_id as usize + 1;
        let name = format!("Track {next_display}");
        let mut tv = TrackView::new(next_display, name.clone());
        tv.engine_id = tid;
        self.tracks.push(tv);
        self.send_engine(
            EngineCommand::AddTrack {
                id: tid,
                name,
                kind: TrackKind::Audio,
            },
            Some(format!("Track {next_display} adăugat")),
        );
        Some(tid)
    }

    pub(super) fn push_track_params(&mut self, idx: usize) {
        let Some(track) = self.tracks.get_mut(idx) else {
            return;
        };
        let tid = track.engine_id;
        let mut p = track.params;
        AiMixer::sanitize_params(&mut p);
        track.params = p;
        self.send_engine(EngineCommand::SetTrackParams(tid, p), None);
    }

    pub(super) fn push_vocal_params(&mut self) {
        let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        self.push_track_params(idx);
    }

    pub(super) fn set_track_send(&mut self, idx: usize, bus: AuxBus, level: f32) {
        let clamped = level.clamp(0.0, 1.0);
        if let Some(track) = self.tracks.get_mut(idx) {
            let tid = track.engine_id;
            match bus {
                AuxBus::Reverb => track.reverb_send = clamped,
                AuxBus::Delay => track.delay_send = clamped,
            }
            self.send_engine(EngineCommand::SetTrackSend(tid, bus, clamped), None);
        }
    }

    pub(super) fn sync_track_gains(&mut self) {
        let cmds: Vec<EngineCommand> = self
            .tracks
            .iter()
            .flat_map(|t| {
                let tid = t.engine_id;
                [
                    EngineCommand::SetTrackGainDb(tid, t.gain_db),
                    EngineCommand::SetTrackMute(tid, t.muted),
                    EngineCommand::SetTrackSolo(tid, t.solo),
                ]
            })
            .collect();
        for cmd in cmds {
            self.send_engine(cmd, None);
        }
    }

    pub(super) fn load_wav_into_track(&mut self, track_idx: usize, path: PathBuf) {
        let tid = self.track_id_at(track_idx);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        if tid == TrackId(0) {
            self.send_engine(
                EngineCommand::LoadBeat(path.clone()),
                Some(format!("Beat încărcat pe Track 1: {name}")),
            );
        } else {
            self.send_engine(
                EngineCommand::LoadClip(tid, path.clone()),
                Some(format!("Clip încărcat pe Track {}: {name}", track_idx + 1)),
            );
        }
        if let Some(clips) = self.engine.track_clips(tid) {
            if let Some(track) = self.tracks.get_mut(track_idx) {
                track.clip_path = Some(path);
                track.clip_dur_sec = clips
                    .iter()
                    .map(|c| c.start_sec + c.dur_sec)
                    .fold(0.0_f32, f32::max);
                track.waveform = clips
                    .first()
                    .map(|c| c.peaks.clone())
                    .unwrap_or_default();
                track.clips = clips;
            }
        } else {
            let (dur_sec, peaks) = sample_wav_preview(&path);
            if let Some(track) = self.tracks.get_mut(track_idx) {
                track.clip_path = Some(path);
                track.clip_dur_sec = dur_sec;
                track.waveform = peaks.clone();
                if dur_sec > 0.0 {
                    let id = self.next_local_clip_id;
                    self.next_local_clip_id += 1;
                    track.clips = vec![UiClip {
                        id,
                        start_sec: 0.0,
                        dur_sec,
                        peaks,
                        name,
                    }];
                } else {
                    track.clips.clear();
                }
            }
        }
    }

    pub(super) fn smooth_meters(&mut self, raw: MeterSnapshot) -> (MeterSnapshot, bool) {
        let mut s = raw;
        let mut active = false;
        let mut step = |prev: f32, target: f32| -> f32 {
            let next = smooth_meter_val(prev, target);
            if next > 0.002 {
                active = true;
            }
            next
        };
        s.beat_peak_l = step(self.smoothed_meters.beat_peak_l, raw.beat_peak_l);
        s.beat_peak_r = step(self.smoothed_meters.beat_peak_r, raw.beat_peak_r);
        s.vocal_peak_l = step(self.smoothed_meters.vocal_peak_l, raw.vocal_peak_l);
        s.vocal_peak_r = step(self.smoothed_meters.vocal_peak_r, raw.vocal_peak_r);
        for i in 0..MAX_TRACKS {
            s.tracks[i].peak_l = step(self.smoothed_meters.tracks[i].peak_l, raw.tracks[i].peak_l);
            s.tracks[i].peak_r = step(self.smoothed_meters.tracks[i].peak_r, raw.tracks[i].peak_r);
        }
        self.smoothed_meters = s;
        (s, active)
    }

    pub(super) fn refresh_track_waveform(&mut self, idx: usize) {
        let tid = self.track_id_at(idx);
        if let Some(clips) = self.engine.track_clips(tid) {
            if let Some(track) = self.tracks.get_mut(idx) {
                track.clip_dur_sec = clips
                    .iter()
                    .map(|c| c.start_sec + c.dur_sec)
                    .fold(0.0_f32, f32::max);
                track.clips = clips;
                if let Some(first) = track.clips.first() {
                    track.waveform = first.peaks.clone();
                } else {
                    track.waveform.clear();
                    track.clip_path = None;
                }
            }
            return;
        }
        if let Some((dur, peaks)) = self.engine.clip_waveform(tid) {
            if let Some(track) = self.tracks.get_mut(idx) {
                track.clip_dur_sec = dur;
                track.waveform = peaks.clone();
                let name = track
                    .clip_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| track.name.clone());
                let id = self.next_local_clip_id;
                self.next_local_clip_id += 1;
                track.clips = vec![UiClip {
                    id,
                    start_sec: 0.0,
                    dur_sec: dur,
                    peaks,
                    name,
                }];
            }
        } else if let Some(track) = self.tracks.get_mut(idx) {
            track.clip_dur_sec = 0.0;
            track.waveform.clear();
            track.clips.clear();
            track.clip_path = None;
        }
    }

}

pub(super) fn panel_frame() -> Frame {
    Frame::new()
        .fill(theme::BG_PANEL)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(10))
        .stroke(Stroke::new(1.0_f32, theme::GLASS_RIM))
}


pub(super) fn sample_wav_preview(path: &PathBuf) -> (f32, Vec<f32>) {
    let Ok(bytes) = std::fs::read(path) else {
        return (0.0, Vec::new());
    };
    parse_wav_preview(&bytes)
}

pub(super) fn parse_wav_preview(bytes: &[u8]) -> (f32, Vec<f32>) {
    if bytes.len() <= 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return (0.0, Vec::new());
    }
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        if id == b"fmt " && body_end >= body_start + 16 {
            audio_format = u16::from_le_bytes([bytes[body_start], bytes[body_start + 1]]);
            channels = u16::from_le_bytes([bytes[body_start + 2], bytes[body_start + 3]]).max(1);
            sample_rate = u32::from_le_bytes([
                bytes[body_start + 4],
                bytes[body_start + 5],
                bytes[body_start + 6],
                bytes[body_start + 7],
            ]);
            bits_per_sample = u16::from_le_bytes([bytes[body_start + 14], bytes[body_start + 15]]);
        } else if id == b"data" {
            data_slice = Some(&bytes[body_start..body_end]);
            break;
        }
        pos = body_end + (size & 1);
    }

    let Some(pcm) = data_slice else {
        return (0.0, Vec::new());
    };
    let bytes_per_sample = (bits_per_sample / 8) as usize;
    if sample_rate == 0 || bytes_per_sample == 0 || pcm.len() < bytes_per_sample {
        return (0.0, Vec::new());
    }
    let total_samples = pcm.len() / bytes_per_sample;
    let total_frames = total_samples / channels as usize;
    if total_frames == 0 {
        return (0.0, Vec::new());
    }
    let dur_sec = total_frames as f32 / sample_rate as f32;
    let bars = ((dur_sec * 16.0) as usize).clamp(64, 2048);
    let samples_per_bar = (total_samples / bars).max(1);
    let mut peaks = Vec::with_capacity(bars);
    for b in 0..bars {
        let s_start = b * samples_per_bar;
        if s_start >= total_samples {
            break;
        }
        let s_end = ((b + 1) * samples_per_bar).min(total_samples);
        let mut max_val = 0.0_f32;
        for s_idx in s_start..s_end {
            let o = s_idx * bytes_per_sample;
            let sample = match (audio_format, bits_per_sample) {
                (1, 16) => i16::from_le_bytes([pcm[o], pcm[o + 1]]) as f32 / 32768.0,
                (1, 24) => {
                    let v = ((pcm[o] as i32)
                        | ((pcm[o + 1] as i32) << 8)
                        | ((pcm[o + 2] as i8 as i32) << 16)) as f32;
                    v / 8_388_608.0
                }
                (1, 32) => {
                    i32::from_le_bytes([pcm[o], pcm[o + 1], pcm[o + 2], pcm[o + 3]]) as f32
                        / 2_147_483_648.0
                }
                (3, 32) => f32::from_le_bytes([pcm[o], pcm[o + 1], pcm[o + 2], pcm[o + 3]]),
                _ => 0.0,
            };
            max_val = max_val.max(sample.abs());
        }
        peaks.push(max_val.clamp(0.04, 1.0));
    }
    (dur_sec, peaks)
}


pub(super) fn podcast_preset() -> VocalChainParams {
    let mut p = dsp::vocal();
    p.hpf_hz = 85.0;
    p.gate_thresh_db = -46.0;
    p.comp_thresh_db = -20.0;
    p.comp_ratio = 3.0;
    p.comp_makeup_db = 3.5;
    p.sat_drive = 0.08;
    p.sat_mix = 0.15;
    p.limiter_ceiling_db = -1.0;
    AiMixer::sanitize_params(&mut p);
    p
}

pub(super) fn smooth_meter_val(prev: f32, target: f32) -> f32 {
    let target = target.clamp(0.0, 1.0);
    let next = if target >= prev {
        prev + (target - prev) * 0.65
    } else {
        prev * 0.84 + target * 0.16
    };
    if next < 0.001 {
        0.0
    } else {
        next
    }
}


pub(super) fn db_to_lin(db: f32) -> f32 {
    if db <= -90.0 {
        0.0
    } else {
        10.0_f32.powf(db / 20.0)
    }
}

