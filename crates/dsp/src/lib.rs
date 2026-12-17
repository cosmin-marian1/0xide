//! # `dsp` — 0xide stock vocal chain
//!
//! Signal path (in order): **HPF → Gate → 6-band EQ → De-esser → Compressor → Saturation → Limiter**.
//!
//! Rules honoured here (see `plan/RULES.md` §3):
//! * no allocation, no locks, no I/O on the audio path — every `process_*` call is
//!   allocation-free; all state lives in [`VocalChain`] and is sized at construction;
//! * every parameter setter is clamped internally, so a bad value cannot produce
//!   inf/NaN or blow a speaker (defence in depth: `ai-mixer` clamps too);
//! * one numeric unit test per effect.

mod analyzer;
#[cfg(test)]
mod alloc_probe;
mod biquad;
mod chain;
mod comp;
mod deess;
mod delay;
mod envelope;
mod eq_response;
mod gate;
mod limiter;
pub mod plugins;
pub mod presets;
mod reverb;
mod sat;
mod spectrum;

pub use analyzer::Analyzer;
pub use biquad::Biquad;
pub use chain::{is_valid_order, ChainMeters, Device, VocalChain, DEFAULT_ORDER, DEVICES};
pub use delay::Delay;
pub use eq_response::eq_response_db;
pub use reverb::Reverb;
pub use spectrum::{SpectrumAnalyzer, SPECTRUM_BINS, SPECTRUM_FFT_SIZE};
pub use presets::{neutral, vocal};
pub use shared::{EqBand, VocalChainParams};

/// Sample rate used when the caller passes a non-finite or non-positive value.
const FALLBACK_SAMPLE_RATE: f32 = 48_000.0;

/// NaN/inf reaching a stage would poison every filter downstream (`0 * inf` is
/// NaN), so non-finite input is replaced by silence. Cheap and branch-predictable.
#[inline]
pub(crate) fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[inline]
pub(crate) fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline]
pub(crate) fn lin_to_db(lin: f32) -> f32 {
    20.0 * lin.abs().max(1.0e-9).log10()
}
