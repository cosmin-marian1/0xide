//! F8.2 CPU benchmark: 16 stereo tracks at 48 kHz, each running the full
//! stock vocal chain (`presets::vocal()`), processed in 4096-frame blocks.
//!
//! Run with:
//! ```text
//! cargo run --release -p dsp --example bench_16_tracks --locked [seconds]
//! ```
//!
//! The budget is defined as real-time factor (RTF) <= 0.5 for all 16 tracks
//! together on one core: rendering 10 s of a 16-track project must take at
//! most 5 s, i.e. <= 50 % of one core and <= 3.125 % per track. The measured
//! time includes refilling the per-track working buffers from a shared input
//! block, so the result is a small conservative upper bound on the DSP cost.

use dsp::{presets, VocalChain};
use std::process::ExitCode;
use std::time::Instant;

const TRACKS: usize = 16;
const SAMPLE_RATE: u32 = 48_000;
const BLOCK: usize = 4096;
const TRIALS: usize = 3;
/// Real-time factor budget for all 16 tracks together on one core.
const MAX_RTF: f64 = 0.5;

fn main() -> ExitCode {
    let seconds: f64 = std::env::args()
        .nth(1)
        .and_then(|arg| arg.parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(10.0);
    let frames = (SAMPLE_RATE as f64 * seconds).round().max(BLOCK as f64) as usize;
    let blocks = frames.div_ceil(BLOCK);
    let processed_per_track = blocks * BLOCK;

    // Deterministic broadband test signal (two tones + low-level noise-ish
    // sweep) so the compressor, de-esser and limiter all have work to do.
    let src_l: Vec<f32> = (0..BLOCK)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            (std::f32::consts::TAU * 220.0 * t).sin() * 0.35
                + (std::f32::consts::TAU * 3_300.0 * t).sin() * 0.25
                + (std::f32::consts::TAU * 7_500.0 * t).sin() * 0.15
        })
        .collect();
    let src_r: Vec<f32> = src_l.iter().map(|s| s * 0.9).collect();

    let mut chains: Vec<VocalChain> = (0..TRACKS)
        .map(|_| {
            let mut chain = VocalChain::new(SAMPLE_RATE as f32);
            chain.set_params(&presets::vocal());
            chain
        })
        .collect();
    let mut left: Vec<Vec<f32>> = vec![vec![0.0; BLOCK]; TRACKS];
    let mut right: Vec<Vec<f32>> = vec![vec![0.0; BLOCK]; TRACKS];

    let mut checksum = 0.0_f64;
    let mut times = Vec::with_capacity(TRIALS);
    for _ in 0..TRIALS {
        for chain in &mut chains {
            chain.reset();
        }
        let start = Instant::now();
        for _ in 0..blocks {
            for (track, chain) in chains.iter_mut().enumerate() {
                left[track].copy_from_slice(&src_l);
                right[track].copy_from_slice(&src_r);
                chain.process_stereo(&mut left[track], &mut right[track]);
                checksum += left[track][0] as f64 + right[track][BLOCK - 1] as f64;
            }
        }
        times.push(start.elapsed().as_secs_f64());
    }

    let best = times.iter().copied().fold(f64::INFINITY, f64::min);
    let track_audio_s = processed_per_track as f64 / SAMPLE_RATE as f64;
    let total_audio_s = track_audio_s * TRACKS as f64;
    let rtf = best / track_audio_s;
    let cpu_one_core = rtf * 100.0;
    let cpu_per_track = cpu_one_core / TRACKS as f64;
    let ns_per_sample = best * 1.0e9 / (processed_per_track as f64 * TRACKS as f64 * 2.0);
    let ms_per_block = best * 1.0e3 / blocks as f64;

    println!(
        "F8.2 DSP bench — {TRACKS} piste stereo {SAMPLE_RATE} Hz, bloc {BLOCK}, preset vocal()"
    );
    println!(
        "audio per pistă: {track_audio_s:.2} s ({total_audio_s:.2} s total piste), {blocks} blocuri/pistă"
    );
    for (i, trial) in times.iter().enumerate() {
        println!("trial {}: {:.1} ms", i + 1, trial * 1.0e3);
    }
    println!(
        "best: {:.1} ms | RTF 16 piste = {rtf:.4} | CPU 1 nucleu = {cpu_one_core:.2}% | per pistă = {cpu_per_track:.2}% | {ns_per_sample:.1} ns/eșantion | {ms_per_block:.3} ms/bloc(16 piste)",
        best * 1.0e3
    );
    println!("checksum: {checksum:.6}");

    if rtf <= MAX_RTF {
        println!(
            "buget: RTF <= {MAX_RTF:.2} (<= {:.1}% dintr-un nucleu, <= {:.3}% per pistă) -> PASS",
            MAX_RTF * 100.0,
            MAX_RTF * 100.0 / TRACKS as f64
        );
        ExitCode::SUCCESS
    } else {
        println!(
            "buget: RTF <= {MAX_RTF:.2} depășit (măsurat {rtf:.4}) -> FAIL"
        );
        ExitCode::FAILURE
    }
}
