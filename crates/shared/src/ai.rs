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
