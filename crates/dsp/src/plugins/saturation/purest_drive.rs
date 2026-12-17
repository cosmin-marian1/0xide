//! Airwindows PurestDrive, MIT, copyright (c) 2016 airwindows / Chris Johnson.
//! Adapted from the upstream LinuxVST double-precision processing path.

use crate::plugins::{DspPlugin, PluginMeter, SmoothedParam};

pub(crate) struct PurestDrivePlugin {
    drive: SmoothedParam,
    previous: [f64; 2],
    sample_rate: f32,
    meter: PluginMeter,
}

impl PurestDrivePlugin {
    pub(crate) fn new() -> Self {
        Self {
            drive: SmoothedParam::new(0.0),
            previous: [0.0; 2],
            sample_rate: 48_000.0,
            meter: PluginMeter::default(),
        }
    }

    fn shape(input: f32, previous: &mut f64, drive: f64) -> f32 {
        let dry = if input.is_finite() {
            f64::from(input)
        } else {
            0.0
        };
        let shaped = dry.sin();
        let amount = 0.5 * (*previous + shaped).abs() * drive;
        *previous = shaped;
        (dry * (1.0 - amount) + shaped * amount) as f32
    }
}

impl DspPlugin for PurestDrivePlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.drive.reset(self.drive.target());
        self.reset();
    }

    fn reset(&mut self) {
        self.previous = [0.0; 2];
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if let [drive] = params {
            self.drive
                .set_target(drive.clamp(0.0, 100.0) / 100.0, self.sample_rate, 5.0);
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let drive = f64::from(self.drive.advance());
        let output = (
            Self::shape(left, &mut self.previous[0], drive),
            Self::shape(right, &mut self.previous[1], drive),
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
    use super::*;
    use shared::plugins::PLUGIN_KIND_PURESTDRIVE;

    #[test]
    fn matches_airwindows_reference_and_allocates_nothing_during_processing() {
        let input = include_bytes!("../../../tests/fixtures/purest-drive-input.f64le");
        let reference = include_bytes!("../../../tests/fixtures/purest-drive-aw-drive-50.f64le");
        let mut rack = crate::plugins::PluginRack::new(48_000.0);
        rack.add(
            1,
            crate::plugins::create_plugin(PLUGIN_KIND_PURESTDRIVE, &[50.0]).unwrap(),
        )
        .unwrap();
        let mut residual = 0.0;
        crate::alloc_probe::arm();
        let (frames, _) = input.as_chunks::<16>();
        let (expected_frames, _) = reference.as_chunks::<16>();
        for (frame, expected) in frames.iter().zip(expected_frames) {
            let left = f64::from_le_bytes(frame[..8].try_into().unwrap()) as f32;
            let right = f64::from_le_bytes(frame[8..].try_into().unwrap()) as f32;
            let (left, right) = rack.process_frame(left, right);
            let error_left =
                f64::from(left) - f64::from_le_bytes(expected[..8].try_into().unwrap());
            let error_right =
                f64::from(right) - f64::from_le_bytes(expected[8..].try_into().unwrap());
            residual += error_left * error_left + error_right * error_right;
        }
        let allocations = crate::alloc_probe::disarm();
        assert_eq!(allocations, 0);
        let rms = (residual / (input.len() / 8) as f64).sqrt();
        assert!(rms < 1e-5, "reference residual exceeds -100 dBFS: {rms}");
    }

    #[test]
    fn drive_generates_third_harmonic_without_crossfeeding_channels() {
        let mut plugin = PurestDrivePlugin::new();
        plugin.set_params(&[100.0]);
        plugin.prepare(48_000.0);
        let mut fundamental = 0.0;
        let mut third = 0.0;
        for index in 48..480 {
            let phase = std::f64::consts::TAU * f64::from(index) / 48.0;
            let (left, right) = plugin.process_frame((0.8 * phase.sin()) as f32, 0.0);
            assert_eq!(right, 0.0);
            fundamental += f64::from(left) * phase.sin();
            third += f64::from(left) * (3.0 * phase).sin();
        }
        let harmonic_ratio = (third / fundamental).abs();
        assert!((0.01..0.1).contains(&harmonic_ratio), "{harmonic_ratio}");
    }
}
