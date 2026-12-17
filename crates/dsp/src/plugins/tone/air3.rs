//! Airwindows Air3 port (MIT, Copyright (c) 2016 airwindows / Chris Johnson).
//!
//! Faithful port of `plugins/LinuxVST/src/Air3/Air3Proc.cpp`
//! (`processDoubleReplacing`). Original controls: Air (A), Gnd (B).

use shared::plugins::{descriptor, PLUGIN_KIND_AIR3};

use crate::plugins::{DspPlugin, PluginMeter};

const PV_AL1: usize = 0;
const PV_SL1: usize = 1;
const ACC_SL1: usize = 2;
const ACC2_SL1: usize = 3;
const PV_AL2: usize = 4;
const PV_SL2: usize = 5;
const ACC_SL2: usize = 6;
const ACC2_SL2: usize = 7;
const PV_AL3: usize = 8;
const PV_SL3: usize = 9;
const ACC_SL3: usize = 10;
const PV_AL4: usize = 11;
const PV_SL4: usize = 12;
const GNDAVG_L: usize = 13;
const OUT_AL: usize = 14;
const GAIN_AL: usize = 15;
const PV_AR1: usize = 16;
const PV_SR1: usize = 17;
const ACC_SR1: usize = 18;
const ACC2_SR1: usize = 19;
const PV_AR2: usize = 20;
const PV_SR2: usize = 21;
const ACC_SR2: usize = 22;
const ACC2_SR2: usize = 23;
const PV_AR3: usize = 24;
const PV_SR3: usize = 25;
const ACC_SR3: usize = 26;
const PV_AR4: usize = 27;
const PV_SR4: usize = 28;
const GNDAVG_R: usize = 29;
const OUT_AR: usize = 30;
const GAIN_AR: usize = 31;
const AIR_TOTAL: usize = 32;

pub struct Air3Plugin {
    sample_rate: f64,
    a: f64,
    b: f64,
    air: [f64; AIR_TOTAL],
    meter: PluginMeter,
}

impl Air3Plugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            a: 0.5,
            b: 0.5,
            air: [0.0; AIR_TOTAL],
            meter: PluginMeter::default(),
        };
        p.prepare(sample_rate);
        p
    }
}

impl DspPlugin for Air3Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate as f64
        } else {
            48_000.0
        };
        self.reset();
    }

    fn reset(&mut self) {
        self.air.fill(0.0);
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if params.len() != 2 {
            return;
        }
        let mut values = [0.0_f64; 2];
        if let Some(desc) = descriptor(PLUGIN_KIND_AIR3) {
            for i in 0..2 {
                let d = &desc.params[i];
                let v = if params[i].is_finite() { params[i] } else { d.default };
                values[i] = (v.clamp(d.min, d.max) / 100.0) as f64;
            }
        }
        self.a = values[0];
        self.b = values[1];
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
        let dry_l = input_l;
        let dry_r = input_r;
        let overall_scale = self.sample_rate / 44_100.0;

        let mut air_gain = self.a * 2.0;
        if air_gain > 1.0 {
            air_gain = air_gain.powf(3.0 + overall_scale.sqrt());
        }
        let gnd_gain = self.b * 2.0;

        let air = &mut self.air;
        air[PV_SL4] = air[PV_AL4] - air[PV_AL3];
        air[PV_SL3] = air[PV_AL3] - air[PV_AL2];
        air[PV_SL2] = air[PV_AL2] - air[PV_AL1];
        air[PV_SL1] = air[PV_AL1] - input_l;
        air[ACC_SL3] = air[PV_SL4] - air[PV_SL3];
        air[ACC_SL2] = air[PV_SL3] - air[PV_SL2];
        air[ACC_SL1] = air[PV_SL2] - air[PV_SL1];
        air[ACC2_SL2] = air[ACC_SL3] - air[ACC_SL2];
        air[ACC2_SL1] = air[ACC_SL2] - air[ACC_SL1];
        air[OUT_AL] = -(air[PV_AL1] + air[PV_SL3] + air[ACC2_SL2]
            - ((air[ACC2_SL2] + air[ACC2_SL1]) * 0.5));
        air[GAIN_AL] *= 0.5;
        air[GAIN_AL] += (dry_l - air[OUT_AL]).abs() * 0.5;
        let gain_limit = 0.3 * overall_scale.sqrt();
        if air[GAIN_AL] > gain_limit {
            air[GAIN_AL] = gain_limit;
        }
        air[PV_AL4] = air[PV_AL3];
        air[PV_AL3] = air[PV_AL2];
        air[PV_AL2] = air[PV_AL1];
        air[PV_AL1] = air[GAIN_AL] * air[OUT_AL] + dry_l;
        let mut gnd = dry_l - (air[OUT_AL] * 0.5 + dry_l * (0.457 - 0.017 * overall_scale));
        let temp = (gnd + air[GNDAVG_L]) * 0.5;
        air[GNDAVG_L] = gnd;
        gnd = temp;
        input_l = (dry_l - gnd) * air_gain + gnd * gnd_gain;

        air[PV_SR4] = air[PV_AR4] - air[PV_AR3];
        air[PV_SR3] = air[PV_AR3] - air[PV_AR2];
        air[PV_SR2] = air[PV_AR2] - air[PV_AR1];
        air[PV_SR1] = air[PV_AR1] - input_r;
        air[ACC_SR3] = air[PV_SR4] - air[PV_SR3];
        air[ACC_SR2] = air[PV_SR3] - air[PV_SR2];
        air[ACC_SR1] = air[PV_SR2] - air[PV_SR1];
        air[ACC2_SR2] = air[ACC_SR3] - air[ACC_SR2];
        air[ACC2_SR1] = air[ACC_SR2] - air[ACC_SR1];
        air[OUT_AR] = -(air[PV_AR1] + air[PV_SR3] + air[ACC2_SR2]
            - ((air[ACC2_SR2] + air[ACC2_SR1]) * 0.5));
        air[GAIN_AR] *= 0.5;
        air[GAIN_AR] += (dry_r - air[OUT_AR]).abs() * 0.5;
        if air[GAIN_AR] > gain_limit {
            air[GAIN_AR] = gain_limit;
        }
        air[PV_AR4] = air[PV_AR3];
        air[PV_AR3] = air[PV_AR2];
        air[PV_AR2] = air[PV_AR1];
        air[PV_AR1] = air[GAIN_AR] * air[OUT_AR] + dry_r;
        let mut gnd_r = dry_r - (air[OUT_AR] * 0.5 + dry_r * (0.457 - 0.017 * overall_scale));
        let temp_r = (gnd_r + air[GNDAVG_R]) * 0.5;
        air[GNDAVG_R] = gnd_r;
        gnd_r = temp_r;
        input_r = (dry_r - gnd_r) * air_gain + gnd_r * gnd_gain;

        let out_l = if input_l.is_finite() { input_l as f32 } else { 0.0 };
        let out_r = if input_r.is_finite() { input_r as f32 } else { 0.0 };
        self.meter.active = true;
        self.meter.input_peak = self.meter.input_peak.max(left.abs()).max(right.abs());
        self.meter.output_peak = self.meter.output_peak.max(out_l.abs()).max(out_r.abs());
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
    use crate::alloc_probe;
    use shared::plugins::default_params;

    #[test]
    fn air3_is_finite_bounded_zero_latency_and_allocation_free() {
        let mut p = Air3Plugin::new(48_000.0);
        p.set_params(&default_params(PLUGIN_KIND_AIR3).unwrap());
        assert_eq!(p.latency_samples(), 0);
        let mut acc = 0.0_f32;
        alloc_probe::arm();
        for i in 0..48_000 {
            let s = (i as f32 * 0.05).sin() * 0.6;
            let (l, r) = p.process_frame(s, -s * 0.8);
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() < 10.0 && r.abs() < 10.0);
            acc += l + r;
        }
        let count = alloc_probe::disarm();
        assert!(acc.is_finite());
        assert_eq!(count, 0);
        p.set_params(&[f32::NAN, 999.0]);
        let (l, r) = p.process_frame(0.1, -0.1);
        assert!(l.is_finite() && r.is_finite());
    }
}
