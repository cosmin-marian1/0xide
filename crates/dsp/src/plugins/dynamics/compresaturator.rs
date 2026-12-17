//! Airwindows Compresaturator, MIT, copyright (c) 2016 airwindows / Chris Johnson.
//! Adapted from the upstream LinuxVST double-precision processing path.

use crate::plugins::{DspPlugin, PluginMeter, SmoothedParam};

const WINDOW: usize = 5000;

struct Channel {
    history: Box<[f64]>,
    width: usize,
    pad: f64,
    rng: u32,
}

impl Channel {
    fn new(seed: u32) -> Self {
        Self {
            history: vec![0.0; 2 * WINDOW + 1].into_boxed_slice(),
            width: 500,
            pad: 0.0,
            rng: seed,
        }
    }

    fn reset(&mut self, seed: u32) {
        self.history.fill(0.0);
        self.width = 500;
        self.pad = 0.0;
        self.rng = seed;
    }

    fn process(&mut self, input: f64, cursor: usize, controls: &Controls) -> (f64, f64) {
        let speed = (1.0 + self.pad / self.width as f64 * controls.clamp).max(1.0);
        let gain = controls.input_gain / speed;
        let driven = input * gain;
        if driven.abs() < 0.01 {
            self.pad *= 0.9999;
        }
        let limit = std::f64::consts::FRAC_PI_2;
        let target = if driven.abs() > limit {
            8
        } else {
            controls.width
        };
        let shaped = driven.abs().min(limit).sin().copysign(driven);
        let overspill = (input.abs() * gain.min(1.0) - shaped.abs()) * controls.clamp;
        self.history[cursor] = overspill;
        self.history[cursor + WINDOW] = overspill;
        self.pad += overspill;
        let random = f64::from(self.rng) / f64::from(u32::MAX);
        if target as f64 * random > self.width as f64 {
            self.width += 1;
        } else {
            self.pad -= self.history[cursor + self.width];
            if target < self.width {
                self.width = (self.width - 1).max(2);
                self.pad -= self.history[cursor + self.width];
            }
        }
        self.pad = self.pad.max(0.0);
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (
            shaped * controls.output * controls.mix + input * (1.0 - controls.mix),
            speed,
        )
    }
}

struct Controls {
    input_gain: f64,
    width: usize,
    clamp: f64,
    output: f64,
    mix: f64,
}

// Match the pinned C++ fixture runner's initial seeds after srand(1) on glibc.
const SEEDS: [u32; 2] = [
    0_u32.wrapping_sub(1_804_289_383),
    0_u32.wrapping_sub(846_930_886),
];

pub(crate) struct CompresaturatorPlugin {
    channels: [Channel; 2],
    params: [SmoothedParam; 5],
    cursor: usize,
    sample_rate: f32,
    meter: PluginMeter,
}

impl CompresaturatorPlugin {
    pub(crate) fn new() -> Self {
        Self {
            channels: SEEDS.map(Channel::new),
            params: [0.0, 50.0, 1250.0, 100.0, 100.0].map(SmoothedParam::new),
            cursor: WINDOW,
            sample_rate: 48_000.0,
            meter: PluginMeter::default(),
        }
    }
}

impl DspPlugin for CompresaturatorPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        for param in &mut self.params {
            param.reset(param.target());
        }
        self.reset();
    }

    fn reset(&mut self) {
        for (channel, seed) in self.channels.iter_mut().zip(SEEDS) {
            channel.reset(seed);
        }
        self.cursor = WINDOW;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if let [drive, clamp, expand, output, mix] = params {
            let values = [
                drive.clamp(-12.0, 12.0),
                clamp.clamp(0.0, 100.0),
                expand.clamp(50.0, 5000.0),
                output.clamp(0.0, 100.0),
                mix.clamp(0.0, 100.0),
            ];
            for (param, value) in self.params.iter_mut().zip(values) {
                param.set_target(value, self.sample_rate, 5.0);
            }
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let [drive, clamp, expand, output, mix] = self
            .params
            .each_mut()
            .map(|param| f64::from(param.advance()));
        let width = expand as usize;
        let clamp = clamp * 0.02;
        let controls = Controls {
            input_gain: 10.0_f64.powf(drive / 20.0),
            width,
            clamp: clamp + width as f64 / 3000.0 * clamp,
            output: output / 100.0,
            mix: mix / 100.0,
        };
        let left = if left.is_finite() { left } else { 0.0 };
        let right = if right.is_finite() { right } else { 0.0 };
        let (out_left, speed_left) =
            self.channels[0].process(f64::from(left), self.cursor, &controls);
        let (out_right, speed_right) =
            self.channels[1].process(f64::from(right), self.cursor, &controls);
        self.cursor = if self.cursor > 1 {
            self.cursor - 1
        } else {
            WINDOW
        };
        let output = (out_left as f32, out_right as f32);
        self.meter = PluginMeter {
            active: true,
            input_peak: left.abs().max(right.abs()),
            output_peak: output.0.abs().max(output.1.abs()),
            gain_reduction_db: (20.0 * speed_left.max(speed_right).log10()) as f32,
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
    use shared::plugins::PLUGIN_KIND_COMPRESATURATOR;

    #[test]
    fn matches_airwindows_reference_and_allocates_nothing_during_processing() {
        let input = include_bytes!("../../../tests/fixtures/compresaturator-input.f64le");
        let reference = include_bytes!("../../../tests/fixtures/compresaturator-aw.f64le");
        let mut rack = PluginRack::new(48_000.0);
        let plugin = create_plugin(
            PLUGIN_KIND_COMPRESATURATOR,
            &[9.0, 75.0, 1250.0, 80.0, 100.0],
        )
        .unwrap();
        rack.add(1, plugin).unwrap();
        let mut residual = 0.0;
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
            }
        }
        let allocations = crate::alloc_probe::disarm();
        assert_eq!(allocations, 0);
        let rms = (residual / (input.len() / 8) as f64).sqrt();
        assert!(rms < 1e-5, "reference residual exceeds -100 dBFS: {rms}");
        for frame in 0..8000 {
            let input = if frame % 2 == 0 { 0.95 } else { -0.95 };
            let output = rack.process_frame(input, input);
            assert!(output.0.abs() <= 1.0 && output.1.abs() <= 1.0);
        }
        assert!(rack.meter(1).unwrap().gain_reduction_db > 0.01);
    }
}
