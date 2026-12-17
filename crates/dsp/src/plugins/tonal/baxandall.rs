//! Airwindows Baxandall port (MIT, Copyright (c) 2016 airwindows / Chris Johnson).
//!
//! Ported to Rust from `plugins/LinuxVST/src/Baxandall/BaxandallProc.cpp` (MIT).
//! Uses f64 interleaved A/B biquads with Console5 sin/asin encoding and
//! catalog-mapped Bass/Treble gain, turnover frequency, and Output trim.

use std::f64::consts::PI;

use shared::plugins::{descriptor, PLUGIN_KIND_BAXANDALL};

use crate::plugins::{DspPlugin, PluginMeter};

#[derive(Clone, Copy, Default)]
struct BiquadState {
    a0: f64,
    a1: f64,
    a2: f64,
    b1: f64,
    b2: f64,
    s1: f64,
    s2: f64,
}

impl BiquadState {
    fn set_coeffs(&mut self, norm_freq: f64, q: f64) {
        let f = norm_freq.clamp(1e-5, 0.45);
        let k = (PI * f).tan();
        let norm = 1.0 / (1.0 + k / q + k * k);
        self.a0 = k * k * norm;
        self.a1 = 2.0 * self.a0;
        self.a2 = self.a0;
        self.b1 = 2.0 * (k * k - 1.0) * norm;
        self.b2 = (1.0 - k / q + k * k) * norm;
    }

    fn reset_state(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }

    #[inline]
    fn process_lowpass(&mut self, input: f64) -> f64 {
        let out = (input * self.a0) + self.s1;
        self.s1 = (input * self.a1) - (out * self.b1) + self.s2;
        self.s2 = (input * self.a2) - (out * self.b2);
        out
    }
}

pub struct BaxandallPlugin {
    sample_rate: f64,
    bass_db: f64,
    treble_db: f64,
    bass_freq_hz: f64,
    treble_freq_hz: f64,
    output_db: f64,
    treble_gain: f64,
    bass_gain: f64,
    output_gain: f64,
    treble_al: BiquadState,
    treble_bl: BiquadState,
    treble_ar: BiquadState,
    treble_br: BiquadState,
    bass_al: BiquadState,
    bass_bl: BiquadState,
    bass_ar: BiquadState,
    bass_br: BiquadState,
    flip: bool,
    meter: PluginMeter,
}

impl BaxandallPlugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: 48_000.0,
            bass_db: 0.0,
            treble_db: 0.0,
            bass_freq_hz: 120.0,
            treble_freq_hz: 8000.0,
            output_db: 0.0,
            treble_gain: 1.0,
            bass_gain: 1.0,
            output_gain: 1.0,
            treble_al: BiquadState::default(),
            treble_bl: BiquadState::default(),
            treble_ar: BiquadState::default(),
            treble_br: BiquadState::default(),
            bass_al: BiquadState::default(),
            bass_bl: BiquadState::default(),
            bass_ar: BiquadState::default(),
            bass_br: BiquadState::default(),
            flip: false,
            meter: PluginMeter::default(),
        };
        p.prepare(sample_rate);
        p
    }

    fn update_coefficients(&mut self) {
        self.treble_gain = 10.0_f64.powf(self.treble_db / 20.0);
        self.bass_gain = 10.0_f64.powf(self.bass_db / 20.0);
        self.output_gain = 10.0_f64.powf(self.output_db / 20.0);

        let treble_scale = (self.treble_freq_hz / 8000.0).clamp(0.25, 2.0);
        let treble_freq = ((4410.0 * treble_scale * self.treble_gain) / self.sample_rate).min(0.45);

        let bass_inv = 10.0_f64.powf(-self.bass_db / 20.0);
        let bass_scale = (self.bass_freq_hz / 120.0).clamp(0.33, 4.2);
        let bass_freq = ((8820.0 * bass_scale * bass_inv) / self.sample_rate).min(0.45);

        self.treble_al.set_coeffs(treble_freq, 0.4);
        self.treble_bl.set_coeffs(treble_freq, 0.4);
        self.treble_ar.set_coeffs(treble_freq, 0.4);
        self.treble_br.set_coeffs(treble_freq, 0.4);

        self.bass_al.set_coeffs(bass_freq, 0.2);
        self.bass_bl.set_coeffs(bass_freq, 0.2);
        self.bass_ar.set_coeffs(bass_freq, 0.2);
        self.bass_br.set_coeffs(bass_freq, 0.2);
    }
}

impl DspPlugin for BaxandallPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            f64::from(sample_rate)
        } else {
            48_000.0
        };
        self.reset();
        self.update_coefficients();
    }

    fn reset(&mut self) {
        self.treble_al.reset_state();
        self.treble_bl.reset_state();
        self.treble_ar.reset_state();
        self.treble_br.reset_state();
        self.bass_al.reset_state();
        self.bass_bl.reset_state();
        self.bass_ar.reset_state();
        self.bass_br.reset_state();
        self.flip = false;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        let Some(desc) = descriptor(PLUGIN_KIND_BAXANDALL) else {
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
        self.bass_db = get(0);
        self.treble_db = get(1);
        self.bass_freq_hz = get(2);
        self.treble_freq_hz = get(3);
        self.output_db = get(4);
        self.update_coefficients();
    }

    fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut in_l = if l.is_finite() { f64::from(l) } else { 0.0 };
        let mut in_r = if r.is_finite() { f64::from(r) } else { 0.0 };

        let in_peak = in_l.abs().max(in_r.abs()) as f32;

        if (self.output_gain - 1.0).abs() > 1e-12 {
            in_l *= self.output_gain;
            in_r *= self.output_gain;
        }

        // Console5 sin() encode (Airwindows Baxandall)
        let enc_l = in_l.clamp(-1.57, 1.57).sin();
        let enc_r = in_r.clamp(-1.57, 1.57).sin();

        let (treble_l, bass_l, treble_r, bass_r) = if self.flip {
            let tl = enc_l - self.treble_al.process_lowpass(enc_l);
            let bl = self.bass_al.process_lowpass(enc_l);
            let tr = enc_r - self.treble_ar.process_lowpass(enc_r);
            let br = self.bass_ar.process_lowpass(enc_r);
            (tl, bl, tr, br)
        } else {
            let tl = enc_l - self.treble_bl.process_lowpass(enc_l);
            let bl = self.bass_bl.process_lowpass(enc_l);
            let tr = enc_r - self.treble_br.process_lowpass(enc_r);
            let br = self.bass_br.process_lowpass(enc_r);
            (tl, bl, tr, br)
        };
        self.flip = !self.flip;

        let mixed_l = (bass_l * self.bass_gain + treble_l * self.treble_gain).clamp(-1.0, 1.0);
        let mixed_r = (bass_r * self.bass_gain + treble_r * self.treble_gain).clamp(-1.0, 1.0);

        let out_l = mixed_l.asin() as f32;
        let out_r = mixed_r.asin() as f32;

        let out_peak = out_l.abs().max(out_r.abs());
        self.meter.active = true;
        self.meter.input_peak = in_peak;
        self.meter.output_peak = out_peak;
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
    use std::f32::consts::TAU;

    fn sine_rms(plugin: &mut BaxandallPlugin, sr: f32, freq: f32) -> f32 {
        plugin.reset();
        let n = (sr * 0.25) as usize;
        let skip = n / 2;
        let mut sum_sq = 0.0_f64;
        for i in 0..n {
            let x = 0.2 * (TAU * freq * i as f32 / sr).sin();
            let (l, _) = plugin.process_frame(x, x);
            if i >= skip {
                sum_sq += f64::from(l) * f64::from(l);
            }
        }
        (sum_sq / (n - skip) as f64).sqrt() as f32
    }

    #[test]
    fn bass_and_treble_boost_shape_spectrum_as_expected() {
        let mut p = BaxandallPlugin::new(48_000.0);
        p.set_params(&[0.0, 0.0, 120.0, 8000.0, 0.0]);
        let flat_low = sine_rms(&mut p, 48_000.0, 100.0);
        let flat_high = sine_rms(&mut p, 48_000.0, 10_000.0);

        p.set_params(&[12.0, 0.0, 120.0, 8000.0, 0.0]);
        let boosted_low = sine_rms(&mut p, 48_000.0, 100.0);
        assert!(boosted_low > flat_low * 1.5, "bass boost should lift 100 Hz");

        p.set_params(&[0.0, 12.0, 120.0, 8000.0, 0.0]);
        let boosted_high = sine_rms(&mut p, 48_000.0, 10_000.0);
        assert!(
            boosted_high > flat_high * 1.5,
            "treble boost should lift 10 kHz"
        );
    }

    #[test]
    fn stable_across_sample_rates_and_non_finite_inputs() {
        for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            let mut p = BaxandallPlugin::new(sr);
            p.set_params(&[18.0, -18.0, 120.0, 8000.0, 6.0]);
            for i in 0..2048 {
                let x = if i == 10 {
                    f32::NAN
                } else if i == 11 {
                    f32::INFINITY
                } else {
                    0.5 * (TAU * 440.0 * i as f32 / sr).sin()
                };
                let (l, r) = p.process_frame(x, -x);
                assert!(l.is_finite() && r.is_finite());
            }
        }
    }
}
