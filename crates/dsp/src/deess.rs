//! Split-band de-esser: band-pass the sibilance region, then duck only that band.
//!
//! `low = x - band` is the complement of the band-pass, so `low + band * g`
//! reconstructs `x` exactly when `g == 1` (no colouring below threshold).

use crate::biquad::Biquad;
use crate::db_to_lin;
use crate::envelope::Envelope;
use crate::lin_to_db;

/// Max reduction applied to the sibilance band.
const MAX_REDUCTION_DB: f32 = 18.0;

#[derive(Debug, Clone, Copy)]
pub struct DeEsser {
    band: Biquad,
    env: Envelope,
    thresh_db: f32,
    gain: f32,
    reduction_db: f32,
    fs: f32,
    freq_hz: f32,
}

impl Default for DeEsser {
    fn default() -> Self {
        let mut d = Self {
            band: Biquad::identity(),
            env: Envelope::new(),
            thresh_db: -24.0,
            gain: 1.0,
            reduction_db: 0.0,
            fs: 48_000.0,
            freq_hz: 6_500.0,
        };
        d.set_sample_rate(48_000.0);
        d
    }
}

impl DeEsser {
    pub fn set_sample_rate(&mut self, fs: f32) {
        self.fs = fs;
        // Fast attack catches "s"/"sh" onsets; 60 ms release avoids pumping.
        self.env.set_times(fs, 0.5, 60.0);
        self.retune();
    }

    pub fn set_freq_hz(&mut self, hz: f32) {
        self.freq_hz = hz;
        self.retune();
    }

    fn retune(&mut self) {
        self.band
            .set_bandpass(self.fs, self.freq_hz.clamp(4_000.0, 10_000.0), 1.5);
    }

    pub fn set_thresh_db(&mut self, db: f32) {
        self.thresh_db = db.clamp(-40.0, 0.0);
    }

    /// Current band attenuation in dB (>= 0), for the UI meter.
    pub fn reduction_db(&self) -> f32 {
        self.reduction_db
    }

    pub fn reset(&mut self) {
        self.band.reset();
        self.env.reset();
        self.gain = 1.0;
        self.reduction_db = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let band = self.band.process(x);
        let low = x - band;

        let env_db = lin_to_db(self.env.process(band));
        let target_db = if env_db > self.thresh_db {
            -(env_db - self.thresh_db).min(MAX_REDUCTION_DB)
        } else {
            0.0
        };
        let target = db_to_lin(target_db);
        // Smooth the gain: fast down, 40 ms up.
        let coeff = if target < self.gain { 0.0 } else { 0.999 };
        self.gain = coeff * self.gain + (1.0 - coeff) * target;
        self.reduction_db = -lin_to_db(self.gain);

        low + band * self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const FS: f32 = 48_000.0;

    fn run(d: &mut DeEsser, amp: f32, freq: f32, ms: f32) -> f32 {
        let n = (FS * ms / 1_000.0) as usize;
        let skip = n / 2;
        let (mut acc, mut cnt) = (0.0f32, 0usize);
        for i in 0..n {
            let x = amp * (2.0 * PI * freq * i as f32 / FS).sin();
            let y = d.process(x);
            if i >= skip {
                acc += y * y;
                cnt += 1;
            }
        }
        (acc / cnt.max(1) as f32).sqrt()
    }

    #[test]
    fn low_tone_is_not_ducked() {
        let mut d = DeEsser::default();
        // -10 dBFS? no: -20 dBFS at 200 Hz, far below the 6.5 kHz band.
        let out = run(&mut d, db_to_lin(-20.0), 200.0, 300.0);
        let expected = db_to_lin(-20.0) / std::f32::consts::SQRT_2;
        assert!(
            (lin_to_db(out) - lin_to_db(expected)).abs() < 0.5,
            "out = {out}, expected = {expected}"
        );
        assert!(d.reduction_db() < 0.5);
    }

    #[test]
    fn loud_sibilance_is_attenuated() {
        let mut d = DeEsser::default();
        // -6 dBFS at 6.5 kHz: ~18 dB over the -24 dB threshold → clamped reduction.
        let out = run(&mut d, db_to_lin(-6.0), 6_500.0, 300.0);
        let expected = db_to_lin(-6.0) / std::f32::consts::SQRT_2;
        assert!(
            lin_to_db(out) < lin_to_db(expected) - 6.0,
            "out = {out}, expected <= {}",
            expected * 0.5
        );
        assert!(d.reduction_db() > 5.0, "reduction = {}", d.reduction_db());
    }
}
