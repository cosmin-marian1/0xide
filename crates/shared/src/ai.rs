use serde::{Deserialize, Serialize};

use crate::{AudioAnalysisReport, VocalChainParams};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    Ollama,
    OpenAiCompatible,
}
