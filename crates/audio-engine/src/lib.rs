mod graph;
mod wav;

use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use dsp::{is_valid_order, Device, VocalChain, DEFAULT_ORDER};
use graph::{mix_frame, Capture, Control, Graph};
use rtrb::{Consumer, Producer, RingBuffer};
use shared::{EngineCommand, MeterSnapshot, VocalChainParams};
use wav::Beat;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Frame = (f32, f32);

const OFFLINE_RATE: u32 = 48_000;
const MAX_RECORD_SECONDS: usize = 120;

pub struct Engine {
    beat: Option<Beat>,
    voice: Vec<f32>,
    recording_truncated: bool,
    params: VocalChainParams,
    chain_order: [Device; 5],
    beat_gain: f32,
    vocal_gain: f32,
    active: Option<Active>,
}

struct Active {
    _output: cpal::Stream,
    input: Option<cpal::Stream>,
    microphone: Option<Producer<f32>>,
    control: Producer<Control>,
    recorded: Consumer<Capture>,
    meters: triple_buffer::Output<MeterSnapshot>,
    failed: Arc<AtomicBool>,
    sample_rate: u32,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            beat: None,
            voice: Vec::new(),
            recording_truncated: false,
            params: VocalChainParams::default(),
            chain_order: DEFAULT_ORDER,
            beat_gain: 1.0,
            vocal_gain: 1.0,
            active: None,
        }
    }

    pub fn start(&mut self) -> Result<()> {
        if self.active.is_none() {
            self.active = Some(self.open_output(self.beat.as_ref())?);
        }
        Ok(())
    }

    pub fn send_command(&mut self, command: EngineCommand) -> Result<()> {
        match command {
            EngineCommand::AddTrack { .. }
            | EngineCommand::RemoveTrack(_)
            | EngineCommand::SetTrackGainDb(..)
            | EngineCommand::SetTrackMute(..)
            | EngineCommand::SetTrackSolo(..)
            | EngineCommand::SetTrackParams(..)
            | EngineCommand::LoadClip(..)
            | EngineCommand::SetTrackEnabled(..) => {
                Err("Dynamic tracks are not implemented yet".into())
            }
            EngineCommand::Play => {
                self.start()?;
                self.active_mut()?.send(Control::Play)
            }
            EngineCommand::Stop => self.stop_capture(Control::Stop),
            EngineCommand::StartRecord => {
                self.start()?;
                let active = self.active_mut()?;
                if active.control.is_full() {
                    return Err("Audio command queue is full".into());
                }
                active.start_input()?;
                active.send(Control::StartRecord)
            }
            EngineCommand::StopRecord => self.stop_capture(Control::StopRecord),
            EngineCommand::LoadBeat(path) => self.load_beat(&path),
            EngineCommand::ExportWav(path) => self.export_wav(&path),
            EngineCommand::UpdateVocalParams(params) => {
                let params = params.clamped();
                self.update(Control::Params(params))?;
                self.params = params;
                Ok(())
            }
            EngineCommand::SetBeatGainDb(db) => {
                let gain = gain_from_db(db)?;
                self.update(Control::BeatGain(gain))?;
                self.beat_gain = gain;
                Ok(())
            }
            EngineCommand::SetVocalGainDb(db) => {
                let gain = gain_from_db(db)?;
                self.update(Control::VocalGain(gain))?;
                self.vocal_gain = gain;
                Ok(())
            }
        }
    }

    /// Update the effect order for both playback and offline export.
    pub fn set_chain_order(&mut self, order: [Device; 5]) -> Result<()> {
        if !is_valid_order(&order) {
            return Err("Invalid vocal effect order".into());
        }
        self.update(Control::ChainOrder(order))?;
        self.chain_order = order;
        Ok(())
    }

    pub fn meter_snapshot(&mut self) -> MeterSnapshot {
        self.drain_recording();
        self.active
            .as_mut()
            .map_or_else(empty_snapshot, |active| *active.meters.read())
    }

    /// Whether the current take stopped after reaching capture capacity.
    pub fn recording_truncated(&mut self) -> bool {
        self.drain_recording();
        self.recording_truncated
    }

    pub fn analysis_input(&mut self) -> Result<(u32, Vec<f32>)> {
        self.drain_recording();
        if self.voice.is_empty() {
            return Err("Record a vocal take before analyzing".into());
        }
        let sample_rate = self
            .active
            .as_ref()
            .map_or(OFFLINE_RATE, |active| active.sample_rate);
        Ok((sample_rate, self.voice.clone()))
    }

    pub fn load_beat(&mut self, path: &Path) -> Result<()> {
        let beat = Beat::read(path)?;
        if self.active.is_some() {
            self.stop_capture(Control::Stop)?;
            self.drain_recording();
            self.active = Some(self.open_output(Some(&beat))?);
        }
        self.beat = Some(beat);
        Ok(())
    }

    pub fn export_wav(&mut self, path: &Path) -> Result<()> {
        self.drain_recording();
        let sample_rate = self.active.as_ref().map_or_else(
            || {
                self.beat
                    .as_ref()
                    .map_or(OFFLINE_RATE, |beat| beat.sample_rate)
            },
            |active| active.sample_rate,
        );
        let beat = self
            .beat
            .as_ref()
            .map_or_else(Vec::new, |beat| beat.at_rate(sample_rate));
        let len = beat.len().max(self.voice.len());
        if len == 0 {
            return Err("There is no audio to export".into());
        }

        let mut writer = hound::WavWriter::create(
            path,
            hound::WavSpec {
                channels: 2,
                sample_rate,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        let mut chain = VocalChain::new(sample_rate as f32);
        chain.set_params(&self.params);
        chain.set_order(&self.chain_order);
        for index in 0..len {
            let frame = beat.get(index).copied().unwrap_or_default();
            let voice = self.voice.get(index).copied().unwrap_or_default();
            let (_, _, mix) = mix_frame(&mut chain, frame, voice, self.beat_gain, self.vocal_gain);
            for sample in [mix.0, mix.1] {
                writer.write_sample((sample * 8_388_607.0).round() as i32)?;
            }
        }
        writer.finalize()?;
        Ok(())
    }

    fn drain_recording(&mut self) {
        if let Some(active) = &mut self.active {
            while let Ok(sample) = active.recorded.pop() {
                match sample {
                    Capture::Sample(sample) => self.voice.push(sample),
                    Capture::Start => {
                        self.voice.clear();
                        self.recording_truncated = false;
                    }
                    Capture::Truncated => self.recording_truncated = true,
                }
            }
        }
    }

    fn active_mut(&mut self) -> Result<&mut Active> {
        let active = self.active.as_mut().ok_or("Audio engine is not active")?;
        if active.failed.load(Ordering::Relaxed) {
            return Err("An audio device stream failed".into());
        }
        Ok(active)
    }

    fn update(&mut self, control: Control) -> Result<()> {
        if self.active.is_some() {
            self.active_mut()?.send(control)?;
        }
        Ok(())
    }

    fn stop_capture(&mut self, control: Control) -> Result<()> {
        if self.active.is_some() {
            let active = self.active_mut()?;
            active.send(control)?;
            if let Some(input) = &active.input {
                input.pause()?;
            }
            self.drain_recording();
        }
        Ok(())
    }

    fn open_output(&self, beat: Option<&Beat>) -> Result<Active> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No default audio output device")?;
        let supported = device.default_output_config()?;
        let format = supported.sample_format();
        let config = supported.config();
        let sample_rate = config.sample_rate.0;
        if !self.voice.is_empty()
            && self
                .active
                .as_ref()
                .is_some_and(|active| active.sample_rate != sample_rate)
        {
            return Err("Output sample rate changed while a voice take was loaded".into());
        }
        let capacity = sample_rate as usize * MAX_RECORD_SECONDS;
        let (control, commands) = RingBuffer::new(64);
        let (microphone, input) = RingBuffer::new((sample_rate as usize / 4).max(1));
        let (recorded, take) = RingBuffer::new(capacity + 64);
        let (meters, snapshot) = triple_buffer::triple_buffer(&empty_snapshot());
        let mut voice = vec![0.0; capacity];
        voice[..self.voice.len()].copy_from_slice(&self.voice);
        let mut dsp = VocalChain::new(sample_rate as f32);
        dsp.set_params(&self.params);
        dsp.set_order(&self.chain_order);
        let graph = Graph {
            beat: beat.map_or_else(Vec::new, |beat| beat.at_rate(sample_rate)),
            voice,
            dsp,
            control: commands,
            input,
            recorded,
            meters,
            previous_peaks: empty_snapshot(),
            sample_rate,
            beat_gain: self.beat_gain,
            vocal_gain: self.vocal_gain,
            cursor: 0,
            voice_len: self.voice.len(),
            playing: false,
            recording: false,
        };
        let failed = Arc::new(AtomicBool::new(false));
        let stream = match format {
            SampleFormat::F32 => output_stream::<f32>(&device, &config, graph, failed.clone()),
            SampleFormat::I16 => output_stream::<i16>(&device, &config, graph, failed.clone()),
            SampleFormat::U16 => output_stream::<u16>(&device, &config, graph, failed.clone()),
            _ => return Err(format!("Unsupported audio output format: {format}").into()),
        }?;
        stream.play()?;
        Ok(Active {
            _output: stream,
            input: None,
            microphone: Some(microphone),
            control,
            recorded: take,
            meters: snapshot,
            failed,
            sample_rate,
        })
    }
}

impl Active {
    fn send(&mut self, command: Control) -> Result<()> {
        self.control
            .push(command)
            .map_err(|_| "Audio command queue is full".into())
    }

    fn start_input(&mut self) -> Result<()> {
        if let Some(stream) = &self.input {
            return stream.play().map_err(Into::into);
        }
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("No default audio input device")?;
        let supported = device
            .supported_input_configs()?
            .filter(|range| {
                matches!(
                    range.sample_format(),
                    SampleFormat::F32 | SampleFormat::I16 | SampleFormat::U16
                )
            })
            .filter_map(|range| range.try_with_sample_rate(cpal::SampleRate(self.sample_rate)))
            .min_by_key(|config| config.channels())
            .ok_or("Input device does not support the output sample rate")?;
        let format = supported.sample_format();
        let config = supported.config();
        let microphone = self
            .microphone
            .take()
            .ok_or("Microphone stream could not be initialized")?;
        let failed = self.failed.clone();
        let stream = match format {
            SampleFormat::F32 => input_stream::<f32>(&device, &config, microphone, failed),
            SampleFormat::I16 => input_stream::<i16>(&device, &config, microphone, failed),
            SampleFormat::U16 => input_stream::<u16>(&device, &config, microphone, failed),
            _ => unreachable!("input formats are filtered above"),
        }?;
        self.input = Some(stream);
        self.input.as_ref().unwrap().play()?;
        Ok(())
    }
}

fn output_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut graph: Graph,
    failed: Arc<AtomicBool>,
) -> std::result::Result<cpal::Stream, cpal::BuildStreamError> {
    let channels = usize::from(config.channels);
    device.build_output_stream(
        config,
        move |output: &mut [T], _| graph.render(output, channels),
        move |_| failed.store(true, Ordering::Relaxed),
        None,
    )
}

fn input_stream<T: SizedSample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut samples: Producer<f32>,
    failed: Arc<AtomicBool>,
) -> std::result::Result<cpal::Stream, cpal::BuildStreamError>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    device.build_input_stream(
        config,
        move |input: &[T], _| {
            for frame in input.chunks_exact(channels) {
                let sample = frame
                    .iter()
                    .map(|value| f32::from_sample(*value))
                    .sum::<f32>()
                    / channels as f32;
                let _ = samples.push(if sample.is_finite() {
                    sample.clamp(-1.0, 1.0)
                } else {
                    0.0
                });
            }
        },
        move |_| failed.store(true, Ordering::Relaxed),
        None,
    )
}

fn gain_from_db(db: f32) -> Result<f32> {
    if !db.is_finite() {
        return Err("Gain must be finite".into());
    }
    if db <= -90.0 {
        return Ok(0.0);
    }
    Ok(10.0_f32.powf(db.min(24.0) / 20.0))
}

fn empty_snapshot() -> MeterSnapshot {
    MeterSnapshot::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_wav_round_trip_preserves_frames_and_applies_gain() -> Result<()> {
        let directory = std::env::temp_dir().join(format!("0xide-audio-{}", std::process::id()));
        std::fs::create_dir(&directory)?;
        let result = (|| {
            let input = directory.join("input.wav");
            let output = directory.join("output.wav");
            let mut writer = hound::WavWriter::create(
                &input,
                hound::WavSpec {
                    channels: 1,
                    sample_rate: 44_100,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )?;
            for sample in [0_i16, 16_384, -16_384, 0] {
                writer.write_sample(sample)?;
            }
            writer.finalize()?;

            let mut engine = Engine::new();
            engine.send_command(EngineCommand::LoadBeat(input))?;
            engine.send_command(EngineCommand::SetBeatGainDb(-6.0206))?;
            engine.send_command(EngineCommand::ExportWav(output.clone()))?;
            let result = Beat::read(&output)?;
            assert_eq!(result.sample_rate, 44_100);
            assert_eq!(result.samples.len(), 4);
            for (frame, expected) in result.samples.iter().zip([0.0, 0.25, -0.25, 0.0]) {
                assert!((frame.0 - expected).abs() < 1e-6);
                assert_eq!(frame.0, frame.1);
            }
            Ok(())
        })();
        std::fs::remove_dir_all(&directory)?;
        result
    }
}
