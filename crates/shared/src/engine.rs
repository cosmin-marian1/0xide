use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{plugins::PluginInstanceId, VocalChainParams};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackKind {
    Audio,
    Vocal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuxBus {
    Reverb,
    Delay,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EngineCommand {
    Play,
    Stop,
    Seek(f32),
    SetTempo(f32),
    Undo,
    Redo,
    BeginUndoGroup,
    EndUndoGroup,
    StartRecord,
    StartTrackRecord(TrackId),
    SetInputMonitoring(bool),
    StopRecord,
    LoadBeat(PathBuf),
    UpdateVocalParams(VocalChainParams),
    SetBeatGainDb(f32),
    SetVocalGainDb(f32),
    ExportWav(PathBuf),
    AddTrack {
        id: TrackId,
        name: String,
        kind: TrackKind,
    },
    SetTrackKind(TrackId, TrackKind),
    RemoveTrack(TrackId),
    LoadClip(TrackId, PathBuf),
    ClearClip(TrackId),
    SplitClip {
        track: TrackId,
        clip: ClipId,
        at_sec: f32,
    },
    MoveClip {
        clip: ClipId,
        target_track: TrackId,
        start_sec: f32,
    },
    SetClipTrim(TrackId, f32, f32),
    DeleteClipRange(TrackId, f32, f32),
    SetTrackEnabled(TrackId, bool),
    SetTrackName(TrackId, String),
    SetTrackGainDb(TrackId, f32),
    SetTrackSend(TrackId, AuxBus, f32),
    SetTrackMute(TrackId, bool),
    SetTrackSolo(TrackId, bool),
    SetTrackParams(TrackId, VocalChainParams),
    SetTrackOrder(TrackId, [u8; 5]),
    SetTrackDeviceEnabled(TrackId, [bool; 7]),
    AddPlugin {
        track: TrackId,
        id: PluginInstanceId,
        kind: u16,
        params: Vec<f32>,
    },
    RemovePlugin {
        track: TrackId,
        instance: PluginInstanceId,
    },
    ReorderPlugins {
        track: TrackId,
        order: Vec<PluginInstanceId>,
    },
    SetPluginEnabled {
        track: TrackId,
        instance: PluginInstanceId,
        enabled: bool,
    },
    SetPluginParams {
        track: TrackId,
        instance: PluginInstanceId,
        params: Vec<f32>,
    },
    ResetPlugin {
        track: TrackId,
        instance: PluginInstanceId,
    },
}

pub const MAX_TRACKS: usize = 16;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackMeter {
    pub id: TrackId,
    pub peak_l: f32,
    pub peak_r: f32,
    pub peak_hold: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MeterSnapshot {
    pub vocal_peak_l: f32,
    pub vocal_peak_r: f32,
    pub beat_peak_l: f32,
    pub beat_peak_r: f32,
    pub comp_gr_db: f32,
    pub playhead_sec: f32,
    pub is_playing: bool,
    pub is_recording: bool,
    #[serde(default)]
    pub tracks: [TrackMeter; MAX_TRACKS],
    #[serde(default)]
    pub track_count: u8,
    #[serde(default)]
    pub recording_truncated: bool,
    #[serde(default)]
    pub recording_error: bool,
}

pub const MAX_WAVEFORM_PEAKS: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveformPeaks {
    pub track: TrackId,
    pub peaks: [f32; MAX_WAVEFORM_PEAKS],
    pub len: usize,
    pub frames_per_peak: u32,
    pub frame_count: u32,
    pub sample_rate: u32,
    pub done: bool,
}
