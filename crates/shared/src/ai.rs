use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{AudioAnalysisReport, AuxBus, TrackId, TrackKind, VocalChainParams};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct AiEngineerRequest {
    pub provider: Provider,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model: String,
    pub user_prompt: String,
    pub current_params: VocalChainParams,
    pub analysis: AudioAnalysisReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiEngineerResponse {
    pub suggested_params: VocalChainParams,
    pub explanation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackAnalysisEntry {
    pub track_id: TrackId,
    pub name: String,
    pub kind: TrackKind,
    pub gain_db: f32,
    pub reverb_send: f32,
    pub delay_send: f32,
    pub params: VocalChainParams,
    pub order: [u8; 5],
    pub device_enabled: [bool; 7],
    pub analysis: AudioAnalysisReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", content = "value")]
pub enum MixActionOp {
    SetChainParams(VocalChainParams),
    SetGainDb(f32),
    SetSend { bus: AuxBus, amount: f32 },
    SetOrder([u8; 5]),
    SetDeviceEnabled([bool; 7]),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixAction {
    pub track: TrackId,
    #[serde(flatten)]
    pub op: MixActionOp,
    pub reason: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct AiMixRequest {
    pub provider: Provider,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model: String,
    pub user_prompt: String,
    pub tracks: Vec<TrackAnalysisEntry>,
    pub mix_analysis: AudioAnalysisReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiMixResponse {
    pub actions: Vec<MixAction>,
    #[serde(default)]
    pub rejected: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    Ollama,
    OpenAiCompatible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiChatMessage {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectClipContext {
    pub id: crate::ClipId,
    pub name: String,
    pub start_sec: f32,
    pub dur_sec: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectTrackContext {
    pub id: TrackId,
    pub name: String,
    pub kind: TrackKind,
    pub enabled: bool,
    pub mute: bool,
    pub solo: bool,
    pub gain_db: f32,
    pub reverb_send: f32,
    pub delay_send: f32,
    pub params: VocalChainParams,
    pub order: [u8; 5],
    pub device_enabled: [bool; 7],
    #[serde(default)]
    pub plugins: Vec<crate::plugins::PluginInstanceSettings>,
    pub clips: Vec<ProjectClipContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis: Option<AudioAnalysisReport>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectContext {
    pub bpm: f32,
    pub tracks: Vec<ProjectTrackContext>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqBandPatch {
    pub freq_hz: Option<f32>,
    pub gain_db: Option<f32>,
    pub q: Option<f32>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChainParamsPatch {
    pub bypass: Option<bool>,
    pub hpf_hz: Option<f32>,
    pub gate_thresh_db: Option<f32>,
    pub eq_bands: Option<Vec<EqBandPatch>>,
    pub deess_freq_hz: Option<f32>,
    pub deess_thresh_db: Option<f32>,
    pub comp_thresh_db: Option<f32>,
    pub comp_ratio: Option<f32>,
    pub comp_attack_ms: Option<f32>,
    pub comp_release_ms: Option<f32>,
    pub comp_makeup_db: Option<f32>,
    pub sat_drive: Option<f32>,
    pub sat_mix: Option<f32>,
    pub limiter_ceiling_db: Option<f32>,
}

/// Plugin parameter payload accepted from the AI model. Models sometimes return
/// a full numeric array in catalog order and sometimes a named object keyed by
/// descriptor parameter keys; both are accepted and normalized to `List` during
/// validation before the action reaches the UI/engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PluginParamsInput {
    List(Vec<f32>),
    Map(BTreeMap<String, f32>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ChatAction {
    SetBpm {
        bpm: f32,
    },
    AddTrack {
        name: String,
        kind: TrackKind,
    },
    RemoveTrack {
        track: TrackId,
    },
    SetTrackName {
        track: TrackId,
        name: String,
    },
    SetTrackKind {
        track: TrackId,
        kind: TrackKind,
    },
    SetTrackEnabled {
        track: TrackId,
        enabled: bool,
    },
    SetTrackMute {
        track: TrackId,
        mute: bool,
    },
    SetTrackSolo {
        track: TrackId,
        solo: bool,
    },
    SetTrackGainDb {
        track: TrackId,
        gain_db: f32,
    },
    SetTrackSend {
        track: TrackId,
        bus: AuxBus,
        amount: f32,
    },
    SetChainParams {
        track: TrackId,
        params: ChainParamsPatch,
    },
    SetEqBand {
        track: TrackId,
        band: usize,
        #[serde(default)]
        freq_hz: Option<f32>,
        #[serde(default)]
        gain_db: Option<f32>,
        #[serde(default)]
        q: Option<f32>,
        #[serde(default)]
        enabled: Option<bool>,
    },
    SetOrder {
        track: TrackId,
        order: Vec<u8>,
    },
    SetDeviceEnabled {
        track: TrackId,
        device_enabled: Vec<bool>,
    },
    LoadClip {
        track: TrackId,
        path: String,
    },
    ClearClip {
        track: TrackId,
    },
    SplitClip {
        track: TrackId,
        clip: crate::ClipId,
        at_sec: f32,
    },
    MoveClip {
        clip: crate::ClipId,
        target_track: TrackId,
        start_sec: f32,
    },
    TrimClip {
        track: TrackId,
        start_sec: f32,
        end_sec: f32,
    },
    DeleteClipRange {
        track: TrackId,
        start_sec: f32,
        end_sec: f32,
    },
    AddPlugin {
        track: TrackId,
        kind: u16,
        #[serde(default)]
        params: Option<PluginParamsInput>,
    },
    RemovePlugin {
        track: TrackId,
        instance: crate::plugins::PluginInstanceId,
    },
    ReorderPlugins {
        track: TrackId,
        order: Vec<crate::plugins::PluginInstanceId>,
    },
    SetPluginEnabled {
        track: TrackId,
        instance: crate::plugins::PluginInstanceId,
        enabled: bool,
    },
    SetPluginParams {
        track: TrackId,
        instance: crate::plugins::PluginInstanceId,
        params: PluginParamsInput,
    },
    ResetPlugin {
        track: TrackId,
        instance: crate::plugins::PluginInstanceId,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiChatRequest {
    pub provider: Provider,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model: String,
    pub messages: Vec<AiChatMessage>,
    pub project: ProjectContext,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiChatResponse {
    pub reply: String,
    #[serde(default)]
    pub actions: Vec<ChatAction>,
    #[serde(default)]
    pub rejected: Vec<String>,
}
