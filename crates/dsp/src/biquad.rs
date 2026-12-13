//! RBJ biquad sections used by the HPF, EQ and de-esser.
//!
//! Transposed direct form II, `f32` state. Coefficients are recalculated on the
//! control path (`set_*`), never on the audio path.

use std::f32::consts::PI;

#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Self::identity()
    }
}

impl Biquad {
    pub const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn set(&mut self, num: [f32; 3], den: [f32; 3]) {
        let inv_a0 = 1.0 / den[0];
        self.b0 = num[0] * inv_a0;
        self.b1 = num[1] * inv_a0;
        self.b2 = num[2] * inv_a0;
        self.a1 = den[1] * inv_a0;
        self.a2 = den[2] * inv_a0;
    }

    /// Nyquist-safe frequency guard.
    #[inline]
    fn w0(fs: f32, f0: f32) -> f32 {
        let f = f0.clamp(10.0, 0.45 * fs);
        2.0 * PI * f / fs
    }

    pub fn set_highpass(&mut self, fs: f32, f0: f32, q: f32) {
        let w0 = Self::w0(fs, f0);
        let (sn, cs) = w0.sin_cos();
        let alpha = sn / (2.0 * q.max(0.1));
        self.set(
            [(1.0 + cs) * 0.5, -(1.0 + cs), (1.0 + cs) * 0.5],
            [1.0 + alpha, -2.0 * cs, 1.0 - alpha],
        );
    }

    /// Constant 0 dB peak gain band-pass (used as the de-esser split).
    pub fn set_bandpass(&mut self, fs: f32, f0: f32, q: f32) {
        let w0 = Self::w0(fs, f0);
        let (sn, cs) = w0.sin_cos();
        let alpha = sn / (2.0 * q.max(0.1));
        self.set([alpha, 0.0, -alpha], [1.0 + alpha, -2.0 * cs, 1.0 - alpha]);
    }

    pub fn set_peaking(&mut self, fs: f32, f0: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 1.0e-4 {
            *self = Self::identity();
            return;
        }
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = Self::w0(fs, f0);
        let (sn, cs) = w0.sin_cos();
        let alpha = sn / (2.0 * q.max(0.1));
        self.set(
            [1.0 + alpha * a, -2.0 * cs, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cs, 1.0 - alpha / a],
        );
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    /// Magnitude response at `f` (finite-view: evaluates |H(e^jw)|).
    #[cfg(test)]
    fn magnitude_at(&self, fs: f32, f: f32) -> f32 {
        let w = 2.0 * PI * f / fs;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let (nr, ni) = (
            self.b0 + self.b1 * c1 + self.b2 * c2,
            -(self.b1 * s1 + self.b2 * s2),
        );
        let (dr, di) = (
            1.0 + self.a1 * c1 + self.a2 * c2,
            -(self.a1 * s1 + self.a2 * s2),
        );
        ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    /// Run a sine and return RMS ratio (steady state, first 50 ms discarded).
    fn sine_gain(filter: &mut Biquad, freq: f32, amp: f32) -> f32 {
        let mut acc_in = 0.0f32;
        let mut acc_out = 0.0f32;
        let n = (FS * 0.25) as usize;
        let skip = (FS * 0.05) as usize;
        for i in 0..n {
            let x = amp * (2.0 * std::f32::consts::PI * freq * i as f32 / FS).sin();
            let y = filter.process(x);
            if i >= skip {
                acc_in += x * x;
                acc_out += y * y;
            }
        }
        (acc_out / acc_in).sqrt()
    }

    #[test]
    fn peaking_plus_6db_boosts_center_by_2x() {
        let mut bq = Biquad::identity();
        bq.set_peaking(FS, 1_000.0, 1.4, 6.0);
        let g = sine_gain(&mut bq, 1_000.0, 0.1);
        assert!((g - 1.995).abs() < 0.05, "gain at center = {g}");
    }

    #[test]
    fn peaking_minus_6db_cuts_center() {
        let mut bq = Biquad::identity();
        bq.set_peaking(FS, 1_000.0, 1.4, -6.0);
        let g = sine_gain(&mut bq, 1_000.0, 0.1);
        assert!((g - 0.501).abs() < 0.02, "gain at center = {g}");
    }

    #[test]
    fn highpass_passes_above_and_stops_below_cutoff() {
        let mut hp = Biquad::identity();
        hp.set_highpass(FS, 200.0, 0.707);
        let above = sine_gain(&mut hp, 2_000.0, 0.1);
        hp.reset();
        let at = sine_gain(&mut hp, 200.0, 0.1);
        hp.reset();
        let below = sine_gain(&mut hp, 20.0, 0.1);
        assert!(above > 0.95, "above cutoff = {above}");
        assert!((at - 0.707).abs() < 0.05, "at cutoff = {at}");
        assert!(below < 0.02, "below cutoff = {below}");
    }

    #[test]
    fn identity_passes_signal_unchanged() {
        let mut bq = Biquad::identity();
        for x in [0.0, 0.5, -0.25, 1.0e-6] {
            assert!((bq.process(x) - x).abs() < 1.0e-9);
        }
    }

    #[test]
    fn bandpass_response_peaks_at_center() {
        let mut bp = Biquad::identity();
        bp.set_bandpass(FS, 6_500.0, 1.5);
        let center = bp.magnitude_at(FS, 6_500.0);
        let low = bp.magnitude_at(FS, 100.0);
        let high = bp.magnitude_at(FS, 20_000.0);
        assert!((center - 1.0).abs() < 0.02, "center = {center}");
        assert!(low < 0.05 && high < 0.3, "low = {low}, high = {high}");
    }
}
