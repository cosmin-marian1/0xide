//! Stereo reverb: Freeverb-style bank of 8 damped combs + 4 allpasses per
//! channel. All state is allocated at construction; `process` is allocation-free.

const COMB_TUNINGS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_TUNINGS: [usize; 4] = [556, 441, 341, 225];
const STEREO_SPREAD: usize = 23;
const REF_SAMPLE_RATE: f32 = 44_100.0;

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
            store: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
        self.store = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        let keep = 1.0 - damp;
        self.store = out * keep + self.store * damp;
        self.buf[self.idx] = input + self.store * feedback;
        self.idx += 1;
        if self.idx == self.buf.len() {
            self.idx = 0;
        }
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let out = self.buf[self.idx];
        self.buf[self.idx] = input + out * 0.5;
        self.idx += 1;
        if self.idx == self.buf.len() {
            self.idx = 0;
        }
        out - input
    }
}

pub struct Reverb {
    combs_l: Vec<Comb>,
    combs_r: Vec<Comb>,
    allpass_l: Vec<Allpass>,
    allpass_r: Vec<Allpass>,
    room_size: f32,
    damping: f32,
    mix: f32,
}

impl Reverb {
    pub fn new(sr: f32) -> Self {
        let sr = if sr.is_finite() && sr > 0.0 {
            sr
        } else {
            48_000.0
        };
        let scale = sr / REF_SAMPLE_RATE;
        let mk = |extra: usize| -> usize { ((extra as f32) * scale).round() as usize };
        let combs_l = COMB_TUNINGS.iter().map(|&t| Comb::new(mk(t))).collect();
        let combs_r = COMB_TUNINGS
            .iter()
            .map(|&t| Comb::new(mk(t + STEREO_SPREAD)))
            .collect();
        let allpass_l: Vec<Allpass> = ALLPASS_TUNINGS.iter().map(|&t| Allpass::new(mk(t))).collect();
        let allpass_r: Vec<Allpass> = ALLPASS_TUNINGS
            .iter()
            .map(|&t| Allpass::new(mk(t + STEREO_SPREAD)))
            .collect();
        let mut r = Self {
            combs_l,
            combs_r,
            allpass_l,
            allpass_r,
            room_size: 0.5,
            damping: 0.5,
            mix: 0.0,
        };
        r.set(0.5, 0.5, 0.0);
        r
    }

    /// `room_size` 0..=1 (decay length), `damping` 0..=1 (HF loss in tail),
    /// `mix` 0..=1 (0 = bit-transparent dry, 1 = fully wet).
    pub fn set(&mut self, room_size: f32, damping: f32, mix: f32) {
        self.room_size = room_size.clamp(0.0, 1.0);
        self.damping = damping.clamp(0.0, 1.0);
        self.mix = mix.clamp(0.0, 1.0);
    }

    pub fn reset(&mut self) {
        self.combs_l.iter_mut().for_each(Comb::reset);
        self.combs_r.iter_mut().for_each(Comb::reset);
        self.allpass_l.iter_mut().for_each(Allpass::reset);
        self.allpass_r.iter_mut().for_each(Allpass::reset);
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.mix == 0.0 {
            return (l, r);
        }
        let input = (l + r) * 0.015;
        let feedback = 0.7 + self.room_size * 0.28;
        let damp = self.damping * 0.4;
        let mut wet_l = 0.0;
        let mut wet_r = 0.0;
        for (a, b) in self.combs_l.iter_mut().zip(self.combs_r.iter_mut()) {
            wet_l += a.process(input, feedback, damp);
            wet_r += b.process(input, feedback, damp);
        }
        for (a, b) in self.allpass_l.iter_mut().zip(self.allpass_r.iter_mut()) {
            wet_l = a.process(wet_l);
            wet_r = b.process(wet_r);
        }
        let dry = 1.0 - self.mix;
        (l * dry + wet_l * self.mix, r * dry + wet_r * self.mix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_mix_is_bit_transparent() {
        let mut rv = Reverb::new(48_000.0);
        rv.set(0.8, 0.5, 0.0);
        assert_eq!(rv.process(0.25, -0.5), (0.25, -0.5));
    }

    #[test]
    fn impulse_produces_decaying_tail() {
        let mut rv = Reverb::new(48_000.0);
        rv.set(0.7, 0.2, 1.0);
        let (l0, r0) = rv.process(1.0, 1.0);
        assert!(l0.is_finite() && r0.is_finite());
        let mut early = 0.0_f32;
        let mut late = 0.0_f32;
        for i in 1..48_000 {
            let (l, r) = rv.process(0.0, 0.0);
            assert!(l.is_finite() && r.is_finite());
            let e = l * l + r * r;
            if i < 24_000 {
                early += e;
            } else {
                late += e;
            }
        }
        assert!(early > 1.0e-4, "reverb tail missing: {early}");
        assert!(late < early, "tail should decay: early={early}, late={late}");
    }

    #[test]
    fn reset_clears_tail() {
        let mut rv = Reverb::new(48_000.0);
        rv.set(0.9, 0.1, 1.0);
        for _ in 0..5000 {
            rv.process(1.0, 1.0);
        }
        rv.reset();
        for _ in 0..2000 {
            let (l, r) = rv.process(0.0, 0.0);
            assert_eq!((l, r), (0.0, 0.0));
        }
    }

    #[test]
    fn non_finite_sample_rate_falls_back() {
        let mut rv = Reverb::new(f32::NAN);
        rv.set(0.5, 0.5, 1.0);
        let (l, r) = rv.process(0.5, -0.5);
        assert!(l.is_finite() && r.is_finite());
    }

    #[test]
    fn process_does_not_allocate() {
        let mut rv = Reverb::new(48_000.0);
        rv.set(0.7, 0.3, 0.5);
        rv.process(0.2, 0.2);
        crate::alloc_probe::arm();
        for _ in 0..512 {
            rv.process(0.1, -0.1);
        }
        let allocs = crate::alloc_probe::disarm();
        assert_eq!(allocs, 0, "reverb process allocated");
    }

    #[test]
    fn larger_room_has_longer_tail() {
        let tail_energy = |room: f32| -> f32 {
            let mut rv = Reverb::new(48_000.0);
            rv.set(room, 0.1, 1.0);
            rv.process(1.0, 1.0);
            let mut late = 0.0_f32;
            for i in 1..96_000 {
                let (l, r) = rv.process(0.0, 0.0);
                if i >= 48_000 {
                    late += l * l + r * r;
                }
            }
            late
        };
        let short = tail_energy(0.1);
        let long = tail_energy(0.95);
        assert!(long > short * 2.0, "short={short}, long={long}");
    }

    #[test]
    fn stereo_output_is_decorrelated() {
        let mut rv = Reverb::new(48_000.0);
        rv.set(0.8, 0.2, 1.0);
        rv.process(1.0, 1.0);
        let mut diff = 0.0_f32;
        for _ in 0..10_000 {
            let (l, r) = rv.process(0.0, 0.0);
            diff += (l - r).abs();
        }
        assert!(diff > 1.0e-3, "reverb stereo channels should differ: {diff}");
    }

    #[test]
    fn extreme_params_stay_bounded() {
        let mut rv = Reverb::new(96_000.0);
        rv.set(10.0, -5.0, 5.0);
        let mut peak = 0.0_f32;
        for i in 0..200_000 {
            let x = if i < 10_000 { 1.0 } else { 0.0 };
            let (l, r) = rv.process(x, -x);
            assert!(l.is_finite() && r.is_finite());
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak < 4.0, "reverb runaway: peak={peak}");
    }
}
