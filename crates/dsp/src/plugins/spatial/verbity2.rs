//! Airwindows Verbity2-inspired algorithmic reverb (MIT, Copyright (c) 2016-2023 airwindows / Chris Johnson).
//!
//! Dense 4x4 Householder FDN with room-size delay scaling, dual-stage damping,
//! low/high-cut filters, M/S stereo width control, and preallocated buffers.

use std::f64::consts::TAU;

use shared::plugins::{descriptor, PLUGIN_KIND_VERBITY2};

use crate::plugins::{DspPlugin, PluginMeter};

const BASE_SR: f64 = 48_000.0;
const BASE_FDN: [usize; 4] = [2111, 2749, 3499, 4397];

#[derive(Clone)]
struct DelayLine {
    buf: Vec<f64>,
    pos: usize,
}

impl DelayLine {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(4)],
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
        let d = delay.clamp(1, len - 1);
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
}

pub struct Verbity2Plugin {
    sample_rate: f64,
    room_size: f64,
    decay: f64,
    damping: f64,
    pre_delay_samples: usize,
    low_cut_hz: f64,
    high_cut_hz: f64,
    width: f64,
    mix: f64,
    pre_l: DelayLine,
    pre_r: DelayLine,
    fdn: [DelayLine; 4],
    damp_a: [f64; 4],
    damp_b: [f64; 4],
    hp_l: f64,
    hp_r: f64,
    lp_l: f64,
    lp_r: f64,
    hp_coeff: f64,
    lp_coeff: f64,
    meter: PluginMeter,
}

impl Verbity2Plugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: BASE_SR,
            room_size: 0.55,
            decay: 0.60,
            damping: 0.45,
            pre_delay_samples: 720,
            low_cut_hz: 100.0,
            high_cut_hz: 10_000.0,
            width: 1.0,
            mix: 1.0,
            pre_l: DelayLine::new(8),
            pre_r: DelayLine::new(8),
            fdn: std::array::from_fn(|_| DelayLine::new(8)),
            damp_a: [0.0; 4],
            damp_b: [0.0; 4],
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

impl DspPlugin for Verbity2Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            f64::from(sample_rate)
        } else {
            BASE_SR
        };
        let scale = self.sample_rate / BASE_SR;
        let max_pre = ((0.110 * self.sample_rate).ceil() as usize).max(16);
        self.pre_l = DelayLine::new(max_pre);
        self.pre_r = DelayLine::new(max_pre);
        for i in 0..4 {
            let max_len = ((BASE_FDN[i] as f64 * 1.5 * scale).ceil() as usize).max(32);
            self.fdn[i] = DelayLine::new(max_len);
        }
        self.reset();
        self.update_filters();
    }

    fn reset(&mut self) {
        self.pre_l.clear();
        self.pre_r.clear();
        for line in &mut self.fdn {
            line.clear();
        }
        self.damp_a = [0.0; 4];
        self.damp_b = [0.0; 4];
        self.hp_l = 0.0;
        self.hp_r = 0.0;
        self.lp_l = 0.0;
        self.lp_r = 0.0;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        let Some(desc) = descriptor(PLUGIN_KIND_VERBITY2) else {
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
        self.room_size = get(0) / 100.0;
        self.decay = get(1) / 100.0;
        self.damping = get(2) / 100.0;
        let pre_ms = get(3);
        self.pre_delay_samples = ((pre_ms * 0.001 * self.sample_rate).round() as usize)
            .min(self.pre_l.buf.len().saturating_sub(1));
        self.low_cut_hz = get(4);
        self.high_cut_hz = get(5);
        self.width = get(6) / 100.0;
        self.mix = get(7) / 100.0;
        self.update_filters();
    }

    fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let dry_l = if l.is_finite() { f64::from(l) } else { 0.0 };
        let dry_r = if r.is_finite() { f64::from(r) } else { 0.0 };
        let in_peak = dry_l.abs().max(dry_r.abs()) as f32;

        self.pre_l.push(dry_l);
        self.pre_r.push(dry_r);
        let in_l = self.pre_l.read_back(self.pre_delay_samples);
        let in_r = self.pre_r.read_back(self.pre_delay_samples);

        let scale = self.sample_rate / BASE_SR;
        let size_mul = 0.45 + self.room_size * 1.0;
        let fb = 0.30 + self.decay * 0.67;
        let damp = 0.1 + self.damping * 0.72;

        let mut tap = [0.0_f64; 4];
        for i in 0..4 {
            let d = ((BASE_FDN[i] as f64 * size_mul * scale).round() as usize)
                .clamp(8, self.fdn[i].buf.len() - 1);
            let raw = self.fdn[i].read_back(d);
            self.damp_a[i] = raw * (1.0 - damp) + self.damp_a[i] * damp;
            self.damp_b[i] = self.damp_a[i] * (1.0 - damp * 0.5) + self.damp_b[i] * (damp * 0.5);
            tap[i] = self.damp_b[i] * fb;
        }

        let sum = 0.5 * (tap[0] + tap[1] + tap[2] + tap[3]);
        let inj = [in_l * 0.5, in_r * 0.5, (in_l - in_r) * 0.25, (in_l + in_r) * 0.25];
        for i in 0..4 {
            self.fdn[i].push((inj[i] + tap[i] - sum).clamp(-4.0, 4.0));
        }

        let wet_l = 0.5 * (tap[0] + tap[3] - tap[1] * 0.3);
        let wet_r = 0.5 * (tap[1] + tap[2] - tap[0] * 0.3);

        // M/S stereo width
        let mid = 0.5 * (wet_l + wet_r);
        let side = 0.5 * (wet_l - wet_r) * self.width;
        let w_l = mid + side;
        let w_r = mid - side;

        // Tail HPF & LPF
        self.hp_l = self.hp_coeff * self.hp_l + (1.0 - self.hp_coeff) * w_l;
        self.hp_r = self.hp_coeff * self.hp_r + (1.0 - self.hp_coeff) * w_r;
        let hp_l = w_l - self.hp_l;
        let hp_r = w_r - self.hp_r;

        self.lp_l += self.lp_coeff * (hp_l - self.lp_l);
        self.lp_r += self.lp_coeff * (hp_r - self.lp_r);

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
    fn width_zero_collapses_stereo_to_mono() {
        let mut p = Verbity2Plugin::new(48_000.0);
        p.set_params(&[60.0, 65.0, 40.0, 5.0, 80.0, 10_000.0, 0.0, 100.0]);
        for i in 0..8000 {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let (l, r) = p.process_frame(x, -x * 0.5);
            assert!((l - r).abs() < 1e-5, "width=0 should produce mono wet output");
        }
    }

    #[test]
    fn stable_across_sample_rates_and_non_finite() {
        for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            let mut p = Verbity2Plugin::new(sr);
            p.set_params(&[100.0, 100.0, 0.0, 100.0, 20.0, 20_000.0, 100.0, 100.0]);
            for i in 0..1024 {
                let x = if i == 3 { f32::NAN } else { 0.3 };
                let (l, r) = p.process_frame(x, x);
                assert!(l.is_finite() && r.is_finite());
            }
        }
    }
}
