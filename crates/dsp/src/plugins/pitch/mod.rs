//! Pitch correction core (P01).

mod detector;
mod plugin;

pub use detector::{PitchDetection, PitchDetector};
pub use plugin::{PitchCorrectPlugin, LATENCY_SAMPLES as PITCH_CORRECT_LATENCY_SAMPLES};
