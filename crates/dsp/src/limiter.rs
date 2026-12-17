//! Brickwall peak limiter: instant attack, 50 ms release, stereo-linked.
//!
//! No look-ahead, so the guarantee is achieved by taking the gain down on the
//! exact sample that exceeds the ceiling (instant attack) and releasing slowly.
//! The final `clamp` is a numerical safety net only.

use crate::{db_to_lin, finite_or_zero};

const RELEASE_MS: f32 = 50.0;

#[derive(Debug, Clone, Copy)]
pub struct Limiter {
    ceiling: f32,
    gain: f32,
    release: f32,
    max_reduction_db: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        let mut l = Self {
            ceiling: db_to_lin(-1.0),
            gain: 1.0,
            release: 0.0,
            max_reduction_db: 0.0,
        };
        l.set_sample_rate(48_000.0);
        l
    }
}

impl Limiter {
    pub fn set_sample_rate(&mut self, fs: f32) {
        // Standalone callers may pass NaN/zero/negative; fall back to 48 kHz.
        let fs = if fs.is_finite() && fs > 0.0 {
            fs
        } else {
            48_000.0
        };
        let samples = fs * RELEASE_MS / 1_000.0;
        self.release = if samples.is_finite() && samples > 0.0 {
            (-1.0 / samples).exp()
        } else {
            0.0
        };
    }

    pub fn set_ceiling_db(&mut self, db: f32) {
        self.ceiling = db_to_lin(db.clamp(-6.0, -0.1));
    }

    #[cfg(test)]
    pub fn ceiling(&self) -> f32 {
        self.ceiling
    }

    /// Max reduction seen since the last `reset` recovery, in dB (>= 0).
    pub fn reduction_db(&self) -> f32 {
        self.max_reduction_db
    }

    pub fn reset(&mut self) {
        self.gain = 1.0;
        self.max_reduction_db = 0.0;
    }

    /// Process one stereo frame. Returns the linked-gain applied.
    #[inline]
    pub fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (l, r) = (finite_or_zero(l), finite_or_zero(r));
        let peak = l.abs().max(r.abs());
        if peak > self.ceiling {
            let needed = self.ceiling / peak;
            // Instant attack: never above the ceiling.
            self.gain = needed;
        } else {
            self.gain = self.release * self.gain + (1.0 - self.release);
        }
        let c = self.ceiling;
        let out = ((l * self.gain).clamp(-c, c), (r * self.gain).clamp(-c, c));
        let red = if self.gain < 1.0 {
            -20.0 * self.gain.log10()
        } else {
            0.0
        };
        self.max_reduction_db = self.max_reduction_db.max(red);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const FS: f32 = 48_000.0;

    #[test]
    fn ceiling_is_never_exceeded() {
        let mut l = Limiter::default();
        // +6 dBFS sine, 20x over a -1 dBFS ceiling.
        let amp = db_to_lin(6.0);
        let mut peak = 0.0f32;
        for i in 0..(FS * 0.2) as usize {
            let x = amp * (2.0 * PI * 440.0 * i as f32 / FS).sin();
            let (yl, _) = l.process_frame(x, -x);
            peak = peak.max(yl.abs());
        }
        assert!(
            peak <= l.ceiling() + 1.0e-6,
            "peak = {peak}, ceiling = {}",
            l.ceiling()
        );
        assert!(
            peak > l.ceiling() * 0.9,
            "limiter too aggressive, peak = {peak}"
        );
    }

    #[test]
    fn signal_under_ceiling_is_untouched() {
        let mut l = Limiter::default();
        for i in 0..1_000 {
            let x = 0.25 * (2.0 * PI * 440.0 * i as f32 / FS).sin();
            let (y, _) = l.process_frame(x, x);
            assert!((y - x).abs() < 1.0e-6);
        }
        assert_eq!(l.reduction_db(), 0.0);
    }

    #[test]
    fn non_finite_input_cannot_poison_the_limiter() {
        let mut l = Limiter::default();
        for x in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 1.0] {
            let (y, _) = l.process_frame(x, x);
            assert!(y.is_finite(), "output = {y} for input = {x}");
            assert!(y.abs() <= l.ceiling() + 1.0e-6);
        }
    }

    #[test]
    fn gain_recovers_after_a_transient() {
        let mut l = Limiter::default();
        l.process_frame(4.0, 4.0);
        for _ in 0..(FS * 0.5) as usize {
            l.process_frame(0.0, 0.0);
        }
        let (y, _) = l.process_frame(0.5, 0.5);
        assert!((y - 0.5).abs() < 1.0e-3, "gain did not recover, y = {y}");
    }

    #[test]
    fn invalid_sample_rate_falls_back_safely() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -48_000.0] {
            let mut l = Limiter::default();
            l.set_sample_rate(bad);
            for i in 0..4_800 {
                let x = 4.0 * (2.0 * PI * 440.0 * i as f32 / FS).sin();
                let (y, _) = l.process_frame(x, -x);
                assert!(y.is_finite(), "fs = {bad}, y = {y}");
                assert!(y.abs() <= l.ceiling() + 1.0e-6, "fs = {bad}, y = {y}");
            }
            assert!(l.release.is_finite() && l.release >= 0.0 && l.release <= 1.0);
        }
    }
}
