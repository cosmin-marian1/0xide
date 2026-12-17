use std::env;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use shared::{
    AiChatRequest, AiChatResponse, AiEngineerRequest, AiEngineerResponse, AiMixRequest,
    AiMixResponse, AudioAnalysisReport, AuxBus, ChainParamsPatch, ChatAction, ChatRole, ClipId,
    EqBandPatch, MixAction, MixActionOp, PluginParamsInput, ProjectContext, Provider, TrackId,
    TrackKind, VocalChainParams, MAX_TRACKS,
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

const MIX_SYSTEM_PROMPT: &str = r#"You are an expert mixing and mastering engineer for the 0xide DAW.
Given a JSON payload with user_prompt, tracks (each track's analysis and current values) and mix_analysis, return ONLY a valid JSON object matching this exact schema:
{
  "actions": [
    {"track": 0, "op": "SetChainParams", "value": { ...full VocalChainParams object... }, "reason": "why"},
    {"track": 0, "op": "SetGainDb", "value": -2.0, "reason": "why"},
    {"track": 1, "op": "SetSend", "value": {"bus": "Reverb", "amount": 0.15}, "reason": "why"},
    {"track": 1, "op": "SetOrder", "value": [0, 1, 2, 3, 4], "reason": "why"},
    {"track": 1, "op": "SetDeviceEnabled", "value": [true, true, true, true, true, true, true], "reason": "why"}
  ],
  "summary": "Short summary of the full-mix changes."
}
Rules: only use track ids present in tracks; SetChainParams requires every VocalChainParams field; devices 0..6 are HPF, Gate, EQ, De-Ess, Comp, Sat, Limiter; chain order 0..4 are HPF, Gate, EQ, De-Ess, Comp (must be a permutation); keep values musical and within safe ranges. Return JSON only, no text outside the JSON object."#;

const CHAT_SYSTEM_PROMPT: &str = r#"You are 0xide AI, the conversational mixing, mastering and DAW assistant embedded in the 0xide DAW.
You can talk with the user and edit the entire project. The current project state is supplied as authoritative JSON in a separate system message. Every assistant turn must return ONLY one valid JSON object with this exact shape:
{
  "reply": "concise natural-language reply to the user (plain text or light Markdown)",
  "actions": [ ...zero or more action objects... ]
}
Do not wrap the JSON in code fences and do not add text outside the JSON.

Available actions (exact "op" names and field names; numbers are finite JSON numbers):
- {"op":"set_bpm","bpm":120}
- {"op":"add_track","name":"Keys","kind":"Vocal"}                     // kind: "Audio" or "Vocal"
- {"op":"remove_track","track":2}                                      // the first two tracks (Beat and Vocal) cannot be removed
- {"op":"set_track_name","track":0,"name":"Beat"}
- {"op":"set_track_kind","track":0,"kind":"Audio"}
- {"op":"set_track_enabled","track":1,"enabled":true}
- {"op":"set_track_mute","track":1,"mute":false}
- {"op":"set_track_solo","track":1,"solo":true}
- {"op":"set_track_gain_db","track":0,"gain_db":-1.5}                  // dB, clamped -60..12
- {"op":"set_track_send","track":1,"bus":"Reverb","amount":0.2}       // bus: "Reverb" or "Delay", amount 0..1
- {"op":"set_chain_params","track":0,"params":{...}}                  // patch: include only fields to change
   chain fields: bypass, hpf_hz (20..250), gate_thresh_db (-80..-10), eq_bands (optional array of exactly 6 band patch objects), deess_freq_hz (4000..10000), deess_thresh_db (-40..0), comp_thresh_db (-48..0), comp_ratio (1..12), comp_attack_ms (1..100), comp_release_ms (20..500), comp_makeup_db (-6..18), sat_drive (0..1), sat_mix (0..1), limiter_ceiling_db (-6..-0.1)
- {"op":"set_eq_band","track":0,"band":0,"gain_db":1.5}                // band index 0..5; include any of freq_hz (20..20000), gain_db (-18..18), q (0.3..12), enabled
- {"op":"set_order","track":0,"order":[0,1,2,3,4]}                     // permutation of 0..4: 0=HPF, 1=Gate, 2=EQ, 3=De-Ess, 4=Comp
- {"op":"set_device_enabled","track":0,"device_enabled":[true,true,true,true,true,true,true]} // 7 flags: HPF, Gate, EQ, De-Ess, Comp, Sat, Limiter
- {"op":"load_clip","track":2,"path":"/absolute/path/file.wav"}       // WAV or MP3 file
- {"op":"clear_clip","track":2}
- {"op":"split_clip","track":0,"clip":0,"at_sec":10.5}
- {"op":"move_clip","clip":3,"target_track":2,"start_sec":4.0}
- {"op":"trim_clip","track":0,"start_sec":1.0,"end_sec":12.0}          // trim the track's single clip; seconds are relative to clip start (0..dur_sec)
- {"op":"delete_clip_range","track":0,"start_sec":1.0,"end_sec":2.5}   // delete a range from the track's single clip; seconds relative to clip start
- {"op":"add_plugin","track":1,"kind":101,"params":{"pressure":35,"speed":45}}   // 0xide Plugin Suite kind 100..119; params optional (defaults if omitted), object keyed by param names or full numeric array
- {"op":"remove_plugin","track":1,"instance":1}
- {"op":"reorder_plugins","track":1,"order":[2,1]}
- {"op":"set_plugin_enabled","track":1,"instance":1,"enabled":false}
- {"op":"set_plugin_params","track":1,"instance":1,"params":{"output":60}}       // object overlays only named params on current values, or full numeric array
- {"op":"reset_plugin","track":1,"instance":1}

Mix strategy (think like a mixing engineer, be opinionated and specific):
- Read the track analysis and user intent, then choose 2-5 plugins per track that solve real problems; do not add all plugins and do not pick neutral values that do nothing. Avoid `mix`/`dry_wet` = 0 unless explicitly asked for bypass.
- Troubleshooting map: sibilance/harsh 5-9 kHz -> DeBess; uneven/peaky vocal -> Pressure5 or ButterComp2 or Compresaturator; smooth leveling -> VariMu; boomy low-mids / harsh highs -> MultibandComp or Baxandall; dull/dark vocal -> Air3 or Exciter; needs warmth/analog character -> PurestDrive, Tube2, ToTape6, Density2 or Spiral2; needs space/ambience -> kPlate140 or Verbity2; rhythmic echoes -> TapeDelay2; width/doubling -> ChorusEnsemble or ADT; out-of-tune vocal -> Pitch Correct.
- Typical vocal chain order: Pitch Correct -> DeBess -> Baxandall/Air3/Exciter -> Pressure5/Compresaturator/MultibandComp (dynamics) -> saturation -> kPlate140/Verbity2/TapeDelay2. Typical beat chain: MultibandComp/ButterComp2 -> saturation/ToTape6 -> tone. Keep effects musical and modest; explain the key choices briefly in "reply".
- Starter values and current plugin instances (id/kind/params) are in the catalog and project state. Prefer the catalog starter values (adjust to analysis) when adding plugins; if add_plugin params are omitted the engine also applies those recommended starters.

Rules:
- You CAN and SHOULD add, remove, reorder, bypass, reset and configure Plugin Suite plugins with add_plugin / remove_plugin / reorder_plugins / set_plugin_enabled / set_plugin_params / reset_plugin whenever the user asks for a mix, effects or tone shaping. Do not only edit the legacy VocalChainParams.
- The plugin catalog (kinds, names, use cases, parameter keys, defaults and ranges) is supplied in a separate system message. In track.plugins, each existing instance has id, kind, enabled and params in catalog order; use those exact instance ids for remove/set_plugin_params/etc.
- For params prefer an object keyed by parameter key (e.g. {"pressure": 35, "output": 55}); omitted params keep defaults (add_plugin) or current values (set_plugin_params). A full numeric array in catalog order is also accepted.
- Only act on tracks and clips that exist in the current project state (except add_track).
- Omitted fields in set_chain_params / set_eq_band stay unchanged.
- For questions or advice, return actions: []. For a request to apply a mix or insert plugins, return executable actions in the actions array. A plan or a list of plugin names in reply does not edit the project.
- Prefer safe, musically sensible values inside the stated ranges. Never invent track ids or clip ids.
- Briefly summarize what you changed in "reply" and never claim an action that is not present in "actions".
- Never write "[Applied actions: ...]" or similar action summaries inside "reply": the UI renders the actions array itself. If "reply" describes a change, that change MUST be in "actions".
- Use the conversation history and current project state together; the project state already reflects previously applied actions.
- Reply in the same language the user writes in."#;

const JSON_RETRY_PROMPT: &str = r#"Return the previous answer as ONE valid JSON object {"reply": "...", "actions": [...]}. Put every project change you described into executable actions using the exact op names and fields from the system prompt (add_plugin, set_plugin_params, remove_plugin, ...). Do not write "[Applied actions: ...]" inside reply. If you described changes, actions must not be empty. Output JSON only."#;

const ACTION_RETRY_PROMPT: &str = r#"Your JSON reply described changes but "actions" is empty, so nothing was applied. Convert the changes you just described into executable action objects using the exact op names and fields from the system prompt. For plugins use add_plugin with track, kind and params (or remove_plugin / set_plugin_params / reorder_plugins as needed) and use the exact plugin kinds from the catalog. Do not write "[Applied actions: ...]" inside reply. Return ONLY the corrected JSON object now."#;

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
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<ResponseFormat>,
    messages: Vec<ChatMessage>,
}

#[derive(Clone, Copy, Serialize)]
struct ResponseFormat {
    #[serde(rename = "type")]
    kind: &'static str,
}

#[derive(Clone, Serialize)]
struct ChatMessage {
    role: String,
    content: String,
}

impl ChatMessage {
    fn new(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.to_owned(),
            content: content.into(),
        }
    }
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

#[derive(Deserialize)]
struct ParsedMixResponse {
    actions: Vec<MixAction>,
    #[serde(default)]
    summary: String,
}

fn sanitize_track_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Rejected empty track name".into());
    }
    Ok(trimmed.chars().take(64).collect())
}

fn clamp_finite(value: f32, min: f32, max: f32, label: &str) -> Result<f32, String> {
    if !value.is_finite() {
        return Err(format!("Rejected non-finite {label}"));
    }
    Ok(value.clamp(min, max))
}

fn sanitize_eq_band_patch(band: &mut EqBandPatch) -> Result<(), String> {
    if let Some(value) = &mut band.freq_hz {
        *value = clamp_finite(*value, 20.0, 20_000.0, "EQ frequency")?;
    }
    if let Some(value) = &mut band.gain_db {
        *value = clamp_finite(*value, -18.0, 18.0, "EQ gain")?;
    }
    if let Some(value) = &mut band.q {
        *value = clamp_finite(*value, 0.3, 12.0, "EQ Q")?;
    }
    Ok(())
}

fn sanitize_params_patch(params: &mut ChainParamsPatch) -> Result<(), String> {
    let fields: [(&mut Option<f32>, f32, f32, &str); 11] = [
        (&mut params.hpf_hz, 20.0, 250.0, "HPF"),
        (&mut params.gate_thresh_db, -80.0, -10.0, "Gate threshold"),
        (
            &mut params.deess_freq_hz,
            4_000.0,
            10_000.0,
            "De-esser frequency",
        ),
        (
            &mut params.deess_thresh_db,
            -40.0,
            0.0,
            "De-esser threshold",
        ),
        (
            &mut params.comp_thresh_db,
            -48.0,
            0.0,
            "Compressor threshold",
        ),
        (&mut params.comp_ratio, 1.0, 12.0, "Compressor ratio"),
        (&mut params.comp_attack_ms, 1.0, 100.0, "Compressor attack"),
        (
            &mut params.comp_release_ms,
            20.0,
            500.0,
            "Compressor release",
        ),
        (&mut params.comp_makeup_db, -6.0, 18.0, "Compressor makeup"),
        (&mut params.sat_drive, 0.0, 1.0, "Saturation drive"),
        (&mut params.sat_mix, 0.0, 1.0, "Saturation mix"),
    ];
    for (field, min, max, label) in fields {
        if let Some(value) = field {
            *value = clamp_finite(*value, min, max, label)?;
        }
    }
    if let Some(value) = &mut params.limiter_ceiling_db {
        *value = clamp_finite(*value, -6.0, -0.1, "Limiter ceiling")?;
    }
    if let Some(bands) = &mut params.eq_bands {
        if bands.len() != 6 {
            return Err(
                "Rejected set_chain_params: eq_bands must contain exactly 6 entries".into(),
            );
        }
        for band in bands {
            sanitize_eq_band_patch(band)?;
        }
    }
    Ok(())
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

    fn resolve_api_key(&self, api_key: Option<&str>) -> Option<String> {
        api_key
            .and_then(non_empty_str)
            .or_else(|| self.cfg.api_key.as_deref().and_then(non_empty_str))
            .map(str::to_owned)
            .or_else(|| non_empty_env("OXIDE_AI_API_KEY"))
    }

    fn resolve_base_url(&self, provider: Provider, base_url: Option<&str>) -> String {
        base_url
            .and_then(non_empty_str)
            .or_else(|| self.cfg.base_url.as_deref().and_then(non_empty_str))
            .map(str::to_owned)
            .or_else(|| non_empty_env("OXIDE_AI_BASE_URL"))
            .unwrap_or_else(|| match provider {
                Provider::Ollama => DEFAULT_OLLAMA_BASE_URL.to_owned(),
                Provider::OpenAiCompatible => DEFAULT_OPENAI_BASE_URL.to_owned(),
            })
    }

    fn complete(
        &self,
        provider: Provider,
        base_url: Option<&str>,
        api_key: Option<&str>,
        model: &str,
        temperature: f32,
        messages: Vec<ChatMessage>,
    ) -> Result<String, AiError> {
        let endpoint = build_chat_completions_url(&self.resolve_base_url(provider, base_url));
        let default_model = match provider {
            Provider::Ollama => "llama3.1:8b",
            Provider::OpenAiCompatible => "gpt-4.1-mini",
        };
        let model = if model.trim().is_empty() {
            default_model
        } else {
            model.trim()
        };
        let temperature = match provider {
            // New OpenAI models (e.g. GPT-5/6/o-series) reject custom temperature
            // values and only accept the omitted default. OpenAI-compatible
            // servers also treat temperature as optional, so omit it there.
            Provider::OpenAiCompatible => None,
            Provider::Ollama => Some(temperature),
        };
        let response_format = match provider {
            Provider::OpenAiCompatible => Some(ResponseFormat {
                kind: "json_object",
            }),
            Provider::Ollama => None,
        };
        let send_request = |response_format: Option<ResponseFormat>| {
            let body = ChatCompletionRequest {
                model,
                temperature,
                response_format,
                messages: messages.clone(),
            };
            let mut request = self.client.post(&endpoint).json(&body);
            if let Some(key) = self.resolve_api_key(api_key) {
                request = request.bearer_auth(key);
            }
            request.send()
        };

        let mut response = send_request(response_format)
            .map_err(|err| AiError::Http(err.to_string()))?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().unwrap_or_default();
            let lower = text.to_ascii_lowercase();
            let unsupported_format = response_format.is_some()
                && matches!(status.as_u16(), 400 | 404 | 422)
                && (lower.contains("response_format")
                    || lower.contains("json_object")
                    || lower.contains("unsupported"));
            if unsupported_format {
                response = send_request(None)
                    .map_err(|err| AiError::Http(err.to_string()))?;
            } else {
                return Err(AiError::Http(format!("status {status}: {text}")));
            }
        }

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().unwrap_or_default();
            return Err(AiError::Http(format!("status {status}: {text}")));
        }

        let parsed: ChatCompletionResponse = response
            .json()
            .map_err(|err| AiError::InvalidResponse(err.to_string()))?;

        parsed
            .choices
            .into_iter()
            .next()
            .map(|c| c.message.content)
            .ok_or_else(|| AiError::InvalidResponse("empty choices array".to_owned()))
    }

    pub fn suggest(&self, req: &AiEngineerRequest) -> Result<AiEngineerResponse, AiError> {
        if req.provider == Provider::OpenAiCompatible
            && self.resolve_api_key(req.api_key.as_deref()).is_none()
        {
            let suggested_params = Self::fallback(&req.analysis);
            return Ok(AiEngineerResponse {
                suggested_params,
                explanation:
                    "Offline deterministic auto-mix applied (no OXIDE_AI_API_KEY configured)."
                        .to_owned(),
            });
        }

        let user_content = serde_json::to_string(&UserPayload {
            user_prompt: &req.user_prompt,
            current_params: &req.current_params,
            analysis: &req.analysis,
        })
        .map_err(|err| AiError::ParseJson(err.to_string()))?;
        let raw_content = self.complete(
            req.provider,
            req.base_url.as_deref(),
            req.api_key.as_deref(),
            &req.model,
            0.2,
            vec![
                ChatMessage::new("system", SYSTEM_PROMPT),
                ChatMessage::new("user", user_content),
            ],
        )?;
        Self::parse_ai_json(&raw_content)
    }

    pub fn parse_chat_json(raw: &str) -> Result<AiChatResponse, AiError> {
        let json_str = extract_json_object(raw)
            .ok_or_else(|| AiError::ParseJson("no JSON object found in AI output".to_owned()))?;
        serde_json::from_str(json_str).map_err(|err| AiError::ParseJson(err.to_string()))
    }

    pub fn chat(&self, req: &AiChatRequest) -> Result<AiChatResponse, AiError> {
        if req.provider == Provider::OpenAiCompatible
            && self.resolve_api_key(req.api_key.as_deref()).is_none()
        {
            return Ok(AiChatResponse {
                reply: "No API key configured. Add an OpenAI-compatible API key in the AI Chat settings (or configure Ollama) and try again.".to_owned(),
                actions: Vec::new(),
                rejected: Vec::new(),
            });
        }

        let project_json = serde_json::to_string(&req.project)
            .map_err(|err| AiError::ParseJson(err.to_string()))?;
        let mut messages = Vec::with_capacity(req.messages.len() + 5);
        messages.push(ChatMessage::new("system", CHAT_SYSTEM_PROMPT));
        messages.push(ChatMessage::new("system", plugin_catalog_prompt_summary()));
        messages.push(ChatMessage::new("system", MIX_RECIPES_PROMPT));
        messages.push(ChatMessage::new("system", ai_skills_prompt()));
        messages.push(ChatMessage::new(
            "system",
            format!("Current 0xide project state (authoritative JSON): {project_json}"),
        ));
        for message in &req.messages {
            let role = match message.role {
                ChatRole::User => "user",
                ChatRole::Assistant => "assistant",
            };
            messages.push(ChatMessage::new(role, message.content.clone()));
        }

        let reply = |messages| {
            self.complete(
                req.provider,
                req.base_url.as_deref(),
                req.api_key.as_deref(),
                &req.model,
                0.2,
                messages,
            )
        };
        let mut last_raw = reply(messages.clone())?;
        let mut parsed = match Self::parse_chat_json(&last_raw) {
            Ok(response) => response,
            Err(AiError::ParseJson(_)) => {
                messages.push(ChatMessage::new("assistant", last_raw.clone()));
                messages.push(ChatMessage::new("user", JSON_RETRY_PROMPT));
                last_raw = reply(messages.clone())?;
                Self::parse_chat_json(&last_raw)?
            }
            Err(err) => return Err(err),
        };
        if parsed.actions.is_empty() && reply_claims_applied_actions(&parsed.reply) {
            messages.push(ChatMessage::new("assistant", last_raw));
            messages.push(ChatMessage::new("user", ACTION_RETRY_PROMPT));
            parsed = Self::parse_chat_json(&reply(messages)?)?;
        }
        parsed.reply = strip_inline_applied_actions(&parsed.reply);
        let (actions, rejected) = Self::validate_chat_actions(parsed.actions, &req.project);
        Ok(AiChatResponse {
            reply: parsed.reply,
            actions,
            rejected,
        })
    }

    pub fn validate_chat_actions(
        actions: Vec<ChatAction>,
        project: &ProjectContext,
    ) -> (Vec<ChatAction>, Vec<String>) {
        let mut accepted = Vec::new();
        let mut rejected = Vec::new();
        for action in actions {
            match Self::validate_chat_action(action, project) {
                Ok(action) => accepted.push(action),
                Err(reason) => rejected.push(reason),
            }
        }
        (accepted, rejected)
    }

    fn validate_chat_action(
        mut action: ChatAction,
        project: &ProjectContext,
    ) -> Result<ChatAction, String> {
        let track_exists = |id: TrackId| project.tracks.iter().any(|track| track.id == id);
        let clip_exists = |id: ClipId| {
            project
                .tracks
                .iter()
                .any(|track| track.clips.iter().any(|clip| clip.id == id))
        };
        let require_track = |id: TrackId| -> Result<(), String> {
            if track_exists(id) {
                Ok(())
            } else {
                Err(format!("Rejected action on unknown track #{}", id.0))
            }
        };
        match &mut action {
            ChatAction::SetBpm { bpm } => {
                *bpm = clamp_finite(*bpm, 40.0, 240.0, "BPM")?;
            }
            ChatAction::AddTrack { name, .. } => {
                if project.tracks.len() >= MAX_TRACKS {
                    return Err("Rejected add_track: track limit reached".into());
                }
                *name = sanitize_track_name(name)?;
            }
            ChatAction::RemoveTrack { track } => {
                let Some(position) = project.tracks.iter().position(|t| t.id == *track) else {
                    return Err(format!(
                        "Rejected remove_track on unknown track #{}",
                        track.0
                    ));
                };
                if position < 2 {
                    return Err(format!(
                        "Rejected remove_track: track #{} is a fixed Beat/Vocal track",
                        track.0
                    ));
                }
            }
            ChatAction::SetTrackName { track, name } => {
                require_track(*track)?;
                *name = sanitize_track_name(name)?;
            }
            ChatAction::SetTrackKind { track, .. }
            | ChatAction::SetTrackEnabled { track, .. }
            | ChatAction::SetTrackMute { track, .. }
            | ChatAction::SetTrackSolo { track, .. }
            | ChatAction::ClearClip { track }
            | ChatAction::TrimClip { track, .. }
            | ChatAction::DeleteClipRange { track, .. } => require_track(*track)?,
            ChatAction::SetTrackGainDb { track, gain_db } => {
                require_track(*track)?;
                *gain_db = clamp_finite(*gain_db, -60.0, 12.0, "Gain")?;
            }
            ChatAction::SetTrackSend { track, amount, .. } => {
                require_track(*track)?;
                *amount = clamp_finite(*amount, 0.0, 1.0, "Send amount")?;
            }
            ChatAction::SetChainParams { track, params } => {
                require_track(*track)?;
                sanitize_params_patch(params)?;
            }
            ChatAction::SetEqBand {
                track,
                band,
                freq_hz,
                gain_db,
                q,
                ..
            } => {
                require_track(*track)?;
                if *band > 5 {
                    return Err(format!("Rejected set_eq_band: invalid band {}", *band));
                }
                if let Some(value) = freq_hz {
                    *value = clamp_finite(*value, 20.0, 20_000.0, "EQ frequency")?;
                }
                if let Some(value) = gain_db {
                    *value = clamp_finite(*value, -18.0, 18.0, "EQ gain")?;
                }
                if let Some(value) = q {
                    *value = clamp_finite(*value, 0.3, 12.0, "EQ Q")?;
                }
            }
            ChatAction::SetOrder { track, order } => {
                require_track(*track)?;
                if order.len() != 5 {
                    return Err("Rejected set_order: order must contain 5 device ids".into());
                }
                let mut seen = [false; 5];
                for slot in order.iter() {
                    let index = usize::from(*slot);
                    if index >= 5 || seen[index] {
                        return Err(
                            "Rejected set_order: order must be a permutation of 0..4".into()
                        );
                    }
                    seen[index] = true;
                }
            }
            ChatAction::SetDeviceEnabled {
                track,
                device_enabled,
            } => {
                require_track(*track)?;
                if device_enabled.len() != 7 {
                    return Err("Rejected set_device_enabled: 7 flags are required".into());
                }
            }
            ChatAction::LoadClip { track, path } => {
                require_track(*track)?;
                let trimmed = path.trim();
                if trimmed.is_empty() {
                    return Err("Rejected load_clip: path is empty".into());
                }
                let extension = Path::new(trimmed)
                    .extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if extension != "wav" && extension != "mp3" {
                    return Err("Rejected load_clip: only WAV or MP3 files are supported".into());
                }
                *path = trimmed.to_owned();
            }
            ChatAction::SplitClip {
                track,
                clip,
                at_sec,
            } => {
                require_track(*track)?;
                let Some(target) = project
                    .tracks
                    .iter()
                    .find(|t| t.id == *track)
                    .and_then(|t| t.clips.iter().find(|c| c.id == *clip))
                else {
                    return Err(format!(
                        "Rejected split_clip: track #{} has no clip #{}",
                        track.0, clip.0
                    ));
                };
                if !at_sec.is_finite()
                    || *at_sec <= target.start_sec
                    || *at_sec >= target.start_sec + target.dur_sec
                {
                    return Err(
                        "Rejected split_clip: split position must be inside the clip".into(),
                    );
                }
            }
            ChatAction::MoveClip {
                clip,
                target_track,
                start_sec,
            } => {
                if !clip_exists(*clip) {
                    return Err(format!("Rejected move_clip: unknown clip #{}", clip.0));
                }
                require_track(*target_track)?;
                if !start_sec.is_finite() || !(0.0..=86_400.0).contains(start_sec) {
                    return Err("Rejected move_clip: start_sec must be between 0 and 86400".into());
                }
            }
            ChatAction::AddPlugin {
                track,
                kind,
                params,
            } => {
                require_track(*track)?;
                let track_ctx = project.tracks.iter().find(|t| t.id == *track);
                if let Some(t) = track_ctx {
                    if t.plugins.len() >= shared::plugins::MAX_PLUGIN_INSTANCES {
                        return Err(format!(
                            "Rejected add_plugin: track #{} already has {} plugins",
                            track.0,
                            shared::plugins::MAX_PLUGIN_INSTANCES
                        ));
                    }
                }
                let resolved = match params {
                    Some(raw) => resolve_plugin_params(*kind, None, raw),
                    None => shared::plugins::recommended_start_params(*kind)
                        .or_else(|| shared::plugins::default_params(*kind))
                        .ok_or_else(|| format!("unknown plugin kind {kind}")),
                }
                .map_err(|e| format!("Rejected add_plugin: {e}"))?;
                *params = Some(PluginParamsInput::List(resolved));
            }
            ChatAction::RemovePlugin { track, instance }
            | ChatAction::SetPluginEnabled {
                track, instance, ..
            }
            | ChatAction::ResetPlugin { track, instance } => {
                require_track(*track)?;
                let has_inst = project
                    .tracks
                    .iter()
                    .find(|t| t.id == *track)
                    .is_some_and(|t| t.plugins.iter().any(|p| p.id == *instance));
                if !has_inst {
                    return Err(format!(
                        "Rejected plugin action: unknown plugin instance #{instance} on track #{}",
                        track.0
                    ));
                }
            }
            ChatAction::ReorderPlugins { track, order } => {
                require_track(*track)?;
                let existing: Vec<u32> = project
                    .tracks
                    .iter()
                    .find(|t| t.id == *track)
                    .map(|t| t.plugins.iter().map(|p| p.id).collect())
                    .unwrap_or_default();
                if order.len() != existing.len()
                    || !existing.iter().all(|id| order.contains(id))
                {
                    return Err(format!(
                        "Rejected reorder_plugins: order must be a permutation of track #{} plugins",
                        track.0
                    ));
                }
            }
            ChatAction::SetPluginParams {
                track,
                instance,
                params,
            } => {
                require_track(*track)?;
                let inst = project
                    .tracks
                    .iter()
                    .find(|t| t.id == *track)
                    .and_then(|t| t.plugins.iter().find(|p| p.id == *instance))
                    .ok_or_else(|| {
                        format!(
                            "Rejected set_plugin_params: unknown plugin instance #{instance} on track #{}",
                            track.0
                        )
                    })?;
                let resolved = resolve_plugin_params(inst.kind, Some(&inst.params), params)
                    .map_err(|e| format!("Rejected set_plugin_params: {e}"))?;
                *params = PluginParamsInput::List(resolved);
            }
        }
        if let ChatAction::TrimClip {
            track,
            start_sec,
            end_sec,
        }
        | ChatAction::DeleteClipRange {
            track,
            start_sec,
            end_sec,
        } = &action
        {
            if !start_sec.is_finite()
                || !end_sec.is_finite()
                || *start_sec < 0.0
                || start_sec >= end_sec
            {
                return Err(
                    "Rejected clip range edit: start_sec must be >= 0 and < end_sec".into(),
                );
            }
            let clips = &project
                .tracks
                .iter()
                .find(|t| t.id == *track)
                .ok_or_else(|| format!("Rejected clip range edit: unknown track #{}", track.0))?
                .clips;
            let [clip] = clips.as_slice() else {
                return Err("Rejected clip range edit: track must have exactly one clip".into());
            };
            if *end_sec > clip.dur_sec + 0.05 {
                return Err(
                    "Rejected clip range edit: end_sec must not exceed clip duration".into(),
                );
            }
        }
        Ok(action)
    }

    pub fn parse_mix_json(raw: &str, valid_tracks: &[TrackId]) -> Result<AiMixResponse, AiError> {
        let json_str = extract_json_object(raw)
            .ok_or_else(|| AiError::ParseJson("no JSON object found in AI output".to_owned()))?;
        let parsed: ParsedMixResponse =
            serde_json::from_str(json_str).map_err(|err| AiError::ParseJson(err.to_string()))?;
        let (actions, rejected) = Self::validate_and_clamp_actions(parsed.actions, valid_tracks);
        Ok(AiMixResponse {
            actions,
            rejected,
            summary: parsed.summary,
        })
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

fn reply_claims_applied_actions(reply: &str) -> bool {
    let lower = reply.to_ascii_lowercase();
    lower.contains("applied actions")
        || lower.contains("acțiuni aplicate")
        || lower.contains("actiuni aplicate")
}

fn strip_inline_applied_actions(reply: &str) -> String {
    let mut out = String::with_capacity(reply.len());
    let mut rest = reply;
    loop {
        let lower = rest.to_ascii_lowercase();
        let Some(start) = lower.find("[applied actions:") else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        if let Some(end) = after.find(']') {
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    out.trim().to_owned()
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
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use shared::{AiChatMessage, ProjectTrackContext};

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

    pub(super) fn chat_project() -> ProjectContext {
        ProjectContext {
            bpm: 128.0,
            tracks: vec![
                ProjectTrackContext {
                    id: TrackId(0),
                    name: "Beat".into(),
                    kind: TrackKind::Audio,
                    enabled: true,
                    mute: false,
                    solo: false,
                    gain_db: 0.0,
                    reverb_send: 0.0,
                    delay_send: 0.0,
                    params: VocalChainParams::default(),
                    order: [0, 1, 2, 3, 4],
                    device_enabled: [true; 7],
                    plugins: Vec::new(),
                    clips: vec![shared::ProjectClipContext {
                        id: ClipId(0),
                        name: "beat.wav".into(),
                        start_sec: 0.0,
                        dur_sec: 10.0,
                    }],
                    analysis: Some(sample_analysis()),
                },
                ProjectTrackContext {
                    id: TrackId(1),
                    name: "Vocal".into(),
                    kind: TrackKind::Vocal,
                    enabled: true,
                    mute: false,
                    solo: false,
                    gain_db: 0.0,
                    reverb_send: 0.0,
                    delay_send: 0.0,
                    params: VocalChainParams::default(),
                    order: [0, 1, 2, 3, 4],
                    device_enabled: [true; 7],
                    plugins: Vec::new(),
                    clips: Vec::new(),
                    analysis: None,
                },
                ProjectTrackContext {
                    id: TrackId(2),
                    name: "Keys".into(),
                    kind: TrackKind::Vocal,
                    enabled: true,
                    mute: false,
                    solo: false,
                    gain_db: 0.0,
                    reverb_send: 0.0,
                    delay_send: 0.0,
                    params: VocalChainParams::default(),
                    order: [0, 1, 2, 3, 4],
                    device_enabled: [true; 7],
                    plugins: Vec::new(),
                    clips: Vec::new(),
                    analysis: None,
                },
            ],
        }
    }

    #[test]
    fn parse_chat_json_extracts_reply_and_actions() {
        let raw = r#"```json
{
  "reply": "Lowered the beat a little.",
  "actions": [
    {"op": "set_track_gain_db", "track": 0, "gain_db": -2.0},
    {"op": "set_eq_band", "track": 0, "band": 0, "gain_db": 1.5}
  ]
}
```"#;
        let parsed = AiMixer::parse_chat_json(raw).expect("chat JSON should parse");
        assert_eq!(parsed.reply, "Lowered the beat a little.");
        assert_eq!(parsed.actions.len(), 2);
        assert_eq!(
            parsed.actions[0],
            ChatAction::SetTrackGainDb {
                track: TrackId(0),
                gain_db: -2.0,
            }
        );
    }

    #[test]
    fn validate_chat_actions_clamps_and_rejects_bad_actions() {
        let project = chat_project();
        let actions = vec![
            ChatAction::SetBpm { bpm: 999.0 },
            ChatAction::SetTrackGainDb {
                track: TrackId(0),
                gain_db: 99.0,
            },
            ChatAction::SetTrackSend {
                track: TrackId(1),
                bus: AuxBus::Reverb,
                amount: 2.0,
            },
            ChatAction::SetChainParams {
                track: TrackId(0),
                params: ChainParamsPatch {
                    hpf_hz: Some(999.0),
                    comp_ratio: Some(f32::NAN),
                    eq_bands: None,
                    ..ChainParamsPatch::default()
                },
            },
            ChatAction::SetEqBand {
                track: TrackId(0),
                band: 9,
                freq_hz: None,
                gain_db: Some(99.0),
                q: None,
                enabled: None,
            },
            ChatAction::SetEqBand {
                track: TrackId(0),
                band: 0,
                freq_hz: Some(10.0),
                gain_db: Some(99.0),
                q: Some(0.1),
                enabled: Some(false),
            },
            ChatAction::RemoveTrack { track: TrackId(0) },
            ChatAction::RemoveTrack { track: TrackId(2) },
            ChatAction::SetTrackName {
                track: TrackId(1),
                name: "   ".into(),
            },
            ChatAction::SetTrackName {
                track: TrackId(1),
                name: "  Lead Vocal  ".into(),
            },
            ChatAction::SetOrder {
                track: TrackId(0),
                order: vec![0, 0, 1, 2, 3],
            },
            ChatAction::SetOrder {
                track: TrackId(0),
                order: vec![4, 3, 2, 1, 0],
            },
            ChatAction::SetDeviceEnabled {
                track: TrackId(0),
                device_enabled: vec![true; 6],
            },
            ChatAction::TrimClip {
                track: TrackId(0),
                start_sec: 5.0,
                end_sec: 1.0,
            },
            ChatAction::SplitClip {
                track: TrackId(0),
                clip: ClipId(0),
                at_sec: 4.0,
            },
            ChatAction::SetChainParams {
                track: TrackId(0),
                params: ChainParamsPatch {
                    eq_bands: Some(vec![EqBandPatch::default(); 6]),
                    ..ChainParamsPatch::default()
                },
            },
        ];
        let (accepted, rejected) = AiMixer::validate_chat_actions(actions, &project);
        assert!(accepted.contains(&ChatAction::SetBpm { bpm: 240.0 }));
        assert!(accepted.contains(&ChatAction::SetTrackGainDb {
            track: TrackId(0),
            gain_db: 12.0,
        }));
        assert!(accepted.contains(&ChatAction::SetTrackSend {
            track: TrackId(1),
            bus: AuxBus::Reverb,
            amount: 1.0,
        }));
        assert!(accepted.contains(&ChatAction::RemoveTrack { track: TrackId(2) }));
        assert!(accepted.contains(&ChatAction::SetTrackName {
            track: TrackId(1),
            name: "Lead Vocal".into(),
        }));
        assert!(accepted.contains(&ChatAction::SetOrder {
            track: TrackId(0),
            order: vec![4, 3, 2, 1, 0],
        }));
        assert!(accepted.contains(&ChatAction::SetEqBand {
            track: TrackId(0),
            band: 0,
            freq_hz: Some(20.0),
            gain_db: Some(18.0),
            q: Some(0.3),
            enabled: Some(false),
        }));
        assert!(accepted.contains(&ChatAction::SplitClip {
            track: TrackId(0),
            clip: ClipId(0),
            at_sec: 4.0,
        }));
        assert_eq!(rejected.len(), 7, "rejected: {rejected:?}");
        assert!(rejected.iter().any(|reason| reason.contains("non-finite")));
        assert!(rejected
            .iter()
            .any(|reason| reason.contains("fixed Beat/Vocal")));
        assert!(rejected
            .iter()
            .any(|reason| reason.contains("invalid band")));
    }

    #[test]
    fn parse_mix_json_validates_and_clamps_actions() {
        let raw = r#"{
          "actions": [
            {"track": 0, "op": "SetGainDb", "value": 99.0, "reason": "clamp"},
            {"track": 99, "op": "SetGainDb", "value": -3.0, "reason": "unknown"}
          ],
          "summary": "Mixed."
        }"#;
        let parsed = AiMixer::parse_mix_json(raw, &[TrackId(0)]).expect("mix JSON should parse");
        assert_eq!(parsed.summary, "Mixed.");
        assert_eq!(parsed.actions.len(), 1);
        assert_eq!(parsed.actions[0].op, MixActionOp::SetGainDb(12.0));
        assert_eq!(parsed.rejected.len(), 1);
    }

    #[test]
    fn chat_without_key_returns_configuration_help() {
        if env::var("OXIDE_AI_API_KEY").is_ok() {
            return;
        }
        let mixer = AiMixer::new(AiConfig::default());
        let req = AiChatRequest {
            provider: Provider::OpenAiCompatible,
            base_url: None,
            api_key: None,
            model: "gpt-4.1-mini".into(),
            messages: vec![AiChatMessage {
                role: ChatRole::User,
                content: "hello".into(),
            }],
            project: chat_project(),
        };
        let response = mixer.chat(&req).expect("missing key should be reported");
        assert!(response.reply.contains("No API key"));
        assert!(response.actions.is_empty());
    }

    #[test]
    fn chat_calls_endpoint_without_leaking_key_and_validates_reply() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = stream.read(&mut buffer).expect("read request");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&request);
                if let Some(header_end) = text.find("\r\n\r\n") {
                    let headers = &text[..header_end];
                    let content_length = headers
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if request.len() >= header_end + 4 + content_length {
                        break;
                    }
                }
            }
            let text = String::from_utf8_lossy(&request).to_string();
            let content = r#"{"reply":"Lowered gain.","actions":[{"op":"set_track_gain_db","track":0,"gain_db":-2.0},{"op":"set_track_gain_db","track":99,"gain_db":-2.0}]}"#;
            let body = serde_json::json!({
                "choices": [{"message": {"content": content}}]
            })
            .to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream
                .write_all(response.as_bytes())
                .expect("write response");
            text
        });

        let mixer = AiMixer::new(AiConfig::default());
        let req = AiChatRequest {
            provider: Provider::OpenAiCompatible,
            base_url: Some(format!("http://127.0.0.1:{port}/v1")),
            api_key: Some("secret-test-key".into()),
            model: "gpt-4.1-mini".into(),
            messages: vec![AiChatMessage {
                role: ChatRole::User,
                content: "lower the beat".into(),
            }],
            project: chat_project(),
        };
        let response = mixer.chat(&req).expect("mock chat should succeed");
        assert_eq!(response.reply, "Lowered gain.");
        assert_eq!(
            response.actions,
            vec![ChatAction::SetTrackGainDb {
                track: TrackId(0),
                gain_db: -2.0,
            }]
        );
        assert_eq!(response.rejected.len(), 1);
        let raw_request = handle.join().expect("server thread");
        assert!(
            raw_request.contains("authorization: Bearer secret-test-key")
                || raw_request.contains("Authorization: Bearer secret-test-key")
        );
        let body_start = raw_request.find("\r\n\r\n").map(|index| index + 4).unwrap();
        let body = &raw_request[body_start..];
        assert!(!body.contains("secret-test-key"));
        assert!(body.contains("Current 0xide project state"));
        assert!(body.contains("AI SKILLS LIBRARY"));
        assert!(body.contains("SKILL: mixing-workflow"));
        assert!(body.contains("\"response_format\":{\"type\":\"json_object\"}"));
        assert!(body.contains("Beat"));
        assert!(
            !body.contains("\"temperature\""),
            "OpenAI-compatible requests must omit temperature for GPT-5/6/o-series compatibility"
        );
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
                        rejected.push(format!(
                            "Rejected non-finite gain on track #{}",
                            action.track.0
                        ));
                        continue;
                    }
                    *db = db.clamp(-60.0, 12.0);
                }
                MixActionOp::SetSend { amount, .. } => {
                    if !amount.is_finite() {
                        rejected.push(format!(
                            "Rejected non-finite send on track #{}",
                            action.track.0
                        ));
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
                        rejected.push(format!(
                            "Rejected invalid FX order on track #{}",
                            action.track.0
                        ));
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
        // Offline deterministic fallback when no API key is configured for OpenAiCompatible.
        if req.provider == Provider::OpenAiCompatible
            && self.resolve_api_key(req.api_key.as_deref()).is_none()
        {
            return Ok(Self::fallback_mix(req));
        }
        let payload = serde_json::json!({
            "user_prompt": req.user_prompt,
            "tracks": req.tracks,
            "mix_analysis": req.mix_analysis,
        });
        let user_content =
            serde_json::to_string(&payload).map_err(|err| AiError::ParseJson(err.to_string()))?;
        let raw_content = self.complete(
            req.provider,
            req.base_url.as_deref(),
            req.api_key.as_deref(),
            &req.model,
            0.2,
            vec![
                ChatMessage::new("system", MIX_SYSTEM_PROMPT),
                ChatMessage::new("user", user_content),
            ],
        )?;
        let valid_tracks: Vec<TrackId> = req.tracks.iter().map(|track| track.track_id).collect();
        Self::parse_mix_json(&raw_content, &valid_tracks)
    }
}

/// Named instruction sets / recipes for the AI mixing assistant. They give
/// weaker models (e.g. mini/flash tiers) concrete plugin chains, values and
/// JSON action patterns for full mixes instead of vague parameter tweaks.
pub const MIX_RECIPES_PROMPT: &str = r#"MIX RECIPES / INSTRUCTION SETS (use as playbooks; adapt values to analysis and user request, but keep these chains/values as strong defaults; use EXACT kinds and param keys from the catalog):

1) FULL VOCAL CHAIN — default when user asks for "full mix", "vocal mix", "mix my vocal", "make it sound pro":
   Order: Pitch Correct (only if off-key) -> DeBess -> Baxandall/EQ tone -> Air3 -> Pressure5 -> ButterComp2 (optional second serial comp) -> PurestDrive/Tube2 -> kPlate140 (blend 25%) -> optional TapeDelay2 (blend 22%) / ADT (blend 40%).
   Example actions for a vocal track (use actual track id, e.g. 1):
   [
     {"op":"add_plugin","track":1,"kind":104,"params":{"intense":70,"sharp":45,"depth":35,"filter":60,"sense":0}},
     {"op":"add_plugin","track":1,"kind":114,"params":{"bass_db":-1.0,"treble_db":1.5,"bass_frequency_hz":120,"treble_frequency_hz":8000,"output_db":0}},
     {"op":"add_plugin","track":1,"kind":112,"params":{"air":55,"gnd":50}},
     {"op":"add_plugin","track":1,"kind":101,"params":{"pressure":45,"speed":35,"mewines":65,"paw_claw":50,"output":45,"dry_wet":100}},
     {"op":"add_plugin","track":1,"kind":103,"params":{"compress":40,"output":48,"dry_wet":100}},
     {"op":"add_plugin","track":1,"kind":107,"params":{"drive":25}},
     {"op":"add_plugin","track":1,"kind":115,"params":{"decay":50,"pre_delay_ms":12,"damping":50,"low_cut_hz":150,"high_cut_hz":9000,"drive":5,"mix":25}}
   ]
   If the vocal sounds dull add Air3 or Exciter; if harsh add DeBess/MultibandComp; if boomy cut bass with Baxandall or MultibandComp; if pitchy add kind 100 Pitch Correct with {"key_root":0,"scale":1,"retune_speed":0.5,"humanize":0.15,"flex_tune":0.25,"strength":1.0,"formant_preserve":1.0,"consonant_preserve":0.75,"mix":100}.

2) BEAT / INSTRUMENTAL CHAIN — when user asks to mix the beat/instrumental or full song:
   Order: MultibandComp (control lows/mids/highs) -> ButterComp2 (glue) -> ToTape6 or PurestDrive (warmth/tape) -> Baxandall/Air3 (tone).
   Example actions (track 0):
   [
     {"op":"add_plugin","track":0,"kind":106,"params":{"low_crossover_hz":140,"high_crossover_hz":4500,"low_threshold_db":-30,"low_ratio":3,"low_attack_ms":15,"low_release_ms":180,"low_makeup_db":1,"mid_threshold_db":-26,"mid_ratio":2.5,"mid_attack_ms":10,"mid_release_ms":140,"mid_makeup_db":1,"high_threshold_db":-24,"high_ratio":3,"high_attack_ms":4,"high_release_ms":100,"high_makeup_db":0.5,"mix":100}},
     {"op":"add_plugin","track":0,"kind":103,"params":{"compress":35,"output":48,"dry_wet":100}},
     {"op":"add_plugin","track":0,"kind":109,"params":{"input_db":4,"soften":45,"head_bump":60,"flutter":18,"output_db":-1,"mix":100}},
     {"op":"add_plugin","track":0,"kind":114,"params":{"bass_db":1.5,"treble_db":1.0,"bass_frequency_hz":120,"treble_frequency_hz":8000,"output_db":0}}
   ]

3) RAP / TRAP VOCAL — aggressive, upfront, dense:
   DeBess -> Pressure5 -> Compresaturator -> Spiral2 -> ADT/ChorusEnsemble (width) -> TapeDelay2 (short rhythmic throw, mix 22%).
   Values: DeBess {"intense":75,"sharp":50,"depth":35,"filter":60,"sense":0}; Pressure5 {"pressure":55,"speed":45,"mewines":70,"paw_claw":55,"output":43,"dry_wet":100}; Compresaturator {"drive_db":7,"clamp":60,"expand":1250,"output":88,"mix":100}; Spiral2 {"input":65,"highpass":15,"presence":55,"output":90,"mix":90}; ADT {"delay_ms":28,"detune_cents":10,"wow":20,"flutter":12,"stereo_width":70,"mix":35}; TapeDelay2 {"sync":1,"subdivision":1,"feedback":22,"drive":25,"wow_flutter":16,"low_cut_hz":150,"high_cut_hz":6000,"stereo_mode":1,"mix":22}.

4) POP / BALLAD VOCAL — smooth, warm, spacious:
   DeBess -> ButterComp2 -> VariMu -> Tube2 -> Verbity2 -> optional ChorusEnsemble.
   Values: ButterComp2 {"compress":45,"output":48,"dry_wet":100}; VariMu {"intensity":45,"speed":40,"output":90,"dry_wet":100}; Tube2 {"input":60,"tube":45}; Verbity2 {"room_size":50,"decay":55,"damping":50,"pre_delay_ms":15,"low_cut_hz":150,"high_cut_hz":9000,"width":100,"mix":25}; ChorusEnsemble {"rate_hz":0.8,"depth_ms":4,"delay_ms":14,"voices":3,"stereo_width":75,"mix":35}.

5) PODCAST / SPOKEN WORD:
   DeBess -> ButterComp2 -> MultibandComp (gentle) -> Exciter -> Baxandall.
   Values: DeBess {"intense":55,"sharp":45,"depth":30,"filter":55,"sense":0}; ButterComp2 {"compress":55,"output":48,"dry_wet":100}; Exciter {"freq":60,"excite":25}; Baxandall {"bass_db":-1,"treble_db":1.5,"bass_frequency_hz":120,"treble_frequency_hz":8000,"output_db":0}.

6) TARGETED FIXES (when user names a single issue):
   - harsh/sibilant vocal -> kind 104 DeBess (intense 70, sharp 45, depth 35) + optional 106 MultibandComp (high band -28 dB threshold, ratio 4)
   - thin/dull vocal -> 112 Air3 {"air":60,"gnd":50} + 113 Exciter {"freq":65,"excite":30}
   - muddy/boomy vocal -> 114 Baxandall {"bass_db":-2.5,"treble_db":0.5} or 106 MultibandComp low band threshold -32 ratio 4
   - uneven dynamics -> 101 Pressure5 or 103 ButterComp2 or 105 Compresaturator with the values above
   - needs space/hall -> 115 kPlate140 or 116 Verbity2 (mix 25%) ; slap/echo -> 117 TapeDelay2 (mix 22%)
   - wide backing vocal/double -> 118 ChorusEnsemble (mix 35%) or 119 ADT (mix 40%)
   - out-of-tune vocal -> 100 Pitch Correct (values above)

CRITICAL EXECUTION RULES:
- When user asks for a full mix or "mix my song", emit actions for BOTH Beat (track 0) and Vocal (track 1) (or actual track ids/names in project state), using recipe 2 for Beat and recipe 1/3/4 for Vocal; do not only tweak legacy VocalChainParams.
- Check track.plugins in the project state first: if the same kind is already present on that track, use set_plugin_params on its instance id instead of adding a duplicate (serial comps should be different kinds like Pressure5 + ButterComp2).
- Prefer params as named objects (key -> number); always include concrete musical values, never neutral mix=0 or dry_wet=0, never leave params empty for effect plugins when a starter is listed.
- Keep 3-7 plugins per track; explain the main choices in 1-3 short sentences in "reply". Return valid JSON only.
"#;

/// Embedded music-production skills supplied to the conversational AI.
pub const AI_SKILLS: &[(&str, &str)] = &[
    (
        "mixing-workflow",
        include_str!("../skills/mixing-workflow.md"),
    ),
    ("vocal-mix", include_str!("../skills/vocal-mix.md")),
    (
        "hiphop-trap-mix",
        include_str!("../skills/hiphop-trap-mix.md"),
    ),
    (
        "mastering-delivery",
        include_str!("../skills/mastering-delivery.md"),
    ),
];

/// Builds the system message with the embedded skills library.
pub fn ai_skills_prompt() -> String {
    let mut out = String::from(
        "AI SKILLS LIBRARY (reference guidance; the catalog, project state, mix recipes and execution rules above take precedence when they are more specific):\n",
    );
    for (name, body) in AI_SKILLS {
        out.push_str("\n\n===== SKILL: ");
        out.push_str(name);
        out.push_str(" =====\n");
        out.push_str(body);
    }
    out
}

/// Concise catalog summary of the 0xide Plugin Suite for AI system prompts.
pub fn plugin_catalog_prompt_summary() -> String {
    let mut out = String::from(
        "0xide Plugin Suite catalog (kind: name [category] — use_cases; params key=default[min..max,taper]):\n",
    );
    for desc in shared::plugins::PLUGIN_CATALOG {
        out.push_str(&format!(
            "- {}: {} [{}] — {}\n  params: ",
            desc.kind, desc.name, desc.category, desc.use_cases
        ));
        for (i, param) in desc.params.iter().enumerate() {
            if i > 0 {
                out.push_str("; ");
            }
            out.push_str(&format!(
                "{}={}[{}..{},{}]",
                param.key, param.default, param.min, param.max, param.taper
            ));
        }
        out.push_str(" | starter: ");
        if let Some(starter) = shared::plugins::recommended_start_params(desc.kind) {
            let mut first = true;
            for (param, &value) in desc.params.iter().zip(&starter) {
                if (value - param.default).abs() > 1.0e-6 {
                    if !first {
                        out.push_str(", ");
                    }
                    out.push_str(&format!("{}={}", param.key, value));
                    first = false;
                }
            }
            if first {
                out.push_str("defaults ok");
            }
        }
        out.push('\n');
    }
    out
}

/// Resolves an AI plugin parameter payload (full/partial numeric array or
/// named object map) against the plugin kind descriptor. Missing entries keep
/// `base` values (or descriptor defaults for a new instance); all values are
/// clamped with the shared catalog rules.
pub fn resolve_plugin_params(
    kind: u16,
    base: Option<&[f32]>,
    input: &PluginParamsInput,
) -> Result<Vec<f32>, String> {
    let desc =
        shared::plugins::descriptor(kind).ok_or_else(|| format!("unknown plugin kind {kind}"))?;
    let len = desc.params.len();
    let mut values: Vec<f32> = match base {
        Some(existing) if existing.len() == len => existing.to_vec(),
        Some(_) => {
            return Err(format!(
                "existing params for {} have the wrong length",
                desc.name
            ))
        }
        None => shared::plugins::recommended_start_params(kind)
            .or_else(|| shared::plugins::default_params(kind))
            .ok_or_else(|| format!("unknown plugin kind {kind}"))?,
    };
    match input {
        PluginParamsInput::List(list) => {
            if list.len() > len {
                return Err(format!(
                    "too many params for {} ({} > {len})",
                    desc.name,
                    list.len()
                ));
            }
            for (slot, &value) in list.iter().enumerate() {
                values[slot] = value;
            }
        }
        PluginParamsInput::Map(map) => {
            for (key, &value) in map {
                let normalized = key.trim().to_ascii_lowercase().replace([' ', '-'], "_");
                let index = desc
                    .params
                    .iter()
                    .position(|p| {
                        p.key.eq_ignore_ascii_case(&normalized)
                            || p.name
                                .to_ascii_lowercase()
                                .replace([' ', '-'], "_")
                                == normalized
                    })
                    .or_else(|| key.trim().parse::<usize>().ok().filter(|&i| i < len))
                    .ok_or_else(|| {
                        let valid: Vec<&str> =
                            desc.params.iter().map(|p| p.key).collect();
                        format!(
                            "unknown param '{key}' for {} (valid: {})",
                            desc.name,
                            valid.join(", ")
                        )
                    })?;
                values[index] = value;
            }
        }
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(format!("non-finite parameter value for {}", desc.name));
    }
    shared::plugins::clamp_params(kind, &values)
        .ok_or_else(|| format!("unknown plugin kind {kind}"))
}

/// Validates and clamps a plugin parameter vector against the shared catalog descriptor.
pub fn validate_plugin_params(kind: u16, params: &[f32]) -> Result<Vec<f32>, String> {
    let desc =
        shared::plugins::descriptor(kind).ok_or_else(|| format!("unknown plugin kind {kind}"))?;
    if params.len() > shared::plugins::MAX_PLUGIN_PARAMS {
        return Err(format!(
            "too many params for {} ({} > {})",
            desc.name,
            params.len(),
            shared::plugins::MAX_PLUGIN_PARAMS
        ));
    }
    if params.iter().any(|v| !v.is_finite()) {
        return Err(format!("non-finite parameter value for {}", desc.name));
    }
    shared::plugins::clamp_params(kind, params)
        .ok_or_else(|| format!("unknown plugin kind {kind}"))
}

#[cfg(test)]
mod chat_recovery_tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use shared::AiChatMessage;

    use super::*;
    use crate::tests::chat_project;

    #[test]
    fn reply_claiming_applied_actions_without_actions_is_retried_and_cleaned() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let contents = [
                r#"{"reply":"Done.\n\n[Applied actions: added DeBess on track 1]","actions":[]}"#,
                r#"{"reply":"Am adăugat DeBess.","actions":[{"op":"add_plugin","track":1,"kind":104}]}"#,
            ];
            for content in contents {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                loop {
                    let read = stream.read(&mut buffer).expect("read request");
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&request);
                    if let Some(header_end) = text.find("\r\n\r\n") {
                        let headers = &text[..header_end];
                        let content_length = headers
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        if request.len() >= header_end + 4 + content_length {
                            break;
                        }
                    }
                }
                let body = serde_json::json!({
                    "choices": [{"message": {"content": content}}]
                })
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream
                    .write_all(response.as_bytes())
                    .expect("write response");
            }
        });
        let mixer = AiMixer::new(AiConfig::default());
        let req = AiChatRequest {
            provider: Provider::OpenAiCompatible,
            base_url: Some(format!("http://127.0.0.1:{port}/v1")),
            api_key: Some("test-key".into()),
            model: "deepseek".into(),
            messages: vec![AiChatMessage {
                role: ChatRole::User,
                content: "adauga DeBess pe vocal".into(),
            }],
            project: chat_project(),
        };
        let response = mixer.chat(&req).expect("mock chat should recover actions");
        handle.join().expect("server thread");
        assert_eq!(response.reply, "Am adăugat DeBess.");
        assert_eq!(response.actions.len(), 1);
        assert!(matches!(
            response.actions[0],
            ChatAction::AddPlugin { track: TrackId(1), .. }
        ));
        assert!(response.rejected.is_empty());
    }

    #[test]
    fn strips_fake_applied_actions_markers() {
        assert!(reply_claims_applied_actions("x [Applied actions: a]"));
        assert_eq!(
            strip_inline_applied_actions("Salut.\n\n[Applied actions: x; y]\n"),
            "Salut."
        );
        assert_eq!(strip_inline_applied_actions("Text normal."), "Text normal.");
    }
}

#[cfg(test)]
mod plugin_suite_ai_tests {
    use super::*;

    #[test]
    fn skills_library_covers_mix_vocal_trap_and_mastering() {
        assert_eq!(AI_SKILLS.len(), 4);
        let prompt = ai_skills_prompt();
        for (name, body) in AI_SKILLS {
            assert!(!body.trim().is_empty(), "skill {name} must not be empty");
            assert!(prompt.contains(&format!("SKILL: {name}")));
        }
        assert!(prompt.contains("DeBess"));
        assert!(prompt.contains("Pressure5"));
        assert!(prompt.contains("trap"));
        assert!(prompt.contains("-14 LUFS"));
        assert!(prompt.contains("-1 dBTP"));
    }

    #[test]
    fn catalog_summary_lists_all_twenty_plugins() {
        let summary = plugin_catalog_prompt_summary();
        assert!(summary.contains("100: Pitch Correct"));
        assert!(summary.contains("114: Baxandall"));
        assert!(summary.contains("119: ADT"));
        assert!(summary.contains("pressure=0[0..100,linear]"));
        assert!(summary.contains("starter: pressure=45, speed=35"));
        assert_eq!(summary.lines().count(), 41);
        assert!(CHAT_SYSTEM_PROMPT.contains("add_plugin"));
        assert!(CHAT_SYSTEM_PROMPT.contains("set_plugin_params"));
    }

    #[test]
    fn recipes_prompt_mentions_all_key_recipes_and_plugins() {
        assert!(MIX_RECIPES_PROMPT.contains("FULL VOCAL CHAIN"));
        assert!(MIX_RECIPES_PROMPT.contains("BEAT / INSTRUMENTAL CHAIN"));
        assert!(MIX_RECIPES_PROMPT.contains("add_plugin"));
        assert!(MIX_RECIPES_PROMPT.contains("MultibandComp"));
        assert!(MIX_RECIPES_PROMPT.contains("kPlate140"));
        assert!(MIX_RECIPES_PROMPT.contains("TapeDelay2"));
        // Spatial insert defaults must stay usable as inserts (not 100% wet).
        let plate = shared::plugins::recommended_start_params(
            shared::plugins::PLUGIN_KIND_KPLATE140,
        )
        .unwrap();
        assert!(plate[6] < 50.0);
    }

    #[test]
    fn parses_and_validates_named_plugin_param_maps() {
        let raw = r#"{
          "reply": "Added Pressure5 and tweaked it.",
          "actions": [
            {"op":"add_plugin","track":0,"kind":101,"params":{"Pressure":35,"speed":45,"bogus":1}},
            {"op":"add_plugin","track":0,"kind":101,"params":{"pressure":35,"speed":45}},
            {"op":"set_plugin_params","track":0,"instance":1,"params":{"output":60}}
          ]
        }"#;
        let parsed = AiMixer::parse_chat_json(raw).expect("map params should deserialize");
        let mut project = shared::ProjectContext {
            bpm: 120.0,
            tracks: vec![shared::ProjectTrackContext {
                id: TrackId(0),
                name: "Beat".into(),
                kind: TrackKind::Audio,
                enabled: true,
                mute: false,
                solo: false,
                gain_db: 1.0,
                reverb_send: 0.0,
                delay_send: 0.0,
                params: VocalChainParams::default(),
                order: [0, 1, 2, 3, 4],
                device_enabled: [false; 7],
                plugins: vec![shared::plugins::PluginInstanceSettings {
                    id: 1,
                    kind: shared::plugins::PLUGIN_KIND_PRESSURE5,
                    enabled: true,
                    params: shared::plugins::default_params(
                        shared::plugins::PLUGIN_KIND_PRESSURE5,
                    )
                    .unwrap(),
                }],
                clips: vec![],
                analysis: None,
            }],
        };
        let (accepted, rejected) = AiMixer::validate_chat_actions(parsed.actions, &project);
        assert_eq!(rejected.len(), 1, "unknown param key should reject only its action");
        assert_eq!(accepted.len(), 2);
        match &accepted[0] {
            ChatAction::AddPlugin {
                params: Some(PluginParamsInput::List(values)),
                ..
            } => {
                assert_eq!(values[0], 35.0);
                assert_eq!(values[1], 45.0);
                assert_eq!(values.len(), 6);
            }
            other => panic!("expected normalized add_plugin list, got {other:?}"),
        }
        match &accepted[1] {
            ChatAction::SetPluginParams {
                params: PluginParamsInput::List(values),
                ..
            } => {
                // Pressure5 output is param index 4; existing other params kept.
                assert_eq!(values[4], 60.0);
                assert_eq!(values[0], 0.0);
            }
            other => panic!("expected normalized set_plugin_params list, got {other:?}"),
        }
        let json = serde_json::to_value(&accepted[0]).unwrap();
        assert!(json["params"].is_array(), "response params must be a numeric array");

        let parsed_omitted = AiMixer::parse_chat_json(
            r#"{"reply":"Add Pressure5","actions":[{"op":"add_plugin","track":0,"kind":101}]}"#,
        )
        .expect("add_plugin without params parses");
        let (accepted, rejected) = AiMixer::validate_chat_actions(parsed_omitted.actions, &project);
        assert!(rejected.is_empty());
        match &accepted[0] {
            ChatAction::AddPlugin {
                params: Some(PluginParamsInput::List(values)),
                ..
            } => {
                let starter = shared::plugins::recommended_start_params(
                    shared::plugins::PLUGIN_KIND_PRESSURE5,
                )
                .unwrap();
                assert_eq!(values, &starter);
                assert_eq!(values[0], 45.0);
            }
            other => panic!("expected starter list, got {other:?}"),
        }
        // Keep project mutable check unused warning away in future changes.
        project.bpm = 120.0;
    }

    #[test]
    fn strips_fake_applied_actions_markers() {
        assert!(reply_claims_applied_actions("x [Applied actions: a]"));
        assert_eq!(
            strip_inline_applied_actions("Salut.\n\n[Applied actions: x; y]\n"),
            "Salut."
        );
        assert_eq!(strip_inline_applied_actions("Text normal."), "Text normal.");
    }

    #[test]
    fn validate_plugin_params_clamps_and_rejects_invalid() {
        assert!(validate_plugin_params(999, &[0.0]).is_err());
        assert!(
            validate_plugin_params(shared::plugins::PLUGIN_KIND_PRESSURE5, &[f32::NAN]).is_err()
        );
        let mut raw =
            shared::plugins::default_params(shared::plugins::PLUGIN_KIND_PRESSURE5).unwrap();
        raw[0] = 999.0;
        raw[1] = -50.0;
        let clamped = validate_plugin_params(shared::plugins::PLUGIN_KIND_PRESSURE5, &raw)
            .expect("valid pressure5 params");
        assert!(shared::plugins::params_in_range(
            shared::plugins::PLUGIN_KIND_PRESSURE5,
            &clamped
        ));
    }
}
