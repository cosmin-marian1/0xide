use std::{hint::black_box, time::Instant};

use dsp::plugins::{create_plugin, PluginRack};
use shared::plugins::PLUGIN_CATALOG;

fn main() -> Result<(), String> {
    const RATE: f32 = 48_000.0;
    const FRAMES: usize = 96_000;
    const WARMUP: usize = 4096;
    let input: Vec<_> = (0..FRAMES)
        .map(|index| {
            let time = index as f32 / RATE;
            let left = (std::f32::consts::TAU * 220.0 * time).sin() * 0.25;
            let right = (std::f32::consts::TAU * 221.0 * time).sin() * 0.25;
            (left, right)
        })
        .collect();
    for descriptor in PLUGIN_CATALOG {
        let mut rack = PluginRack::new(RATE);
        rack.add(1, create_plugin(descriptor.kind, &[])?)?;
        for &(left, right) in &input[..WARMUP] {
            black_box(rack.process_frame(left, right));
        }
        let start = Instant::now();
        for &(left, right) in &input {
            black_box(rack.process_frame(left, right));
        }
        let audio_seconds = FRAMES as f64 / f64::from(RATE);
        let cpu_percent = 100.0 * start.elapsed().as_secs_f64() / audio_seconds;
        println!(
            "{:>3}  {:<24} {:>7.3}%  {:>5} samples",
            descriptor.kind,
            descriptor.name,
            cpu_percent,
            rack.latency_samples()
        );
    }
    Ok(())
}
