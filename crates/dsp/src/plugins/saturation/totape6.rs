//! Airwindows ToTape6, MIT, copyright (c) 2016 airwindows / Chris Johnson.
//! Adapted from the upstream LinuxVST double-precision processing path.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::plugins::{DspPlugin, PluginMeter, SmoothedParam};

const FLUTTER_BUFFER: usize = 500;

#[derive(Clone, Copy)]
struct Bandpass {
    feed: f64,
    feedback: [f64; 2],
}

impl Bandpass {
    fn new(frequency: f64, q: f64) -> Self {
        let k = (PI * frequency.min(0.499)).tan();
        let k_squared = k * k;
        let width = k / q;
        let norm = 1.0 / (1.0 + width + k_squared);
        Self {
            feed: width * norm,
            feedback: [
                2.0 * (k_squared - 1.0) * norm,
                (1.0 - width + k_squared) * norm,
            ],
        }
    }

    fn process(self, input: f64, state: &mut [f64; 2]) -> f64 {
        let output = input * self.feed + state[0];
        state[0] = state[1] - output * self.feedback[0];
        state[1] = -input * self.feed - output * self.feedback[1];
        output.clamp(-1.0, 1.0).asin()
    }
}

#[derive(Default)]
struct Channel {
    roller: [f64; 2],
    head: [f64; 2],
    head_filter: [[f64; 2]; 2],
    tape_filter: [[f64; 2]; 2],
    last_clip: f64,
}

struct Controls {
    input_gain: f64,
    roll: f64,
    bump: f64,
    bump_frequency: f64,
    output_gain: f64,
    head_filter: Bandpass,
    tape_filter: Bandpass,
}

impl Channel {
    fn process(&mut self, input: f64, phase: usize, controls: &Controls) -> f64 {
        self.roller[phase] = self.roller[phase] * (1.0 - controls.roll) + input * controls.roll;
        let highs = input - self.roller[phase];

        let head = &mut self.head[phase];
        *head += input * 0.05;
        *head -= *head * *head * *head * controls.bump_frequency;
        *head = controls
            .head_filter
            .process(head.sin(), &mut self.head_filter[phase]);

        let mut sample = controls
            .tape_filter
            .process(input.sin(), &mut self.tape_filter[phase]);
        let ground = input - sample;
        sample *= controls.input_gain.max(1.0);
        let soften = 1.0 - (highs.abs().min(1.0) * FRAC_PI_2).cos();
        sample -= soften.copysign(highs);

        let suppress = (1.0 - sample.abs()) * 0.00013;
        for head in &mut self.head {
            if *head > suppress {
                *head -= suppress;
            }
            if *head < -suppress {
                *head += suppress;
            }
        }
        sample += (self.head[0] + self.head[1]) * controls.bump;
        sample = sample.clamp(-1.0, 1.0);
        let mojo = sample.abs().sqrt().sqrt();
        if mojo > 0.0 {
            sample = (sample * mojo * PI * 0.5).sin() / mojo;
        }
        self.clip((sample + ground) * controls.output_gain)
    }

    fn clip(&mut self, mut sample: f64) -> f64 {
        const LIMIT: f64 = 0.99;
        const SOFTNESS: f64 = 0.618_033_988_749_894_8;
        let previous = &mut self.last_clip;
        if *previous >= LIMIT {
            *previous = if sample < LIMIT {
                LIMIT * SOFTNESS + sample * (1.0 - SOFTNESS)
            } else {
                LIMIT
            };
        }
        if *previous <= -LIMIT {
            *previous = if sample > -LIMIT {
                -LIMIT * SOFTNESS + sample * (1.0 - SOFTNESS)
            } else {
                -LIMIT
            };
        }
        if sample > LIMIT {
            sample = if *previous < LIMIT {
                LIMIT * SOFTNESS + *previous * (1.0 - SOFTNESS)
            } else {
                LIMIT
            };
        }
        if sample < -LIMIT {
            sample = if *previous > -LIMIT {
                -LIMIT * SOFTNESS + *previous * (1.0 - SOFTNESS)
            } else {
                -LIMIT
            };
        }
        *previous = sample;
        sample.clamp(-LIMIT, LIMIT)
    }
}

pub(crate) struct ToTape6Plugin {
    channels: [Channel; 2],
    params: [SmoothedParam; 6],
    scale: f64,
    sample_rate: f32,
    head_filter: Bandpass,
    tape_filter: Bandpass,
    flutter: Box<[[f64; 2]]>,
    cursor: usize,
    phase: usize,
    flutter_rate: f64,
    flutter_phase: f64,
    flutter_target: f64,
    rng: u32,
    meter: PluginMeter,
}

impl ToTape6Plugin {
    pub(crate) fn new() -> Self {
        let scale = 48_000.0 / 44_100.0;
        Self {
            channels: std::array::from_fn(|_| Channel::default()),
            params: [0.0, 50.0, 50.0, 50.0, 0.0, 100.0].map(SmoothedParam::new),
            scale,
            sample_rate: 48_000.0,
            head_filter: Bandpass::new(0.007 / scale, 0.0009),
            tape_filter: Bandpass::new(0.032 / scale, 0.0007),
            flutter: vec![[0.0; 2]; FLUTTER_BUFFER].into_boxed_slice(),
            cursor: 0,
            phase: 1,
            flutter_rate: 0.5,
            flutter_phase: PI,
            flutter_target: 0.5,
            rng: 0_u32.wrapping_sub(1_804_289_383),
            meter: PluginMeter::default(),
        }
    }

    fn apply_flutter(&mut self, input: [f64; 2], amount: f64) -> [f64; 2] {
        self.flutter[self.cursor] = input;
        let mut output = input;
        if amount > 0.0 {
            let depth = amount * self.scale * 70.0;
            let trim = 0.0024 * amount / self.scale;
            let offset = depth + depth * self.flutter_rate.powi(2) * self.flutter_phase.sin();
            let integer = offset.floor();
            let fraction = offset - integer;
            let index = (self.cursor + integer as usize) % FLUTTER_BUFFER;
            let next = (index + 1) % FLUTTER_BUFFER;
            for (channel, sample) in output.iter_mut().enumerate() {
                *sample = self.flutter[index][channel] * (1.0 - fraction)
                    + self.flutter[next][channel] * fraction;
            }
            self.flutter_rate = self.flutter_rate * (1.0 - trim) + self.flutter_target * trim;
            self.flutter_phase += self.flutter_rate * trim;
            if self.flutter_phase >= TAU {
                self.flutter_phase -= PI;
                self.flutter_target = 0.24 + f64::from(self.rng) / f64::from(u32::MAX) * 0.74;
            }
        }
        self.cursor = if self.cursor > 0 {
            self.cursor - 1
        } else {
            FLUTTER_BUFFER - 1
        };
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        output
    }
}

impl DspPlugin for ToTape6Plugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.scale = f64::from(sample_rate) / 44_100.0;
        self.head_filter = Bandpass::new(0.007 / self.scale, 0.0009);
        self.tape_filter = Bandpass::new(0.032 / self.scale, 0.0007);
        for param in &mut self.params {
            param.reset(param.target());
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.channels = std::array::from_fn(|_| Channel::default());
        self.flutter.fill([0.0; 2]);
        self.cursor = 0;
        self.phase = 1;
        self.flutter_rate = 0.5;
        self.flutter_phase = PI;
        self.flutter_target = 0.5;
        self.rng = 0_u32.wrapping_sub(1_804_289_383);
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if let [input, soften, bump, flutter, output, mix] = params {
            let values = [
                input.clamp(-12.0, 12.0),
                soften.clamp(0.0, 100.0),
                bump.clamp(0.0, 100.0),
                flutter.clamp(0.0, 100.0),
                output.clamp(-12.0, 12.0),
                mix.clamp(0.0, 100.0),
            ];
            for (param, value) in self.params.iter_mut().zip(values) {
                param.set_target(value, self.sample_rate, 5.0);
            }
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let [input, soften, bump, flutter, output, mix] = self
            .params
            .each_mut()
            .map(|param| f64::from(param.advance()));
        let input_gain = 10.0_f64.powf(input / 20.0);
        let controls = Controls {
            input_gain,
            roll: ((1.0 - (soften / 100.0).powi(2) * 0.45) / self.scale).min(1.0),
            bump: bump / 100.0 * 0.25 * input_gain,
            bump_frequency: 0.12 / self.scale,
            output_gain: 10.0_f64.powf(output / 20.0),
            head_filter: self.head_filter,
            tape_filter: self.tape_filter,
        };
        let dry = [left, right].map(|sample| {
            if sample.is_finite() {
                f64::from(sample)
            } else {
                0.0
            }
        });
        let fluttered = self.apply_flutter(
            dry.map(|sample| sample * input_gain.min(1.0)),
            (flutter / 100.0).powi(2),
        );
        let mix = mix / 100.0;
        let output = std::array::from_fn::<_, 2, _>(|channel| {
            let wet = self.channels[channel].process(fluttered[channel], self.phase, &controls);
            (wet * mix + dry[channel] * (1.0 - mix)) as f32
        });
        self.phase ^= 1;
        self.meter.active = true;
        self.meter.input_peak = self.meter.input_peak.max(left.abs().max(right.abs()));
        self.meter.output_peak = self
            .meter
            .output_peak
            .max(output[0].abs().max(output[1].abs()));
        (output[0], output[1])
    }

    fn latency_samples(&self) -> u32 {
        // Flutter is an intentionally variable wet delay.
        0
    }

    fn meter(&self) -> PluginMeter {
        self.meter
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_airwindows_with_flutter_enabled() {
        super::super::assert_reference(
            shared::plugins::PLUGIN_KIND_TOTAPE6,
            &[3.0, 50.0, 70.0, 25.0, 0.0, 85.0],
            48_000.0,
            include_bytes!("../../../tests/fixtures/debess-input.f64le"),
            include_bytes!("../../../tests/fixtures/totape6-aw.f64le"),
        );
    }
}
