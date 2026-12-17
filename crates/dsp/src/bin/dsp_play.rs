//! `dsp-play` — run the stock vocal chain on a WAV file, so the chain can be
//! heard and measured before the audio engine exists.
//!
//! ```text
//! cargo run -p dsp --features wav-io --bin dsp-play -- in.wav out.wav
//! ```
//!
//! Prints the analysis report (LUFS, true peak, RMS, crest, band energies)
//! before and after the chain; the output WAV keeps the input sample rate,
//! channel count and bit depth (16-bit input becomes 24-bit-free float-free).

use dsp::{presets, Analyzer, VocalChain, VocalChainParams};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use shared::AudioAnalysisReport;
use std::process::ExitCode;

fn fmt_report(tag: &str, r: &AudioAnalysisReport) -> String {
    format!(
        "{tag}: {:.2}s {} Hz | LUFS {:.1} | TP {:.1} dBTP | RMS {:.1} | crest {:.1} dB | floor {:.1}\n  \
         benzi dB: sub {:.1} mud {:.1} boxy {:.1} presence {:.1} sibilance {:.1} air {:.1}",
        r.duration_sec,
        r.sample_rate,
        r.integrated_lufs,
        r.true_peak_db,
        r.rms_db,
        r.crest_factor_db,
        r.noise_floor_db,
        r.band_sub_db,
        r.band_mud_db,
        r.band_boxy_db,
        r.band_presence_db,
        r.band_sibilance_db,
        r.band_air_db,
    )
}

/// Peak-hold meter values across the whole file.
#[derive(Default, Clone, Copy)]
struct Meters {
    comp_gr_db: f32,
    deess_gr_db: f32,
    limiter_gr_db: f32,
}

/// Linear scale for an integer PCM bit depth; 1-bit or >32-bit are refused
/// before any shift (shifting by `bits - 2` would underflow/overflow).
fn int_scale(bits: u16) -> Result<f32, String> {
    if !(2..=32).contains(&bits) {
        return Err(format!("unsupported bit depth: {bits} (need 2..=32)"));
    }
    Ok((1i64 << (bits - 1)) as f32)
}

/// Read every channel as `f32` in -1..1, returned channel-major.
fn read_wav(path: &str) -> Result<(WavSpec, Vec<Vec<f32>>), String> {
    let mut reader = WavReader::open(path).map_err(|e| format!("{path}: {e}"))?;
    let spec = reader.spec();
    let channels = spec.channels as usize;
    let frames = reader.len() as usize / channels;
    let mut data = vec![vec![0.0f32; frames]; channels];
    let mut frame = 0usize;

    match spec.sample_format {
        SampleFormat::Float => {
            for (i, sample) in reader.samples::<f32>().enumerate() {
                let s = sample.map_err(|e| e.to_string())?;
                data[i % channels][frame] = s;
                if i % channels == channels - 1 {
                    frame += 1;
                }
            }
        }
        SampleFormat::Int => {
            let scale = 1.0 / int_scale(spec.bits_per_sample)?;
            for (i, sample) in reader.samples::<i32>().enumerate() {
                let s = sample.map_err(|e| e.to_string())?;
                data[i % channels][frame] = s as f32 * scale;
                if i % channels == channels - 1 {
                    frame += 1;
                }
            }
        }
    }
    Ok((spec, data))
}

fn write_wav(path: &str, spec: WavSpec, data: &[Vec<f32>]) -> Result<(), String> {
    let mut writer = WavWriter::create(path, spec).map_err(|e| format!("{path}: {e}"))?;
    let frames = data.iter().map(|c| c.len()).min().unwrap_or(0);
    let scale = match spec.sample_format {
        SampleFormat::Float => 0.0,
        SampleFormat::Int => int_scale(spec.bits_per_sample)?,
    };

    for frame in 0..frames {
        for channel in data.iter() {
            let v = channel[frame].clamp(-1.0, 1.0);
            match spec.sample_format {
                SampleFormat::Float => writer.write_sample(v).map_err(|e| e.to_string())?,
                SampleFormat::Int => {
                    // i16::MAX is scale - 1; without this clamp +1.0 wraps to -1.0.
                    let q = (v * scale).clamp(-scale, scale - 1.0) as i32;
                    writer.write_sample(q).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    writer.finalize().map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: dsp-play <in.wav> <out.wav> [--preset default|neutral|vocal] [--bypass] [--hpf <hz>] [--comp-ratio <r>]");
        return ExitCode::from(2);
    }
    let (input, output) = (&args[0], &args[1]);

    let mut params = VocalChainParams::default();
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => {
                i += 1;
                params = match args.get(i).map(String::as_str) {
                    Some("vocal") => presets::vocal(),
                    Some("neutral") => presets::neutral(),
                    Some("default") | None => VocalChainParams::default(),
                    Some(other) => {
                        eprintln!("unknown preset: {other} (default|neutral|vocal)");
                        return ExitCode::from(2);
                    }
                };
            }
            "--bypass" => params.bypass = true,
            "--hpf" => {
                i += 1;
                params.hpf_hz = args
                    .get(i)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(params.hpf_hz);
            }
            "--comp-ratio" => {
                i += 1;
                params.comp_ratio = args
                    .get(i)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(params.comp_ratio);
            }
            other => {
                eprintln!("unknown flag: {other}");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let (spec, mut data) = match read_wav(input) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("read error: {e}");
            return ExitCode::FAILURE;
        }
    };
    if spec.channels > 2 {
        eprintln!(
            "unsupported: {} channels (mono/stereo only — multichannel would be partly unprocessed)",
            spec.channels
        );
        return ExitCode::FAILURE;
    }
    if data.is_empty() || data[0].is_empty() {
        eprintln!("read error: empty wav");
        return ExitCode::FAILURE;
    }

    let mut analyzer = Analyzer::new(spec.sample_rate);
    let mixed: Vec<f32> = if data.len() == 1 {
        data[0].clone()
    } else {
        (0..data[0].len())
            .map(|i| (data[0][i] + data[1][i]) * 0.5)
            .collect()
    };
    println!("{}", fmt_report("in ", &analyzer.analyze(&mixed)));

    let mut chain = VocalChain::new(spec.sample_rate as f32);
    chain.set_params(&params);
    // Process in 1024-frame blocks and keep peak-hold meters (the last frame of
    // a file is rarely its loudest, so a single end-of-file read would lie).
    let frames = data[0].len();
    let mut peak = Meters::default();
    let mut start = 0;
    while start < frames {
        let end = (start + 1024).min(frames);
        if data.len() >= 2 {
            let (left, right) = data.split_at_mut(1);
            chain.process_stereo(&mut left[0][start..end], &mut right[0][start..end]);
        } else {
            chain.process_mono(&mut data[0][start..end]);
        }
        let m = chain.meters();
        peak.comp_gr_db = peak.comp_gr_db.min(m.comp_gr_db);
        peak.deess_gr_db = peak.deess_gr_db.max(m.deess_gr_db);
        peak.limiter_gr_db = peak.limiter_gr_db.max(m.limiter_gr_db);
        start = end;
    }

    let mixed_out: Vec<f32> = if data.len() == 1 {
        data[0].clone()
    } else {
        (0..data[0].len())
            .map(|i| (data[0][i] + data[1][i]) * 0.5)
            .collect()
    };
    println!("{}", fmt_report("out", &analyzer.analyze(&mixed_out)));
    println!(
        "meters (peak): comp {:.1} dB | de-ess {:.1} dB | limiter {:.1} dB",
        peak.comp_gr_db, peak.deess_gr_db, peak.limiter_gr_db
    );

    if let Err(e) = write_wav(output, spec, &data) {
        eprintln!("write error: {e}");
        return ExitCode::FAILURE;
    }
    println!("scris: {output}");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_scale_rejects_bit_depths_outside_2_to_32() {
        assert!(int_scale(0).is_err());
        assert!(int_scale(1).is_err());
        assert!(int_scale(33).is_err());
        assert!(int_scale(u16::MAX).is_err());
        assert_eq!(int_scale(2), Ok(2.0));
        assert_eq!(int_scale(16), Ok(32_768.0));
        assert_eq!(int_scale(24), Ok(8_388_608.0));
        assert!(int_scale(32).unwrap() > 0.0);
    }
}
