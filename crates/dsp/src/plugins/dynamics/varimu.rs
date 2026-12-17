//! Airwindows VariMu port (MIT, Copyright (c) 2016 airwindows / Chris Johnson).
//!
//! Faithful port of `plugins/LinuxVST/src/VariMu/VariMuProc.cpp`
//! (`processDoubleReplacing`): stereo-linked? No — original processes L/R
//! with independent coeff/speed states sharing threshold/flip/output/wet.
//! Original controls: Intensity (A), Speed (B), Output (C), Dry/Wet (D).

use shared::plugins::{descriptor, PLUGIN_KIND_VARIMU};

use crate::plugins::{DspPlugin, PluginMeter};

pub struct VariMuPlugin {
    sample_rate: f64,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    mu_vary_l: f64,
    mu_attack_l: f64,
    mu_new_speed_l: f64,
    mu_speed_al: f64,
    mu_speed_bl: f64,
    mu_coefficient_al: f64,
    mu_coefficient_bl: f64,
    previous_l: f64,
    mu_vary_r: f64,
    mu_attack_r: f64,
    mu_new_speed_r: f64,
    mu_speed_ar: f64,
    mu_speed_br: f64,
    mu_coefficient_ar: f64,
    mu_coefficient_br: f64,
    previous_r: f64,
    flip: bool,
    meter: PluginMeter,
}

impl VariMuPlugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            a: 0.0,
            b: 0.5,
            c: 1.0,
            d: 1.0,
            mu_vary_l: 1.0,
            mu_attack_l: 1.0,
            mu_new_speed_l: 10000.0,
            mu_speed_al: 10000.0,
            mu_speed_bl: 10000.0,
            mu_coefficient_al: 1.0,
            mu_coefficient_bl: 1.0,
            previous_l: 0.0,
            mu_vary_r: 1.0,
            mu_attack_r: 1.0,
            mu_new_speed_r: 10000.0,
            mu_speed_ar: 10000.0,
            mu_speed_br: 10000.0,
            mu_coefficient_ar: 1.0,
            mu_coefficient_br: 1.0,
            previous_r: 0.0,
            flip: false,
            meter: PluginMeter::default(),
        };
        p.prepare(sample_rate);
        p
    }
}

impl DspPlugin for VariMuPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate as f64
        } else {
            48_000.0
        };
        self.reset();
    }

    fn reset(&mut self) {
        self.mu_vary_l = 1.0;
        self.mu_attack_l = 1.0;
        self.mu_new_speed_l = 10000.0;
        self.mu_speed_al = 10000.0;
        self.mu_speed_bl = 10000.0;
        self.mu_coefficient_al = 1.0;
        self.mu_coefficient_bl = 1.0;
        self.previous_l = 0.0;
        self.mu_vary_r = 1.0;
        self.mu_attack_r = 1.0;
        self.mu_new_speed_r = 10000.0;
        self.mu_speed_ar = 10000.0;
        self.mu_speed_br = 10000.0;
        self.mu_coefficient_ar = 1.0;
        self.mu_coefficient_br = 1.0;
        self.previous_r = 0.0;
        self.flip = false;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if params.len() != 4 {
            return;
        }
        let mut values = [0.0_f64; 4];
        if let Some(desc) = descriptor(PLUGIN_KIND_VARIMU) {
            for i in 0..4 {
                let d = &desc.params[i];
                let v = if params[i].is_finite() { params[i] } else { d.default };
                values[i] = (v.clamp(d.min, d.max) / 100.0) as f64;
            }
        }
        self.a = values[0];
        self.b = values[1];
        self.c = values[2];
        self.d = values[3];
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut input_l = left as f64;
        let mut input_r = right as f64;
        if !input_l.is_finite() {
            input_l = 0.0;
        }
        if !input_r.is_finite() {
            input_r = 0.0;
        }
        let dry_l = input_l;
        let dry_r = input_r;

        let overall_scale = 2.0 / 44_100.0 * self.sample_rate;
        let threshold = 1.001 - (1.0 - (1.0 - self.a).powi(3));
        let mut mu_makeup_gain = (1.0 / threshold).sqrt();
        mu_makeup_gain = (mu_makeup_gain + mu_makeup_gain.sqrt()) / 2.0;
        mu_makeup_gain = mu_makeup_gain.sqrt();
        let out_gain = mu_makeup_gain.sqrt();
        let release = (1.15 - self.b).powi(5) * 32768.0 / overall_scale;
        let fastest = release.sqrt();

        let squared_l = if input_l.abs() > self.previous_l.abs() {
            self.previous_l * self.previous_l
        } else {
            input_l * input_l
        };
        self.previous_l = input_l;
        input_l *= mu_makeup_gain;
        let squared_r = if input_r.abs() > self.previous_r.abs() {
            self.previous_r * self.previous_r
        } else {
            input_r * input_r
        };
        self.previous_r = input_r;
        input_r *= mu_makeup_gain;

        let (speed_l, coeff_l) = if self.flip {
            (&mut self.mu_speed_al, &mut self.mu_coefficient_al)
        } else {
            (&mut self.mu_speed_bl, &mut self.mu_coefficient_bl)
        };
        let factor_l = update_mu(
            &mut self.mu_vary_l,
            &mut self.mu_attack_l,
            &mut self.mu_new_speed_l,
            speed_l,
            coeff_l,
            squared_l,
            threshold,
            release,
            fastest,
        );
        let (speed_r, coeff_r) = if self.flip {
            (&mut self.mu_speed_ar, &mut self.mu_coefficient_ar)
        } else {
            (&mut self.mu_speed_br, &mut self.mu_coefficient_br)
        };
        let factor_r = update_mu(
            &mut self.mu_vary_r,
            &mut self.mu_attack_r,
            &mut self.mu_new_speed_r,
            speed_r,
            coeff_r,
            squared_r,
            threshold,
            release,
            fastest,
        );
        input_l *= factor_l;
        input_r *= factor_r;
        self.flip = !self.flip;

        let output = out_gain * self.c;
        if output < 1.0 {
            input_l *= output;
            input_r *= output;
        }
        let wet = self.d;
        if wet < 1.0 {
            input_l = dry_l * (1.0 - wet) + input_l * wet;
            input_r = dry_r * (1.0 - wet) + input_r * wet;
        }

        let out_l = if input_l.is_finite() { input_l as f32 } else { 0.0 };
        let out_r = if input_r.is_finite() { input_r as f32 } else { 0.0 };
        self.meter.active = true;
        self.meter.input_peak = self.meter.input_peak.max(left.abs()).max(right.abs());
        self.meter.output_peak = self.meter.output_peak.max(out_l.abs()).max(out_r.abs());
        let min_factor = factor_l.min(factor_r).max(1.0e-9);
        self.meter.gain_reduction_db = self
            .meter
            .gain_reduction_db
            .min((20.0 * min_factor.log10()) as f32);
        (out_l, out_r)
    }

    fn latency_samples(&self) -> u32 {
        0
    }

    fn meter(&self) -> PluginMeter {
        self.meter
    }
}

#[allow(clippy::too_many_arguments)]
fn update_mu(
    mu_vary: &mut f64,
    mu_attack: &mut f64,
    mu_new_speed: &mut f64,
    mu_speed: &mut f64,
    mu_coefficient: &mut f64,
    squared_sample: f64,
    threshold: f64,
    release: f64,
    fastest: f64,
) -> f64 {
    let power = squared_sample.abs();
    if power > threshold {
        *mu_vary = threshold / power;
        *mu_attack = mu_speed.abs().sqrt();
        *mu_coefficient *= *mu_attack - 1.0;
        if *mu_vary < threshold {
            *mu_coefficient += threshold;
        } else {
            *mu_coefficient += *mu_vary;
        }
        *mu_coefficient /= *mu_attack;
    } else {
        *mu_coefficient = (*mu_coefficient * (*mu_speed * *mu_speed - 1.0) + 1.0)
            / (*mu_speed * *mu_speed);
    }
    *mu_new_speed = *mu_speed * (*mu_speed - 1.0) + (squared_sample * release).abs() + fastest;
    *mu_speed = *mu_new_speed / *mu_speed;
    (*mu_coefficient + mu_coefficient.powi(2)) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alloc_probe;
    use shared::plugins::default_params;

    fn default_plugin() -> VariMuPlugin {
        let mut p = VariMuPlugin::new(48_000.0);
        p.set_params(&default_params(PLUGIN_KIND_VARIMU).unwrap());
        p
    }

    #[test]
    fn zero_latency_and_finite_bounded_output() {
        let mut p = default_plugin();
        let mut out = Vec::new();
        for i in 0..4096 {
            let s = (i as f32 * 0.02).sin() * 0.9;
            let (l, r) = p.process_frame(s, -s * 0.8);
            assert!(l.is_finite() && r.is_finite());
            out.push(l);
        }
        assert_eq!(p.latency_samples(), 0);
        assert!(out.iter().all(|v| v.abs() < 10.0));
    }

    #[test]
    fn processing_is_allocation_free() {
        let mut p = default_plugin();
        let mut acc = 0.0_f32;
        alloc_probe::arm();
        for i in 0..48_000 {
            let s = (i as f32 * 0.04).sin() * 0.7;
            let (l, r) = p.process_frame(s, -s);
            acc += l + r;
        }
        let count = alloc_probe::disarm();
        assert!(acc.is_finite());
        assert_eq!(count, 0, "VariMu allocated on the audio path");
    }

    #[test]
    fn intensity_changes_dynamic_level() {
        let mut params = default_params(PLUGIN_KIND_VARIMU).unwrap();
        let mut soft = VariMuPlugin::new(48_000.0);
        soft.set_params(&params);
        params[0] = 80.0;
        let mut heavy = VariMuPlugin::new(48_000.0);
        heavy.set_params(&params);
        let mut soft_rms = 0.0_f32;
        let mut heavy_rms = 0.0_f32;
        for i in 0..24_000 {
            let s = (i as f32 * 0.06).sin() * 0.6;
            soft_rms += soft.process_frame(s, s).0.powi(2);
            heavy_rms += heavy.process_frame(s, s).0.powi(2);
        }
        assert!((soft_rms - heavy_rms).abs() > 1.0);
    }

    #[test]
    fn resets_and_handles_bad_params() {
        let mut p = VariMuPlugin::new(96_000.0);
        p.set_params(&[f32::NAN, 999.0, -5.0, 100.0]);
        for i in 0..2048 {
            let (l, r) = p.process_frame((i as f32 * 0.01).sin(), 0.0);
            assert!(l.is_finite() && r.is_finite());
        }
        p.reset();
        assert_eq!(p.process_frame(0.0, 0.0), (0.0, 0.0));
    }
}
