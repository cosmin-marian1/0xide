//! Peak envelope follower with independent attack/release (one-pole).

#[derive(Debug, Clone, Copy)]
pub struct Envelope {
    env: f32,
    att: f32,
    rel: f32,
}

impl Default for Envelope {
    fn default() -> Self {
        Self::new()
    }
}

impl Envelope {
    pub const fn new() -> Self {
        Self {
            env: 0.0,
            att: 0.0,
            rel: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.env = 0.0;
    }

    /// One-pole coefficients in `[0, 1)`; `0` means "instant" for that direction.
    pub fn set_times(&mut self, fs: f32, attack_ms: f32, release_ms: f32) {
        self.att = Self::coeff(fs, attack_ms);
        self.rel = Self::coeff(fs, release_ms);
    }

    fn coeff(fs: f32, ms: f32) -> f32 {
        let samples = fs * ms.max(0.0) / 1_000.0;
        if !samples.is_finite() || samples <= 0.0 {
            0.0
        } else {
            (-1.0 / samples).exp()
        }
    }

    /// Feed one sample (x is the *linear* magnitude; abs is taken here).
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let a = x.abs();
        self.env = if a > self.env {
            self.att * self.env + (1.0 - self.att) * a
        } else {
            self.rel * self.env + (1.0 - self.rel) * a
        };
        // Snap to zero instead of decaying through the denormal range.
        if self.env < 1.0e-30 {
            self.env = 0.0;
        }
        self.env
    }

    #[cfg(test)]
    pub fn value(&self) -> f32 {
        self.env
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    #[test]
    fn attack_to_full_scale_within_5ms() {
        let mut e = Envelope::new();
        e.set_times(FS, 1.0, 100.0);
        let n = (FS * 0.005) as usize;
        for _ in 0..n {
            e.process(1.0);
        }
        assert!(e.value() > 0.98, "env after 5ms = {}", e.value());
    }

    #[test]
    fn release_decays_smoothly_to_zero() {
        let mut e = Envelope::new();
        e.set_times(FS, 1.0, 50.0);
        for _ in 0..(FS * 0.01) as usize {
            e.process(1.0);
        }
        for _ in 0..(FS * 0.5) as usize {
            e.process(0.0);
        }
        assert!(
            e.value() < 1.0e-4,
            "env after 500ms of silence = {}",
            e.value()
        );
    }
}
