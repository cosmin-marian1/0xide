//! Airwindows kPlate140-inspired plate reverb (MIT, Copyright (c) 2016-2023 airwindows / Chris Johnson).
//!
//! Pre-delay + input drive + 4-stage allpass diffuser + 4x4 Householder FDN with
//! per-line damping and low/high-cut tail filters. All buffers are preallocated in `prepare`.

use std::f64::consts::TAU;

use shared::plugins::{descriptor, PLUGIN_KIND_KPLATE140};

use crate::plugins::{DspPlugin, PluginMeter};

const BASE_SR: f64 = 48_000.0;
const DIFF_LENS: [usize; 4] = [149, 211, 263, 337];
const FDN_LENS: [usize; 4] = [1657, 2089, 2557, 3079];

#[derive(Clone)]
struct RingBuf {
    buf: Vec<f64>,
    pos: usize,
}

impl RingBuf {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(2)],
            pos: 0,
        }
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
    }

    #[inline]
    fn read_back(&self, delay: usize) -> f64 {
        let len = self.buf.len();
        let d = delay.min(len - 1);
        let idx = (self.pos + len - d) % len;
        self.buf[idx]
    }

    #[inline]
    fn push(&mut self, v: f64) {
        self.buf[self.pos] = v;
        self.pos += 1;
        if self.pos >= self.buf.len() {
            self.pos = 0;
        }
    }

    #[inline]
    fn process_allpass(&mut self, input: f64, g: f64) -> f64 {
        let delayed = self.buf[self.pos];
        let v = input - g * delayed;
        self.buf[self.pos] = v;
        self.pos += 1;
        if self.pos >= self.buf.len() {
            self.pos = 0;
        }
        delayed + g * v
    }
}

pub struct KPlate140Plugin {
    sample_rate: f64,
    decay: f64,
    pre_delay_samples: usize,
    damping: f64,
    low_cut_hz: f64,
    high_cut_hz: f64,
    drive: f64,
    mix: f64,
    pre_l: RingBuf,
    pre_r: RingBuf,
    diff_l: [RingBuf; 4],
    diff_r: [RingBuf; 4],
    fdn: [RingBuf; 4],
    fdn_damp: [f64; 4],
    hp_l: f64,
    hp_r: f64,
    lp_l: f64,
    lp_r: f64,
    hp_coeff: f64,
    lp_coeff: f64,
    meter: PluginMeter,
}

impl KPlate140Plugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: BASE_SR,
            decay: 0.55,
            pre_delay_samples: 480,
            damping: 0.45,
            low_cut_hz: 80.0,
            high_cut_hz: 12_000.0,
            drive: 0.10,
            mix: 1.0,
            pre_l: RingBuf::new(8),
            pre_r: RingBuf::new(8),
            diff_l: std::array::from_fn(|_| RingBuf::new(8)),
            diff_r: std::array::from_fn(|_| RingBuf::new(8)),
            fdn: std::array::from_fn(|_| RingBuf::new(8)),
            fdn_damp: [0.0; 4],
            hp_l: 0.0,
            hp_r: 0.0,
            lp_l: 0.0,
            lp_r: 0.0,
            hp_coeff: 0.99,
            lp_coeff: 0.5,
            meter: PluginMeter::default(),
        };
        p.prepare(sample_rate);
        p
    }

    fn update_filters(&mut self) {
        self.hp_coeff = (-TAU * self.low_cut_hz / self.sample_rate).exp().clamp(0.0, 0.9999);
        self.lp_coeff = (1.0 - (-TAU * self.high_cut_hz / self.sample_rate).exp()).clamp(0.001, 1.0);
    }
}

impl DspPlugin for KPlate140Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            f64::from(sample_rate)
        } else {
            BASE_SR
        };
        let scale = self.sample_rate / BASE_SR;
        let max_pre = ((0.160 * self.sample_rate).ceil() as usize).max(16);
        self.pre_l = RingBuf::new(max_pre);
        self.pre_r = RingBuf::new(max_pre);
        for i in 0..4 {
            let dl = ((DIFF_LENS[i] as f64 * scale).round() as usize).max(4);
            let dr = (((DIFF_LENS[i] + 17) as f64 * scale).round() as usize).max(4);
            self.diff_l[i] = RingBuf::new(dl);
            self.diff_r[i] = RingBuf::new(dr);
            let fl = ((FDN_LENS[i] as f64 * scale).round() as usize).max(16);
            self.fdn[i] = RingBuf::new(fl);
        }
        self.reset();
        self.update_filters();
    }

    fn reset(&mut self) {
        self.pre_l.clear();
        self.pre_r.clear();
        for i in 0..4 {
            self.diff_l[i].clear();
            self.diff_r[i].clear();
            self.fdn[i].clear();
        }
        self.fdn_damp = [0.0; 4];
        self.hp_l = 0.0;
        self.hp_r = 0.0;
        self.lp_l = 0.0;
        self.lp_r = 0.0;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        let Some(desc) = descriptor(PLUGIN_KIND_KPLATE140) else {
            return;
        };
        let get = |idx: usize| -> f64 {
            let p = &desc.params[idx];
            let raw = params.get(idx).copied().unwrap_or(p.default);
            let v = if raw.is_finite() {
                raw.clamp(p.min, p.max)
            } else {
                p.default
            };
            f64::from(v)
        };
        self.decay = get(0) / 100.0;
        let pre_ms = get(1);
        self.pre_delay_samples = ((pre_ms * 0.001 * self.sample_rate).round() as usize)
            .min(self.pre_l.buf.len().saturating_sub(1));
        self.damping = get(2) / 100.0;
        self.low_cut_hz = get(3);
        self.high_cut_hz = get(4);
        self.drive = get(5) / 100.0;
        self.mix = get(6) / 100.0;
        self.update_filters();
    }

    fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let dry_l = if l.is_finite() { f64::from(l) } else { 0.0 };
        let dry_r = if r.is_finite() { f64::from(r) } else { 0.0 };
        let in_peak = dry_l.abs().max(dry_r.abs()) as f32;

        // Pre-delay
        self.pre_l.push(dry_l);
        self.pre_r.push(dry_r);
        let mut sig_l = self.pre_l.read_back(self.pre_delay_samples);
        let mut sig_r = self.pre_r.read_back(self.pre_delay_samples);

        // Input drive
        let drv = 1.0 + self.drive * 3.0;
        sig_l = (sig_l * drv).tanh() / drv.sqrt();
        sig_r = (sig_r * drv).tanh() / drv.sqrt();

        // 4-stage allpass diffusion
        for i in 0..4 {
            sig_l = self.diff_l[i].process_allpass(sig_l, 0.55);
            sig_r = self.diff_r[i].process_allpass(sig_r, 0.55);
        }

        // 4x4 Householder FDN
        let fb = 0.25 + self.decay * 0.72;
        let damp = 0.1 + self.damping * 0.75;
        let mut tap = [0.0_f64; 4];
        for i in 0..4 {
            let raw = self.fdn[i].read_back(self.fdn[i].buf.len() - 1);
            self.fdn_damp[i] = raw * (1.0 - damp) + self.fdn_damp[i] * damp;
            tap[i] = self.fdn_damp[i] * fb;
        }
        let sum = 0.5 * (tap[0] + tap[1] + tap[2] + tap[3]);
        let inj = [sig_l * 0.5, sig_r * 0.5, sig_l * 0.35, sig_r * 0.35];
        for i in 0..4 {
            let next = (inj[i] + tap[i] - sum).clamp(-4.0, 4.0);
            self.fdn[i].push(next);
        }

        let raw_wet_l = 0.5 * (tap[0] + tap[2] - tap[1] * 0.35);
        let raw_wet_r = 0.5 * (tap[1] + tap[3] - tap[0] * 0.35);

        // Tail HPF & LPF
        self.hp_l = self.hp_coeff * self.hp_l + (1.0 - self.hp_coeff) * raw_wet_l;
        self.hp_r = self.hp_coeff * self.hp_r + (1.0 - self.hp_coeff) * raw_wet_r;
        let hp_out_l = raw_wet_l - self.hp_l;
        let hp_out_r = raw_wet_r - self.hp_r;

        self.lp_l += self.lp_coeff * (hp_out_l - self.lp_l);
        self.lp_r += self.lp_coeff * (hp_out_r - self.lp_r);

        let out_l = (dry_l * (1.0 - self.mix) + self.lp_l * self.mix) as f32;
        let out_r = (dry_r * (1.0 - self.mix) + self.lp_r * self.mix) as f32;

        self.meter.active = true;
        self.meter.input_peak = in_peak;
        self.meter.output_peak = out_l.abs().max(out_r.abs());
        (out_l, out_r)
    }

    fn latency_samples(&self) -> u32 {
        0
    }

    fn meter(&self) -> PluginMeter {
        self.meter
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impulse_produces_decaying_stereo_tail() {
        let mut p = KPlate140Plugin::new(48_000.0);
        p.set_params(&[65.0, 5.0, 40.0, 80.0, 12_000.0, 15.0, 100.0]);
        let mut early = 0.0_f64;
        let mut late = 0.0_f64;
        let mut diff = 0.0_f64;
        for i in 0..48_000 {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let (l, r) = p.process_frame(x, x);
            assert!(l.is_finite() && r.is_finite());
            if (2000..8000).contains(&i) {
                early += f64::from(l * l + r * r);
                diff += f64::from((l - r).abs());
            } else if (40_000..46_000).contains(&i) {
                late += f64::from(l * l + r * r);
            }
        }
        assert!(early > 1e-4, "plate should produce audible early tail");
        assert!(late < early, "plate tail should decay over time");
        assert!(diff > 1e-3, "plate should decorrelate stereo output");
    }

    #[test]
    fn stable_across_sample_rates_and_non_finite() {
        for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            let mut p = KPlate140Plugin::new(sr);
            p.set_params(&[100.0, 150.0, 0.0, 20.0, 20_000.0, 100.0, 100.0]);
            for i in 0..1024 {
                let x = if i == 5 { f32::NAN } else { 0.25 };
                let (l, r) = p.process_frame(x, -x);
                assert!(l.is_finite() && r.is_finite());
            }
        }
    }
}
