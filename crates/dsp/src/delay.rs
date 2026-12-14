//! Stereo feedback delay. Buffers are sized at construction; `process` never
//! allocates.

const MAX_DELAY_MS: f32 = 2_000.0;

pub struct Delay {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write: usize,
    sr: f32,
    delay_ms: f32,
    feedback: f32,
    mix: f32,
}

impl Delay {
    pub fn new(sr: f32) -> Self {
        let sr = if sr.is_finite() && sr > 0.0 {
            sr
        } else {
            48_000.0
        };
        let len = ((sr * MAX_DELAY_MS / 1000.0).ceil() as usize).max(2) + 1;
        let mut d = Self {
            buf_l: vec![0.0; len],
            buf_r: vec![0.0; len],
            write: 0,
            sr,
            delay_ms: 250.0,
            feedback: 0.35,
            mix: 0.0,
        };
        d.set(250.0, 0.35, 0.0);
        d
    }

    /// `time_ms` 1..=2000, `feedback` 0..=0.95, `mix` 0..=1.
    pub fn set(&mut self, time_ms: f32, feedback: f32, mix: f32) {
        self.delay_ms = time_ms.clamp(1.0, MAX_DELAY_MS);
        self.feedback = feedback.clamp(0.0, 0.95);
        self.mix = mix.clamp(0.0, 1.0);
    }

    pub fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.write = 0;
    }

    #[inline]
    fn delay_samples(&self) -> usize {
        let n = (self.delay_ms / 1000.0 * self.sr).round() as usize;
        n.clamp(1, self.buf_l.len() - 1)
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.mix == 0.0 {
            return (l, r);
        }
        let len = self.buf_l.len();
        let read = (self.write + len - self.delay_samples()) % len;
        let wet_l = self.buf_l[read];
        let wet_r = self.buf_r[read];
        self.buf_l[self.write] = l + wet_l * self.feedback;
        self.buf_r[self.write] = r + wet_r * self.feedback;
        self.write = (self.write + 1) % len;
        let dry = 1.0 - self.mix;
        (l * dry + wet_l * self.mix, r * dry + wet_r * self.mix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_mix_is_bit_transparent() {
        let mut d = Delay::new(48_000.0);
        d.set(100.0, 0.5, 0.0);
        assert_eq!(d.process(0.25, -0.5), (0.25, -0.5));
    }

    #[test]
    fn impulse_appears_after_delay_time() {
        let mut d = Delay::new(48_000.0);
        d.set(10.0, 0.0, 1.0); // 480 samples
        d.process(1.0, 0.5);
        let mut hit = None;
        for i in 1..1000 {
            let (l, _) = d.process(0.0, 0.0);
            if l.abs() > 0.5 && hit.is_none() {
                hit = Some(i);
            }
        }
        assert_eq!(hit, Some(480));
    }

    #[test]
    fn feedback_creates_repeating_echoes() {
        let mut d = Delay::new(48_000.0);
        d.set(5.0, 0.5, 1.0); // 240 samples
        d.process(1.0, 0.0);
        let mut peaks = Vec::new();
        for i in 1..2000 {
            let (l, _) = d.process(0.0, 0.0);
            if l.abs() > 0.2 {
                peaks.push((i, l));
            }
        }
        assert!(peaks.len() >= 3, "expected repeats, got {peaks:?}");
        assert!(peaks[1].1.abs() < peaks[0].1.abs());
    }

    #[test]
    fn reset_clears_buffer() {
        let mut d = Delay::new(48_000.0);
        d.set(5.0, 0.9, 1.0);
        for _ in 0..500 {
            d.process(1.0, 1.0);
        }
        d.reset();
        for _ in 0..1000 {
            assert_eq!(d.process(0.0, 0.0), (0.0, 0.0));
        }
    }

    #[test]
    fn non_finite_sample_rate_falls_back() {
        let mut d = Delay::new(f32::INFINITY);
        d.set(10.0, 0.3, 1.0);
        d.process(0.5, 0.5);
        let mut ok = false;
        for _ in 0..1000 {
            let (l, r) = d.process(0.0, 0.0);
            assert!(l.is_finite() && r.is_finite());
            if l.abs() > 0.1 {
                ok = true;
            }
        }
        assert!(ok);
    }

    #[test]
    fn process_does_not_allocate() {
        let mut d = Delay::new(48_000.0);
        d.set(100.0, 0.4, 0.5);
        d.process(0.2, 0.2);
        crate::alloc_probe::arm();
        for _ in 0..512 {
            d.process(0.1, -0.1);
        }
        let allocs = crate::alloc_probe::disarm();
        assert_eq!(allocs, 0, "delay process allocated");
    }

    #[test]
    fn delay_time_scales_with_sample_rate() {
        let mut d = Delay::new(44_100.0);
        d.set(10.0, 0.0, 1.0); // 441 samples
        d.process(1.0, 0.0);
        let mut hit = None;
        for i in 1..1000 {
            let (l, _) = d.process(0.0, 0.0);
            if l.abs() > 0.5 && hit.is_none() {
                hit = Some(i);
            }
        }
        assert_eq!(hit, Some(441));
    }

    #[test]
    fn feedback_is_clamped_and_stable() {
        let mut d = Delay::new(48_000.0);
        d.set(1.0, 100.0, 5.0); // feedback clamps to 0.95, mix to 1.0
        let mut peak = 0.0_f32;
        for _ in 0..200_000 {
            let (l, r) = d.process(1.0, 1.0);
            assert!(l.is_finite() && r.is_finite());
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak < 25.0, "delay runaway: peak={peak}");
    }

    #[test]
    fn time_is_clamped_to_valid_range() {
        let mut d = Delay::new(48_000.0);
        d.set(0.0, 0.0, 1.0); // clamps to 1 ms = 48 samples
        d.process(1.0, 0.0);
        let mut hit = None;
        for i in 1..200 {
            let (l, _) = d.process(0.0, 0.0);
            if l.abs() > 0.5 && hit.is_none() {
                hit = Some(i);
            }
        }
        assert_eq!(hit, Some(48));
    }

    #[test]
    fn stereo_channels_are_independent() {
        let mut d = Delay::new(48_000.0);
        d.set(5.0, 0.0, 1.0);
        d.process(0.8, -0.4);
        let mut max_l = 0.0_f32;
        let mut max_r = 0.0_f32;
        for _ in 0..500 {
            let (l, r) = d.process(0.0, 0.0);
            max_l = max_l.max(l.abs());
            max_r = max_r.max(r.abs());
        }
        assert!((max_l - 0.8).abs() < 1.0e-5, "max_l={max_l}");
        assert!((max_r - 0.4).abs() < 1.0e-5, "max_r={max_r}");
    }
}
