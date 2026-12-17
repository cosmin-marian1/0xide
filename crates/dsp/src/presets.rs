//! Ready-made parameter sets.
//!
//! The contract's `VocalChainParams::default()` is the starting preset:
//! gate threshold -60 dB, 2:1 compression at -18 dB threshold and flat EQ.
//! [`neutral()`] is the truly level-neutral chain (1:1 compression, gate
//! disabled by threshold, flat EQ, no saturation, limiter only protecting the
//! ceiling). [`vocal()`] is the "stock mix" preset the plan promises by
//! default: usable on a close-mic vocal without touching anything.

use shared::{EqBand, VocalChainParams};

/// Truly neutral: no gate action, no EQ, no compression, no saturation, the
/// de-esser off and the limiter only protecting the ceiling.
pub fn neutral() -> VocalChainParams {
    let mut p = VocalChainParams {
        hpf_hz: 20.0,
        gate_thresh_db: -80.0,
        deess_thresh_db: 0.0,
        comp_thresh_db: 0.0,
        comp_ratio: 1.0,
        comp_makeup_db: 0.0,
        sat_drive: 0.0,
        sat_mix: 0.0,
        ..VocalChainParams::default()
    };
    for band in p.eq_bands.iter_mut() {
        band.gain_db = 0.0;
    }
    p
}

/// Stock vocal preset: rumble cut, gentle 3:1 compression with make-up, a
/// working de-esser, and a touch of saturation at -1 dBFS ceiling.
pub fn vocal() -> VocalChainParams {
    VocalChainParams {
        hpf_hz: 80.0,
        gate_thresh_db: -55.0,
        eq_bands: [
            EqBand {
                freq_hz: 120.0,
                gain_db: -2.0,
                q: 1.0,
                enabled: false,
            },
            EqBand {
                freq_hz: 300.0,
                gain_db: -1.5,
                q: 1.0,
                enabled: true,
            },
            EqBand {
                freq_hz: 900.0,
                gain_db: -1.0,
                q: 1.2,
                enabled: true,
            },
            EqBand {
                freq_hz: 3_000.0,
                gain_db: 1.5,
                q: 1.0,
                enabled: true,
            },
            EqBand {
                freq_hz: 6_000.0,
                gain_db: 0.0,
                q: 1.0,
                enabled: false,
            },
            EqBand {
                freq_hz: 12_000.0,
                gain_db: 1.0,
                q: 1.0,
                enabled: true,
            },
        ],
        deess_freq_hz: 6_500.0,
        deess_thresh_db: -24.0,
        comp_thresh_db: -18.0,
        comp_ratio: 3.0,
        comp_attack_ms: 10.0,
        comp_release_ms: 120.0,
        comp_makeup_db: 4.0,
        sat_drive: 0.15,
        sat_mix: 0.10,
        limiter_ceiling_db: -1.0,
        ..VocalChainParams::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db_to_lin, Analyzer, VocalChain};
    use std::f32::consts::PI;

    const FS: f32 = 48_000.0;

    fn sine(amp: f32, freq: f32, secs: f32) -> Vec<f32> {
        let n = (FS * secs) as usize;
        (0..n)
            .map(|i| amp * (2.0 * PI * freq * i as f32 / FS).sin())
            .collect()
    }

    #[test]
    fn neutral_is_level_neutral_below_the_ceiling() {
        let mut chain = VocalChain::new(FS);
        chain.set_params(&neutral());
        let mut buf = sine(db_to_lin(-20.0), 1_000.0, 0.5);
        let mut analyzer = Analyzer::new(FS as u32);
        let before = analyzer.analyze(&buf).rms_db;
        chain.process_mono(&mut buf);
        let after = analyzer.analyze(&buf).rms_db;
        assert!(
            (after - before).abs() < 0.5,
            "neutral changed level: {before} → {after}"
        );
    }

    #[test]
    fn vocal_preset_keeps_loudness_and_limits() {
        let mut chain = VocalChain::new(FS);
        chain.set_params(&vocal());
        let mut buf = sine(db_to_lin(-12.0), 500.0, 1.0);
        let mut analyzer = Analyzer::new(FS as u32);
        let before = analyzer.analyze(&buf);
        chain.process_mono(&mut buf);
        let after = analyzer.analyze(&buf);
        // "Stock mix by default": within 2 dB of the input loudness…
        assert!(
            (after.integrated_lufs - before.integrated_lufs).abs() < 2.0,
            "LUFS {} → {}",
            before.integrated_lufs,
            after.integrated_lufs
        );
        // …and never above the ceiling.
        assert!(
            after.true_peak_db <= db_to_lin(-1.0).log10() * 20.0 + 1.0e-3 + 0.1,
            "tp = {}",
            after.true_peak_db
        );
    }

    #[test]
    fn presets_are_already_clamped() {
        for p in [neutral(), vocal()] {
            assert_eq!(p.clamped(), p);
        }
    }

    #[test]
    fn default_is_not_the_neutral_preset() {
        // The shared contract default carries gate/comp settings; only
        // `neutral()` is truly level-neutral (documented in the module header).
        let default = VocalChainParams::default();
        let neutral = neutral();
        assert_ne!(default, neutral);
        assert_ne!(default.gate_thresh_db, neutral.gate_thresh_db);
        assert_ne!(default.comp_ratio, neutral.comp_ratio);
        assert_eq!(neutral.gate_thresh_db, -80.0);
        assert_eq!(neutral.comp_ratio, 1.0);
        assert_eq!(neutral.comp_thresh_db, 0.0);
    }
}
