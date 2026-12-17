//! Airwindows DeBess, MIT, copyright (c) 2016 airwindows / Chris Johnson.
//! Adapted from the upstream LinuxVST double-precision processing path.

use crate::plugins::{DspPlugin, PluginMeter, SmoothedParam};

struct Channel {
    samples: [f64; 41],
    slews: [f64; 41],
    ratio: [f64; 2],
    low: [f64; 2],
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            samples: [0.0; 41],
            slews: [0.0; 41],
            ratio: [1.0; 2],
            low: [0.0; 2],
        }
    }
}

struct Controls {
    sharpness: f64,
    intensity: f64,
    depth: f64,
    filter: f64,
    monitor: bool,
}

impl Channel {
    fn process(&mut self, input: f64, parity: usize, controls: &Controls) -> f64 {
        let length = controls.sharpness as usize;
        self.samples[0] = input;
        self.samples.copy_within(..length, 1);
        let first = self.samples[1] - self.samples[2];
        self.slews[1] = first * (first / 1.3);
        for index in 2..length {
            self.slews[index] = (self.samples[index] - self.samples[index + 1])
                * ((self.samples[index - 1] - self.samples[index]) / 1.3);
        }
        let scaled_difference = |index: usize| {
            (self.slews[index] - self.slews[index + 1]).abs()
                * controls.sharpness
                * controls.sharpness
        };
        let mut sense = scaled_difference(1);
        for index in (1..length).rev() {
            sense *= scaled_difference(index).min(1.0);
        }
        let sense = (1.0 + controls.intensity * controls.intensity * sense).min(controls.intensity);
        let speed = 0.1 / controls.sharpness;
        let low = self.low[parity] * (1.0 - controls.filter) + input * controls.filter;
        self.low[parity] = low;
        let ratio = (self.ratio[parity] * (1.0 - speed) + sense * speed).min(controls.depth);
        self.ratio[parity] = ratio;
        // The original gates both alternating filters with the A envelope.
        let output = if self.ratio[0] > 1.0 {
            low + (input - low) / ratio
        } else {
            input
        };
        if controls.monitor {
            input - output
        } else {
            output
        }
    }
}

pub(crate) struct DeBessPlugin {
    channels: [Channel; 2],
    params: [SmoothedParam; 4],
    monitor: bool,
    flip: bool,
    sample_rate: f32,
    meter: PluginMeter,
}

impl DeBessPlugin {
    pub(crate) fn new() -> Self {
        Self {
            channels: std::array::from_fn(|_| Channel::default()),
            params: [0.0, 0.5, 0.5, 0.5].map(SmoothedParam::new),
            monitor: false,
            flip: false,
            sample_rate: 48_000.0,
            meter: PluginMeter::default(),
        }
    }
}

impl DspPlugin for DeBessPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        for param in &mut self.params {
            param.reset(param.target());
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.channels = std::array::from_fn(|_| Channel::default());
        self.flip = false;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if let [intense, sharp, depth, filter, sense] = params {
            for (target, value) in self.params.iter_mut().zip([intense, sharp, depth, filter]) {
                target.set_target(value.clamp(0.0, 100.0) / 100.0, self.sample_rate, 5.0);
            }
            self.monitor = *sense > 0.5;
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let [intense, sharp, depth, filter] = self
            .params
            .each_mut()
            .map(|param| f64::from(param.advance()));
        let controls = Controls {
            sharpness: (sharp * 40.0).max(2.0),
            intensity: intense.powi(5) * (8192.0 / (f64::from(self.sample_rate) / 44100.0)),
            depth: 1.0 / (depth + 0.0001),
            filter,
            monitor: self.monitor,
        };
        let parity = usize::from(!self.flip);
        self.flip = !self.flip;
        let left = if left.is_finite() { left } else { 0.0 };
        let right = if right.is_finite() { right } else { 0.0 };
        let output = (
            self.channels[0].process(f64::from(left), parity, &controls) as f32,
            self.channels[1].process(f64::from(right), parity, &controls) as f32,
        );
        let ratio = self.channels[0].ratio[parity]
            .max(self.channels[1].ratio[parity])
            .max(1.0);
        self.meter = PluginMeter {
            active: true,
            input_peak: left.abs().max(right.abs()),
            output_peak: output.0.abs().max(output.1.abs()),
            gain_reduction_db: (20.0 * ratio.log10()) as f32,
            ..PluginMeter::default()
        };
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
    use crate::plugins::{create_plugin, PluginRack};
    use shared::plugins::PLUGIN_KIND_DEBESS;

    #[test]
    fn matches_airwindows_reference_and_attenuates_sibilance() {
        let input = include_bytes!("../../../tests/fixtures/debess-input.f64le");
        let reference = include_bytes!("../../../tests/fixtures/debess-aw.f64le");
        let mut rack = PluginRack::new(48_000.0);
        let plugin = create_plugin(PLUGIN_KIND_DEBESS, &[80.0, 20.0, 40.0, 45.0, 0.0]).unwrap();
        rack.add(1, plugin).unwrap();
        let mut residual = 0.0;
        let mut dry_energy = 0.0;
        let mut wet_energy = 0.0;
        crate::alloc_probe::arm();
        for (frame, expected) in input
            .as_chunks::<16>()
            .0
            .iter()
            .zip(reference.as_chunks::<16>().0)
        {
            let left = f64::from_le_bytes(frame[..8].try_into().unwrap()) as f32;
            let right = f64::from_le_bytes(frame[8..].try_into().unwrap()) as f32;
            let output = rack.process_frame(left, right);
            for (value, bytes) in [output.0, output.1]
                .into_iter()
                .zip(expected.as_chunks::<8>().0)
            {
                let error = f64::from(value) - f64::from_le_bytes(*bytes);
                residual += error * error;
                wet_energy += f64::from(value).powi(2);
            }
            dry_energy += f64::from(left).powi(2) + f64::from(right).powi(2);
        }
        let allocations = crate::alloc_probe::disarm();
        assert_eq!(allocations, 0);
        let rms = (residual / (input.len() / 8) as f64).sqrt();
        assert!(rms < 1e-5, "reference residual exceeds -100 dBFS: {rms}");
        assert!(wet_energy < 0.8 * dry_energy);
    }
}
