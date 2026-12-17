//! Airwindows ADT-inspired Artificial Double Tracker (MIT, Copyright (c) 2016-2023 airwindows / Chris Johnson).
//!
//! Creates stereo vocal doubles using dual modulated delay lines with independent
//! wow (slow drift), flutter (fast modulation), detune offset, and stereo width.

use std::f64::consts::TAU;

use shared::plugins::{descriptor, PLUGIN_KIND_ADT};

use crate::plugins::{DspPlugin, PluginMeter};

pub struct AdtPlugin {
    sample_rate: f64,
    delay_ms: f64,
    detune_cents: f64,
    wow: f64,
    flutter: f64,
    width: f64,
    mix: f64,
    buf_l: Vec<f64>,
    buf_r: Vec<f64>,
    pos: usize,
    wow_phase: f64,
    flutter_phase: f64,
    meter: PluginMeter,
}

impl AdtPlugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            delay_ms: 32.0,
            detune_cents: 12.0,
            wow: 0.25,
            flutter: 0.15,
            width: 0.70,
            mix: 1.0,
            buf_l: vec![0.0; 16],
            buf_r: vec![0.0; 16],
            pos: 0,
            wow_phase: 0.0,
            flutter_phase: 0.0,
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

impl DspPlugin for AdtPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            f64::from(sample_rate)
        } else {
            48_000.0
        };
        let cap = ((0.160 * self.sample_rate).ceil() as usize).max(64);
        self.buf_l = vec![0.0; cap];
        self.buf_r = vec![0.0; cap];
        self.reset();
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.pos = 0;
        self.wow_phase = 0.0;
        self.flutter_phase = 0.0;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        let Some(desc) = descriptor(PLUGIN_KIND_ADT) else {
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
        self.delay_ms = get(0);
        self.detune_cents = get(1);
        self.wow = get(2) / 100.0;
        self.flutter = get(3) / 100.0;
        self.width = get(4) / 100.0;
        self.mix = get(5) / 100.0;
    }

    fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let dry_l = if l.is_finite() { f64::from(l) } else { 0.0 };
        let dry_r = if r.is_finite() { f64::from(r) } else { 0.0 };
        let in_peak = dry_l.abs().max(dry_r.abs()) as f32;

        self.buf_l[self.pos] = dry_l;
        self.buf_r[self.pos] = dry_r;

        self.wow_phase = (self.wow_phase + 0.65 / self.sample_rate) % 1.0;
        self.flutter_phase = (self.flutter_phase + 6.2 / self.sample_rate) % 1.0;

        let base_s = self.delay_ms * 0.001 * self.sample_rate;
        let detune_s = (self.detune_cents / 50.0) * 0.0025 * self.sample_rate;
        let wow_l = (TAU * self.wow_phase).sin() * self.wow * 0.004 * self.sample_rate;
        let wow_r = (TAU * (self.wow_phase + 0.35)).sin() * self.wow * 0.004 * self.sample_rate;
        let flt_l = (TAU * self.flutter_phase).sin() * self.flutter * 0.0008 * self.sample_rate;
        let flt_r =
            (TAU * (self.flutter_phase + 0.5)).sin() * self.flutter * 0.0008 * self.sample_rate;

        let dbl_l = Self::read_frac(&self.buf_l, self.pos, base_s + detune_s + wow_l + flt_l);
        let dbl_r = Self::read_frac(
            &self.buf_r,
            self.pos,
            base_s * 1.13 - detune_s + wow_r + flt_r,
        );

        self.pos += 1;
        if self.pos >= self.buf_l.len() {
            self.pos = 0;
        }

        let mid = 0.5 * (dbl_l + dbl_r);
        let side = 0.5 * (dbl_l - dbl_r) * self.width;
        let wet_l = 0.5 * (dry_l + mid + side);
        let wet_r = 0.5 * (dry_r + mid - side);

        let out_l = (dry_l * (1.0 - self.mix) + wet_l * self.mix) as f32;
        let out_r = (dry_r * (1.0 - self.mix) + wet_r * self.mix) as f32;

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
    fn decorrelates_mono_vocal_and_stays_finite() {
        let mut p = AdtPlugin::new(48_000.0);
        p.set_params(&[32.0, 15.0, 35.0, 20.0, 80.0, 100.0]);
        let mut diff = 0.0_f64;
        for i in 0..8000 {
            let x = 0.3 * (TAU * 330.0 * i as f64 / 48_000.0).sin() as f32;
            let (l, r) = p.process_frame(x, x);
            assert!(l.is_finite() && r.is_finite());
            if i > 2500 {
                diff += f64::from((l - r).abs());
            }
        }
        assert!(diff > 1.0, "ADT should decorrelate stereo output");
    }
}
