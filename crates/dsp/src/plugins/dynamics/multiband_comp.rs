//! Clean-room three-band multiband compressor (P07).
//!
//! No LGPL code was copied: the signal path uses our own Butterworth-style
//! biquad crossovers, per-band stereo-linked envelope followers and smooth
//! gain reduction, based on standard DSP literature. All buffers/state are
//! fixed in `new`/`prepare`; `process_frame` is allocation-free.

use std::f64::consts::PI;

use shared::plugins::{descriptor, PLUGIN_KIND_MULTIBAND_COMP};

use crate::plugins::{DspPlugin, PluginMeter};

const PARAM_COUNT: usize = 24;

#[derive(Clone, Copy, Default)]
struct Biquad {
    a0: f64,
    a1: f64,
    a2: f64,
    b1: f64,
    b2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn set_lowpass(&mut self, freq_hz: f64, sample_rate: f64) {
        let fc = (freq_hz / sample_rate).clamp(0.0005, 0.45);
        let k = (PI * fc).tan();
        let r = std::f64::consts::SQRT_2;
        let norm = 1.0 / (1.0 + r * k + k * k);
        self.a0 = k * k * norm;
        self.a1 = 2.0 * self.a0;
        self.a2 = self.a0;
        self.b1 = 2.0 * (k * k - 1.0) * norm;
        self.b2 = (1.0 - r * k + k * k) * norm;
    }

    fn set_highpass(&mut self, freq_hz: f64, sample_rate: f64) {
        let fc = (freq_hz / sample_rate).clamp(0.0005, 0.45);
        let k = (PI * fc).tan();
        let r = std::f64::consts::SQRT_2;
        let norm = 1.0 / (1.0 + r * k + k * k);
        self.a0 = norm;
        self.a1 = -2.0 * norm;
        self.a2 = norm;
        self.b1 = 2.0 * (k * k - 1.0) * norm;
        self.b2 = (1.0 - r * k + k * k) * norm;
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f64) -> f64 {
        let out = input * self.a0 + self.z1;
        self.z1 = input * self.a1 - out * self.b1 + self.z2;
        self.z2 = input * self.a2 - out * self.b2;
        out
    }
}

#[derive(Clone, Copy, Default)]
struct Cascade4 {
    s1: Biquad,
    s2: Biquad,
}

impl Cascade4 {
    fn set_lowpass(&mut self, freq_hz: f64, sample_rate: f64) {
        self.s1.set_lowpass(freq_hz, sample_rate);
        self.s2.set_lowpass(freq_hz, sample_rate);
    }

    fn set_highpass(&mut self, freq_hz: f64, sample_rate: f64) {
        self.s1.set_highpass(freq_hz, sample_rate);
        self.s2.set_highpass(freq_hz, sample_rate);
    }

    fn reset(&mut self) {
        self.s1.reset();
        self.s2.reset();
    }

    #[inline]
    fn process(&mut self, input: f64) -> f64 {
        let mid = self.s1.process(input);
        self.s2.process(mid)
    }
}

#[derive(Clone, Copy)]
struct BandParams {
    threshold_db: f64,
    ratio: f64,
    attack_coeff: f64,
    release_coeff: f64,
    makeup_db: f64,
    enabled: bool,
    solo: bool,
}

impl Default for BandParams {
    fn default() -> Self {
        Self {
            threshold_db: -20.0,
            ratio: 2.0,
            attack_coeff: 0.01,
            release_coeff: 0.001,
            makeup_db: 0.0,
            enabled: true,
            solo: false,
        }
    }
}

struct BandState {
    env_db: f64,
    gr_db: f64,
}

impl BandState {
    fn new() -> Self {
        Self {
            env_db: -120.0,
            gr_db: 0.0,
        }
    }

    fn reset(&mut self) {
        self.env_db = -120.0;
        self.gr_db = 0.0;
    }

    #[inline]
    fn process(&mut self, l: f64, r: f64, p: &BandParams) -> (f64, f64) {
        let peak = l.abs().max(r.abs()).max(1.0e-9);
        let level_db = 20.0 * peak.log10();
        let coeff = if level_db > self.env_db {
            p.attack_coeff
        } else {
            p.release_coeff
        };
        self.env_db += (level_db - self.env_db) * coeff;
        let target_gr = if p.ratio > 1.0 && self.env_db > p.threshold_db {
            -((self.env_db - p.threshold_db) * (1.0 - 1.0 / p.ratio))
        } else {
            0.0
        };
        let target_coeff = if target_gr < self.gr_db {
            p.attack_coeff
        } else {
            p.release_coeff
        };
        self.gr_db += (target_gr - self.gr_db) * target_coeff;
        let makeup = 10.0_f64.powf(p.makeup_db / 20.0);
        let gain = 10.0_f64.powf(self.gr_db / 20.0) * makeup;
        (l * gain, r * gain)
    }
}

pub struct MultibandCompPlugin {
    sample_rate: f64,
    raw_params: [f32; PARAM_COUNT],
    low_crossover_hz: f64,
    high_crossover_hz: f64,
    mix: f64,
    bands: [BandParams; 3],
    lp_low: [Cascade4; 2],
    hp_low: [Cascade4; 2],
    lp_mid: [Cascade4; 2],
    hp_high: [Cascade4; 2],
    states: [BandState; 3],
    meter: PluginMeter,
}

impl MultibandCompPlugin {
    pub fn new(sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: if sample_rate.is_finite() && sample_rate >= 8_000.0 {
                f64::from(sample_rate)
            } else {
                48_000.0
            },
            raw_params: [0.0; PARAM_COUNT],
            low_crossover_hz: 150.0,
            high_crossover_hz: 4000.0,
            mix: 1.0,
            bands: [BandParams::default(); 3],
            lp_low: [Cascade4::default(); 2],
            hp_low: [Cascade4::default(); 2],
            lp_mid: [Cascade4::default(); 2],
            hp_high: [Cascade4::default(); 2],
            states: [BandState::new(), BandState::new(), BandState::new()],
            meter: PluginMeter::default(),
        };
        if let Some(desc) = descriptor(PLUGIN_KIND_MULTIBAND_COMP) {
            for (i, raw) in p.raw_params.iter_mut().enumerate() {
                *raw = desc.params[i].default;
            }
        }
        let raw = p.raw_params;
        p.set_params(&raw);
        p.reset();
        p
    }

    fn update_crossovers(&mut self) {
        let low_x = self.low_crossover_hz.min(self.high_crossover_hz * 0.95);
        let high_x = self.high_crossover_hz.max(low_x * 1.05);
        for channel in 0..2 {
            self.lp_low[channel].set_lowpass(low_x, self.sample_rate);
            self.hp_low[channel].set_highpass(low_x, self.sample_rate);
            self.lp_mid[channel].set_lowpass(high_x, self.sample_rate);
            self.hp_high[channel].set_highpass(high_x, self.sample_rate);
        }
    }

    fn time_coeff(ms: f64, sample_rate: f64) -> f64 {
        let tau = (ms.max(0.05) / 1000.0 * sample_rate).max(1.0);
        1.0 - (-1.0 / tau).exp()
    }

    fn crossover(&mut self, channel: usize, input: f64) -> [f64; 3] {
        let low = self.lp_low[channel].process(input);
        let rest = self.hp_low[channel].process(input);
        let mid = self.lp_mid[channel].process(rest);
        let high = self.hp_high[channel].process(rest);
        [low, mid, high]
    }
}

impl DspPlugin for MultibandCompPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            f64::from(sample_rate)
        } else {
            48_000.0
        };
        let raw = self.raw_params;
        self.set_params(&raw);
        self.reset();
    }

    fn reset(&mut self) {
        for filter in self
            .lp_low
            .iter_mut()
            .chain(self.hp_low.iter_mut())
            .chain(self.lp_mid.iter_mut())
            .chain(self.hp_high.iter_mut())
        {
            filter.reset();
        }
        for state in &mut self.states {
            state.reset();
        }
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if params.len() != PARAM_COUNT {
            return;
        }
        let Some(desc) = descriptor(PLUGIN_KIND_MULTIBAND_COMP) else {
            return;
        };
        let mut values = [0.0_f64; PARAM_COUNT];
        for (i, v) in values.iter_mut().enumerate() {
            let d = &desc.params[i];
            let raw = if params[i].is_finite() {
                params[i]
            } else {
                d.default
            };
            let mut clamped = raw.clamp(d.min, d.max);
            if d.taper == "discrete" {
                clamped = clamped.round();
            }
            *v = f64::from(clamped);
            self.raw_params[i] = clamped;
        }
        self.low_crossover_hz = values[0];
        self.high_crossover_hz = values[1];
        for (band, item) in self.bands.iter_mut().enumerate() {
            let base = 2 + band * 5;
            item.threshold_db = values[base];
            item.ratio = values[base + 1];
            item.attack_coeff = Self::time_coeff(values[base + 2], self.sample_rate);
            item.release_coeff = Self::time_coeff(values[base + 3], self.sample_rate);
            item.makeup_db = values[base + 4];
            item.enabled = values[17 + band] >= 0.5;
            item.solo = values[20 + band] >= 0.5;
        }
        self.mix = values[23].clamp(0.0, 100.0) / 100.0;
        self.update_crossovers();
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let dry_l = if left.is_finite() { f64::from(left) } else { 0.0 };
        let dry_r = if right.is_finite() { f64::from(right) } else { 0.0 };
        let low_l = self.crossover(0, dry_l);
        let low_r = self.crossover(1, dry_r);
        let any_solo = self.bands.iter().any(|b| b.solo);

        let mut wet_l = 0.0_f64;
        let mut wet_r = 0.0_f64;
        let mut grs = [0.0_f64; 3];
        for band in 0..3 {
            let active = !any_solo || self.bands[band].solo;
            let (l, r) = if self.bands[band].enabled {
                let res = self.states[band].process(low_l[band], low_r[band], &self.bands[band]);
                grs[band] = self.states[band].gr_db;
                res
            } else {
                (low_l[band], low_r[band])
            };
            if active {
                wet_l += l;
                wet_r += r;
            }
        }
        let wet_l = dry_l * (1.0 - self.mix) + wet_l * self.mix;
        let wet_r = dry_r * (1.0 - self.mix) + wet_r * self.mix;
        let out_l = if wet_l.is_finite() { wet_l as f32 } else { 0.0 };
        let out_r = if wet_r.is_finite() { wet_r as f32 } else { 0.0 };

        self.meter.active = true;
        self.meter.input_peak = self.meter.input_peak.max(left.abs()).max(right.abs());
        self.meter.output_peak = self.meter.output_peak.max(out_l.abs()).max(out_r.abs());
        self.meter.gain_reduction_db = grs[0].min(grs[1]).min(grs[2]) as f32;
        self.meter.value_a = grs[0] as f32;
        self.meter.value_b = grs[1] as f32;
        self.meter.value_c = grs[2] as f32;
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

    fn default_plugin() -> MultibandCompPlugin {
        let mut p = MultibandCompPlugin::new(48_000.0);
        p.set_params(&default_params(PLUGIN_KIND_MULTIBAND_COMP).unwrap());
        p
    }

    #[test]
    fn processing_is_allocation_free_and_bounded() {
        let mut p = default_plugin();
        let mut acc = 0.0_f32;
        alloc_probe::arm();
        for i in 0..48_000 {
            let s = (i as f32 * 0.03).sin() * 0.6;
            let (l, r) = p.process_frame(s, -s * 0.5);
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() < 5.0 && r.abs() < 5.0);
            acc += l + r;
        }
        let count = alloc_probe::disarm();
        assert!(acc.is_finite());
        assert_eq!(count, 0, "MultibandComp allocated on the audio path");
    }

    #[test]
    fn neutral_settings_are_close_to_passthrough() {
        let mut p = default_plugin();
        let mut params = default_params(PLUGIN_KIND_MULTIBAND_COMP).unwrap();
        for band in 0..3 {
            let base = 2 + band * 5;
            params[base + 1] = 1.0;
            params[base + 4] = 0.0;
        }
        p.set_params(&params);
        let mut out_energy = 0.0_f64;
        let mut in_energy = 0.0_f64;
        for i in 0..24_000 {
            let s = (i as f32 * 0.05).sin() * 0.5;
            let (l, _) = p.process_frame(s, s);
            if i > 2000 {
                out_energy += f64::from(l).powi(2);
                in_energy += f64::from(s).powi(2);
            }
        }
        let ratio = (out_energy / in_energy.max(1.0e-9)).sqrt();
        assert!((ratio - 1.0).abs() < 0.1, "crossover sum RMS gain {ratio}");
    }

    #[test]
    fn solo_and_compression_behave_sensibly() {
        let mut p = default_plugin();
        let mut params = default_params(PLUGIN_KIND_MULTIBAND_COMP).unwrap();
        params[20] = 1.0; // low solo
        p.set_params(&params);
        let mut low_energy = 0.0_f64;
        for i in 0..24_000 {
            let low = (i as f32 * 0.03).sin();
            let high = (i as f32 * 2.5).sin();
            let (l, _) = p.process_frame(low + high, low + high);
            if i > 2000 {
                low_energy += f64::from(l).powi(2);
            }
        }
        assert!(low_energy > 1.0);

        let mut quiet = default_plugin();
        let mut params = default_params(PLUGIN_KIND_MULTIBAND_COMP).unwrap();
        quiet.set_params(&params);
        let mut loud = MultibandCompPlugin::new(48_000.0);
        params[2] = -35.0;
        params[3] = 8.0;
        params[7] = -35.0;
        params[8] = 8.0;
        params[12] = -35.0;
        params[13] = 8.0;
        loud.set_params(&params);
        let mut q_rms = 0.0_f64;
        let mut l_rms = 0.0_f64;
        for i in 0..24_000 {
            let s = (i as f32 * 0.07).sin() * 0.5;
            q_rms += f64::from(quiet.process_frame(s, s).0).powi(2);
            l_rms += f64::from(loud.process_frame(s, s).0).powi(2);
        }
        assert!((q_rms - l_rms).abs() > 1.0);
        assert!(l_rms.is_finite());
    }

    #[test]
    fn resets_and_handles_bad_params() {
        let mut p = MultibandCompPlugin::new(96_000.0);
        p.set_params(&[f32::NAN; PARAM_COUNT]);
        for i in 0..2048 {
            let (l, r) = p.process_frame((i as f32 * 0.02).sin(), 0.0);
            assert!(l.is_finite() && r.is_finite());
        }
    }
}
