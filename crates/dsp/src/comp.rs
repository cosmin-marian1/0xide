//! Feed-forward compressor with soft knee (6 dB) and smoothed detector.

use crate::db_to_lin;
use crate::envelope::Envelope;
use crate::lin_to_db;

const KNEE_DB: f32 = 6.0;

#[derive(Debug, Clone, Copy)]
pub struct Compressor {
    env: Envelope,
    thresh_db: f32,
    ratio: f32,
    makeup_db: f32,
    gr_db: f32,
}

impl Default for Compressor {
    fn default() -> Self {
        let mut c = Self {
            env: Envelope::new(),
            thresh_db: -18.0,
            ratio: 3.0,
            makeup_db: 0.0,
            gr_db: 0.0,
        };
        c.set_sample_rate(48_000.0);
        c
    }
}

impl Compressor {
    pub fn set_sample_rate(&mut self, fs: f32) {
        // Standalone callers may pass NaN/zero/negative; fall back to 48 kHz.
        let fs = if fs.is_finite() && fs > 0.0 {
            fs
        } else {
            48_000.0
        };
        self.set_times(fs, 10.0, 120.0);
    }

    pub fn set_times(&mut self, fs: f32, attack_ms: f32, release_ms: f32) {
        self.env.set_times(
            fs,
            attack_ms.clamp(1.0, 100.0),
            release_ms.clamp(20.0, 500.0),
        );
    }

    pub fn set_thresh_db(&mut self, db: f32) {
        self.thresh_db = db.clamp(-48.0, 0.0);
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.clamp(1.0, 12.0);
    }

    pub fn set_makeup_db(&mut self, db: f32) {
        self.makeup_db = db.clamp(-6.0, 18.0);
    }

    /// Current gain reduction in dB (<= 0), for the UI meter.
    pub fn gain_reduction_db(&self) -> f32 {
        self.gr_db
    }

    pub fn reset(&mut self) {
        self.env.reset();
        self.gr_db = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let env_db = lin_to_db(self.env.process(x));
        let over = env_db - self.thresh_db;
        let slope = 1.0 - 1.0 / self.ratio;
        let gr_db = if over <= -KNEE_DB * 0.5 {
            0.0
        } else if over >= KNEE_DB * 0.5 {
            -over * slope
        } else {
            let t = over + KNEE_DB * 0.5;
            -(t * t) / (2.0 * KNEE_DB) * slope
        };
        self.gr_db = gr_db;
        x * db_to_lin(gr_db + self.makeup_db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const FS: f32 = 48_000.0;

    fn rms_db_after(c: &mut Compressor, amp: f32, freq: f32, ms: f32) -> f32 {
        let n = (FS * ms / 1_000.0) as usize;
        let skip = n / 2;
        let (mut acc, mut cnt) = (0.0f32, 0usize);
        for i in 0..n {
            let x = amp * (2.0 * PI * freq * i as f32 / FS).sin();
            let y = c.process(x);
            if i >= skip {
                acc += y * y;
                cnt += 1;
            }
        }
        lin_to_db((acc / cnt.max(1) as f32).sqrt())
    }

    #[test]
    fn signal_below_threshold_is_untouched() {
        let mut c = Compressor::default();
        // -30 dBFS peak sine (~ -33 dBFS RMS) with a -18 dB threshold.
        let out = rms_db_after(&mut c, db_to_lin(-30.0), 220.0, 400.0);
        let expected = lin_to_db(db_to_lin(-30.0) / std::f32::consts::SQRT_2);
        assert!(
            (out - expected).abs() < 0.5,
            "out = {out}, expected = {expected}"
        );
        assert_eq!(c.gain_reduction_db(), 0.0);
    }

    #[test]
    fn ratio_4_compresses_12db_over_to_3db() {
        let mut c = Compressor::default();
        c.set_ratio(4.0);
        c.set_times(FS, 1.0, 20.0);
        // Peak detector: a -6 dBFS peak sine sits 12 dB over the -18 dB
        // threshold, so its peak comes out at -18 + 12/4 = -15 dBFS.
        let out = rms_db_after(&mut c, db_to_lin(-6.0), 220.0, 600.0);
        let expected_peak_out = c.thresh_db + (-6.0 + 18.0) / 4.0;
        let expected_rms = expected_peak_out + lin_to_db(std::f32::consts::FRAC_1_SQRT_2);
        assert!(
            (out - expected_rms).abs() < 1.0,
            "out = {out}, expected = {expected_rms}"
        );
    }

    #[test]
    fn makeup_gain_is_applied() {
        let mut c = Compressor::default();
        c.set_thresh_db(0.0); // never compress
        c.set_makeup_db(6.0);
        let out = rms_db_after(&mut c, db_to_lin(-40.0), 220.0, 400.0);
        let expected = lin_to_db(db_to_lin(-40.0) / std::f32::consts::SQRT_2) + 6.0;
        assert!(
            (out - expected).abs() < 0.5,
            "out = {out}, expected = {expected}"
        );
    }

    #[test]
    fn invalid_sample_rate_keeps_compressor_finite() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -44_100.0] {
            let mut c = Compressor::default();
            c.set_sample_rate(bad);
            c.set_ratio(4.0);
            c.set_times(bad, 5.0, 80.0);
            for _ in 0..1_000 {
                let y = c.process(0.9);
                assert!(y.is_finite(), "fs = {bad}, y = {y}");
                assert!(c.gain_reduction_db().is_finite());
            }
        }
    }
}
