//! Native plugin framework for the ported 20-plugin vocal suite.
//!
//! Every plugin in the suite implements [`DspPlugin`] and lives inside a
//! [`PluginRack`] on a track. The audio path is allocation-, lock- and I/O-free:
//! buffers are sized in `prepare`, parameters are copied into internal targets
//! through `set_params`, and `process_frame` only does arithmetic.

mod common;
pub mod dynamics;
mod factory;
pub mod pitch;
mod rack;
pub mod spatial;
pub mod tonal;
pub mod tone;
mod saturation;

pub use common::{DelayLine, Oversampler2x, SmoothedParam};
pub use dynamics::{ButterComp2Plugin, MultibandCompPlugin, Pressure5Plugin, VariMuPlugin};
pub use factory::create_plugin;
pub use pitch::{
    PitchCorrectPlugin, PitchDetection, PitchDetector, PITCH_CORRECT_LATENCY_SAMPLES,
};
pub use rack::{DspPlugin, MockGainPlugin, PluginMeter, PluginRack};
pub use tonal::BaxandallPlugin;
pub use spatial::{
    AdtPlugin, ChorusEnsemblePlugin, KPlate140Plugin, TapeDelay2Plugin, Verbity2Plugin,
};
pub use tone::{Air3Plugin, ExciterPlugin};
pub use shared::plugins::{PluginInstanceId, MAX_PLUGIN_INSTANCES, MAX_PLUGIN_PARAMS};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alloc_probe;

    #[test]
    fn smoothed_param_reaches_target_without_overshoot() {
        let mut p = SmoothedParam::new(0.0);
        p.set_target(1.0, 48_000.0, 10.0);
        let steps = 480;
        let mut last = p.value();
        for _ in 0..steps {
            let v = p.advance();
            assert!(v >= last - 1.0e-6 && v <= 1.0 + 1.0e-6);
            last = v;
        }
        assert!((p.value() - 1.0).abs() < 1.0e-4);
    }

    #[test]
    fn smoothed_param_handles_nan_and_zero_time() {
        let mut p = SmoothedParam::new(0.25);
        p.set_target(f32::NAN, 48_000.0, 5.0);
        assert_eq!(p.target(), 0.25);
        p.set_target(0.75, 48_000.0, 0.0);
        assert_eq!(p.advance(), 0.75);
        assert_eq!(p.value(), 0.75);
    }

    #[test]
    fn delay_line_impulse_and_fractional_delay() {
        let mut line = DelayLine::new(64);
        line.set_delay_samples(4.0);
        assert_eq!(line.process(1.0), 0.0);
        let mut out = Vec::new();
        for _ in 0..8 {
            out.push(line.process(0.0));
        }
        assert!(out[3].abs() > 0.99);
        for v in &out {
            assert!(v.is_finite());
        }
    }

    #[test]
    fn oversampler_reports_integer_base_latency_and_unity_gain() {
        let mut os = Oversampler2x::new();
        assert_eq!(os.latency_samples(), 16);
        let mut peak = 0.0_f32;
        let mut delayed = Vec::new();
        for i in 0..96 {
            let input = if i == 0 { 1.0 } else { 0.0 };
            let (l, _) = os.process(input, input, |l, r| (l, r));
            delayed.push(l);
            peak = peak.max(l.abs());
        }
        let mut sum = 0.0_f32;
        for v in &delayed {
            sum += v;
        }
        let hit = delayed
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .map(|(i, _)| i)
            .unwrap();
        assert_eq!(hit, 16);
        assert!((sum - 1.0).abs() < 0.02, "DC gain sum={sum}");
        assert!(peak > 0.9 && peak <= 1.05, "impulse peak={peak}");
    }

    #[test]
    fn rack_is_empty_by_default_and_passthrough() {
        let mut rack = PluginRack::new(48_000.0);
        assert!(rack.is_empty());
        assert_eq!(rack.process_frame(0.25, -0.5), (0.25, -0.5));
        assert_eq!(rack.latency_samples(), 0);
    }

    #[test]
    fn rack_coalesces_order_and_latency() {
        let mut rack = PluginRack::new(48_000.0);
        let gain = MockGainPlugin::new(2.0, 0);
        let delay = MockGainPlugin::new(1.0, 3);
        rack.add(1, Box::new(gain)).unwrap();
        rack.add(2, Box::new(delay)).unwrap();
        assert_eq!(rack.len(), 2);
        assert_eq!(rack.latency_samples(), 3);
        assert_eq!(rack.process_frame(0.5, -0.25), (1.0, -0.5));
        assert!(rack.add(1, Box::new(MockGainPlugin::new(1.0, 0))).is_err());
        rack.set_enabled(1, false).unwrap();
        assert_eq!(rack.latency_samples(), 3);
        rack.set_enabled(2, false).unwrap();
        assert_eq!(rack.latency_samples(), 0);
        assert_eq!(rack.process_frame(0.5, -0.25), (0.5, -0.25));
    }

    #[test]
    fn rack_reorders_without_losing_instances() {
        let mut rack = PluginRack::new(48_000.0);
        rack.add(1, Box::new(MockGainPlugin::new(2.0, 0))).unwrap();
        rack.add(2, Box::new(MockGainPlugin::new(3.0, 0))).unwrap();
        assert_eq!(rack.process_frame(1.0, 1.0), (6.0, 6.0));
        rack.reorder(&[2, 1]).unwrap();
        assert_eq!(rack.process_frame(1.0, 1.0), (6.0, 6.0));
        assert!(rack.reorder(&[2]).is_err());
    }

    #[test]
    fn rack_rejects_overflow_and_non_finite_params() {
        let mut rack = PluginRack::new(48_000.0);
        for id in 0..MAX_PLUGIN_INSTANCES as u32 {
            rack.add(id, Box::new(MockGainPlugin::new(1.0, 0))).unwrap();
        }
        assert!(rack.add(99, Box::new(MockGainPlugin::new(1.0, 0))).is_err());
        assert!(rack.set_params(0, &[f32::NAN]).is_err());
        assert!(rack.set_params(999, &[1.0]).is_err());
    }

    #[test]
    fn rack_process_is_allocation_free() {
        let mut rack = PluginRack::new(48_000.0);
        rack.add(1, Box::new(MockGainPlugin::new(1.5, 4))).unwrap();
        rack.add(2, Box::new(MockGainPlugin::new(0.5, 0))).unwrap();
        let mut acc = 0.0_f32;
        alloc_probe::arm();
        for i in 0..48_000 {
            let s = ((i as f32) * 0.001).sin();
            let (l, r) = rack.process_frame(s, -s);
            acc += l + r;
        }
        let count = alloc_probe::disarm();
        assert!(acc.is_finite());
        assert_eq!(count, 0, "plugin rack allocated on the audio path");
    }

    #[test]
    fn rack_guards_against_nan_output() {
        let mut rack = PluginRack::new(48_000.0);
        rack.add(1, Box::new(MockGainPlugin::new(f32::NAN, 0))).unwrap();
        let (l, r) = rack.process_frame(0.5, -0.5);
        assert!(l.is_finite() && r.is_finite());
    }
}
