//! Airwindows ButterComp2 port (MIT, Copyright (c) 2016 airwindows / Chris Johnson).
//!
//! Faithful port of `plugins/LinuxVST/src/ButterComp2/ButterComp2Proc.cpp`
//! (`processDoubleReplacing`). Original controls: Compress (A), Output (B),
//! Dry/Wet (C). Zero latency, zero allocations on the audio path.

use shared::plugins::{descriptor, PLUGIN_KIND_BUTTERCOMP2};

use crate::plugins::{DspPlugin, PluginMeter};

pub struct ButterComp2Plugin {
    sample_rate: f64,
    a: f64,
    b: f64,
    c: f64,
    control_a_pos_l: f64,
    control_a_neg_l: f64,
    control_b_pos_l: f64,
    control_b_neg_l: f64,
    target_pos_l: f64,
    target_neg_l: f64,
    last_output_l: f64,
    control_a_pos_r: f64,
    control_a_neg_r: f64,
    control_b_pos_r: f64,
    control_b_neg_r: f64,
    target_pos_r: f64,
    target_neg_r: f64,
    last_output_r: f64,
    flip: bool,
    meter: PluginMeter,
}

impl ButterComp2Plugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            a: 0.0,
            b: 0.5,
            c: 1.0,
            control_a_pos_l: 1.0,
            control_a_neg_l: 1.0,
            control_b_pos_l: 1.0,
            control_b_neg_l: 1.0,
            target_pos_l: 1.0,
            target_neg_l: 1.0,
            last_output_l: 0.0,
            control_a_pos_r: 1.0,
            control_a_neg_r: 1.0,
            control_b_pos_r: 1.0,
            control_b_neg_r: 1.0,
            target_pos_r: 1.0,
            target_neg_r: 1.0,
            last_output_r: 0.0,
            flip: false,
            meter: PluginMeter::default(),
        };
        p.prepare(sample_rate);
        p
    }

    #[allow(clippy::too_many_arguments)]
    fn channel_sample(
        input: f64,
        divisor: f64,
        remainder: f64,
        flip: bool,
        target_pos: &mut f64,
        target_neg: &mut f64,
        control_a_pos: &mut f64,
        control_a_neg: &mut f64,
        control_b_pos: &mut f64,
        control_b_neg: &mut f64,
    ) -> (f64, f64, f64) {
        let input_pos = (input + 1.0).max(0.0);
        let output_pos = (input_pos / 2.0).min(1.0);
        let input_pos_sq = input_pos * input_pos;
        *target_pos = *target_pos * divisor + input_pos_sq * remainder;
        let calc_pos = (1.0 / *target_pos).powi(2);

        let input_neg = (-input + 1.0).max(0.0);
        let output_neg = (input_neg / 2.0).min(1.0);
        let input_neg_sq = input_neg * input_neg;
        *target_neg = *target_neg * divisor + input_neg_sq * remainder;
        let calc_neg = (1.0 / *target_neg).powi(2);

        if input > 0.0 {
            if flip {
                *control_a_pos = *control_a_pos * divisor + calc_pos * remainder;
            } else {
                *control_b_pos = *control_b_pos * divisor + calc_pos * remainder;
            }
        } else if flip {
            *control_a_neg = *control_a_neg * divisor + calc_neg * remainder;
        } else {
            *control_b_neg = *control_b_neg * divisor + calc_neg * remainder;
        }

        let multiplier = if flip {
            *control_a_pos * output_pos + *control_a_neg * output_neg
        } else {
            *control_b_pos * output_pos + *control_b_neg * output_neg
        };
        (multiplier, output_pos, output_neg)
    }
}

impl DspPlugin for ButterComp2Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate as f64
        } else {
            48_000.0
        };
        self.reset();
    }

    fn reset(&mut self) {
        self.control_a_pos_l = 1.0;
        self.control_a_neg_l = 1.0;
        self.control_b_pos_l = 1.0;
        self.control_b_neg_l = 1.0;
        self.target_pos_l = 1.0;
        self.target_neg_l = 1.0;
        self.last_output_l = 0.0;
        self.control_a_pos_r = 1.0;
        self.control_a_neg_r = 1.0;
        self.control_b_pos_r = 1.0;
        self.control_b_neg_r = 1.0;
        self.target_pos_r = 1.0;
        self.target_neg_r = 1.0;
        self.last_output_r = 0.0;
        self.flip = false;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if params.len() != 3 {
            return;
        }
        let mut values = [0.0_f64; 3];
        if let Some(desc) = descriptor(PLUGIN_KIND_BUTTERCOMP2) {
            for i in 0..3 {
                let d = &desc.params[i];
                let v = if params[i].is_finite() { params[i] } else { d.default };
                values[i] = (v.clamp(d.min, d.max) / 100.0) as f64;
            }
        }
        self.a = values[0];
        self.b = values[1];
        self.c = values[2];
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

        let overall_scale = self.sample_rate / 44_100.0;
        let input_gain = 10.0_f64.powf(self.a * 14.0 / 20.0);
        let comp_factor = 0.012 * (self.a / 135.0);
        let output = self.b * 2.0;
        let wet = self.c;
        let output_gain = (input_gain - 1.0) / 1.5 + 1.0;

        input_l *= input_gain;
        input_r *= input_gain;

        let mut divisor_l = comp_factor / (1.0 + self.last_output_l.abs());
        divisor_l /= overall_scale;
        let remainder_l = divisor_l;
        divisor_l = 1.0 - divisor_l;
        let (mult_l, _, _) = Self::channel_sample(
            input_l,
            divisor_l,
            remainder_l,
            self.flip,
            &mut self.target_pos_l,
            &mut self.target_neg_l,
            &mut self.control_a_pos_l,
            &mut self.control_a_neg_l,
            &mut self.control_b_pos_l,
            &mut self.control_b_neg_l,
        );
        input_l = input_l * mult_l / output_gain;

        let mut divisor_r = comp_factor / (1.0 + self.last_output_r.abs());
        divisor_r /= overall_scale;
        let remainder_r = divisor_r;
        divisor_r = 1.0 - divisor_r;
        let (mult_r, _, _) = Self::channel_sample(
            input_r,
            divisor_r,
            remainder_r,
            self.flip,
            &mut self.target_pos_r,
            &mut self.target_neg_r,
            &mut self.control_a_pos_r,
            &mut self.control_a_neg_r,
            &mut self.control_b_pos_r,
            &mut self.control_b_neg_r,
        );
        input_r = input_r * mult_r / output_gain;

        if output != 1.0 {
            input_l *= output;
            input_r *= output;
        }
        if wet != 1.0 {
            input_l = input_l * wet + dry_l * (1.0 - wet);
            input_r = input_r * wet + dry_r * (1.0 - wet);
        }
        self.last_output_l = input_l;
        self.last_output_r = input_r;
        self.flip = !self.flip;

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

    fn default_plugin() -> ButterComp2Plugin {
        let mut p = ButterComp2Plugin::new(48_000.0);
        p.set_params(&default_params(PLUGIN_KIND_BUTTERCOMP2).unwrap());
        p
    }

    #[test]
    fn zero_latency_finite_and_allocation_free() {
        let mut p = default_plugin();
        assert_eq!(p.latency_samples(), 0);
        let mut acc = 0.0_f32;
        alloc_probe::arm();
        for i in 0..48_000 {
            let s = (i as f32 * 0.03).sin() * 0.6;
            let (l, r) = p.process_frame(s, -s * 0.7);
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() < 20.0 && r.abs() < 20.0);
            acc += l + r;
        }
        let count = alloc_probe::disarm();
        assert!(acc.is_finite());
        assert_eq!(count, 0, "ButterComp2 allocated on the audio path");
    }

    #[test]
    fn compression_changes_level_and_handles_extremes() {
        let mut params = default_params(PLUGIN_KIND_BUTTERCOMP2).unwrap();
        let mut light = ButterComp2Plugin::new(48_000.0);
        light.set_params(&params);
        params[0] = 90.0;
        let mut heavy = ButterComp2Plugin::new(48_000.0);
        heavy.set_params(&params);
        let mut light_rms = 0.0_f32;
        let mut heavy_rms = 0.0_f32;
        for i in 0..24_000 {
            let s = (i as f32 * 0.08).sin() * 0.5;
            light_rms += light.process_frame(s, s).0.powi(2);
            heavy_rms += heavy.process_frame(s, s).0.powi(2);
        }
        assert!((light_rms - heavy_rms).abs() > 0.5);
        let mut p = ButterComp2Plugin::new(96_000.0);
        p.set_params(&[f32::NAN, 999.0, 100.0]);
        for i in 0..2048 {
            let (l, r) = p.process_frame((i as f32 * 0.01).sin(), 0.0);
            assert!(l.is_finite() && r.is_finite());
        }
    }
}
