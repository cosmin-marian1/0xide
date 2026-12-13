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

    pub(crate) fn at_rate(&self, rate: u32) -> Vec<Frame> {
        if rate == self.sample_rate {
            return self.samples.clone();
        }
        let ratio = f64::from(self.sample_rate) / f64::from(rate);
        let len = (self.samples.len() as f64 / ratio).ceil() as usize;
        (0..len)
            .map(|index| {
                let position = index as f64 * ratio;
                let left = position as usize;
                let fraction = position.fract() as f32;
                let a = self.samples[left];
                let b = self.samples[(left + 1).min(self.samples.len() - 1)];
                (a.0 + (b.0 - a.0) * fraction, a.1 + (b.1 - a.1) * fraction)
            })
            .collect()
    }
}
