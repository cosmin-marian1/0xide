use std::{fs::File, io::ErrorKind, path::Path};

use symphonia::core::{
    audio::SampleBuffer, codecs::DecoderOptions, errors::Error, formats::FormatOptions,
    io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
};

use crate::{Frame, Result};

pub(crate) struct Beat {
    pub(crate) samples: Vec<Frame>,
    pub(crate) sample_rate: u32,
}

impl Beat {
    pub(crate) fn read(path: &Path) -> Result<Self> {
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
        {
            return Self::read_mp3(path);
        }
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

    fn read_mp3(path: &Path) -> Result<Self> {
        let source = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
        let mut format = symphonia::default::get_probe()
            .format(
                Hint::new().with_extension("mp3"),
                source,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )?
            .format;
        let track = format.default_track().ok_or("MP3 has no audio track")?;
        let track_id = track.id;
        let sample_rate = track
            .codec_params
            .sample_rate
            .ok_or("MP3 has no sample rate")?;
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())?;
        let mut samples = Vec::new();
        loop {
            let packet = match format.next_packet() {
                Ok(packet) => packet,
                Err(Error::IoError(error)) if error.kind() == ErrorKind::UnexpectedEof => break,
                Err(error) => return Err(error.into()),
            };
            if packet.track_id() != track_id {
                continue;
            }

            let decoded = decoder.decode(&packet)?;
            let spec = *decoded.spec();
            let channels = spec.channels.count();
            if !(1..=2).contains(&channels) || spec.rate != sample_rate || sample_rate == 0 {
                return Err(
                    "MP3 must have one or two channels and a fixed positive sample rate".into(),
                );
            }
            let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            buffer.copy_interleaved_ref(decoded);
            samples.extend(
                buffer
                    .samples()
                    .chunks_exact(channels)
                    .map(|frame| (frame[0], frame[channels - 1])),
            );
        }

        if samples.is_empty()
            || samples
                .iter()
                .any(|&(l, r)| !l.is_finite() || !r.is_finite())
        {
            return Err("MP3 contains no usable audio samples".into());
        }
        Ok(Self {
            samples,
            sample_rate,
        })
    }

    pub(crate) fn at_rate(&self, samples: &[Frame], rate: u32) -> Vec<Frame> {
        if rate == self.sample_rate {
            return samples.to_vec();
        }
        let ratio = f64::from(self.sample_rate) / f64::from(rate);
        let len = (samples.len() as f64 / ratio).ceil() as usize;
        if ratio > 1.0 {
            return self.downsample_at_rate(samples, rate, ratio, len);
        }
        (0..len)
            .map(|index| {
                let position = index as f64 * ratio;
                let left = position as usize;
                let fraction = position.fract() as f32;
                let a = samples[left];
                let b = samples[(left + 1).min(samples.len() - 1)];
                (a.0 + (b.0 - a.0) * fraction, a.1 + (b.1 - a.1) * fraction)
            })
            .collect()
    }

    fn downsample_at_rate(
        &self,
        samples: &[Frame],
        rate: u32,
        ratio: f64,
        len: usize,
    ) -> Vec<Frame> {
        let (mut divisor, mut remainder) = (self.sample_rate, rate);
        while remainder != 0 {
            (divisor, remainder) = (remainder, divisor % remainder);
        }
        let period = (rate / divisor) as usize;
        let radius = 16.0 * ratio;
        // Bound the weight table for uncommon rates. Standard pairs repeat in at most 640 phases.
        if period > 1024 || radius > 256.0 || period > len {
            return (0..len)
                .map(|index| Self::downsample(samples, index as f64 * ratio, ratio))
                .collect();
        }

        let source_rate = u64::from(self.sample_rate);
        let target_rate = u64::from(rate);
        let kernels: Vec<_> = (0..period)
            .map(|phase| {
                let fraction =
                    ((phase as u64 * source_rate) % target_rate) as f64 / f64::from(rate);
                let first = (fraction - radius).ceil() as isize;
                let last = (fraction + radius).floor() as isize;
                let weights: Vec<_> = (first..=last)
                    .map(|offset| Self::sinc_weight(offset as f64 - fraction, ratio, radius))
                    .collect();
                (first, weights)
            })
            .collect();

        (0..len)
            .zip(kernels.iter().cycle())
            .map(|(index, (first, weights))| {
                let center = (index as u64 * source_rate / target_rate) as isize;
                let start = center + first;
                let end = start + weights.len() as isize;
                let lo = start.max(0);
                let hi = end.min(samples.len() as isize);
                let input = &samples[lo as usize..hi as usize];
                let weights = &weights[(lo - start) as usize..(hi - start) as usize];
                Self::filter_samples(input, weights.iter().copied())
            })
            .collect()
    }

    // Windowed sinc low-pass at the destination Nyquist frequency.
    fn sinc_weight(distance: f64, ratio: f64, radius: f64) -> f64 {
        let phase = std::f64::consts::PI * distance / ratio;
        let sinc = if phase == 0.0 {
            1.0
        } else {
            phase.sin() / phase
        };
        let window = 0.5 + 0.5 * (std::f64::consts::PI * distance / radius).cos();
        sinc * window
    }

    fn downsample(samples: &[Frame], position: f64, ratio: f64) -> Frame {
        let radius = 16.0 * ratio;
        let first = (position - radius).ceil().max(0.0) as usize;
        let last = ((position + radius).floor() as usize).min(samples.len() - 1);
        let weights =
            (first..=last).map(|index| Self::sinc_weight(index as f64 - position, ratio, radius));
        Self::filter_samples(&samples[first..=last], weights)
    }

    fn filter_samples(samples: &[Frame], weights: impl Iterator<Item = f64>) -> Frame {
        let mut sum = (0.0, 0.0);
        let mut weight_sum = 0.0;
        for (&(left, right), weight) in samples.iter().zip(weights) {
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
    fn cached_phases_match_direct_filtering_at_fractional_rates() {
        let beat = Beat {
            samples: (0..2048)
                .map(|index| ((index as f32 * 0.013).sin(), (index as f32 * 0.065).cos()))
                .collect(),
            sample_rate: 96_000,
        };
        let rate = 44_100;
        let ratio = f64::from(beat.sample_rate) / f64::from(rate);
        for (index, (left, right)) in beat.at_rate(&beat.samples, rate).into_iter().enumerate() {
            let expected = Beat::downsample(&beat.samples, index as f64 * ratio, ratio);
            assert!((left - expected.0).abs() < 1e-6);
            assert!((right - expected.1).abs() < 1e-6);
        }
    }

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
