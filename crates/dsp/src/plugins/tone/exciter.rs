//! Airwindows Exciter port (MIT, Copyright (c) 2016 airwindows / Chris Johnson).
//!
//! Faithful port of `plugins/LinuxVST/src/Exciter/ExciterProc.cpp`
//! (`processDoubleReplacing`). Original controls: Freq (A), Excite (B).

use shared::plugins::{descriptor, PLUGIN_KIND_EXCITER};

use crate::plugins::{DspPlugin, PluginMeter};

pub struct ExciterPlugin {
    sample_rate: f64,
    a: f64,
    b: f64,
    biquad: [f64; 11],
    meter: PluginMeter,
}

impl ExciterPlugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            a: 0.6,
            b: 0.0,
            biquad: [0.0; 11],
            meter: PluginMeter::default(),
        };
        p.prepare(sample_rate);
        p
    }

    fn update_filter(&mut self) {
        self.biquad[0] = ((self.a * 7000.0) + 8000.0) / self.sample_rate;
        self.biquad[1] = self.a + self.b + std::f64::consts::FRAC_1_SQRT_2;
        let _boost = self.b.powi(2) * 16.0;
        let k = (std::f64::consts::PI * self.biquad[0]).tan();
        let norm = 1.0 / (1.0 + k / self.biquad[1] + k * k);
        self.biquad[2] = k / std::f64::consts::FRAC_1_SQRT_2 * norm;
        self.biquad[4] = -self.biquad[2];
        self.biquad[5] = 2.0 * (k * k - 1.0) * norm;
        self.biquad[6] = (1.0 - k / self.biquad[1] + k * k) * norm;
        self.biquad[3] = 0.0;
    }
}

impl DspPlugin for ExciterPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate as f64
        } else {
            48_000.0
        };
        self.update_filter();
        self.reset();
    }

    fn reset(&mut self) {
        self.biquad[7..].fill(0.0);
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if params.len() != 2 {
            return;
        }
        let mut values = [0.0_f64; 2];
        if let Some(desc) = descriptor(PLUGIN_KIND_EXCITER) {
            for i in 0..2 {
                let d = &desc.params[i];
                let v = if params[i].is_finite() { params[i] } else { d.default };
                values[i] = (v.clamp(d.min, d.max) / 100.0) as f64;
            }
        }
        self.a = values[0];
        self.b = values[1];
        self.update_filter();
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
        if input_l.abs() < 1.18e-23 {
            input_l = 1.18e-17;
        }
        if input_r.abs() < 1.18e-23 {
            input_r = 1.18e-17;
        }
        let boost = self.b.powi(2) * 16.0;
        let b = &mut self.biquad;
        let out_l = input_l * b[2] + b[7];
        b[7] = input_l * b[3] - out_l * b[5] + b[8];
        b[8] = input_l * b[4] - out_l * b[6];
        let out_r = input_r * b[2] + b[9];
        b[9] = input_r * b[3] - out_r * b[5] + b[10];
        b[10] = input_r * b[4] - out_r * b[6];

        let pi = std::f64::consts::PI;
        let process = |sample: f64| -> f64 {
            let mut s = (sample * boost).clamp(-pi, pi);
            s -= s.sin();
            s = (s * boost).clamp(-pi, pi);
            s.sin()
        };
        let wet_l = process(out_l);
        let wet_r = process(out_r);
        input_l = (input_l - wet_l).clamp(-1.0, 1.0);
        input_r = (input_r - wet_r).clamp(-1.0, 1.0);

        let out_l_f = if input_l.is_finite() { input_l as f32 } else { 0.0 };
        let out_r_f = if input_r.is_finite() { input_r as f32 } else { 0.0 };
        self.meter.active = true;
        self.meter.input_peak = self.meter.input_peak.max(left.abs()).max(right.abs());
        self.meter.output_peak = self.meter.output_peak.max(out_l_f.abs()).max(out_r_f.abs());
        (out_l_f, out_r_f)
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
    use crate::alloc_probe;
    use shared::plugins::default_params;

    #[test]
    fn exciter_is_finite_bounded_and_allocation_free() {
        let mut p = ExciterPlugin::new(48_000.0);
        let mut params = default_params(PLUGIN_KIND_EXCITER).unwrap();
        params[1] = 50.0;
        p.set_params(&params);
        let mut acc = 0.0_f32;
        alloc_probe::arm();
        for i in 0..48_000 {
            let s = (i as f32 * 0.04).sin() * 0.5;
            let (l, r) = p.process_frame(s, -s);
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() <= 1.0 && r.abs() <= 1.0);
            acc += l + r;
        }
        let count = alloc_probe::disarm();
        assert!(acc.is_finite());
        assert_eq!(count, 0);
        p.set_params(&[f32::NAN, 999.0]);
        let (l, r) = p.process_frame(0.2, -0.2);
        assert!(l.is_finite() && r.is_finite());
    }
}
