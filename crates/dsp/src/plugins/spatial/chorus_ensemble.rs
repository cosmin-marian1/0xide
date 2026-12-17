//! Airwindows ChorusEnsemble-inspired multi-voice chorus (MIT, Copyright (c) 2016-2023 airwindows / Chris Johnson).
//!
//! 1..4 quadrature-phased modulated delay voices with fractional linear interpolation
//! and M/S stereo width control. Preallocated buffers, zero allocations in `process_frame`.

use std::f64::consts::TAU;

use shared::plugins::{descriptor, PLUGIN_KIND_CHORUSENSEMBLE};

use crate::plugins::{DspPlugin, PluginMeter};

pub struct ChorusEnsemblePlugin {
    sample_rate: f64,
    rate_hz: f64,
    depth_ms: f64,
    delay_ms: f64,
    voices: usize,
    width: f64,
    mix: f64,
    buf_l: Vec<f64>,
    buf_r: Vec<f64>,
    pos: usize,
    phase: f64,
    meter: PluginMeter,
}

impl ChorusEnsemblePlugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            rate_hz: 0.8,
            depth_ms: 4.0,
            delay_ms: 14.0,
            voices: 3,
            width: 0.75,
            mix: 1.0,
            buf_l: vec![0.0; 16],
            buf_r: vec![0.0; 16],
            pos: 0,
            phase: 0.0,
            meter: PluginMeter::default(),
        };
        p.prepare(sample_rate);
        p
    }

    #[inline]
    fn read_frac(buf: &[f64], pos: usize, delay: f64) -> f64 {
        let len = buf.len();
        let d = delay.clamp(1.0, (len - 2) as f64);
        let d_int = d.floor() as usize;
        let frac = d - d_int as f64;
        let idx0 = (pos + len - d_int) % len;
        let idx1 = (idx0 + len - 1) % len;
        buf[idx0] * (1.0 - frac) + buf[idx1] * frac
    }
}

impl DspPlugin for ChorusEnsemblePlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            f64::from(sample_rate)
        } else {
            48_000.0
        };
        let cap = ((0.080 * self.sample_rate).ceil() as usize).max(64);
        self.buf_l = vec![0.0; cap];
        self.buf_r = vec![0.0; cap];
        self.reset();
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.pos = 0;
        self.phase = 0.0;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        let Some(desc) = descriptor(PLUGIN_KIND_CHORUSENSEMBLE) else {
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
        self.rate_hz = get(0);
        self.depth_ms = get(1);
        self.delay_ms = get(2);
        self.voices = (get(3).round() as usize).clamp(1, 4);
        self.width = get(4) / 100.0;
        self.mix = get(5) / 100.0;
    }

    fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let dry_l = if l.is_finite() { f64::from(l) } else { 0.0 };
        let dry_r = if r.is_finite() { f64::from(r) } else { 0.0 };
        let in_peak = dry_l.abs().max(dry_r.abs()) as f32;

        self.buf_l[self.pos] = dry_l;
        self.buf_r[self.pos] = dry_r;

        self.phase += self.rate_hz / self.sample_rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }

        let base_s = self.delay_ms * 0.001 * self.sample_rate;
        let depth_s = self.depth_ms * 0.001 * self.sample_rate;
        let mut sum_l = 0.0_f64;
        let mut sum_r = 0.0_f64;
        let inv_v = 1.0 / (self.voices as f64);

        for v in 0..self.voices {
            let off = (v as f64) / (self.voices as f64);
            let lfo_l = (TAU * (self.phase + off)).sin();
            let lfo_r = (TAU * (self.phase + off + 0.25)).sin();
            sum_l += Self::read_frac(&self.buf_l, self.pos, base_s + lfo_l * depth_s);
            sum_r += Self::read_frac(
                &self.buf_r,
                self.pos,
                base_s + 0.25 * depth_s + lfo_r * depth_s,
            );
        }
        sum_l *= inv_v;
        sum_r *= inv_v;

        self.pos += 1;
        if self.pos >= self.buf_l.len() {
            self.pos = 0;
        }

        let mid = 0.5 * (sum_l + sum_r);
        let side = 0.5 * (sum_l - sum_r) * self.width;
        let out_l = (dry_l * (1.0 - self.mix) + (mid + side) * self.mix) as f32;
        let out_r = (dry_r * (1.0 - self.mix) + (mid - side) * self.mix) as f32;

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
    fn widens_mono_input_and_stays_finite() {
        let mut p = ChorusEnsemblePlugin::new(48_000.0);
        p.set_params(&[1.2, 6.0, 15.0, 4.0, 100.0, 100.0]);
        let mut diff = 0.0_f64;
        for i in 0..8000 {
            let x = 0.3 * (TAU * 440.0 * i as f64 / 48_000.0).sin() as f32;
            let (l, r) = p.process_frame(x, x);
            assert!(l.is_finite() && r.is_finite());
            if i > 2000 {
                diff += f64::from((l - r).abs());
            }
        }
        assert!(diff > 1.0, "chorus should create stereo width from mono");
    }
}
