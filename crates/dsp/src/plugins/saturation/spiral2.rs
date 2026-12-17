//! Airwindows Spiral2, MIT, copyright (c) 2016 airwindows / Chris Johnson.
//! Adapted from the upstream LinuxVST double-precision processing path.

use crate::plugins::{DspPlugin, PluginMeter, SmoothedParam};

#[derive(Default)]
struct Channel {
    low: [f64; 2],
    previous: f64,
}

struct Controls {
    gain: f64,
    highpass: f64,
    presence: f64,
    output: f64,
    mix: f64,
}

impl Channel {
    fn shape(sample: f64, magnitude: f64) -> f64 {
        if magnitude == 0.0 {
            0.0
        } else {
            (sample * magnitude).sin() / magnitude
        }
    }

    fn process(&mut self, input: f32, phase: usize, controls: &Controls) -> f32 {
        let dry = f64::from(if input.is_finite() { input } else { 0.0 });
        let mut sample = dry * controls.gain;
        self.low[phase] = self.low[phase] * (1.0 - controls.highpass) + sample * controls.highpass;
        sample -= self.low[phase];
        let presence = Self::shape(sample, (self.previous * controls.gain).abs());
        self.previous = dry;
        let shaped = Self::shape(sample, sample.abs());
        let wet =
            (shaped * (1.0 - controls.presence) + presence * controls.presence) * controls.output;
        (dry * (1.0 - controls.mix) + wet * controls.mix) as f32
    }
}

pub(crate) struct Spiral2Plugin {
    channels: [Channel; 2],
    params: [SmoothedParam; 5],
    phase: usize,
    sample_rate: f32,
    meter: PluginMeter,
}

impl Spiral2Plugin {
    pub(crate) fn new() -> Self {
        Self {
            channels: std::array::from_fn(|_| Channel::default()),
            params: [0.5, 0.0, 0.5, 1.0, 1.0].map(SmoothedParam::new),
            phase: 0,
            sample_rate: 48_000.0,
            meter: PluginMeter::default(),
        }
    }
}

impl DspPlugin for Spiral2Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        for param in &mut self.params {
            param.reset(param.target());
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.channels = std::array::from_fn(|_| Channel::default());
        self.phase = 0;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if let [input, highpass, presence, output, mix] = params {
            for (param, value) in self
                .params
                .iter_mut()
                .zip([input, highpass, presence, output, mix])
            {
                param.set_target(value.clamp(0.0, 100.0) / 100.0, self.sample_rate, 5.0);
            }
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let [input, highpass, presence, output, mix] = self
            .params
            .each_mut()
            .map(|param| f64::from(param.advance()));
        let controls = Controls {
            gain: (input * 2.0).powi(2),
            highpass: (highpass.powi(3) / (f64::from(self.sample_rate) / 44100.0)).min(1.0),
            presence,
            output,
            mix,
        };
        let output = (
            self.channels[0].process(left, self.phase, &controls),
            self.channels[1].process(right, self.phase, &controls),
        );
        self.phase ^= 1;
        self.meter.active = true;
        self.meter.input_peak = self.meter.input_peak.max(left.abs().max(right.abs()));
        self.meter.output_peak = self
            .meter
            .output_peak
            .max(output.0.abs().max(output.1.abs()));
        output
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
    fn matches_airwindows_reference() {
        super::super::assert_reference(
            shared::plugins::PLUGIN_KIND_SPIRAL2,
            &[80.0, 30.0, 50.0, 90.0, 75.0],
            48_000.0,
            include_bytes!("../../../tests/fixtures/debess-input.f64le"),
            include_bytes!("../../../tests/fixtures/spiral2-aw.f64le"),
        );
    }

    #[test]
    fn high_rate_avoids_folded_third_harmonic_at_21_khz() {
        fn amplitude(rate: f32) -> f64 {
            let mut plugin = Spiral2Plugin::new();
            plugin.set_params(&[70.0, 0.0, 0.0, 100.0, 100.0]);
            plugin.prepare(rate);
            let frames = rate as usize / 100;
            let mut real = 0.0;
            let mut imaginary = 0.0;
            for index in 0..frames {
                let t = index as f64 / f64::from(rate);
                let input_phase = std::f64::consts::TAU * 9000.0 * t;
                let output_phase = std::f64::consts::TAU * 21_000.0 * t;
                let output = f64::from(
                    plugin
                        .process_frame((0.6 * input_phase.sin()) as f32, 0.0)
                        .0,
                );
                real += output * output_phase.cos();
                imaginary += output * output_phase.sin();
            }
            2.0 * real.hypot(imaginary) / frames as f64
        }
        assert!(amplitude(48_000.0) > 0.01);
        assert!(amplitude(96_000.0) < 1e-4);
    }
}
