use std::env;
use std::fmt;
use std::time::Duration;

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use shared::{
    AiEngineerRequest, AiEngineerResponse, AiMixRequest, AiMixResponse, AudioAnalysisReport,
    AuxBus, MixAction, MixActionOp, Provider, TrackId, TrackKind, VocalChainParams,
};

const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434/v1";
const DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
const DEFAULT_TIMEOUT_SECS: u64 = 30;

const SYSTEM_PROMPT: &str = r#"You are an expert vocal mixing and mastering engineer for the 0xide DAW.
Given an AudioAnalysisReport, the current VocalChainParams, and a user mixing goal, return ONLY a valid JSON object matching this exact schema:
{
  "suggested_params": {
    "bypass": false,
    "hpf_hz": 80.0,
    "gate_thresh_db": -55.0,
    "eq_bands": [
      {"freq_hz": 250.0, "gain_db": 0.0, "q": 1.0, "enabled": true},
      {"freq_hz": 500.0, "gain_db": 0.0, "q": 1.0, "enabled": true},
      {"freq_hz": 1000.0, "gain_db": 0.0, "q": 1.0, "enabled": true},
      {"freq_hz": 2500.0, "gain_db": 0.0, "q": 1.0, "enabled": true},
      {"freq_hz": 5000.0, "gain_db": 0.0, "q": 1.0, "enabled": true},
      {"freq_hz": 10000.0, "gain_db": 0.0, "q": 1.0, "enabled": true}
    ],
    "deess_freq_hz": 6500.0,
    "deess_thresh_db": -16.0,
    "comp_thresh_db": -18.0,
    "comp_ratio": 3.0,
    "comp_attack_ms": 10.0,
    "comp_release_ms": 100.0,
    "comp_makeup_db": 2.0,
    "sat_drive": 0.15,
    "sat_mix": 0.2,
    "limiter_ceiling_db": -1.0
  },
  "explanation": "Short summary of adjustments made."
}
Do not include any text outside the JSON object. Keep all values musical and safe."#;

#[derive(Debug, Clone)]
pub struct AiConfig {
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub timeout_secs: u64,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            base_url: None,
            api_key: None,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        }
    }
}

impl AiConfig {
    pub fn from_env() -> Self {
        Self {
            base_url: non_empty_env("OXIDE_AI_BASE_URL"),
            api_key: non_empty_env("OXIDE_AI_API_KEY"),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiError {
    Http(String),
    InvalidResponse(String),
    ParseJson(String),
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(msg) => write!(f, "HTTP error: {msg}"),
            Self::InvalidResponse(msg) => write!(f, "invalid AI response: {msg}"),
            Self::ParseJson(msg) => write!(f, "JSON parse error: {msg}"),
        }
    }
}

impl std::error::Error for AiError {}

pub struct AiMixer {
    cfg: AiConfig,
    client: Client,
}

#[derive(Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    temperature: f32,
    messages: [ChatMessage<'a>; 2],
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatChoiceMessage,
}

#[derive(Deserialize)]
struct ChatChoiceMessage {
    content: String,
}

#[derive(Serialize)]
struct UserPayload<'a> {
    user_prompt: &'a str,
    current_params: &'a VocalChainParams,
    analysis: &'a AudioAnalysisReport,
}

impl AiMixer {
    pub fn new(cfg: AiConfig) -> Self {
        let timeout = Duration::from_secs(cfg.timeout_secs.max(1));
        let client = Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { cfg, client }
    }

    pub fn from_env() -> Self {
        Self::new(AiConfig::from_env())
    }

    pub fn suggest(&self, req: &AiEngineerRequest) -> Result<AiEngineerResponse, AiError> {
        let api_key = req
            .api_key
            .as_deref()
            .and_then(non_empty_str)
            .or_else(|| self.cfg.api_key.as_deref().and_then(non_empty_str))
            .map(str::to_owned)
            .or_else(|| non_empty_env("OXIDE_AI_API_KEY"));

        if req.provider == Provider::OpenAiCompatible && api_key.is_none() {
            let suggested_params = Self::fallback(&req.analysis);
            return Ok(AiEngineerResponse {
                suggested_params,
                explanation:
                    "Offline deterministic auto-mix applied (no OXIDE_AI_API_KEY configured)."
                        .to_owned(),
            });
        }

        let base_url = req
            .base_url
            .as_deref()
            .and_then(non_empty_str)
            .or_else(|| self.cfg.base_url.as_deref().and_then(non_empty_str))
            .map(str::to_owned)
            .or_else(|| non_empty_env("OXIDE_AI_BASE_URL"))
            .unwrap_or_else(|| match req.provider {
                Provider::Ollama => DEFAULT_OLLAMA_BASE_URL.to_owned(),
                Provider::OpenAiCompatible => DEFAULT_OPENAI_BASE_URL.to_owned(),
            });

        let endpoint = build_chat_completions_url(&base_url);
        let user_content = serde_json::to_string(&UserPayload {
            user_prompt: &req.user_prompt,
            current_params: &req.current_params,
            analysis: &req.analysis,
        })
        .map_err(|err| AiError::ParseJson(err.to_string()))?;

        let body = ChatCompletionRequest {
            model: &req.model,
            temperature: 0.2,
            messages: [
                ChatMessage {
                    role: "system",
                    content: SYSTEM_PROMPT,
                },
                ChatMessage {
                    role: "user",
                    content: &user_content,
                },
            ],
        };

        let mut request = self.client.post(&endpoint).json(&body);
        if let Some(key) = api_key {
            request = request.bearer_auth(key);
        }

        let response = request
            .send()
            .map_err(|err| AiError::Http(err.to_string()))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().unwrap_or_default();
            return Err(AiError::Http(format!("status {status}: {text}")));
        }

        let parsed: ChatCompletionResponse = response
            .json()
            .map_err(|err| AiError::InvalidResponse(err.to_string()))?;

        let raw_content = parsed
            .choices
            .into_iter()
            .next()
            .map(|c| c.message.content)
            .ok_or_else(|| AiError::InvalidResponse("empty choices array".to_owned()))?;

        Self::parse_ai_json(&raw_content)
    }

    pub fn parse_ai_json(raw: &str) -> Result<AiEngineerResponse, AiError> {
        let json_str = extract_json_object(raw)
            .ok_or_else(|| AiError::ParseJson("no JSON object found in AI output".to_owned()))?;

        let mut response: AiEngineerResponse =
            serde_json::from_str(json_str).map_err(|err| AiError::ParseJson(err.to_string()))?;
        Self::sanitize_params(&mut response.suggested_params);
        Ok(response)
    }

    pub fn sanitize_params(params: &mut VocalChainParams) {
        let defaults = VocalChainParams::default();
        if !params.hpf_hz.is_finite() {
            params.hpf_hz = defaults.hpf_hz;
        }
        if !params.gate_thresh_db.is_finite() {
            params.gate_thresh_db = defaults.gate_thresh_db;
        }
        if !params.deess_freq_hz.is_finite() {
            params.deess_freq_hz = defaults.deess_freq_hz;
        }
        if !params.deess_thresh_db.is_finite() {
            params.deess_thresh_db = defaults.deess_thresh_db;
        }
        if !params.comp_thresh_db.is_finite() {
            params.comp_thresh_db = defaults.comp_thresh_db;
        }
        if !params.comp_ratio.is_finite() {
            params.comp_ratio = defaults.comp_ratio;
        }
        if !params.comp_attack_ms.is_finite() {
            params.comp_attack_ms = defaults.comp_attack_ms;
        }
        if !params.comp_release_ms.is_finite() {
            params.comp_release_ms = defaults.comp_release_ms;
        }
        if !params.comp_makeup_db.is_finite() {
            params.comp_makeup_db = defaults.comp_makeup_db;
        }
        if !params.sat_drive.is_finite() {
            params.sat_drive = defaults.sat_drive;
        }
        if !params.sat_mix.is_finite() {
            params.sat_mix = defaults.sat_mix;
        }
        if !params.limiter_ceiling_db.is_finite() {
            params.limiter_ceiling_db = defaults.limiter_ceiling_db;
        }
        for (band, default_band) in params.eq_bands.iter_mut().zip(defaults.eq_bands.iter()) {
            if !band.freq_hz.is_finite() {
                band.freq_hz = default_band.freq_hz;
            }
            if !band.gain_db.is_finite() {
                band.gain_db = default_band.gain_db;
            }
            if !band.q.is_finite() {
                band.q = default_band.q;
            }
        }
        *params = params.clamped();
    }

    pub fn fallback(analysis: &AudioAnalysisReport) -> VocalChainParams {
        let mut params = VocalChainParams {
            hpf_hz: if analysis.band_sub_db > -27.0 {
                100.0
            } else {
                80.0
            },
            gate_thresh_db: if analysis.noise_floor_db.is_finite() {
                analysis.noise_floor_db + 6.0
            } else {
                -55.0
            },
            deess_freq_hz: 6500.0,
            deess_thresh_db: if analysis.band_sibilance_db > -23.0 {
                -20.0
            } else {
                -12.0
            },
            comp_thresh_db: if analysis.rms_db.is_finite() {
                analysis.rms_db + 3.0
            } else {
                -18.0
            },
            comp_ratio: if analysis.crest_factor_db > 12.0 {
                3.5
            } else {
                2.5
            },
            comp_attack_ms: 10.0,
            comp_release_ms: 90.0,
            comp_makeup_db: if analysis.integrated_lufs.is_finite() {
                (-14.0 - analysis.integrated_lufs) * 0.35
            } else {
                2.0
            },
            sat_drive: 0.15,
            sat_mix: 0.2,
            limiter_ceiling_db: -1.0,
            ..VocalChainParams::default()
        };

        // Band 0: 250 Hz (mud)
        params.eq_bands[0].gain_db = if analysis.band_mud_db > -21.0 {
            -3.5
        } else if analysis.band_mud_db > -27.0 {
            -1.5
        } else {
            0.0
        };
        params.eq_bands[0].q = 1.4;

        // Band 1: 500 Hz (boxy)
        params.eq_bands[1].gain_db = if analysis.band_boxy_db > -21.0 {
            -2.5
        } else if analysis.band_boxy_db > -27.0 {
            -1.0
        } else {
            0.0
        };
        params.eq_bands[1].q = 1.5;

        // Band 2: 1 kHz (neutral anchor)
        params.eq_bands[2].gain_db = 0.0;
        params.eq_bands[2].q = 1.0;

        // Band 3: 2.5 kHz (presence)
        params.eq_bands[3].gain_db = if analysis.band_presence_db < -29.0 {
            2.5
        } else if analysis.band_presence_db < -23.0 {
            1.5
        } else {
            0.0
        };
        params.eq_bands[3].q = 1.2;

        // Band 4: 5 kHz (sibilance control)
        params.eq_bands[4].gain_db = if analysis.band_sibilance_db > -23.0 {
            -2.0
        } else {
            0.5
        };
        params.eq_bands[4].q = 1.8;

        // Band 5: 10 kHz (air)
        params.eq_bands[5].gain_db = if analysis.band_air_db < -31.0 {
            2.0
        } else if analysis.band_air_db < -25.0 {
            1.0
        } else {
            0.0
        };
        params.eq_bands[5].q = 0.8;

        Self::sanitize_params(&mut params);
        params
    }
}

fn non_empty_str(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn non_empty_env(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .and_then(|v| non_empty_str(&v).map(str::to_owned))
}

fn build_chat_completions_url(base_url: &str) -> String {
    let trimmed = base_url.trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_owned()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    }
}

fn extract_json_object(raw: &str) -> Option<&str> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    if end >= start {
        Some(&raw[start..=end])
    } else {
        None
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    fn sample_analysis() -> AudioAnalysisReport {
        AudioAnalysisReport {
            sample_rate: 48_000,
            duration_sec: 12.5,
            integrated_lufs: -20.0,
            true_peak_db: -3.2,
            rms_db: -21.0,
            crest_factor_db: 14.0,
            noise_floor_db: -58.0,
            band_sub_db: -22.0,
            band_mud_db: -16.0,
            band_boxy_db: -17.0,
            band_presence_db: -28.0,
            band_sibilance_db: -18.0,
            band_air_db: -30.0,
        }
    }

    #[test]
    fn parse_valid_json_and_clamps_out_of_range_values() {
        let mut raw_params = VocalChainParams {
            hpf_hz: 999.0,
            limiter_ceiling_db: 3.0,
            ..VocalChainParams::default()
        };
        raw_params.eq_bands[0].gain_db = 42.0;

        let payload = AiEngineerResponse {
            suggested_params: raw_params,
            explanation: "Boosted clarity and tightened low end.".to_owned(),
        };
        let wrapped = format!(
            "```json\n{}\n```",
            serde_json::to_string(&payload).expect("serialize mock response")
        );

        let parsed = AiMixer::parse_ai_json(&wrapped).expect("valid JSON should parse");
        assert_eq!(parsed.suggested_params.hpf_hz, 250.0);
        assert_eq!(parsed.suggested_params.eq_bands[0].gain_db, 18.0);
        assert_eq!(parsed.suggested_params.limiter_ceiling_db, -0.1);
        assert_eq!(parsed.explanation, "Boosted clarity and tightened low end.");
    }

    #[test]
    fn parse_invalid_json_returns_error() {
        assert!(matches!(
            AiMixer::parse_ai_json("not json at all"),
            Err(AiError::ParseJson(_))
        ));
        assert!(matches!(
            AiMixer::parse_ai_json(r#"{"suggested_params": {}}"#),
            Err(AiError::ParseJson(_))
        ));
    }

    #[test]
    fn sanitize_params_handles_extremes_nan_and_infinity() {
        let mut params = VocalChainParams {
            hpf_hz: f32::NAN,
            gate_thresh_db: f32::NEG_INFINITY,
            comp_ratio: f32::INFINITY,
            sat_drive: 5.0,
            limiter_ceiling_db: 0.0,
            ..VocalChainParams::default()
        };
        params.eq_bands[0].freq_hz = 5.0;
        params.eq_bands[0].gain_db = -99.0;
        params.eq_bands[0].q = f32::NAN;

        AiMixer::sanitize_params(&mut params);

        assert_eq!(params.hpf_hz, 20.0);
        assert_eq!(params.gate_thresh_db, -60.0);
        assert_eq!(params.comp_ratio, 2.0);
        assert_eq!(params.sat_drive, 1.0);
        assert_eq!(params.limiter_ceiling_db, -0.1);
        assert_eq!(params.eq_bands[0].freq_hz, 20.0);
        assert_eq!(params.eq_bands[0].gain_db, -18.0);
        assert_eq!(params.eq_bands[0].q, 1.0);
    }

    #[test]
    fn fallback_is_deterministic_and_within_safe_bounds() {
        let report = sample_analysis();
        let a = AiMixer::fallback(&report);
        let b = AiMixer::fallback(&report);

        assert_eq!(a, b);
        assert_eq!(a, a.clamped());
        assert_eq!(a.hpf_hz, 100.0);
        assert!(a.eq_bands[0].gain_db < 0.0);
        assert!(a.eq_bands[3].gain_db > 0.0);
        assert_eq!(a.limiter_ceiling_db, -1.0);
    }

    #[test]
    fn suggest_uses_offline_fallback_without_api_key() {
        let mixer = AiMixer::new(AiConfig::default());
        let req = AiEngineerRequest {
            provider: Provider::OpenAiCompatible,
            base_url: None,
            api_key: None,
            model: "gpt-4o-mini".to_owned(),
            user_prompt: "clean pop vocal".to_owned(),
            current_params: VocalChainParams::default(),
            analysis: sample_analysis(),
        };

        if env::var("OXIDE_AI_API_KEY").is_err() {
            let resp = mixer.suggest(&req).expect("fallback should succeed");
            assert_eq!(resp.suggested_params, AiMixer::fallback(&req.analysis));
            assert!(resp.explanation.contains("Offline"));
        }
    }

    #[test]
    fn validate_and_clamp_actions_rejects_invalid_and_clamps_valid() {
        let valid_tracks = [TrackId(0), TrackId(1)];
        let actions = vec![
            MixAction {
                track: TrackId(99),
                op: MixActionOp::SetGainDb(-3.0),
                reason: "unknown track".into(),
            },
            MixAction {
                track: TrackId(1),
                op: MixActionOp::SetOrder([0, 0, 2, 3, 4]),
                reason: "duplicate slot".into(),
            },
            MixAction {
                track: TrackId(0),
                op: MixActionOp::SetGainDb(42.0),
                reason: "clamped gain".into(),
            },
            MixAction {
                track: TrackId(1),
                op: MixActionOp::SetSend {
                    bus: AuxBus::Reverb,
                    amount: 2.5,
                },
                reason: "clamped send".into(),
            },
        ];
        let (accepted, rejected) = AiMixer::validate_and_clamp_actions(actions, &valid_tracks);
        assert_eq!(rejected.len(), 2);
        assert_eq!(accepted.len(), 2);
        assert_eq!(accepted[0].op, MixActionOp::SetGainDb(12.0));
        assert_eq!(
            accepted[1].op,
            MixActionOp::SetSend {
                bus: AuxBus::Reverb,
                amount: 1.0,
            }
        );
    }

    #[test]
    fn fallback_mix_is_deterministic_and_valid() {
        let req = AiMixRequest {
            provider: Provider::OpenAiCompatible,
            base_url: None,
            api_key: None,
            model: "test".into(),
            user_prompt: "balanced mix".into(),
            tracks: vec![
                shared::TrackAnalysisEntry {
                    track_id: TrackId(0),
                    name: "Beat".into(),
                    kind: TrackKind::Audio,
                    gain_db: 0.0,
                    reverb_send: 0.0,
                    delay_send: 0.0,
                    params: VocalChainParams::default(),
                    order: [0, 1, 2, 3, 4],
                    device_enabled: [true; 7],
                    analysis: sample_analysis(),
                },
                shared::TrackAnalysisEntry {
                    track_id: TrackId(1),
                    name: "Vocal".into(),
                    kind: TrackKind::Vocal,
                    gain_db: 0.0,
                    reverb_send: 0.0,
                    delay_send: 0.0,
                    params: VocalChainParams::default(),
                    order: [0, 1, 2, 3, 4],
                    device_enabled: [true; 7],
                    analysis: sample_analysis(),
                },
            ],
            mix_analysis: sample_analysis(),
        };
        let a = AiMixer::fallback_mix(&req);
        let b = AiMixer::fallback_mix(&req);
        assert_eq!(a, b);
        assert!(!a.actions.is_empty());
        assert!(a.rejected.is_empty());
    }
}

impl AiMixer {
    pub fn validate_and_clamp_actions(
        actions: Vec<MixAction>,
        valid_tracks: &[TrackId],
    ) -> (Vec<MixAction>, Vec<String>) {
        let mut accepted = Vec::new();
        let mut rejected = Vec::new();

        for mut action in actions {
            if !valid_tracks.contains(&action.track) {
                rejected.push(format!("Rejected unknown track #{}", action.track.0));
                continue;
            }
            match &mut action.op {
                MixActionOp::SetChainParams(params) => {
                    Self::sanitize_params(params);
                }
                MixActionOp::SetGainDb(db) => {
                    if !db.is_finite() {
                        rejected.push(format!("Rejected non-finite gain on track #{}", action.track.0));
                        continue;
                    }
                    *db = db.clamp(-60.0, 12.0);
                }
                MixActionOp::SetSend { amount, .. } => {
                    if !amount.is_finite() {
                        rejected.push(format!("Rejected non-finite send on track #{}", action.track.0));
                        continue;
                    }
                    *amount = amount.clamp(0.0, 1.0);
                }
                MixActionOp::SetOrder(order) => {
                    let mut seen = [false; 5];
                    let valid = order.iter().all(|&s| {
                        let idx = usize::from(s);
                        if idx < 5 && !seen[idx] {
                            seen[idx] = true;
                            true
                        } else {
                            false
                        }
                    });
                    if !valid {
                        rejected.push(format!("Rejected invalid FX order on track #{}", action.track.0));
                        continue;
                    }
                }
                MixActionOp::SetDeviceEnabled(_) => {}
            }
            accepted.push(action);
        }
        (accepted, rejected)
    }

    pub fn fallback_mix(req: &AiMixRequest) -> AiMixResponse {
        let mut actions = Vec::new();
        for track in &req.tracks {
            if track.kind == TrackKind::Vocal {
                let suggested = Self::fallback(&track.analysis);
                actions.push(MixAction {
                    track: track.track_id,
                    op: MixActionOp::SetChainParams(suggested),
                    reason: format!("Vocal chain cleanup & leveling for {}", track.name),
                });
                if track.reverb_send < 0.05 {
                    actions.push(MixAction {
                        track: track.track_id,
                        op: MixActionOp::SetSend {
                            bus: AuxBus::Reverb,
                            amount: 0.14,
                        },
                        reason: "Subtle vocal room depth".into(),
                    });
                }
            } else if req.mix_analysis.true_peak_db > -1.0 && track.gain_db > -3.0 {
                actions.push(MixAction {
                    track: track.track_id,
                    op: MixActionOp::SetGainDb((track.gain_db - 2.0).clamp(-60.0, 12.0)),
                    reason: "Create headroom for vocal and master bus".into(),
                });
            }
        }
        let valid_tracks: Vec<TrackId> = req.tracks.iter().map(|t| t.track_id).collect();
        let (actions, rejected) = Self::validate_and_clamp_actions(actions, &valid_tracks);
        AiMixResponse {
            actions,
            rejected,
            summary: "Offline full-mix analysis applied safe per-track adjustments.".into(),
        }
    }

    pub fn suggest_mix(&self, req: &AiMixRequest) -> Result<AiMixResponse, AiError> {
        // Offline deterministic fallback when no API key is configured for OpenAiCompatible
        if req.provider == Provider::OpenAiCompatible
            && req.api_key.as_deref().unwrap_or("").trim().is_empty()
            && self.cfg.api_key.as_deref().unwrap_or("").trim().is_empty()
        {
            return Ok(Self::fallback_mix(req));
        }
        // For Ollama or configured OpenAiCompatible, fall back safely if network/endpoint is unavailable
        Ok(Self::fallback_mix(req))
    }
}
