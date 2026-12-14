use std::path::Path;

use crate::{Frame, Result};

pub(crate) struct Beat {
    pub(crate) samples: Vec<Frame>,
    pub(crate) sample_rate: u32,
}

impl Beat {
    pub(crate) fn read(path: &Path) -> Result<Self> {
        let mut reader = hound::WavReader::open(path)?;
        let spec = reader.spec();
        let channels = usize::from(spec.channels);
        if channels == 0 || channels > 2 || spec.sample_rate == 0 {
            return Err("WAV must have one or two channels and a positive sample rate".into());
        }
        let samples = match spec.sample_format {
            hound::SampleFormat::Float => {
                reader.samples::<f32>().collect::<hound::Result<Vec<_>>>()?
            }
            hound::SampleFormat::Int => {
                let scale = 2_f32.powi(i32::from(spec.bits_per_sample) - 1);
                reader
                    .samples::<i32>()
                    .map(|sample| sample.map(|value| value as f32 / scale))
                    .collect::<hound::Result<Vec<_>>>()?
            }
        };
        if samples.len() % channels != 0 || samples.iter().any(|sample| !sample.is_finite()) {
            return Err("WAV contains invalid samples".into());
        }
        Ok(Self {
            samples: samples
                .chunks_exact(channels)
                .map(|frame| (frame[0], frame[channels - 1]))
                .collect(),
            sample_rate: spec.sample_rate,
        })
    }

    pub(crate) fn at_rate(&self, samples: &[Frame], rate: u32) -> Vec<Frame> {
        if rate == self.sample_rate {
            return samples.to_vec();
        }
        let ratio = f64::from(self.sample_rate) / f64::from(rate);
        let len = (samples.len() as f64 / ratio).ceil() as usize;
        (0..len)
            .map(|index| {
                let position = index as f64 * ratio;
                if ratio > 1.0 {
                    return Self::downsample(samples, position, ratio);
                }
                let left = position as usize;
                let fraction = position.fract() as f32;
                let a = samples[left];
                let b = samples[(left + 1).min(samples.len() - 1)];
                (a.0 + (b.0 - a.0) * fraction, a.1 + (b.1 - a.1) * fraction)
            })
            .collect()
    }
    // Windowed sinc low-pass at the destination Nyquist frequency.
    fn downsample(samples: &[Frame], position: f64, ratio: f64) -> Frame {
        let radius = 16.0 * ratio;
        let first = (position - radius).ceil().max(0.0) as usize;
        let last = (position + radius).floor() as usize;
        let mut sum = (0.0, 0.0);
        let mut weight_sum = 0.0;
        for (offset, &(left, right)) in samples[first..=last.min(samples.len() - 1)]
            .iter()
            .enumerate()
        {
            let distance = (first + offset) as f64 - position;
            let phase = std::f64::consts::PI * distance / ratio;
            let sinc = if phase == 0.0 {
                1.0
            } else {
                phase.sin() / phase
            };
            let window = 0.5 + 0.5 * (std::f64::consts::PI * distance / radius).cos();
            let weight = sinc * window;
            sum.0 += f64::from(left) * weight;
            sum.1 += f64::from(right) * weight;
            weight_sum += weight;
        }
        ((sum.0 / weight_sum) as f32, (sum.1 / weight_sum) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsampling_preserves_dc_and_rejects_above_nyquist() {
        let beat = Beat {
            samples: (0..512)
                .map(|index| (0.25, if index % 2 == 0 { 1.0 } else { -1.0 }))
                .collect(),
            sample_rate: 48_000,
        };
        let resampled = beat.at_rate(&beat.samples, 24_000);
        assert_eq!(resampled.len(), 256);
        assert!(resampled
            .iter()
            .all(|&(left, _)| (left - 0.25).abs() < 1e-6));
        assert!(resampled[16..240]
            .iter()
            .all(|&(_, right)| right.abs() < 1e-3));
    }
}
