//! Offline analysis: loudness (EBU R128), true peak, crest factor, noise floor
//! and per-band energy. Produces the contract's [`AudioAnalysisReport`].
//!
//! This runs on the control path (file/record analysis), not on the audio
//! callback, so it may allocate its FFT scratch buffers once when the analyzer
//! is built. `analyze` reuses those buffers, so repeated calls don't allocate.

use ebur128::{EbuR128, Mode};
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use shared::AudioAnalysisReport;
use std::sync::Arc;

/// FFT size for the band-energy estimate (~85 ms at 48 kHz).
pub const FFT_SIZE: usize = 4096;

/// Analysis bands, in Hz: (name is only used for docs/tests).
pub const BANDS: [(f32, f32); 6] = [
    (20.0, 80.0),
    (180.0, 400.0),
    (400.0, 900.0),
    (2_000.0, 5_000.0),
    (5_000.0, 9_000.0),
    (10_000.0, 16_000.0),
];

/// Frame length for the short-term RMS statistics (50 ms).
fn frame_len(sample_rate: u32) -> usize {
    (sample_rate as usize / 20).max(64)
}

/// 10th percentile of the per-frame RMS: a robust "silence between phrases"
/// estimate that is not dragged down by a single dropout.
fn noise_floor_db(mono: &[f32], sample_rate: u32) -> f32 {
    let len = frame_len(sample_rate);
    if mono.len() < len {
        return -120.0;
    }
    let mut levels: Vec<f32> = mono
        .chunks_exact(len)
        .map(|frame| {
            let sum: f32 = frame.iter().map(|s| s * s).sum();
            crate::lin_to_db((sum / frame.len() as f32).sqrt())
        })
        .collect();
    levels.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = (levels.len() as f32 * 0.10) as usize;
    levels[idx.min(levels.len() - 1)].max(-120.0)
}

fn rms_db(mono: &[f32]) -> f32 {
    if mono.is_empty() {
        return -120.0;
    }
    let sum: f32 = mono.iter().map(|s| s * s).sum();
    crate::lin_to_db((sum / mono.len() as f32).sqrt()).max(-120.0)
}

fn peak_db(mono: &[f32]) -> f32 {
    let peak = mono.iter().fold(0.0f32, |acc, s| acc.max(s.abs()));
    crate::lin_to_db(peak).max(-120.0)
}

/// Hann window.
fn hann(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let x = std::f32::consts::PI * i as f32 / (n as f32 - 1.0);
            x.sin() * x.sin()
        })
        .collect()
}

pub struct Analyzer {
    sample_rate: u32,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    frame: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = if sample_rate >= 8_000 {
            sample_rate
        } else {
            48_000
        };
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let scratch = fft.make_scratch_vec();
        Self {
            sample_rate,
            frame: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch,
            window: hann(FFT_SIZE),
            fft,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Analyse a mono buffer. The buffer is not modified.
    pub fn analyze(&mut self, mono: &[f32]) -> AudioAnalysisReport {
        let fs = self.sample_rate;
        let duration_sec = mono.len() as f32 / fs as f32;

        // Hostile/NaN input must not leak NaN into loudness/FFT statistics.
        // Sanitizing copies only in that rare case; normal audio stays borrow.
        let clean;
        let mono: &[f32] = if mono.iter().all(|s| s.is_finite()) {
            mono
        } else {
            clean = mono
                .iter()
                .map(|&s| crate::finite_or_zero(s))
                .collect::<Vec<f32>>();
            &clean
        };

        let rms = rms_db(mono);
        let peak = peak_db(mono);
        let noise_floor = noise_floor_db(mono, fs);

        let (integrated_lufs, true_peak_db) = self.loudness(mono);
        let band_db = self.band_energies(mono);

        AudioAnalysisReport {
            sample_rate: fs,
            duration_sec,
            integrated_lufs,
            true_peak_db,
            rms_db: rms,
            crest_factor_db: peak - rms,
            noise_floor_db: noise_floor,
            band_sub_db: band_db[0],
            band_mud_db: band_db[1],
            band_boxy_db: band_db[2],
            band_presence_db: band_db[3],
            band_sibilance_db: band_db[4],
            band_air_db: band_db[5],
        }
    }

    /// EBU R128 integrated loudness + true peak, via the `ebur128` crate.
    fn loudness(&self, mono: &[f32]) -> (f32, f32) {
        let Ok(mut meter) = EbuR128::new(1, self.sample_rate, Mode::I | Mode::TRUE_PEAK) else {
            return (-70.0, peak_db(mono));
        };
        if meter.add_frames_f32(mono).is_err() {
            return (-70.0, peak_db(mono));
        }
        let lufs = meter.loudness_global().unwrap_or(-70.0);
        // The crate returns linear peak; convert to dBTP.
        let tp = meter
            .true_peak(0)
            .map(|v| if v > 0.0 { 20.0 * v.log10() } else { -120.0 })
            .unwrap_or(peak_db(mono) as f64);
        (lufs as f32, tp as f32)
    }

    /// Mean power density per band, in dB relative to the mean power density of
    /// the whole spectrum (0 dB = band is as dense as the average of all bands).
    fn band_energies(&mut self, mono: &[f32]) -> [f32; 6] {
        let mut band_power = [0.0f64; 6];
        let mut frames = 0u32;
        let hop = FFT_SIZE / 2;

        if mono.len() >= FFT_SIZE {
            let mut pos = 0;
            while pos + FFT_SIZE <= mono.len() {
                self.accumulate_frame(&mono[pos..pos + FFT_SIZE], &mut band_power);
                frames += 1;
                pos += hop;
            }
        } else if !mono.is_empty() {
            // Zero-pad short input so a click-length buffer still yields bands.
            self.frame.iter_mut().for_each(|s| *s = 0.0);
            let n = mono.len().min(FFT_SIZE);
            self.frame[..n].copy_from_slice(&mono[..n]);
            self.transform();
            Self::accumulate_spectrum(&self.spectrum, self.sample_rate, &mut band_power);
            frames = 1;
        }

        // Bin 0 (DC) is skipped; the Nyquist bin is iterated but falls outside
        // every band, so N/2 - 1 bins carry band power.
        let total_bins = (FFT_SIZE / 2 - 1) as f64;
        let total: f64 = band_power.iter().sum();
        if frames == 0 || total <= 1.0e-20 {
            return [-120.0; 6];
        }
        let full_density = total / total_bins;
        let mut out = [0.0f32; 6];
        for (i, (lo, hi)) in BANDS.iter().enumerate() {
            let bins = ((hi - lo) / self.bin_hz()).max(1.0) as f64;
            let density = band_power[i] / frames as f64 / bins;
            out[i] = (10.0 * (density / full_density).log10()).max(-120.0) as f32;
        }
        out
    }

    fn bin_hz(&self) -> f32 {
        self.sample_rate as f32 / FFT_SIZE as f32
    }

    fn accumulate_frame(&mut self, input: &[f32], band_power: &mut [f64; 6]) {
        for (dst, (src, w)) in self
            .frame
            .iter_mut()
            .zip(input.iter().zip(self.window.iter()))
        {
            *dst = src * w;
        }
        self.transform();
        Self::accumulate_spectrum(&self.spectrum, self.sample_rate, band_power);
    }

    fn transform(&mut self) {
        self.fft
            .process_with_scratch(&mut self.frame, &mut self.spectrum, &mut self.scratch)
            .expect("FFT buffers are sized by make_input_vec/make_output_vec");
    }

    fn accumulate_spectrum(spectrum: &[Complex<f32>], sample_rate: u32, band_power: &mut [f64; 6]) {
        let bin_hz = sample_rate as f32 / FFT_SIZE as f32;
        for (bin, value) in spectrum.iter().enumerate() {
            if bin == 0 {
                continue;
            }
            let freq = bin as f32 * bin_hz;
            let power = value.norm_sqr() as f64;
            for (i, (lo, hi)) in BANDS.iter().enumerate() {
                if freq >= *lo && freq < *hi {
                    band_power[i] += power;
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const FS: u32 = 48_000;

    fn sine(amp: f32, freq: f32, secs: f32) -> Vec<f32> {
        let n = (FS as f32 * secs) as usize;
        (0..n)
            .map(|i| amp * (2.0 * PI * freq * i as f32 / FS as f32).sin())
            .collect()
    }

    #[test]
    fn sine_levels_match_rms_and_lufs() {
        let mut a = Analyzer::new(FS);
        let buf = sine(crate::db_to_lin(-20.0), 1_000.0, 2.0);
        let r = a.analyze(&buf);
        assert_eq!(r.sample_rate, FS);
        assert!((r.duration_sec - 2.0).abs() < 0.01);
        // -20 dBFS sine → -23 dBFS RMS.
        assert!((r.rms_db + 23.0).abs() < 0.3, "rms = {}", r.rms_db);
        // Mono 1 kHz sine at -20 dBFS ≈ -23 LUFS.
        assert!(
            (r.integrated_lufs + 23.0).abs() < 1.0,
            "lufs = {}",
            r.integrated_lufs
        );
        assert!(
            r.true_peak_db > -21.0 && r.true_peak_db < -19.0,
            "tp = {}",
            r.true_peak_db
        );
        assert!(
            (r.crest_factor_db - 3.01).abs() < 0.5,
            "crest = {}",
            r.crest_factor_db
        );
    }

    #[test]
    fn band_energy_peaks_where_the_tone_is() {
        let mut a = Analyzer::new(FS);
        // 3 kHz sits inside the 2–5 kHz presence band.
        let buf = sine(crate::db_to_lin(-20.0), 3_000.0, 1.0);
        let r = a.analyze(&buf);
        assert!(
            r.band_presence_db > r.band_sub_db + 20.0,
            "presence = {}, sub = {}",
            r.band_presence_db,
            r.band_sub_db
        );
        assert!(
            r.band_presence_db > r.band_air_db + 10.0,
            "presence = {}, air = {}",
            r.band_presence_db,
            r.band_air_db
        );
    }

    #[test]
    fn sibilance_tone_lands_in_sibilance_band() {
        let mut a = Analyzer::new(FS);
        let buf = sine(crate::db_to_lin(-20.0), 7_000.0, 1.0);
        let r = a.analyze(&buf);
        assert!(
            r.band_sibilance_db > r.band_mud_db + 20.0,
            "sib = {}, mud = {}",
            r.band_sibilance_db,
            r.band_mud_db
        );
    }

    #[test]
    fn silence_is_stable_and_quiet() {
        let mut a = Analyzer::new(FS);
        let buf = vec![0.0f32; FS as usize];
        let r = a.analyze(&buf);
        assert!(r.rms_db <= -119.0);
        assert!(r.noise_floor_db <= -119.0);
        assert!(r.integrated_lufs <= -60.0, "lufs = {}", r.integrated_lufs);
        assert!(r.band_air_db <= -119.0);
    }

    #[test]
    fn short_buffer_does_not_panic() {
        let mut a = Analyzer::new(FS);
        let r = a.analyze(&[0.5, -0.5, 0.25]);
        assert_eq!(r.sample_rate, FS);
        assert!(r.rms_db.is_finite() && r.band_sub_db.is_finite());
    }

    #[test]
    fn noise_floor_tracks_gaps_between_phrases() {
        let mut a = Analyzer::new(FS);
        // Loud burst for 1 s, then a quiet tail at -70 dBFS for 3 s.
        let mut buf = sine(crate::db_to_lin(-6.0), 1_000.0, 1.0);
        buf.extend(sine(crate::db_to_lin(-70.0), 1_000.0, 3.0));
        let r = a.analyze(&buf);
        assert!(
            r.noise_floor_db < -50.0,
            "noise floor = {}",
            r.noise_floor_db
        );
        assert!(
            r.noise_floor_db > -85.0,
            "noise floor = {}",
            r.noise_floor_db
        );
    }

    #[test]
    fn non_finite_input_is_sanitized() {
        let mut a = Analyzer::new(FS);
        let mut buf = sine(crate::db_to_lin(-12.0), 1_000.0, 0.5);
        buf[100] = f32::NAN;
        buf[101] = f32::INFINITY;
        buf[102] = f32::NEG_INFINITY;
        let r = a.analyze(&buf);
        let fields = [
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
        ];
        assert!(fields.iter().all(|v| v.is_finite()), "{fields:?}");
        assert!(r.rms_db.is_finite() && r.rms_db > -30.0);
    }
}
