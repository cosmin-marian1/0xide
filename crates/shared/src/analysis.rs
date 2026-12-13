use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioAnalysisReport {
    pub sample_rate: u32,
    pub duration_sec: f32,
    pub integrated_lufs: f32,
    pub true_peak_db: f32,
    pub rms_db: f32,
    pub crest_factor_db: f32,
    pub noise_floor_db: f32,
    // Energie medie relativă pe benzi (dB):
    pub band_sub_db: f32,       // 20–80 Hz
    pub band_mud_db: f32,       // 180–400 Hz
    pub band_boxy_db: f32,      // 400–900 Hz
    pub band_presence_db: f32,  // 2–5 kHz
    pub band_sibilance_db: f32, // 5–9 kHz
    pub band_air_db: f32,       // 10–16 kHz
}
