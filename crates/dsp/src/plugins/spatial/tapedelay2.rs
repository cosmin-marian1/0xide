//! Airwindows TapeDelay2-inspired tape delay (MIT, Copyright (c) 2016-2023 airwindows / Chris Johnson).
//!
//! Fractional interpolated delay line with tape drive saturation, wow/flutter modulation,
//! HPF/LPF in the feedback path, Stereo / Ping-Pong / Mono modes, and BPM sync hook.

use std::f64::consts::TAU;

use shared::plugins::{descriptor, PLUGIN_KIND_TAPEDELAY2};

use crate::plugins::{DspPlugin, PluginMeter};

const MAX_DELAY_SEC: f64 = 2.05;

struct FracDelay {
    buf: Vec<f64>,
    pos: usize,
}

impl FracDelay {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(8)],
            pos: 0,
        }
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
    }

    #[inline]
    fn read_frac(&self, delay_samples: f64) -> f64 {
        let len = self.buf.len();
        let max_d = (len - 2) as f64;
        let d = delay_samples.clamp(1.0, max_d);
        let d_int = d.floor() as usize;
        let frac = d - d_int as f64;
        let idx0 = (self.pos + len - d_int) % len;
        let idx1 = (idx0 + len - 1) % len;
        self.buf[idx0] * (1.0 - frac) + self.buf[idx1] * frac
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

pub struct TapeDelay2Plugin {
    sample_rate: f64,
    bpm: f64,
    time_ms: f64,
    sync: bool,
    subdivision: usize,
    feedback: f64,
    drive: f64,
    wow_flutter: f64,
    low_cut_hz: f64,
    high_cut_hz: f64,
    stereo_mode: usize, // 0=Stereo, 1=Ping-pong, 2=Mono
    mix: f64,
    delay_l: FracDelay,
    delay_r: FracDelay,
    lfo_phase: f64,
    smooth_delay: f64,
    hp_l: f64,
    hp_r: f64,
    lp_l: f64,
    lp_r: f64,
    hp_coeff: f64,
    lp_coeff: f64,
    meter: PluginMeter,
}

impl TapeDelay2Plugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            bpm: 120.0,
            time_ms: 250.0,
            sync: false,
            subdivision: 3,
            feedback: 0.30,
            drive: 0.25,
            wow_flutter: 0.20,
            low_cut_hz: 80.0,
            high_cut_hz: 8000.0,
            stereo_mode: 0,
            mix: 1.0,
            delay_l: FracDelay::new(16),
            delay_r: FracDelay::new(16),
            lfo_phase: 0.0,
            smooth_delay: 12_000.0,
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

    /// Tempo-sync hook for engine `SetTempo` integration.
    pub fn set_tempo_bpm(&mut self, bpm: f32) {
        if bpm.is_finite() {
            self.bpm = f64::from(bpm).clamp(30.0, 300.0);
        }
    }

    fn effective_delay_ms(&self) -> f64 {
        if !self.sync {
            return self.time_ms;
        }
        let quarter_ms = 60_000.0 / self.bpm;
        // 0=1/16, 1=1/8, 2=1/8d, 3=1/4, 4=1/4d, 5=1/8t, 6=1/2, 7=1/1
        let mul = match self.subdivision {
            0 => 0.25,
            1 => 0.5,
            2 => 0.75,
            3 => 1.0,
            4 => 1.5,
            5 => 1.0 / 3.0,
            6 => 2.0,
            _ => 4.0,
        };
        (quarter_ms * mul).clamp(1.0, 2000.0)
    }

    fn update_filters(&mut self) {
        self.hp_coeff = (-TAU * self.low_cut_hz / self.sample_rate).exp().clamp(0.0, 0.9999);
        self.lp_coeff = (1.0 - (-TAU * self.high_cut_hz / self.sample_rate).exp()).clamp(0.001, 1.0);
    }
}

impl DspPlugin for TapeDelay2Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            f64::from(sample_rate)
        } else {
            48_000.0
        };
        let cap = ((MAX_DELAY_SEC * self.sample_rate).ceil() as usize).max(64);
        self.delay_l = FracDelay::new(cap);
        self.delay_r = FracDelay::new(cap);
        self.reset();
        self.update_filters();
    }

    fn reset(&mut self) {
        self.delay_l.clear();
        self.delay_r.clear();
        self.lfo_phase = 0.0;
        self.smooth_delay = (self.effective_delay_ms() * 0.001 * self.sample_rate).max(1.0);
        self.hp_l = 0.0;
        self.hp_r = 0.0;
        self.lp_l = 0.0;
        self.lp_r = 0.0;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        let Some(desc) = descriptor(PLUGIN_KIND_TAPEDELAY2) else {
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
        self.time_ms = get(0);
        self.sync = get(1) >= 0.5;
        self.subdivision = (get(2).round() as usize).min(7);
        self.feedback = (get(3) / 100.0).clamp(0.0, 0.95);
        self.drive = get(4) / 100.0;
        self.wow_flutter = get(5) / 100.0;
        self.low_cut_hz = get(6);
        self.high_cut_hz = get(7);
        self.stereo_mode = (get(8).round() as usize).min(2);
        self.mix = get(9) / 100.0;
        self.update_filters();
    }

    fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let dry_l = if l.is_finite() { f64::from(l) } else { 0.0 };
        let dry_r = if r.is_finite() { f64::from(r) } else { 0.0 };
        let in_peak = dry_l.abs().max(dry_r.abs()) as f32;

        let target_delay = self.effective_delay_ms() * 0.001 * self.sample_rate;
        self.smooth_delay += 0.002 * (target_delay - self.smooth_delay);

        // Wow + flutter modulation
        self.lfo_phase += 1.8 / self.sample_rate;
        if self.lfo_phase >= 1.0 {
            self.lfo_phase -= 1.0;
        }
        let mod_samples =
            (TAU * self.lfo_phase).sin() * self.wow_flutter * 0.003 * self.sample_rate;

        let d_l = (self.smooth_delay + mod_samples).max(1.0);
        let d_r = (self.smooth_delay - mod_samples * 0.8).max(1.0);

        let tap_l = self.delay_l.read_frac(d_l);
        let tap_r = self.delay_r.read_frac(d_r);

        // Filter & tape saturate feedback
        self.hp_l = self.hp_coeff * self.hp_l + (1.0 - self.hp_coeff) * tap_l;
        self.hp_r = self.hp_coeff * self.hp_r + (1.0 - self.hp_coeff) * tap_r;
        let flt_l = tap_l - self.hp_l;
        let flt_r = tap_r - self.hp_r;

        self.lp_l += self.lp_coeff * (flt_l - self.lp_l);
        self.lp_r += self.lp_coeff * (flt_r - self.lp_r);

        let drv = 1.0 + self.drive * 2.5;
        let sat_l = (self.lp_l * drv).tanh() / drv.sqrt();
        let sat_r = (self.lp_r * drv).tanh() / drv.sqrt();

        let (fb_l, fb_r) = match self.stereo_mode {
            1 => (dry_l + sat_r * self.feedback, sat_l * self.feedback), // Ping-pong
            2 => {
                let m = 0.5 * (dry_l + dry_r) + 0.5 * (sat_l + sat_r) * self.feedback;
                (m, m)
            }
            _ => (dry_l + sat_l * self.feedback, dry_r + sat_r * self.feedback),
        };
        self.delay_l.push(fb_l.clamp(-4.0, 4.0));
        self.delay_r.push(fb_r.clamp(-4.0, 4.0));

        let out_l = (dry_l * (1.0 - self.mix) + sat_l * self.mix) as f32;
        let out_r = (dry_r * (1.0 - self.mix) + sat_r * self.mix) as f32;

        self.meter.active = true;
        self.meter.input_peak = in_peak;
        self.meter.output_peak = out_l.abs().max(out_r.abs());
        (out_l, out_r)
    }

    fn set_tempo_bpm(&mut self, bpm: f32) {
        TapeDelay2Plugin::set_tempo_bpm(self, bpm);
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
    fn feedback_stays_bounded_and_tempo_sync_changes_delay() {
        let mut p = TapeDelay2Plugin::new(48_000.0);
        p.set_tempo_bpm(120.0);
        p.set_params(&[250.0, 1.0, 3.0, 95.0, 50.0, 20.0, 80.0, 8000.0, 1.0, 100.0]);
        assert!((p.effective_delay_ms() - 500.0).abs() < 1e-3);
        p.set_tempo_bpm(150.0);
        assert!((p.effective_delay_ms() - 400.0).abs() < 1e-3);
        for i in 0..48_000 {
            let x = if i < 10 { 1.0 } else { 0.0 };
            let (l, r) = p.process_frame(x, x);
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() < 4.0 && r.abs() < 4.0);
        }
    }
}
