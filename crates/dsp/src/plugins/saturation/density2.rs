//! Airwindows Density2, MIT, copyright (c) 2016 airwindows / Chris Johnson.
//! Adapted from the upstream LinuxVST double-precision processing path.

use crate::plugins::{DspPlugin, PluginMeter, SmoothedParam};

#[derive(Default)]
struct Channel {
    last: [f64; 3],
    highpass: [f64; 2],
    correction: [f64; 2],
    last_diff: f64,
}

struct Controls {
    density: f64,
    blend: f64,
    highpass: f64,
    output: f64,
    mix: f64,
}

impl Channel {
    fn shape(mut input: f64, density: f64, blend: f64) -> f64 {
        use std::f64::consts::FRAC_PI_2;
        let mut passes = density;
        while passes > 1.0 {
            input = (input.abs().min(1.0) * FRAC_PI_2).sin().copysign(input);
            passes -= 1.0;
        }
        let bridge = input.abs().min(1.0) * FRAC_PI_2;
        let shaped = if density > 0.0 {
            bridge.sin()
        } else {
            1.0 - bridge.cos()
        };
        input * (1.0 - blend) + shaped.copysign(input) * blend
    }

    fn difference(&mut self, dry: f64, phase: usize, controls: &Controls) -> f64 {
        let amount = controls.highpass;
        self.highpass[phase] = self.highpass[phase] * (1.0 - amount) + dry * amount;
        let shaped = Self::shape(dry - self.highpass[phase], controls.density, controls.blend);
        let diff = shaped - dry;

        const DECAY: f64 = 0.915_965_594_177_219;
        self.correction[phase] = self.correction[phase] * DECAY + diff;
        self.correction[1 - phase] = self.correction[1 - phase] * DECAY - diff;
        self.correction[phase] * DECAY
    }

    fn process(&mut self, input: f32, controls: &Controls) -> f32 {
        let dry = f64::from(if input.is_finite() { input } else { 0.0 });
        let halfway =
            (dry + self.last[0] + (-self.last[1] + self.last[2]) * 0.041_421_356_237_309_5) * 0.5;
        self.last = [dry, self.last[0], self.last[1]];
        let half_diff = self.difference(halfway, 1, controls);
        let full_diff = self.difference(dry, 0, controls);
        let wet = (dry + (full_diff + half_diff + self.last_diff) / 1.187) * controls.output;
        self.last_diff = full_diff * 0.5;
        (dry * (1.0 - controls.mix) + wet * controls.mix) as f32
    }
}

pub(crate) struct Density2Plugin {
    channels: [Channel; 2],
    params: [SmoothedParam; 4],
    sample_rate: f32,
    meter: PluginMeter,
}

impl Density2Plugin {
    pub(crate) fn new() -> Self {
        Self {
            channels: std::array::from_fn(|_| Channel::default()),
            params: [0.2, 0.0, 1.0, 1.0].map(SmoothedParam::new),
            sample_rate: 48_000.0,
            meter: PluginMeter::default(),
        }
    }
}

impl DspPlugin for Density2Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        for param in &mut self.params {
            param.reset(param.target());
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.channels = std::array::from_fn(|_| Channel::default());
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if let [density, highpass, output, mix] = params {
            for (param, value) in self.params.iter_mut().zip([density, highpass, output, mix]) {
                param.set_target(value.clamp(0.0, 100.0) / 100.0, self.sample_rate, 5.0);
            }
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let [density, highpass, output, mix] = self
            .params
            .each_mut()
            .map(|param| f64::from(param.advance()));
        let density = density * 5.0 - 1.0;
        let blend = density.abs() - (density.abs().ceil() - 1.0).max(0.0);
        let controls = Controls {
            density: density * density.abs(),
            blend,
            highpass: (highpass.powi(3) / (f64::from(self.sample_rate) / 44100.0)).min(1.0),
            output,
            mix,
        };
        let output = (
            self.channels[0].process(left, &controls),
            self.channels[1].process(right, &controls),
        );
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
    #[test]
    fn matches_airwindows_reference() {
        super::super::assert_reference(
            shared::plugins::PLUGIN_KIND_DENSITY2,
            &[60.0, 25.0, 85.0, 75.0],
            48_000.0,
            include_bytes!("../../../tests/fixtures/debess-input.f64le"),
            include_bytes!("../../../tests/fixtures/density2-aw.f64le"),
        );
    }
}
