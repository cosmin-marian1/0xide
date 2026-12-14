//! Live spectrum for the EQ spectrogram overlay.
//!
//! Control/UI path only: takes a mono block of recent samples and writes
//! [`SPECTRUM_BINS`] log-spaced magnitudes in `0.0..=1.0` (1.0 = 0 dBFS sine).
//! Scratch buffers are allocated in [`SpectrumAnalyzer::new`]; [`compute`]
//! performs no allocations and never touches the audio callback.

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub const SPECTRUM_FFT_SIZE: usize = 2048;
pub const SPECTRUM_BINS: usize = 64;
const MIN_HZ: f32 = 20.0;
const MAX_HZ: f32 = 20_000.0;
const DB_FLOOR: f32 = -80.0;

pub struct SpectrumAnalyzer {
    sample_rate: u32,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    window_sum: f32,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    ranges: [(usize, usize); SPECTRUM_BINS],
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = if sample_rate >= 8_000 { sample_rate } else { 48_000 };
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(SPECTRUM_FFT_SIZE);
        let scratch = fft.make_scratch_vec();
        let window: Vec<f32> = (0..SPECTRUM_FFT_SIZE)
            .map(|i| {
                let x = std::f32::consts::PI * i as f32 / (SPECTRUM_FFT_SIZE as f32 - 1.0);
                x.sin() * x.sin()
            })
            .collect();
        let window_sum: f32 = window.iter().sum();

        let bin_hz = sample_rate as f32 / SPECTRUM_FFT_SIZE as f32;
        let max_bin = SPECTRUM_FFT_SIZE / 2 - 1;
        let ratio = MAX_HZ / MIN_HZ;
        let mut ranges = [(1usize, 1usize); SPECTRUM_BINS];
        for (i, range) in ranges.iter_mut().enumerate() {
            let lo_hz = MIN_HZ * ratio.powf(i as f32 / SPECTRUM_BINS as f32);
            let hi_hz = MIN_HZ * ratio.powf((i + 1) as f32 / SPECTRUM_BINS as f32);
            let lo = ((lo_hz / bin_hz).floor() as usize).max(1);
            let hi = ((hi_hz / bin_hz).ceil() as usize).clamp(lo, max_bin);
            *range = (lo.min(max_bin), hi);
        }

        Self {
            sample_rate,
            input: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch,
            window,
            window_sum,
            fft,
            ranges,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Compute log-spaced magnitudes from the most recent samples of `mono`
    /// (older samples are dropped, missing samples are zero-padded). `out` is
    /// filled up to `min(out.len(), SPECTRUM_BINS)`; remaining entries untouched.
    pub fn compute(&mut self, mono: &[f32], out: &mut [f32]) {
        let n = SPECTRUM_FFT_SIZE;
        self.input.fill(0.0);
        let take = mono.len().min(n);
        let src = &mono[mono.len() - take..];
        let dst_start = n - take;
        self.input.fill(0.0);
        for (i, &s) in src.iter().enumerate() {
            let x = if s.is_finite() { s } else { 0.0 };
            self.input[dst_start + i] = x * self.window[dst_start + i];
        }

        if self.fft.process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch).is_err() {
            out.iter_mut().take(SPECTRUM_BINS).for_each(|v| *v = 0.0);
            return;
        }

        let scale = 2.0 / self.window_sum.max(1.0e-9);
        for (band, &(lo, hi)) in out.iter_mut().take(SPECTRUM_BINS).zip(self.ranges.iter()) {
            let mut peak = 0.0_f32;
            for c in &self.spectrum[lo..=hi.min(self.spectrum.len() - 1)] {
                let amp = (c.re * c.re + c.im * c.im).sqrt() * scale;
                peak = peak.max(amp);
            }
            let db = 20.0 * peak.max(1.0e-5).log10();
            *band = ((db - DB_FLOOR) / -DB_FLOOR).clamp(0.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn tone(freq: f32, amp: f32, sr: u32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| amp * (2.0 * PI * freq * i as f32 / sr as f32).sin())
            .collect()
    }

    fn peak_bin(out: &[f32; SPECTRUM_BINS]) -> usize {
        out.iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    #[test]
    fn full_scale_tone_peaks_near_full_scale() {
        let mut an = SpectrumAnalyzer::new(48_000);
        let mono = tone(1_000.0, 1.0, 48_000, SPECTRUM_FFT_SIZE);
        let mut out = [0.0_f32; SPECTRUM_BINS];
        an.compute(&mono, &mut out);
        let p = peak_bin(&out);
        assert!(out[p] > 0.9, "peak {p} = {}", out[p]);
        // 1 kHz sits in the upper half of the 20 Hz..20 kHz log axis.
        assert!(p > SPECTRUM_BINS / 2, "peak bin {p}");
    }

    #[test]
    fn silence_is_at_floor() {
        let mut an = SpectrumAnalyzer::new(48_000);
        let mono = vec![0.0_f32; SPECTRUM_FFT_SIZE];
        let mut out = [1.0_f32; SPECTRUM_BINS];
        an.compute(&mono, &mut out);
        assert!(out.iter().all(|&v| v <= 0.001), "silence not at floor: {out:?}");
    }

    #[test]
    fn higher_frequency_peaks_in_higher_band() {
        let mut an = SpectrumAnalyzer::new(48_000);
        let mut low = [0.0_f32; SPECTRUM_BINS];
        let mut high = [0.0_f32; SPECTRUM_BINS];
        an.compute(&tone(120.0, 0.8, 48_000, SPECTRUM_FFT_SIZE), &mut low);
        an.compute(&tone(8_000.0, 0.8, 48_000, SPECTRUM_FFT_SIZE), &mut high);
        assert!(peak_bin(&low) < peak_bin(&high));
    }

    #[test]
    fn short_buffers_are_zero_padded_without_panicking() {
        let mut an = SpectrumAnalyzer::new(44_100);
        let mono = tone(440.0, 0.5, 44_100, 300);
        let mut out = [0.0_f32; SPECTRUM_BINS];
        an.compute(&mono, &mut out);
        assert!(out.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        assert!(out[peak_bin(&out)] > 0.0);
        an.compute(&[], &mut out);
        assert!(out.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn non_finite_samples_and_rate_are_safe() {
        let mut an = SpectrumAnalyzer::new(0);
        assert_eq!(an.sample_rate(), 48_000);
        let mono = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        let mut out = [0.0_f32; SPECTRUM_BINS];
        an.compute(&mono, &mut out);
        assert!(out.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
    }

    #[test]
    fn compute_does_not_allocate() {
        let mut an = SpectrumAnalyzer::new(48_000);
        let mono = tone(1_000.0, 0.5, 48_000, SPECTRUM_FFT_SIZE);
        let mut out = [0.0_f32; SPECTRUM_BINS];
        an.compute(&mono, &mut out);
        crate::alloc_probe::arm();
        for _ in 0..16 {
            an.compute(&mono, &mut out);
        }
        let allocs = crate::alloc_probe::disarm();
        assert_eq!(allocs, 0, "spectrum compute allocated");
    }
}
