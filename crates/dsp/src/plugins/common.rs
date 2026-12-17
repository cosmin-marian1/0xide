//! Shared real-time DSP building blocks for the plugin suite.

/// Linear parameter ramp for click-free changes.
#[derive(Debug, Clone, Copy)]
pub struct SmoothedParam {
    current: f32,
    target: f32,
    step: f32,
    remaining: u32,
}

impl SmoothedParam {
    pub fn new(initial: f32) -> Self {
        let value = if initial.is_finite() { initial } else { 0.0 };
        Self {
            current: value,
            target: value,
            step: 0.0,
            remaining: 0,
        }
    }

    pub fn value(&self) -> f32 {
        self.current
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Set a new target and ramp over `smoothing_ms` at `sample_rate`.
    /// Non-finite values are ignored; non-positive times snap immediately.
    pub fn set_target(&mut self, value: f32, sample_rate: f32, smoothing_ms: f32) {
        if !value.is_finite() {
            return;
        }
        self.target = value;
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let time_ms = if smoothing_ms.is_finite() {
            smoothing_ms.max(0.0)
        } else {
            0.0
        };
        let frames = (sr * time_ms / 1000.0).round() as u32;
        if frames <= 1 || (value - self.current).abs() <= f32::EPSILON {
            self.current = value;
            self.remaining = 0;
            self.step = 0.0;
        } else {
            self.remaining = frames;
            self.step = (value - self.current) / frames as f32;
        }
    }

    /// Advance one frame and return the current smoothed value.
    #[inline]
    pub fn advance(&mut self) -> f32 {
        if self.remaining > 0 {
            self.remaining -= 1;
            if self.remaining == 0 {
                self.current = self.target;
                self.step = 0.0;
            } else {
                self.current += self.step;
            }
        }
        self.current
    }

    pub fn reset(&mut self, value: f32) {
        if value.is_finite() {
            self.current = value;
            self.target = value;
            self.step = 0.0;
            self.remaining = 0;
        }
    }
}

/// Fixed-capacity delay line with fractional read (linear interpolation).
/// All memory is allocated at construction; `process` never allocates.
#[derive(Debug, Clone)]
pub struct DelayLine {
    buf: Vec<f32>,
    write: usize,
    delay_samples: f32,
}

impl DelayLine {
    pub fn new(max_samples: usize) -> Self {
        Self {
            buf: vec![0.0; max_samples.max(2) + 1],
            write: 0,
            delay_samples: 0.0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.buf.len() - 1
    }

    pub fn set_delay_samples(&mut self, samples: f32) {
        let max = self.capacity() as f32;
        self.delay_samples = if samples.is_finite() {
            samples.clamp(0.0, max)
        } else {
            0.0
        };
    }

    pub fn delay_samples(&self) -> f32 {
        self.delay_samples
    }

    pub fn reset(&mut self) {
        self.buf.fill(0.0);
        self.write = 0;
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let len = self.buf.len();
        self.buf[self.write] = if input.is_finite() { input } else { 0.0 };
        let read = self.write as f32 - self.delay_samples;
        let read = if read < 0.0 {
            read + len as f32
        } else {
            read
        };
        let idx0 = read.floor() as usize % len;
        let frac = read - read.floor();
        let idx1 = if idx0 + 1 == len { 0 } else { idx0 + 1 };
        let out = self.buf[idx0] * (1.0 - frac) + self.buf[idx1] * frac;
        self.write = if self.write + 1 == len { 0 } else { self.write + 1 };
        out
    }
}

/// 2x oversampler with linear-phase FIR half-band-ish lowpass.
///
/// Upsampling filter has DC gain 2 (zero insertion halves average), the
/// downsampling filter has DC gain 1. The total latency is exactly 16 base
/// samples for the fixed 33-tap filters, reported by [`Self::latency_samples`].
pub struct Oversampler2x {
    up_l: FirState,
    up_r: FirState,
    down_l: FirState,
    down_r: FirState,
}

const TAPS: usize = 33;
const HALF: usize = (TAPS - 1) / 2;

struct FirState {
    buf: [f32; TAPS],
    idx: usize,
    coeffs: [f32; TAPS],
}

impl FirState {
    fn new(coeffs: [f32; TAPS]) -> Self {
        Self {
            buf: [0.0; TAPS],
            idx: 0,
            coeffs,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        self.idx = if self.idx + 1 == TAPS { 0 } else { self.idx + 1 };
        self.buf[self.idx] = if input.is_finite() { input } else { 0.0 };
        let mut sum = 0.0_f32;
        for (k, &h) in self.coeffs.iter().enumerate() {
            let pos = if self.idx >= k {
                self.idx - k
            } else {
                self.idx + TAPS - k
            };
            sum += h * self.buf[pos];
        }
        sum
    }
}

fn sinc(x: f32) -> f32 {
    if x.abs() < 1.0e-7 {
        1.0
    } else {
        let p = std::f32::consts::PI * x;
        p.sin() / p
    }
}

fn lowpass_coeffs(gain: f32) -> [f32; TAPS] {
    // Cutoff at 0.25 cycles/sample of the 2x rate = original Nyquist.
    let fc = 0.25_f32;
    let mut coeffs = [0.0_f32; TAPS];
    let mut sum = 0.0_f32;
    for (n, c) in coeffs.iter_mut().enumerate() {
        let x = n as f32 - HALF as f32;
        let blackman = 0.42 - 0.5 * (2.0 * std::f32::consts::PI * n as f32 / (TAPS - 1) as f32).cos()
            + 0.08 * (4.0 * std::f32::consts::PI * n as f32 / (TAPS - 1) as f32).cos();
        *c = 2.0 * fc * sinc(2.0 * fc * x) * blackman;
        sum += *c;
    }
    let norm = if sum.abs() > 1.0e-12 { gain / sum } else { 1.0 };
    for c in &mut coeffs {
        *c *= norm;
    }
    coeffs
}

impl Default for Oversampler2x {
    fn default() -> Self {
        Self::new()
    }
}

impl Oversampler2x {
    pub fn new() -> Self {
        let up = lowpass_coeffs(2.0);
        let down = lowpass_coeffs(1.0);
        Self {
            up_l: FirState::new(up),
            up_r: FirState::new(up),
            down_l: FirState::new(down),
            down_r: FirState::new(down),
        }
    }

    pub fn latency_samples(&self) -> u32 {
        // TAPS=33 at 2x rate: HALF high-rate samples per FIR stage = HALF/2
        // base samples each; two stages = HALF base samples total.
        HALF as u32
    }

    pub fn reset(&mut self) {
        self.up_l.reset();
        self.up_r.reset();
        self.down_l.reset();
        self.down_r.reset();
    }

    /// Run one base-rate frame through `process_2x` at twice the sample rate.
    /// `process_2x` is called twice per base frame (phase 0 and phase 1) and
    /// must be allocation-free. Output is delayed by [`Self::latency_samples`].
    #[inline]
    pub fn process(
        &mut self,
        left: f32,
        right: f32,
        mut process_2x: impl FnMut(f32, f32) -> (f32, f32),
    ) -> (f32, f32) {
        let mut out = (0.0, 0.0);
        for phase in 0..2 {
            let (in_l, in_r) = if phase == 0 { (left, right) } else { (0.0, 0.0) };
            let up_l = self.up_l.process(in_l);
            let up_r = self.up_r.process(in_r);
            let (wet_l, wet_r) = process_2x(up_l, up_r);
            let down_l = self.down_l.process(wet_l);
            let down_r = self.down_r.process(wet_r);
            if phase == 0 {
                out = (down_l, down_r);
            }
        }
        out
    }
}
