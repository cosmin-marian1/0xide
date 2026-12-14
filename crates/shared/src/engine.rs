use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::VocalChainParams;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackId(pub u32);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EngineCommand {
    Play,
    Stop,
    StartRecord,
    StopRecord,
    LoadBeat(PathBuf),
    UpdateVocalParams(VocalChainParams),
    SetBeatGainDb(f32),
    SetVocalGainDb(f32),
    ExportWav(PathBuf),
    AddTrack(TrackId),
    LoadClip(TrackId, PathBuf),
    SetTrackEnabled(TrackId, bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MeterSnapshot {
    pub vocal_peak_l: f32,
    pub vocal_peak_r: f32,
    pub beat_peak_l: f32,
    pub beat_peak_r: f32,
    pub comp_gr_db: f32,
    pub playhead_sec: f32,
    pub is_playing: bool,
    pub is_recording: bool,
}
