//! Airwindows Tube2, MIT, copyright (c) 2016 airwindows / Chris Johnson.
//! Adapted from the upstream LinuxVST double-precision processing path.

use crate::plugins::{DspPlugin, PluginMeter, SmoothedParam};

#[derive(Default)]
struct Channel {
    input: f64,
    tube: f64,
    hysteresis: f64,
}

impl Channel {
    fn process(&mut self, input: f32, pad: f64, power: i32, high_rate: bool) -> f32 {
        let mut sample = f64::from(if input.is_finite() { input } else { 0.0 }) * pad;
        if high_rate {
            sample = 0.5 * (sample + std::mem::replace(&mut self.input, sample));
        }

        let power_f64 = f64::from(power);
        sample = sample.clamp(-1.0, 1.0) / power_f64;
        let sharpen = 1.0 - sample.abs().sqrt().copysign(sample);
        sample -= sample * sample.abs() * sharpen * 0.25;
        sample *= power_f64;

        let gain = 1.0 / (power_f64 + 1.0);
        let factor = sample.abs().powi(power + 1).copysign(sample);
        sample = (sample - factor * gain) * (1.0 + 1.0 / power_f64);
        if high_rate {
            sample = 0.5 * (sample + std::mem::replace(&mut self.tube, sample));
        }

        let previous = std::mem::replace(&mut self.hysteresis, sample);
        let slew = previous - sample;
        if high_rate {
            sample = 0.5 * (sample + previous);
        }
        let slew_factor = 1.0 + slew.abs().sqrt().copysign(slew) * 0.5;
        sample -= sample * sample.abs() * slew_factor * gain;
        (sample.clamp(-0.52, 0.52) * 1.923076923076923) as f32
    }
}

pub(crate) struct Tube2Plugin {
    channels: [Channel; 2],
    params: [SmoothedParam; 2],
    sample_rate: f32,
    meter: PluginMeter,
}

impl Tube2Plugin {
    pub(crate) fn new() -> Self {
        Self {
            channels: std::array::from_fn(|_| Channel::default()),
            params: [0.5, 0.5].map(SmoothedParam::new),
            sample_rate: 48_000.0,
            meter: PluginMeter::default(),
        }
    }
}

impl DspPlugin for Tube2Plugin {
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
        if let [input, tube] = params {
            for (param, value) in self.params.iter_mut().zip([input, tube]) {
                param.set_target(value.clamp(0.0, 100.0) / 100.0, self.sample_rate, 5.0);
            }
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let [pad, tube] = self
            .params
            .each_mut()
            .map(|param| f64::from(param.advance()));
        let power = ((1.0 - tube) * 9.0 + 1.0) as i32;
        let high_rate = f64::from(self.sample_rate) / 44100.0 > 1.9;
        let output = (
            self.channels[0].process(left, pad, power, high_rate),
            self.channels[1].process(right, pad, power, high_rate),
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
    fn matches_airwindows_at_96_khz() {
        super::super::assert_reference(
            shared::plugins::PLUGIN_KIND_TUBE2,
            &[80.0, 50.0],
            96_000.0,
            include_bytes!("../../../tests/fixtures/debess-input.f64le"),
            include_bytes!("../../../tests/fixtures/tube2-aw-96k.f64le"),
        );
    }
}
