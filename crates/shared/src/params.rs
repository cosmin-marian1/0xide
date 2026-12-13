use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqBand {
    pub freq_hz: f32, // clamp: 20.0 ..= 20_000.0
    pub gain_db: f32, // clamp: -18.0 ..= 18.0
    pub q: f32,       // clamp: 0.3 ..= 12.0
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VocalChainParams {
    pub bypass: bool,
    pub hpf_hz: f32,         // clamp: 20.0 ..= 250.0
    pub gate_thresh_db: f32, // clamp: -80.0 ..= -10.0
    pub eq_bands: [EqBand; 6],
    pub deess_freq_hz: f32,      // clamp: 4_000.0 ..= 10_000.0
    pub deess_thresh_db: f32,    // clamp: -40.0 ..= 0.0
    pub comp_thresh_db: f32,     // clamp: -48.0 ..= 0.0
    pub comp_ratio: f32,         // clamp: 1.0 ..= 12.0
    pub comp_attack_ms: f32,     // clamp: 1.0 ..= 100.0
    pub comp_release_ms: f32,    // clamp: 20.0 ..= 500.0
    pub comp_makeup_db: f32,     // clamp: -6.0 ..= 18.0
    pub sat_drive: f32,          // clamp: 0.0 ..= 1.0
    pub sat_mix: f32,            // clamp: 0.0 ..= 1.0
    pub limiter_ceiling_db: f32, // clamp: -6.0 ..= -0.1
}

impl Default for VocalChainParams {
    fn default() -> Self {
        Self {
            bypass: false,
            eq_bands: [250.0, 500.0, 1_000.0, 2_500.0, 5_000.0, 10_000.0].map(|freq_hz| EqBand {
                freq_hz,
                gain_db: 0.0,
                q: 1.0,
                enabled: true,
            }),
            hpf_hz: 20.0,
            gate_thresh_db: -60.0,
            deess_freq_hz: 6500.0,
            deess_thresh_db: 0.0,
            comp_thresh_db: -18.0,
            comp_ratio: 2.0,
            comp_attack_ms: 10.0,
            comp_release_ms: 100.0,
            comp_makeup_db: 0.0,
            sat_drive: 0.0,
            sat_mix: 0.0,
            limiter_ceiling_db: -1.0,
        }
    }
}

impl VocalChainParams {
    pub fn clamped(&self) -> Self {
        let mut params = *self;
        params.hpf_hz = clamp(params.hpf_hz, 20.0, 250.0, 20.0);
        params.gate_thresh_db = clamp(params.gate_thresh_db, -80.0, -10.0, -60.0);
        params.deess_freq_hz = clamp(params.deess_freq_hz, 4_000.0, 10_000.0, 6500.0);
        params.deess_thresh_db = clamp(params.deess_thresh_db, -40.0, 0.0, 0.0);
        params.comp_thresh_db = clamp(params.comp_thresh_db, -48.0, 0.0, -18.0);
        params.comp_ratio = clamp(params.comp_ratio, 1.0, 12.0, 2.0);
        params.comp_attack_ms = clamp(params.comp_attack_ms, 1.0, 100.0, 10.0);
        params.comp_release_ms = clamp(params.comp_release_ms, 20.0, 500.0, 100.0);
        params.comp_makeup_db = clamp(params.comp_makeup_db, -6.0, 18.0, 0.0);
        params.sat_drive = clamp(params.sat_drive, 0.0, 1.0, 0.0);
        params.sat_mix = clamp(params.sat_mix, 0.0, 1.0, 0.0);
        params.limiter_ceiling_db = clamp(params.limiter_ceiling_db, -6.0, -0.1, -1.0);
        for band in &mut params.eq_bands {
            band.freq_hz = clamp(band.freq_hz, 20.0, 20_000.0, 1000.0);
            band.gain_db = clamp(band.gain_db, -18.0, 18.0, 0.0);
            band.q = clamp(band.q, 0.3, 12.0, 1.0);
        }
        params
    }
}

fn clamp(value: f32, min: f32, max: f32, default: f32) -> f32 {
    if value.is_nan() {
        default
    } else {
        value.clamp(min, max)
    }
}
