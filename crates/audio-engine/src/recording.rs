//! Streaming capture writer: the audio callback pushes frames into a lock-free
//! ring buffer, and a dedicated thread writes them to a temporary float WAV file.
//! No allocations, locks or I/O on the audio thread and no fixed take length.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use rtrb::{Producer, RingBuffer};

use crate::{Frame, Result};

static NEXT_CAPTURE_ID: AtomicU64 = AtomicU64::new(0);

pub(crate) struct RecordingSummary {
    pub(crate) path: PathBuf,
    pub(crate) sample_rate: u32,
    pub(crate) frames: usize,
    pub(crate) error: Option<String>,
}

pub(crate) struct RecordingSink {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<RecordingSummary>>,
    path: PathBuf,
    sample_rate: u32,
}

impl RecordingSink {
    pub(crate) fn start(sample_rate: u32) -> Result<(Self, Producer<Frame>)> {
        let id = NEXT_CAPTURE_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "0xide-recording-{}-{}.wav",
            std::process::id(),
            id
        ));
        Self::start_at(sample_rate, path)
    }

    pub(crate) fn start_at(
        sample_rate: u32,
        path: PathBuf,
    ) -> Result<(Self, Producer<Frame>)> {
        // ~2 seconds of headroom (power of two for rtrb), capped for very high rates.
        let capacity = (sample_rate as usize * 2).next_power_of_two().max(4096);
        let (producer, mut consumer) = RingBuffer::<Frame>::new(capacity);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let thread_path = path.clone();
        let handle = thread::Builder::new()
            .name("oxide-recording-writer".into())
            .spawn(move || -> RecordingSummary {
                let mut written = 0usize;
                let mut error: Option<String> = None;
                let spec = hound::WavSpec {
                    channels: 2,
                    sample_rate,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float,
                };
                let mut writer = match hound::WavWriter::create(&thread_path, spec) {
                    Ok(writer) => Some(writer),
                    Err(err) => {
                        error = Some(format!("could not create recording file: {err}"));
                        None
                    }
                };
                while let Some(active_writer) = writer.as_mut() {
                    let mut progressed = false;
                    while let Ok(frame) = consumer.pop() {
                        if let Err(err) = active_writer
                            .write_sample(frame.0)
                            .and_then(|_| active_writer.write_sample(frame.1))
                        {
                            error = Some(format!("could not write recording: {err}"));
                            break;
                        }
                        written += 1;
                        progressed = true;
                    }
                    if error.is_some() {
                        break;
                    }
                    if stop_thread.load(Ordering::Acquire) && consumer.is_empty() {
                        break;
                    }
                    if !progressed {
                        thread::park_timeout(Duration::from_micros(200));
                    }
                }
                if let Some(active_writer) = writer {
                    if error.is_none() {
                        if let Err(err) = active_writer.finalize() {
                            error = Some(format!("could not finalize recording: {err}"));
                        }
                    }
                }
                RecordingSummary {
                    path: thread_path,
                    sample_rate,
                    frames: written,
                    error,
                }
            })?;
        Ok((
            Self {
                stop,
                handle: Some(handle),
                path,
                sample_rate,
            },
            producer,
        ))
    }

    pub(crate) fn finish(&mut self) -> RecordingSummary {
        self.stop.store(true, Ordering::Release);
        self.handle
            .take()
            .and_then(|handle| handle.join().ok())
            .unwrap_or_else(|| RecordingSummary {
                path: self.path.clone(),
                sample_rate: self.sample_rate,
                frames: 0,
                error: Some("recording writer thread panicked".into()),
            })
    }
}

impl Drop for RecordingSink {
    fn drop(&mut self) {
        if self.handle.is_some() {
            let summary = self.finish();
            let _ = std::fs::remove_file(summary.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Beat;

    #[test]
    fn ten_minute_synthetic_signal_loses_no_samples() -> Result<()> {
        let rate = 8_000u32;
        let frames = rate as usize * 600;
        let (mut sink, mut producer) = RecordingSink::start(rate)?;
        let mut expected_hash = 0xcbf29ce484222325u64;
        for index in 0..frames {
            let v = (index % 997) as f32 / 997.0 - 0.5;
            let frame = (v, -v);
            expected_hash = hash_frame(expected_hash, frame);
            let mut pending = frame;
            loop {
                match producer.push(pending) {
                    Ok(()) => break,
                    Err(rtrb::PushError::Full(rejected)) => {
                        pending = rejected;
                        thread::yield_now();
                    }
                }
            }
        }
        drop(producer);
        let summary = sink.finish();
        assert!(summary.error.is_none(), "writer error: {:?}", summary.error);
        assert_eq!(summary.frames, frames);
        let beat = Beat::read(&summary.path)?;
        assert_eq!(beat.sample_rate, rate);
        assert_eq!(beat.samples.len(), frames);
        let mut actual_hash = 0xcbf29ce484222325u64;
        for &sample in &beat.samples {
            actual_hash = hash_frame(actual_hash, sample);
        }
        assert_eq!(actual_hash, expected_hash);
        let _ = std::fs::remove_file(&summary.path);
        Ok(())
    }

    fn hash_frame(mut hash: u64, (left, right): Frame) -> u64 {
        for bits in [left.to_bits(), right.to_bits()] {
            for byte in bits.to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        hash
    }

    #[test]
    fn writer_failure_is_reported() -> Result<()> {
        let bad_path = PathBuf::from("/nonexistent-0xide-dir/recording.wav");
        let (mut sink, _producer) = RecordingSink::start_at(8_000, bad_path)?;
        let summary = sink.finish();
        assert!(summary.error.is_some());
        assert_eq!(summary.frames, 0);
        Ok(())
    }
}
