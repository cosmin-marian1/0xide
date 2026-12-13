//! Saturation: static `tanh` shaper, unity gain for small signals, dry/wet mix.

#[derive(Debug, Clone, Copy)]
pub struct Saturator {
    /// `k = 1 + 5 * drive`; small-signal slope `k / tanh(k)` is ~1 for k=1.
    k: f32,
    mix: f32,
}

impl Default for Saturator {
    fn default() -> Self {
        let mut s = Self { k: 1.0, mix: 0.0 };
        s.set(0.0, 0.0);
        s
    }
}

impl Saturator {
    pub fn set(&mut self, drive: f32, mix: f32) {
        let drive = drive.clamp(0.0, 1.0);
        self.k = 1.0 + 5.0 * drive;
        self.mix = mix.clamp(0.0, 1.0);
    }

    /// Small-signal-unity `tanh` shaper: `tanh(k·x) / k ≈ x` for small `x`,
    /// compressing hard for large `x` (the louder the input, the more it bends).
    #[inline]
    fn shaper(&self, x: f32) -> f32 {
        (x * self.k).tanh() / self.k
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.mix == 0.0 {
            return x;
        }
        let wet = self.shaper(x);
        x * (1.0 - self.mix) + wet * self.mix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_mix_is_bit_transparent() {
        let mut s = Saturator::default();
        s.set(1.0, 0.0);
        for x in [-1.0, -0.3, 0.0, 0.25, 1.0] {
            assert_eq!(s.process(x), x);
        }
    }

    #[test]
    fn small_signal_keeps_unity_gain() {
        let mut s = Saturator::default();
        s.set(0.0, 1.0);
        for x in [-0.01, 0.0, 0.01] {
            let y = s.process(x);
            assert!((y - x).abs() < 0.01 * 0.05 + 1.0e-6, "y = {y}, x = {x}");
        }
    }

    #[test]
    fn output_is_bounded_and_monotonic() {
        let mut s = Saturator::default();
        s.set(1.0, 1.0);
        let mut prev = f32::MIN;
        for i in 0..=100 {
            let x = -1.0 + i as f32 * 0.02;
            let y = s.process(x);
            assert!(y.abs() < 0.2, "y = {y} for x = {x}");
            assert!(y >= prev - 1.0e-6, "shaper must be monotonic");
            prev = y;
        }
    }

    #[test]
    fn heavy_drive_compresses_loud_signal() {
        let mut s = Saturator::default();
        s.set(1.0, 1.0);
        // k = 6: tanh(3) / 6 = 0.166 — loud input is squashed, small stays linear.
        let loud = s.process(0.5);
        let quiet = s.process(0.02);
        assert!(loud < 0.25 && loud > 0.1, "loud = {loud}");
        assert!((quiet - 0.02).abs() < 1.0e-3, "quiet = {quiet}");
    }
}
