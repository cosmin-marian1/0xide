//! Streaming monophonic pitch detection (YIN) for the Vocal Pitch Correct plugin.
//!
//! The detector decimates high sample rates to ~44.1–48 kHz internally so the
//! YIN difference function stays cheap and the search range is consistent
//! across 44.1/48/88.2/96/192 kHz. All buffers are allocated in `new`;
//! `process_frame` performs no allocations, locks or I/O.

const WINDOW: usize = 1024;
const HOP: usize = 256;
const YIN_THRESHOLD: f32 = 0.15;
const VOICED_THRESHOLD: f32 = 0.5;
const SILENCE_RMS: f32 = 1.0e-4;
const LOWEST_RANGE_HZ: f32 = 55.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PitchDetection {
    /// Detected fundamental in Hz (0 when unvoiced).
    pub frequency_hz: f32,
    /// YIN confidence 0..=1 (1 = perfectly periodic).
    pub confidence: f32,
    /// MIDI note number (69 = A4 = 440 Hz); 0 when unvoiced.
    pub midi_note: f32,
    pub voiced: bool,
}

impl PitchDetection {
    /// Signed deviation from the nearest equal-tempered semitone, in cents.
    pub fn cents_off(&self) -> f32 {
        if !self.voiced {
            0.0
        } else {
            (self.midi_note - self.midi_note.round()) * 100.0
        }
    }
}

pub struct PitchDetector {
    source_rate: f32,
    rate: f32,
    decimation: usize,
    decim_sum: f32,
    decim_count: usize,
    ring: Vec<f32>,
    write: usize,
    pushed: usize,
    since_hop: usize,
    work: Vec<f32>,
    diff: Vec<f32>,
    cmndf: Vec<f32>,
    min_hz: f32,
    max_hz: f32,
    pub detection: PitchDetection,
}

impl PitchDetector {
    pub fn new(sample_rate: f32) -> Self {
        let source_rate = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let decimation = ((source_rate / 48_000.0).round() as usize).max(1);
        let rate = source_rate / decimation as f32;
        let cap_for_lowest = (rate / LOWEST_RANGE_HZ).ceil() as usize + 2;
        let cap = WINDOW + cap_for_lowest + 4;
        Self {
            source_rate,
            rate,
            decimation,
            decim_sum: 0.0,
            decim_count: 0,
            ring: vec![0.0; cap],
            write: 0,
            pushed: 0,
            since_hop: 0,
            work: vec![0.0; WINDOW + cap_for_lowest + 2],
            diff: vec![0.0; cap_for_lowest + 2],
            cmndf: vec![0.0; cap_for_lowest + 2],
            min_hz: 80.0,
            max_hz: 1000.0,
            detection: PitchDetection::default(),
        }
    }

    pub fn source_sample_rate(&self) -> f32 {
        self.source_rate
    }

    /// Internal analysis rate after decimation (approximately 44.1–48 kHz).
    pub fn analysis_rate(&self) -> f32 {
        self.rate
    }

    pub fn set_range(&mut self, min_hz: f32, max_hz: f32) {
        let low = if min_hz.is_finite() {
            min_hz.clamp(LOWEST_RANGE_HZ, 1000.0)
        } else {
            80.0
        };
        let high = if max_hz.is_finite() {
            max_hz.clamp(low + 1.0, 4000.0)
        } else {
            1000.0
        };
        self.min_hz = low;
        self.max_hz = high;
    }

    pub fn reset(&mut self) {
        self.decim_sum = 0.0;
        self.decim_count = 0;
        self.ring.fill(0.0);
        self.write = 0;
        self.pushed = 0;
        self.since_hop = 0;
        self.detection = PitchDetection::default();
    }

    /// Feed one stereo frame; returns a new detection every hop, otherwise the
    /// previous cached detection.
    #[inline]
    pub fn process_frame(&mut self, left: f32, right: f32) -> PitchDetection {
        let mono = (finite(left) + finite(right)) * 0.5;
        self.decim_sum += mono;
        self.decim_count += 1;
        if self.decim_count < self.decimation {
            return self.detection;
        }
        let sample = self.decim_sum / self.decimation as f32;
        self.decim_sum = 0.0;
        self.decim_count = 0;

        let cap = self.ring.len();
        self.ring[self.write] = sample;
        self.write = if self.write + 1 == cap { 0 } else { self.write + 1 };
        self.pushed += 1;
        self.since_hop += 1;
        if self.since_hop >= HOP {
            self.since_hop = 0;
            if let Some(detection) = self.analyze() {
                self.detection = detection;
            }
        }
        self.detection
    }

    fn analyze(&mut self) -> Option<PitchDetection> {
        let min_tau = (self.rate / self.max_hz).floor().max(2.0) as usize;
        let max_tau = (self.rate / self.min_hz).ceil() as usize;
        let max_tau = max_tau.min(self.cmndf.len() - 2).max(min_tau + 2);
        let needed = WINDOW + max_tau;
        if self.pushed < needed || self.work.len() < needed || self.cmndf.len() <= max_tau {
            return None;
        }

        let cap = self.ring.len();
        let mut read = (self.write + cap - (needed % cap)) % cap;
        for slot in self.work.iter_mut().take(needed) {
            *slot = self.ring[read];
            read += 1;
            if read == cap {
                read = 0;
            }
        }

        let rms = (self.work[..WINDOW]
            .iter()
            .map(|v| v * v)
            .sum::<f32>()
            / WINDOW as f32)
            .sqrt();
        if rms < SILENCE_RMS {
            return Some(PitchDetection::default());
        }

        // YIN difference function d(tau).
        for tau in 1..=max_tau {
            let mut sum = 0.0_f32;
            for j in 0..WINDOW {
                let d = self.work[j] - self.work[j + tau];
                sum += d * d;
            }
            self.diff[tau] = sum;
        }
        self.diff[0] = 0.0;

        // Cumulative mean normalized difference function.
        self.cmndf[0] = 1.0;
        let mut running = 0.0_f32;
        for tau in 1..=max_tau {
            running += self.diff[tau];
            self.cmndf[tau] = if running > 1.0e-12 {
                self.diff[tau] * tau as f32 / running
            } else {
                1.0
            };
        }

        // First local minimum under threshold, else global minimum.
        let mut tau_est = None;
        for tau in min_tau..max_tau {
            if self.cmndf[tau] < YIN_THRESHOLD {
                let mut t = tau;
                while t + 1 < max_tau && self.cmndf[t + 1] < self.cmndf[t] {
                    t += 1;
                }
                tau_est = Some(t);
                break;
            }
        }
        let tau = tau_est.unwrap_or_else(|| {
            let mut best = min_tau;
            for t in min_tau..=max_tau {
                if self.cmndf[t] < self.cmndf[best] {
                    best = t;
                }
            }
            best
        });

        let confidence = (1.0 - self.cmndf[tau]).clamp(0.0, 1.0);
        if confidence < VOICED_THRESHOLD {
            return Some(PitchDetection {
                confidence,
                ..PitchDetection::default()
            });
        }

        // Parabolic refinement around the selected minimum.
        let mut refined = tau as f32;
        if tau > min_tau && tau < max_tau {
            let prev = self.cmndf[tau - 1];
            let curr = self.cmndf[tau];
            let next = self.cmndf[tau + 1];
            let denom = prev - 2.0 * curr + next;
            if denom.abs() > 1.0e-9 {
                let shift = (0.5 * (prev - next) / denom).clamp(-1.0, 1.0);
                refined += shift;
            }
        }
        let frequency_hz = self.rate / refined.max(1.0);
        if !frequency_hz.is_finite() || frequency_hz < self.min_hz * 0.9 || frequency_hz > self.max_hz * 1.1 {
            return Some(PitchDetection {
                confidence,
                ..PitchDetection::default()
            });
        }
        let midi_note = 69.0 + 12.0 * (frequency_hz / 440.0).log2();
        Some(PitchDetection {
            frequency_hz,
            confidence,
            midi_note,
            voiced: true,
        })
    }
}

#[inline]
fn finite(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_sine(detector: &mut PitchDetector, freq: f32, rate: f32, frames: usize) -> Vec<PitchDetection> {
        let mut out = Vec::new();
        for i in 0..frames {
            let t = i as f32 / rate;
            let s = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.5;
            let d = detector.process_frame(s, s);
            if i % HOP == 0 {
                out.push(d);
            }
        }
        out
    }

    #[test]
    fn detects_common_vocal_pitches_at_48k() {
        for &freq in &[110.0_f32, 220.0, 330.0, 440.0] {
            let mut det = PitchDetector::new(48_000.0);
            let results = feed_sine(&mut det, freq, 48_000.0, 24_000);
            let voiced: Vec<_> = results.into_iter().filter(|d| d.voiced).collect();
            assert!(!voiced.is_empty(), "no voiced detection for {freq} Hz");
            let avg = voiced.iter().map(|d| d.frequency_hz).sum::<f32>() / voiced.len() as f32;
            assert!(
                (avg - freq).abs() < 1.5,
                "expected {freq} Hz, got {avg} Hz (confidence {:.2})",
                voiced.last().unwrap().confidence
            );
            assert!(voiced.last().unwrap().confidence > 0.8);
        }
    }

    #[test]
    fn decimates_96k_and_192k_rates() {
        for &rate in &[96_000.0_f32, 192_000.0] {
            let mut det = PitchDetector::new(rate);
            assert!(det.analysis_rate() <= 48_500.0);
            let results = feed_sine(&mut det, 220.0, rate, (rate * 0.5) as usize);
            let last = results.iter().rev().find(|d| d.voiced).copied().unwrap_or_default();
            assert!(last.voiced, "not voiced at {rate}");
            assert!((last.frequency_hz - 220.0).abs() < 1.5, "{rate}: {}", last.frequency_hz);
        }
    }

    #[test]
    fn silence_and_noise_are_unvoiced() {
        let mut det = PitchDetector::new(48_000.0);
        for _ in 0..24_000 {
            let d = det.process_frame(0.0, 0.0);
            assert!(!d.voiced);
        }
        let mut det = PitchDetector::new(48_000.0);
        let mut state = 0x1234_5678_u32;
        let mut detections = Vec::new();
        for i in 0..24_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = ((state >> 8) as f32 / 8_388_608.0) - 1.0;
            let d = det.process_frame(noise * 0.25, noise * 0.25);
            if i % HOP == 0 && i > 4_000 {
                detections.push(d);
            }
        }
        assert!(detections.iter().any(|d| !d.voiced));
    }

    #[test]
    fn tracks_a_pitch_step() {
        let mut det = PitchDetector::new(48_000.0);
        let first = feed_sine(&mut det, 220.0, 48_000.0, 12_000);
        assert!(first.last().unwrap().voiced);
        assert!((first.last().unwrap().frequency_hz - 220.0).abs() < 1.5);
        let second = feed_sine(&mut det, 330.0, 48_000.0, 12_000);
        let last = second.last().unwrap();
        assert!(last.voiced);
        assert!((last.frequency_hz - 330.0).abs() < 1.5, "got {}", last.frequency_hz);
    }

    #[test]
    fn range_filters_out_of_range_pitch() {
        let mut det = PitchDetector::new(48_000.0);
        det.set_range(180.0, 600.0);
        let low = feed_sine(&mut det, 100.0, 48_000.0, 24_000);
        assert!(low.iter().all(|d| !d.voiced));
    }
}
