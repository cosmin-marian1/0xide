//! EQ magnitude response for the Rack spectrum overlay.
//!
//! Control path only: builds the six peaking biquads from the same
//! [`Biquad::set_peaking`] coefficients used by [`VocalChain`] and evaluates
//! their combined magnitude response at the requested frequencies. Disabled
//! bands (and bands with zero gain) are unity; non-finite parameters are
//! sanitized so hostile input cannot leak NaN into the UI curve.

use crate::biquad::Biquad;
use crate::chain::EQ_BANDS;
use crate::FALLBACK_SAMPLE_RATE;
use shared::VocalChainParams;

/// Combined peaking-EQ magnitude response in dB (0 dB = unity) at each
/// frequency in `frequencies_hz`. Output length always equals input length.
pub fn eq_response_db(
    params: &VocalChainParams,
    sample_rate: f32,
    frequencies_hz: &[f32],
) -> Vec<f32> {
    let fs = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
        sample_rate
    } else {
        FALLBACK_SAMPLE_RATE
    };
    let mut bands = [Biquad::identity(); EQ_BANDS];
    for (band, bq) in params.eq_bands.iter().zip(bands.iter_mut()) {
        if !band.enabled {
            continue;
        }
        if !band.freq_hz.is_finite() || !band.gain_db.is_finite() || !band.q.is_finite() {
            continue;
        }
        let freq = band.freq_hz.clamp(10.0, 0.45 * fs);
        let q = band.q.clamp(0.1, 50.0);
        let gain_db = band.gain_db.clamp(-48.0, 48.0);
        bq.set_peaking(fs, freq, q, gain_db);
    }

    frequencies_hz
        .iter()
        .map(|&f| {
            if !f.is_finite() || f < 0.0 {
                return 0.0;
            }
            // 0 Hz (DC) and Nyquist-adjacent values are valid limits for the biquad.
            let f = f.min(0.499 * fs);
            let mut mag = 1.0_f32;
            for bq in &bands {
                mag *= bq.magnitude_at(fs, f);
            }
            if !mag.is_finite() || mag <= 1.0e-12 {
                return -120.0;
            }
            (20.0 * mag.log10()).clamp(-120.0, 60.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::EqBand;
    use std::f32::consts::PI;

    const FS: f32 = 48_000.0;

    fn flat_params() -> VocalChainParams {
        let mut p = VocalChainParams::default();
        for band in p.eq_bands.iter_mut() {
            band.gain_db = 0.0;
        }
        p
    }

    fn single_band(freq: f32, gain_db: f32, q: f32) -> VocalChainParams {
        let mut p = flat_params();
        p.eq_bands = [EqBand {
            freq_hz: freq,
            gain_db,
            q,
            enabled: true,
        }; 6];
        p.eq_bands[1..].iter_mut().for_each(|b| b.enabled = false);
        p
    }

    /// Reference: run a sine through the same biquad in time domain and measure RMS gain.
    fn sine_gain_db(p: &VocalChainParams, freq: f32) -> f32 {
        let mut bq = Biquad::identity();
        let band = p.eq_bands.iter().find(|b| b.enabled).unwrap();
        bq.set_peaking(FS, band.freq_hz, band.q, band.gain_db);
        let n = (FS * 0.5) as usize;
        let skip = (FS * 0.1) as usize;
        let mut acc_in = 0.0_f32;
        let mut acc_out = 0.0_f32;
        for i in 0..n {
            let x = (2.0 * PI * freq * i as f32 / FS).sin();
            let y = bq.process(x);
            if i >= skip {
                acc_in += x * x;
                acc_out += y * y;
            }
        }
        10.0 * (acc_out / acc_in).log10()
    }

    #[test]
    fn flat_eq_is_zero_db_everywhere() {
        let out = eq_response_db(&flat_params(), FS, &[20.0, 100.0, 500.0, 1_000.0, 5_000.0, 20_000.0]);
        assert_eq!(out.len(), 6);
        for (f, db) in [20.0, 100.0, 500.0, 1_000.0, 5_000.0, 20_000.0].iter().zip(out) {
            assert!(db.abs() < 0.02, "flat at {f} Hz = {db}");
        }
    }

    #[test]
    fn single_boost_peaks_at_center_and_matches_time_domain() {
        let p = single_band(1_000.0, 6.0, 1.4);
        let out = eq_response_db(&p, FS, &[100.0, 1_000.0, 10_000.0]);
        assert!((out[1] - 6.0).abs() < 0.05, "center = {}", out[1]);
        assert!(out[0].abs() < 1.0, "100 Hz = {}", out[0]);
        assert!(out[2].abs() < 0.5, "10 kHz = {}", out[2]);
        let measured = sine_gain_db(&p, 1_000.0);
        assert!((out[1] - measured).abs() < 0.3, "{} vs {}", out[1], measured);
    }

    #[test]
    fn cut_band_gives_negative_db_and_q_controls_width() {
        let tight = single_band(2_000.0, -6.0, 6.0);
        let wide = single_band(2_000.0, -6.0, 0.7);
        let freqs = [1_500.0, 2_000.0];
        let tight_out = eq_response_db(&tight, FS, &freqs);
        let wide_out = eq_response_db(&wide, FS, &freqs);
        assert!((tight_out[1] + 6.0).abs() < 0.05);
        assert!(tight_out[0] > wide_out[0], "Q înalt = bandă mai îngustă");
        assert!(wide_out[0] < 0.0);
    }

    #[test]
    fn disabled_and_non_finite_bands_are_ignored() {
        let mut p = single_band(1_000.0, 12.0, 1.0);
        p.eq_bands[0].enabled = false;
        let out = eq_response_db(&p, FS, &[1_000.0]);
        assert!(out[0].abs() < 0.02);

        let mut hostile = single_band(1_000.0, 12.0, 1.0);
        hostile.eq_bands[0].freq_hz = f32::NAN;
        hostile.eq_bands[1] = EqBand {
            freq_hz: 2_000.0,
            gain_db: f32::INFINITY,
            q: 1.0,
            enabled: true,
        };
        let out = eq_response_db(&hostile, FS, &[1_000.0, 2_000.0]);
        assert!(out.iter().all(|v| v.is_finite() && v.abs() < 0.02));
    }

    #[test]
    fn multiple_bands_multiply_their_responses() {
        let mut p = flat_params();
        p.eq_bands[0] = EqBand {
            freq_hz: 1_000.0,
            gain_db: 6.0,
            q: 1.4,
            enabled: true,
        };
        p.eq_bands[1] = EqBand {
            freq_hz: 4_000.0,
            gain_db: -6.0,
            q: 1.4,
            enabled: true,
        };
        let out = eq_response_db(&p, FS, &[1_000.0, 4_000.0, 100.0]);
        assert!(out[0] > 4.0, "1k = {}", out[0]);
        assert!(out[1] < -4.0, "4k = {}", out[1]);
        assert!(out[2].abs() < 1.0, "100 Hz = {}", out[2]);
    }

    #[test]
    fn handles_empty_invalid_and_other_sample_rates() {
        assert!(eq_response_db(&single_band(1_000.0, 3.0, 1.0), FS, &[]).is_empty());

        let p = single_band(1_000.0, 3.0, 1.0);
        let out = eq_response_db(&p, FS, &[f32::NAN, -5.0, 0.0, 0.4 * FS, 100_000.0]);
        assert!(out.iter().all(|v| v.is_finite()));
        assert_eq!(out.len(), 5);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], 0.0);

        // 44.1 kHz: 1 kHz still peaks near +3 dB.
        let out44 = eq_response_db(&p, 44_100.0, &[1_000.0]);
        assert!((out44[0] - 3.0).abs() < 0.1, "44.1k = {}", out44[0]);
        // Invalid rate falls back to 48 kHz.
        let out_bad = eq_response_db(&p, f32::NAN, &[1_000.0]);
        let out48 = eq_response_db(&p, FS, &[1_000.0]);
        assert_eq!(out_bad, out48);
    }
}
