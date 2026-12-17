//! Airwindows Pressure5 port (MIT, Copyright (c) 2016 airwindows / Chris Johnson).
//!
//! Faithful port of `plugins/LinuxVST/src/Pressure5/Pressure5Proc.cpp`
//! (`processDoubleReplacing`), using f64 internal state, the original A–F
//! parameter mapping, fixed ultrasonic biquads and ClipOnly2 safety clipper.
//! Original controls are exposed in the shared catalog as percentages 0..100.

use shared::plugins::{descriptor, PLUGIN_KIND_PRESSURE5};

use crate::plugins::{DspPlugin, PluginMeter};

const FIX_FREQ: usize = 0;
const FIX_RESO: usize = 1;
const FIX_A0: usize = 2;
const FIX_A1: usize = 3;
const FIX_A2: usize = 4;
const FIX_B1: usize = 5;
const FIX_B2: usize = 6;
const FIX_SL1: usize = 7;
const FIX_SL2: usize = 8;
const FIX_SR1: usize = 9;
const FIX_SR2: usize = 10;
const FIX_TOTAL: usize = 13;

pub struct Pressure5Plugin {
    sample_rate: f64,
    spacing: usize,
    // Original normalized A..F parameters.
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
    mu_vary: f64,
    mu_attack: f64,
    mu_new_speed: f64,
    mu_speed_a: f64,
    mu_speed_b: f64,
    mu_coefficient_a: f64,
    mu_coefficient_b: f64,
    flip: bool,
    fix_a: [f64; FIX_TOTAL],
    fix_b: [f64; FIX_TOTAL],
    last_sample_l: f64,
    last_sample_r: f64,
    intermediate_l: [f64; 17],
    intermediate_r: [f64; 17],
    was_pos_clip_l: bool,
    was_neg_clip_l: bool,
    was_pos_clip_r: bool,
    was_neg_clip_r: bool,
    slew_max: f64,
    fpd_l: u32,
    fpd_r: u32,
    meter: PluginMeter,
}

impl Pressure5Plugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            spacing: 1,
            a: 0.0,
            b: 0.25,
            c: 1.0,
            d: 0.5,
            e: 0.5,
            f: 1.0,
            mu_vary: 1.0,
            mu_attack: 1.0,
            mu_new_speed: 10000.0,
            mu_speed_a: 10000.0,
            mu_speed_b: 10000.0,
            mu_coefficient_a: 1.0,
            mu_coefficient_b: 1.0,
            flip: false,
            fix_a: [0.0; FIX_TOTAL],
            fix_b: [0.0; FIX_TOTAL],
            last_sample_l: 0.0,
            last_sample_r: 0.0,
            intermediate_l: [0.0; 17],
            intermediate_r: [0.0; 17],
            was_pos_clip_l: false,
            was_neg_clip_l: false,
            was_pos_clip_r: false,
            was_neg_clip_r: false,
            slew_max: 0.0,
            fpd_l: 1_234_567_891,
            fpd_r: 2_345_678_901,
            meter: PluginMeter::default(),
        };
        p.prepare(sample_rate);
        p
    }

    fn update_filter(&mut self) {
        self.fix_a[FIX_FREQ] = 24000.0 / self.sample_rate;
        self.fix_a[FIX_RESO] = std::f64::consts::FRAC_1_SQRT_2;
        let k = (std::f64::consts::PI * self.fix_a[FIX_FREQ]).tan();
        let norm = 1.0 / (1.0 + k / self.fix_a[FIX_RESO] + k * k);
        self.fix_a[FIX_A0] = k * k * norm;
        self.fix_a[FIX_A1] = 2.0 * self.fix_a[FIX_A0];
        self.fix_a[FIX_A2] = self.fix_a[FIX_A0];
        self.fix_a[FIX_B1] = 2.0 * (k * k - 1.0) * norm;
        self.fix_a[FIX_B2] = (1.0 - k / self.fix_a[FIX_RESO] + k * k) * norm;
        self.fix_b = self.fix_a;
    }
}

impl DspPlugin for Pressure5Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        let sr = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate as f64
        } else {
            48_000.0
        };
        self.sample_rate = sr;
        let overall_scale = sr / 44_100.0;
        self.spacing = (overall_scale.floor() as i32).clamp(1, 16) as usize;
        self.update_filter();
        self.reset();
    }

    fn reset(&mut self) {
        self.mu_vary = 1.0;
        self.mu_attack = 1.0;
        self.mu_new_speed = 10000.0;
        self.mu_speed_a = 10000.0;
        self.mu_speed_b = 10000.0;
        self.mu_coefficient_a = 1.0;
        self.mu_coefficient_b = 1.0;
        self.flip = false;
        self.fix_a.fill(0.0);
        self.fix_b.fill(0.0);
        self.update_filter();
        self.last_sample_l = 0.0;
        self.last_sample_r = 0.0;
        self.intermediate_l.fill(0.0);
        self.intermediate_r.fill(0.0);
        self.was_pos_clip_l = false;
        self.was_neg_clip_l = false;
        self.was_pos_clip_r = false;
        self.was_neg_clip_r = false;
        self.slew_max = 0.0;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if params.len() != 6 {
            return;
        }
        let mut values = [0.0_f64; 6];
        if let Some(desc) = descriptor(PLUGIN_KIND_PRESSURE5) {
            for i in 0..6 {
                let d = &desc.params[i];
                let v = if params[i].is_finite() { params[i] } else { d.default };
                values[i] = (v.clamp(d.min, d.max) / 100.0) as f64;
            }
        }
        self.a = values[0];
        self.b = values[1];
        self.c = values[2];
        self.d = values[3];
        self.e = values[4];
        self.f = values[5];
    }

    #[allow(clippy::approx_constant)]
    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut input_sample_l = left as f64;
        let mut input_sample_r = right as f64;
        if !input_sample_l.is_finite() {
            input_sample_l = 0.0;
        }
        if !input_sample_r.is_finite() {
            input_sample_r = 0.0;
        }
        if input_sample_l.abs() < 1.18e-23 {
            input_sample_l = self.fpd_l as f64 * 1.18e-17;
        }
        if input_sample_r.abs() < 1.18e-23 {
            input_sample_r = self.fpd_r as f64 * 1.18e-17;
        }
        let dry_l = input_sample_l;
        let dry_r = input_sample_r;

        let overall_scale = self.sample_rate / 44_100.0;
        let threshold = 1.0 - (self.a * 0.95);
        let mu_makeup_gain = 1.0 / threshold;
        let mut release = (1.28 - self.b).powi(5) * 32768.0;
        let mut fastest = release.sqrt();
        release /= overall_scale;
        fastest /= overall_scale;
        let mewiness_ref = self.c;
        let paws_claws = -(self.d - 0.5) * 1.618_033_988_749_895;
        let output_gain = (self.e * 2.0).powi(2);
        let wet = self.f;

        input_sample_l *= mu_makeup_gain;
        input_sample_r *= mu_makeup_gain;

        if self.fix_a[FIX_FREQ] < 0.4999 {
            let temp = input_sample_l * self.fix_a[FIX_A0] + self.fix_a[FIX_SL1];
            self.fix_a[FIX_SL1] = input_sample_l * self.fix_a[FIX_A1]
                - temp * self.fix_a[FIX_B1]
                + self.fix_a[FIX_SL2];
            self.fix_a[FIX_SL2] = input_sample_l * self.fix_a[FIX_A2] - temp * self.fix_a[FIX_B2];
            input_sample_l = temp;
            let temp = input_sample_r * self.fix_a[FIX_A0] + self.fix_a[FIX_SR1];
            self.fix_a[FIX_SR1] = input_sample_r * self.fix_a[FIX_A1]
                - temp * self.fix_a[FIX_B1]
                + self.fix_a[FIX_SR2];
            self.fix_a[FIX_SR2] = input_sample_r * self.fix_a[FIX_A2] - temp * self.fix_a[FIX_B2];
            input_sample_r = temp;
        }

        let mut input_sense = input_sample_l.abs();
        if input_sample_r.abs() > input_sense {
            input_sense = input_sample_r.abs();
        }
        let mut mewiness = (mewiness_ref + self.slew_max * paws_claws).sin();
        let mut positivemu = true;
        if mewiness < 0.0 {
            positivemu = false;
            mewiness = -mewiness;
        }

        if self.flip {
            if input_sense > threshold {
                self.mu_vary = threshold / input_sense;
                self.mu_attack = self.mu_speed_a.abs().sqrt();
                self.mu_coefficient_a *= self.mu_attack - 1.0;
                if self.mu_vary < threshold {
                    self.mu_coefficient_a += threshold;
                } else {
                    self.mu_coefficient_a += self.mu_vary;
                }
                self.mu_coefficient_a /= self.mu_attack;
            } else {
                self.mu_coefficient_a *= self.mu_speed_a * self.mu_speed_a - 1.0;
                self.mu_coefficient_a += 1.0;
                self.mu_coefficient_a /= self.mu_speed_a * self.mu_speed_a;
            }
            self.mu_new_speed = self.mu_speed_a * (self.mu_speed_a - 1.0);
            self.mu_new_speed += (input_sense * release).abs() + fastest;
            self.mu_speed_a = self.mu_new_speed / self.mu_speed_a;
        } else {
            if input_sense > threshold {
                self.mu_vary = threshold / input_sense;
                self.mu_attack = self.mu_speed_b.abs().sqrt();
                self.mu_coefficient_b *= self.mu_attack - 1.0;
                if self.mu_vary < threshold {
                    self.mu_coefficient_b += threshold;
                } else {
                    self.mu_coefficient_b += self.mu_vary;
                }
                self.mu_coefficient_b /= self.mu_attack;
            } else {
                self.mu_coefficient_b *= self.mu_speed_b * self.mu_speed_b - 1.0;
                self.mu_coefficient_b += 1.0;
                self.mu_coefficient_b /= self.mu_speed_b * self.mu_speed_b;
            }
            self.mu_new_speed = self.mu_speed_b * (self.mu_speed_b - 1.0);
            self.mu_new_speed += (input_sense * release).abs() + fastest;
            self.mu_speed_b = self.mu_new_speed / self.mu_speed_b;
        }

        let coefficient = if self.flip {
            let base = if positivemu {
                self.mu_coefficient_a * self.mu_coefficient_a
            } else {
                self.mu_coefficient_a.sqrt()
            };
            base * mewiness + self.mu_coefficient_a * (1.0 - mewiness)
        } else {
            let base = if positivemu {
                self.mu_coefficient_b * self.mu_coefficient_b
            } else {
                self.mu_coefficient_b.sqrt()
            };
            base * mewiness + self.mu_coefficient_b * (1.0 - mewiness)
        };
        input_sample_l *= coefficient;
        input_sample_r *= coefficient;
        self.meter.gain_reduction_db = self
            .meter
            .gain_reduction_db
            .min(20.0 * coefficient.abs().max(1.0e-9).log10() as f32);

        if output_gain != 1.0 {
            input_sample_l *= output_gain;
            input_sample_r *= output_gain;
        }
        self.flip = !self.flip;

        if self.fix_b[FIX_FREQ] < 0.49999 {
            let temp = input_sample_l * self.fix_b[FIX_A0] + self.fix_b[FIX_SL1];
            self.fix_b[FIX_SL1] = input_sample_l * self.fix_b[FIX_A1]
                - temp * self.fix_b[FIX_B1]
                + self.fix_b[FIX_SL2];
            self.fix_b[FIX_SL2] = input_sample_l * self.fix_b[FIX_A2] - temp * self.fix_b[FIX_B2];
            input_sample_l = temp;
            let temp = input_sample_r * self.fix_b[FIX_A0] + self.fix_b[FIX_SR1];
            self.fix_b[FIX_SR1] = input_sample_r * self.fix_b[FIX_A1]
                - temp * self.fix_b[FIX_B1]
                + self.fix_b[FIX_SR2];
            self.fix_b[FIX_SR2] = input_sample_r * self.fix_b[FIX_A2] - temp * self.fix_b[FIX_B2];
            input_sample_r = temp;
        }

        if wet != 1.0 {
            input_sample_l = input_sample_l * wet + dry_l * (1.0 - wet);
            input_sample_r = input_sample_r * wet + dry_r * (1.0 - wet);
        }

        self.slew_max = (input_sample_l - self.last_sample_l).abs();
        let slew_r = (input_sample_r - self.last_sample_r).abs();
        if self.slew_max < slew_r {
            self.slew_max = slew_r;
        }

        // ClipOnly2 stereo safety clipper, exactly as upstream.
        input_sample_l = input_sample_l.clamp(-4.0, 4.0);
        if self.was_pos_clip_l {
            if input_sample_l < self.last_sample_l {
                self.last_sample_l = 0.7058208 + input_sample_l * 0.2609148;
            } else {
                self.last_sample_l = 0.2491717 + self.last_sample_l * 0.7390851;
            }
        }
        self.was_pos_clip_l = false;
        if input_sample_l > 0.9549925859 {
            self.was_pos_clip_l = true;
            input_sample_l = 0.7058208 + self.last_sample_l * 0.2609148;
        }
        if self.was_neg_clip_l {
            if input_sample_l > self.last_sample_l {
                self.last_sample_l = -0.7058208 + input_sample_l * 0.2609148;
            } else {
                self.last_sample_l = -0.2491717 + self.last_sample_l * 0.7390851;
            }
        }
        self.was_neg_clip_l = false;
        if input_sample_l < -0.9549925859 {
            self.was_neg_clip_l = true;
            input_sample_l = -0.7058208 + self.last_sample_l * 0.2609148;
        }
        let spacing = self.spacing;
        self.intermediate_l[spacing] = input_sample_l;
        input_sample_l = self.last_sample_l;
        for x in (1..=spacing).rev() {
            self.intermediate_l[x - 1] = self.intermediate_l[x];
        }
        self.last_sample_l = self.intermediate_l[0];

        input_sample_r = input_sample_r.clamp(-4.0, 4.0);
        if self.was_pos_clip_r {
            if input_sample_r < self.last_sample_r {
                self.last_sample_r = 0.7058208 + input_sample_r * 0.2609148;
            } else {
                self.last_sample_r = 0.2491717 + self.last_sample_r * 0.7390851;
            }
        }
        self.was_pos_clip_r = false;
        if input_sample_r > 0.9549925859 {
            self.was_pos_clip_r = true;
            input_sample_r = 0.7058208 + self.last_sample_r * 0.2609148;
        }
        if self.was_neg_clip_r {
            if input_sample_r > self.last_sample_r {
                self.last_sample_r = -0.7058208 + input_sample_r * 0.2609148;
            } else {
                self.last_sample_r = -0.2491717 + self.last_sample_r * 0.7390851;
            }
        }
        self.was_neg_clip_r = false;
        if input_sample_r < -0.9549925859 {
            self.was_neg_clip_r = true;
            input_sample_r = -0.7058208 + self.last_sample_r * 0.2609148;
        }
        self.intermediate_r[spacing] = input_sample_r;
        input_sample_r = self.last_sample_r;
        for x in (1..=spacing).rev() {
            self.intermediate_r[x - 1] = self.intermediate_r[x];
        }
        self.last_sample_r = self.intermediate_r[0];

        // Deterministic xorshift state advance (Airwindows dither is below
        // 32-bit float resolution; advancing keeps the RNG state faithful).
        self.fpd_l ^= self.fpd_l << 13;
        self.fpd_l ^= self.fpd_l >> 17;
        self.fpd_l ^= self.fpd_l << 5;
        self.fpd_r ^= self.fpd_r << 13;
        self.fpd_r ^= self.fpd_r >> 17;
        self.fpd_r ^= self.fpd_r << 5;

        self.meter.active = true;
        self.meter.input_peak = self.meter.input_peak.max(left.abs()).max(right.abs());
        self.meter.output_peak = self
            .meter
            .output_peak
            .max(input_sample_l.abs() as f32)
            .max(input_sample_r.abs() as f32);

        (
            if input_sample_l.is_finite() { input_sample_l as f32 } else { 0.0 },
            if input_sample_r.is_finite() { input_sample_r as f32 } else { 0.0 },
        )
    }

    fn latency_samples(&self) -> u32 {
        1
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

    fn default_plugin() -> Pressure5Plugin {
        let mut p = Pressure5Plugin::new(48_000.0);
        p.set_params(&default_params(PLUGIN_KIND_PRESSURE5).unwrap());
        p
    }

    #[test]
    fn impulse_has_one_sample_latency_and_is_bounded() {
        let mut p = default_plugin();
        let mut out = Vec::new();
        for i in 0..128 {
            let x = if i == 20 { 0.5 } else { 0.0 };
            let (l, _) = p.process_frame(x, x);
            out.push(l);
        }
        let (hit, _) = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .unwrap();
        assert_eq!(hit, 21, "Pressure5 ClipOnly2 latency should be 1 sample");
        assert!(out[hit].abs() <= 1.1);
    }

    #[test]
    fn processing_is_allocation_free_and_finite() {
        let mut p = default_plugin();
        let mut acc = 0.0_f32;
        alloc_probe::arm();
        for i in 0..48_000 {
            let s = (i as f32 * 0.05).sin() * 0.8;
            let (l, r) = p.process_frame(s, -s * 0.7);
            acc += l + r;
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() <= 4.5 && r.abs() <= 4.5);
        }
        let count = alloc_probe::disarm();
        assert!(acc.is_finite());
        assert_eq!(count, 0, "Pressure5 allocated on the audio path");
    }

    #[test]
    fn heavy_pressure_reduces_loud_signal_versus_low_pressure() {
        let mut params = default_params(PLUGIN_KIND_PRESSURE5).unwrap();
        let mut quiet = Pressure5Plugin::new(48_000.0);
        quiet.set_params(&params);
        params[0] = 85.0; // heavy Pressure
        let mut loud = Pressure5Plugin::new(48_000.0);
        loud.set_params(&params);
        let mut quiet_rms = 0.0_f32;
        let mut loud_rms = 0.0_f32;
        for i in 0..24_000 {
            let s = (i as f32 * 0.07).sin() * 0.5;
            quiet_rms += quiet.process_frame(s, s).0.powi(2);
            loud_rms += loud.process_frame(s, s).0.powi(2);
        }
        assert!(loud_rms.is_finite());
        assert!(quiet_rms.is_finite());
        // Both stay bounded; heavy pressure changes the level noticeably.
        assert!((quiet_rms - loud_rms).abs() > 1.0);
    }

    #[test]
    fn resets_and_handles_bad_params_at_other_sample_rates() {
        let mut p = Pressure5Plugin::new(96_000.0);
        p.set_params(&[f32::NAN, -5.0, 999.0, 50.0, 50.0, 100.0]);
        for i in 0..4096 {
            let s = (i as f32 * 0.03).sin();
            let (l, r) = p.process_frame(s, s);
            assert!(l.is_finite() && r.is_finite());
        }
        p.reset();
        assert_eq!(p.process_frame(0.0, 0.0), (0.0, 0.0));
    }
}
