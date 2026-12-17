pub mod ai;
pub mod analysis;
pub mod engine;
pub mod params;

pub use ai::{
    AiChatMessage, AiChatRequest, AiChatResponse, AiEngineerRequest, AiEngineerResponse,
    AiMixRequest, AiMixResponse, ChainParamsPatch, ChatAction, ChatRole, EqBandPatch, MixAction,
    MixActionOp, PluginParamsInput, ProjectClipContext, ProjectContext, ProjectTrackContext,
    Provider, TrackAnalysisEntry,
};
pub use analysis::AudioAnalysisReport;
pub use engine::{
    AuxBus, ClipId, EngineCommand, MeterSnapshot, TrackId, TrackKind, TrackMeter, WaveformPeaks,
    MAX_TRACKS, MAX_WAVEFORM_PEAKS,
};
pub use params::{EqBand, VocalChainParams};

#[cfg(test)]
mod tests {
    use serde::{de::DeserializeOwned, Serialize};

    use super::*;

    fn round_trip<T: Serialize + DeserializeOwned + PartialEq>(value: T) {
        let json = serde_json::to_string(&value).unwrap();
        assert!(value == serde_json::from_str(&json).unwrap());
    }

    #[test]
    fn contracts_round_trip() {
        let params = VocalChainParams::default();
        let analysis = AudioAnalysisReport {
            sample_rate: 48_000,
            duration_sec: 5.0,
            integrated_lufs: -18.0,
            true_peak_db: -2.0,
            rms_db: -20.0,
            crest_factor_db: 18.0,
            noise_floor_db: -70.0,
            band_sub_db: -40.0,
            band_mud_db: -30.0,
            band_boxy_db: -28.0,
            band_presence_db: -26.0,
            band_sibilance_db: -35.0,
            band_air_db: -36.0,
        };
        round_trip(params.eq_bands[0]);
        round_trip(params);
        round_trip(analysis.clone());
        round_trip(EngineCommand::UpdateVocalParams(params));
        let track = TrackId(2);
        round_trip(track);
        round_trip(EngineCommand::AddTrack {
            id: track,
            name: "Track 3".into(),
            kind: TrackKind::Vocal,
        });
        round_trip(EngineCommand::RemoveTrack(track));
        round_trip(EngineCommand::StartTrackRecord(track));
        round_trip(EngineCommand::SetInputMonitoring(false));
        round_trip(EngineCommand::SetTrackKind(track, TrackKind::Audio));
        round_trip(EngineCommand::SetTrackGainDb(track, -3.0));
        round_trip(EngineCommand::SetTrackSend(track, AuxBus::Reverb, 0.3));
        round_trip(EngineCommand::SetTrackName(track, "Lead".into()));
        round_trip(EngineCommand::SetTrackSend(track, AuxBus::Delay, 0.5));
        round_trip(EngineCommand::SetTrackMute(track, true));
        round_trip(EngineCommand::SetTrackSolo(track, true));
        round_trip(EngineCommand::SetTrackParams(track, params));
        round_trip(EngineCommand::SetTrackOrder(track, [1, 0, 2, 3, 4]));
        round_trip(EngineCommand::SetTrackDeviceEnabled(track, [true; 7]));
        round_trip(EngineCommand::LoadClip(track, "clip.wav".into()));
        round_trip(EngineCommand::Seek(1.0));
        round_trip(EngineCommand::ClearClip(track));
        round_trip(EngineCommand::SetClipTrim(track, 1.0, 2.0));
        round_trip(EngineCommand::DeleteClipRange(track, 1.0, 2.0));
        round_trip(EngineCommand::SetTrackEnabled(track, false));
        round_trip(MeterSnapshot {
            vocal_peak_l: 0.1,
            vocal_peak_r: 0.2,
            beat_peak_l: 0.3,
            beat_peak_r: 0.4,
            comp_gr_db: -2.0,
            playhead_sec: 1.0,
            is_playing: true,
            is_recording: false,
            ..MeterSnapshot::default()
        });
        round_trip(Provider::OpenAiCompatible);
        round_trip(AiEngineerRequest {
            provider: Provider::Ollama,
            base_url: None,
            api_key: None,
            model: "test".into(),
            user_prompt: "test".into(),
            current_params: params,
            analysis,
        });
        round_trip(AiEngineerResponse {
            suggested_params: params,
            explanation: "test".into(),
        });
    }

    #[test]
    fn clamps_out_of_range_and_nonfinite_values() {
        let defaults = VocalChainParams::default();
        assert_eq!(defaults.clamped(), defaults);
        let mut params = VocalChainParams {
            hpf_hz: f32::INFINITY,
            comp_ratio: f32::NAN,
            limiter_ceiling_db: f32::NEG_INFINITY,
            ..defaults
        };
        params.eq_bands[0].gain_db = 30.0;
        let clamped = params.clamped();
        assert_eq!(clamped.hpf_hz, 250.0);
        assert_eq!(clamped.comp_ratio, defaults.comp_ratio);
        assert_eq!(clamped.limiter_ceiling_db, -6.0);
        assert_eq!(clamped.eq_bands[0].gain_db, 18.0);
    }
}

pub mod plugins;
