mod graph;
mod wav;

use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
pub use dsp::SPECTRUM_BINS;
use dsp::{is_valid_order, Device, SpectrumAnalyzer, DEFAULT_ORDER, SPECTRUM_FFT_SIZE};
use graph::{Capture, Control, Graph, LiveWaveform, Mixer, RenderTrack, Settings, SpectrumTap};
use rtrb::{Consumer, Producer, RingBuffer};
use shared::{
    AuxBus, EngineCommand, MeterSnapshot, TrackId, TrackKind, TrackMeter, VocalChainParams,
    WaveformPeaks, MAX_TRACKS,
};
use wav::Beat;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Frame = (f32, f32);

const OFFLINE_RATE: u32 = 48_000;
const MAX_RECORD_SECONDS: usize = 120;

pub struct Engine {
    tracks: [Option<Track>; MAX_TRACKS],
    recording_truncated: bool,
    capture_pending: Option<usize>,
    input_monitoring: bool,
    active: Option<Active>,
    initial_seek: f32,
}

struct Track {
    id: TrackId,
    name: String,
    kind: TrackKind,
    clip: Option<Beat>,
    trim: Option<std::ops::Range<usize>>,
    settings: Settings,
}

impl Track {
    fn new(id: TrackId, name: String, kind: TrackKind) -> Self {
        Self {
            id,
            name,
            kind,
            clip: None,
            trim: None,
            settings: Settings {
                params: match kind {
                    TrackKind::Audio => Settings::default().params,
                    TrackKind::Vocal => dsp::vocal(),
                },
                ..Settings::default()
            },
        }
    }

    fn clip_range(&self, clip: &Beat) -> std::ops::Range<usize> {
        self.trim.clone().unwrap_or(0..clip.samples.len())
    }

    fn renderer(
        &self,
        clip: Option<&Beat>,
        trim: Option<std::ops::Range<usize>>,
        rate: u32,
    ) -> Box<RenderTrack> {
        let frames = clip.map_or_else(Vec::new, |clip| {
            let range = trim.unwrap_or(0..clip.samples.len());
            clip.at_rate(&clip.samples[range], rate)
        });
        Box::new(RenderTrack::new(self.id, frames, self.settings, rate))
    }
}

struct Active {
    _output: cpal::Stream,
    input: Option<cpal::Stream>,
    microphone: Option<Producer<f32>>,
    control: Producer<Control>,
    retired: Consumer<Box<RenderTrack>>,
    recorded: Consumer<Capture>,
    meters: triple_buffer::Output<MeterSnapshot>,
    waveform: triple_buffer::Output<Option<WaveformPeaks>>,
    spectrum: triple_buffer::Output<Option<[f32; SPECTRUM_FFT_SIZE]>>,
    spectrum_analyzer: SpectrumAnalyzer,
    spectrum_bins: [f32; SPECTRUM_BINS],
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
        let mut tracks = std::array::from_fn(|_| None);
        tracks[0] = Some(Track::new(TrackId(0), "Beat".into(), TrackKind::Audio));
        let mut vocal = Track::new(TrackId(1), "Vocal".into(), TrackKind::Vocal);
        vocal.settings.params = VocalChainParams::default();
        tracks[1] = Some(vocal);
        Self {
            tracks,
            recording_truncated: false,
            capture_pending: None,
            input_monitoring: false,
            active: None,
            initial_seek: 0.0,
        }
    }

    pub fn start(&mut self) -> Result<()> {
        if self.active.is_none() {
            self.active = Some(self.open_output()?);
        }
        Ok(())
    }

    pub fn send_command(&mut self, command: EngineCommand) -> Result<()> {
        match command {
            EngineCommand::AddTrack { id, name, kind } => self.add_track(id, name, kind),
            EngineCommand::SetTrackKind(id, kind) => {
                self.drain_recording();
                let slot = self.slot(id)?;
                if self.capture_pending == Some(slot) {
                    return Err("Stop recording before changing the track type".into());
                }
                if self.tracks[slot].as_ref().unwrap().kind != kind {
                    self.change_settings(id, |settings| {
                        settings.params.bypass = kind == TrackKind::Audio;
                    })?;
                }
                self.tracks[slot].as_mut().unwrap().kind = kind;
                Ok(())
            }
            EngineCommand::SetInputMonitoring(enabled) => {
                self.update(Control::InputMonitoring(enabled))?;
                self.input_monitoring = enabled;
                Ok(())
            }
            EngineCommand::RemoveTrack(id) => self.remove_track(id),
            EngineCommand::LoadClip(id, path) => self.load_clip(id, &path),
            EngineCommand::ClearClip(id) => {
                let slot = self.editable_clip_slot(id)?;
                self.replace_clip(slot, None, None)
            }
            EngineCommand::SetClipTrim(id, start, end) => self.edit_clip(id, start, end, false),
            EngineCommand::DeleteClipRange(id, start, end) => self.edit_clip(id, start, end, true),
            EngineCommand::Seek(seconds) => {
                self.drain_recording();
                if self.capture_pending.is_some() {
                    return Err("Stop recording before seeking".into());
                }
                if !seconds.is_finite() {
                    return Err("Seek position must be finite".into());
                }
                let seconds = seconds.max(0.0);
                if self.active.is_some() {
                    self.update(Control::Seek(seconds))?;
                } else {
                    self.initial_seek = seconds.min(self.clip_duration());
                }
                Ok(())
            }
            EngineCommand::SetTrackEnabled(id, enabled) => {
                self.change_settings(id, |settings| settings.enabled = enabled)
            }
            EngineCommand::SetTrackGainDb(id, db) => {
                let gain = gain_from_db(db)?;
                self.change_settings(id, |settings| settings.gain = gain)
            }
            EngineCommand::SetTrackSend(id, bus, level) => {
                if !level.is_finite() {
                    return Err("Send level must be finite".into());
                }
                self.change_settings(id, |settings| {
                    let send = match bus {
                        AuxBus::Reverb => &mut settings.reverb_send,
                        AuxBus::Delay => &mut settings.delay_send,
                    };
                    *send = level.clamp(0.0, 1.0);
                })
            }
            EngineCommand::SetTrackMute(id, mute) => {
                self.change_settings(id, |settings| settings.mute = mute)
            }
            EngineCommand::SetTrackSolo(id, solo) => {
                self.change_settings(id, |settings| settings.solo = solo)
            }
            EngineCommand::SetTrackParams(id, params) => {
                self.change_settings(id, |settings| settings.params = params.clamped())
            }
            EngineCommand::SetTrackOrder(id, ids) => {
                let mut order = DEFAULT_ORDER;
                for (device, id) in order.iter_mut().zip(ids) {
                    *device = Device::from_id(id).ok_or("Unknown rack device")?;
                }
                self.set_track_chain_order(id, order)
            }
            EngineCommand::SetTrackDeviceEnabled(id, enabled) => {
                self.change_settings(id, |settings| settings.device_enabled = enabled)
            }
            EngineCommand::Play => {
                self.start()?;
                self.active_mut()?.send(Control::Play)
            }
            EngineCommand::Stop => self.stop_capture(Control::Stop),
            EngineCommand::StartRecord => self.start_track_record(TrackId(1)),
            EngineCommand::StartTrackRecord(id) => self.start_track_record(id),
            EngineCommand::StopRecord => self.stop_capture(Control::StopRecord),
            EngineCommand::LoadBeat(path) => self.load_beat(&path),
            EngineCommand::ExportWav(path) => self.export_wav(&path),
            EngineCommand::UpdateVocalParams(params) => {
                self.send_command(EngineCommand::SetTrackParams(TrackId(1), params))
            }
            EngineCommand::SetBeatGainDb(db) => {
                self.send_command(EngineCommand::SetTrackGainDb(TrackId(0), db))
            }
            EngineCommand::SetVocalGainDb(db) => {
                self.send_command(EngineCommand::SetTrackGainDb(TrackId(1), db))
            }
        }
    }

    fn start_track_record(&mut self, id: TrackId) -> Result<()> {
        self.drain_recording();
        if self.capture_pending.is_some() {
            return Err("The previous capture is still active".into());
        }
        let slot = self.slot(id)?;
        let track = self.tracks[slot].as_ref().unwrap();
        if track.kind != TrackKind::Vocal {
            return Err("Select a Vocal track to record".into());
        }
        let settings = track.settings;
        self.start()?;
        let active = self.active_mut()?;
        if active.control.is_full() {
            return Err("Audio command queue is full".into());
        }
        let capacity = active.sample_rate as usize * MAX_RECORD_SECONDS;
        let mut renderer =
            RenderTrack::new(id, vec![(0.0, 0.0); capacity], settings, active.sample_rate);
        renderer.frame_len = 0;
        active.start_input()?;
        active.send(Control::StartRecord(slot, Box::new(renderer)))?;
        self.capture_pending = Some(slot);
        Ok(())
    }

    pub fn track_name(&self, id: TrackId) -> Option<&str> {
        self.tracks
            .iter()
            .flatten()
            .find(|track| track.id == id)
            .map(|track| track.name.as_str())
    }

    fn slot(&self, id: TrackId) -> Result<usize> {
        self.tracks
            .iter()
            .position(|track| track.as_ref().is_some_and(|track| track.id == id))
            .ok_or_else(|| format!("Unknown track {}", id.0).into())
    }

    fn add_track(&mut self, id: TrackId, name: String, kind: TrackKind) -> Result<()> {
        if self.slot(id).is_ok() {
            return Err(format!("Track {} already exists", id.0).into());
        }
        let slot = self
            .tracks
            .iter()
            .position(Option::is_none)
            .ok_or("Track limit reached")?;
        let track = Track::new(id, name, kind);
        if let Some(active) = &self.active {
            let renderer = track.renderer(None, None, active.sample_rate);
            self.update(Control::Replace(slot, Some(renderer)))?;
        }
        self.tracks[slot] = Some(track);
        Ok(())
    }

    fn remove_track(&mut self, id: TrackId) -> Result<()> {
        self.drain_recording();
        let slot = self.slot(id)?;
        if self.capture_pending == Some(slot) {
            return Err("Stop recording before removing the track".into());
        }
        if slot < 2 {
            return Err("Beat and Vocal tracks cannot be removed".into());
        }
        self.update(Control::Replace(slot, None))?;
        self.tracks[slot] = None;
        Ok(())
    }

    fn change_settings(&mut self, id: TrackId, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let slot = self.slot(id)?;
        let mut settings = self.tracks[slot].as_ref().unwrap().settings;
        change(&mut settings);
        self.update(Control::Settings(slot, settings))?;
        self.tracks[slot].as_mut().unwrap().settings = settings;
        Ok(())
    }

    /// Update the effect order for both playback and offline export.
    pub fn set_chain_order(&mut self, order: [Device; 5]) -> Result<()> {
        self.set_track_chain_order(TrackId(1), order)
    }

    fn set_track_chain_order(&mut self, id: TrackId, order: [Device; 5]) -> Result<()> {
        if !is_valid_order(&order) {
            return Err("Invalid track effect order".into());
        }
        self.change_settings(id, |settings| settings.order = order)
    }

    pub fn meter_snapshot(&mut self) -> MeterSnapshot {
        self.drain_recording();
        if let Some(active) = &mut self.active {
            return *active.meters.read();
        }
        let mut snapshot = empty_snapshot();
        snapshot.playhead_sec = self.initial_seek;
        for track in self.tracks.iter().flatten() {
            snapshot.tracks[usize::from(snapshot.track_count)] = TrackMeter {
                id: track.id,
                ..TrackMeter::default()
            };
            snapshot.track_count += 1;
        }
        snapshot
    }

    pub fn live_waveform(&mut self) -> Option<WaveformPeaks> {
        self.active
            .as_mut()
            .and_then(|active| *active.waveform.read())
    }

    pub fn live_spectrum(&mut self) -> [f32; SPECTRUM_BINS] {
        let Some(active) = &mut self.active else {
            return [0.0; SPECTRUM_BINS];
        };
        if active.spectrum.update() {
            if let Some(block) = active.spectrum.output_buffer_mut() {
                active
                    .spectrum_analyzer
                    .compute(block, &mut active.spectrum_bins);
            } else {
                active.spectrum_bins.fill(0.0);
            }
        }
        active.spectrum_bins
    }

    /// Whether the current take stopped after reaching capture capacity.
    pub fn recording_truncated(&mut self) -> bool {
        self.drain_recording();
        self.recording_truncated
    }

    pub fn analysis_input(&mut self, id: TrackId) -> Result<(u32, Vec<f32>)> {
        self.drain_recording();
        let slot = self.slot(id)?;
        let track = self.tracks[slot].as_ref().unwrap();
        let clip = track
            .clip
            .as_ref()
            .ok_or("Record or load a vocal take before analyzing")?;
        let frames = &clip.samples[track.clip_range(clip)];
        if frames.is_empty() {
            return Err("Record or load a vocal take before analyzing".into());
        }
        let samples = frames
            .iter()
            .map(|(left, right)| (left + right) * 0.5)
            .collect();
        Ok((clip.sample_rate, samples))
    }

    pub fn load_beat(&mut self, path: &Path) -> Result<()> {
        self.load_clip(TrackId(0), path)
    }

    pub fn clip_waveform(&mut self, id: TrackId) -> Option<(f32, Vec<f32>)> {
        self.drain_recording();
        let track = self.tracks[self.slot(id).ok()?].as_ref()?;
        let clip = track.clip.as_ref()?;
        let frames = &clip.samples[track.clip_range(clip)];
        let peaks = frames
            .chunks(frames.len().div_ceil(shared::MAX_WAVEFORM_PEAKS).max(1))
            .map(|chunk| {
                chunk
                    .iter()
                    .map(|(left, right)| left.abs().max(right.abs()))
                    .fold(0.0, f32::max)
            })
            .collect();
        Some((frames.len() as f32 / clip.sample_rate as f32, peaks))
    }

    fn clip_duration(&self) -> f32 {
        self.tracks
            .iter()
            .flatten()
            .filter_map(|track| {
                let clip = track.clip.as_ref()?;
                Some(track.clip_range(clip).len() as f32 / clip.sample_rate as f32)
            })
            .fold(0.0, f32::max)
    }

    fn load_clip(&mut self, id: TrackId, path: &Path) -> Result<()> {
        let slot = self.editable_clip_slot(id)?;
        self.replace_clip(slot, Some(Beat::read(path)?), None)
    }

    fn editable_clip_slot(&mut self, id: TrackId) -> Result<usize> {
        self.drain_recording();
        let slot = self.slot(id)?;
        if self.capture_pending == Some(slot) {
            return Err("Stop recording before editing this clip".into());
        }
        Ok(slot)
    }

    fn replace_clip(
        &mut self,
        slot: usize,
        clip: Option<Beat>,
        trim: Option<std::ops::Range<usize>>,
    ) -> Result<()> {
        if let Some(active) = &self.active {
            let track = self.tracks[slot].as_ref().unwrap();
            let renderer = track.renderer(clip.as_ref(), trim.clone(), active.sample_rate);
            self.update(Control::Replace(slot, Some(renderer)))?;
        }
        let track = self.tracks[slot].as_mut().unwrap();
        track.clip = clip;
        track.trim = trim;
        self.initial_seek = self.initial_seek.min(self.clip_duration());
        Ok(())
    }

    fn edit_clip(&mut self, id: TrackId, start: f32, end: f32, delete: bool) -> Result<()> {
        let slot = self.editable_clip_slot(id)?;
        let track = self.tracks[slot].as_ref().unwrap();
        let clip = track.clip.as_ref().ok_or("Track has no clip")?;
        let visible = track.clip_range(clip);
        if !start.is_finite() || !end.is_finite() || start >= end {
            return Err("Select a valid clip range".into());
        }
        let to_frame = |seconds: f32| {
            ((f64::from(seconds) * f64::from(clip.sample_rate)).round() as usize).min(visible.len())
        };
        let range = visible.start + to_frame(start)..visible.start + to_frame(end);
        if range.is_empty() {
            return Err("Select a nonempty clip range".into());
        }
        if delete {
            let mut samples = clip.samples.clone();
            samples.drain(range.clone());
            let trim = visible.start..visible.end - range.len();
            if trim.is_empty() {
                return self.replace_clip(slot, None, None);
            }
            let clip = Beat {
                samples,
                sample_rate: clip.sample_rate,
            };
            return self.replace_clip(slot, Some(clip), Some(trim));
        }

        if let Some(active) = &self.active {
            let renderer = track.renderer(Some(clip), Some(range.clone()), active.sample_rate);
            self.update(Control::Replace(slot, Some(renderer)))?;
        }
        self.tracks[slot].as_mut().unwrap().trim = Some(range);
        self.initial_seek = self.initial_seek.min(self.clip_duration());
        Ok(())
    }

    fn mixer(&self, sample_rate: u32) -> Mixer {
        let mut mixer = Mixer::empty(sample_rate);
        for (slot, track) in self.tracks.iter().enumerate() {
            if let Some(track) = track {
                mixer.tracks[slot] =
                    Some(track.renderer(track.clip.as_ref(), track.trim.clone(), sample_rate));
            }
        }
        mixer
    }

    pub fn export_wav(&mut self, path: &Path) -> Result<()> {
        self.drain_recording();
        let sample_rate = self.active.as_ref().map_or_else(
            || {
                self.tracks
                    .iter()
                    .flatten()
                    .find_map(|track| track.clip.as_ref())
                    .map_or(OFFLINE_RATE, |clip| clip.sample_rate)
            },
            |active| active.sample_rate,
        );
        let mut mixer = self.mixer(sample_rate);
        let len = mixer.len();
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
        let soloed = mixer.soloed();
        let mut index = 0;
        while index < len || mixer.has_tail() {
            let mix = mixer.frame(index, None, soloed);
            for sample in [mix.0, mix.1] {
                writer.write_sample((sample * 8_388_607.0).round() as i32)?;
            }
            index += 1;
        }
        writer.finalize()?;
        Ok(())
    }

    fn drain_recording(&mut self) {
        if let Some(active) = &mut self.active {
            while let Ok(sample) = active.recorded.pop() {
                let Some(slot) = self.capture_pending else {
                    continue;
                };
                match sample {
                    Capture::Sample(sample) => {
                        if let Some(clip) = self.tracks[slot]
                            .as_mut()
                            .and_then(|track| track.clip.as_mut())
                        {
                            clip.samples.push((sample, sample));
                        }
                    }
                    Capture::Start(id) => {
                        let track = self.tracks[slot].as_mut().unwrap();
                        debug_assert_eq!(track.id, id);
                        track.trim = None;
                        track.clip = Some(Beat {
                            samples: Vec::new(),
                            sample_rate: active.sample_rate,
                        });
                        self.recording_truncated = false;
                    }
                    Capture::Stop => self.capture_pending = None,
                    Capture::Truncated => {
                        self.recording_truncated = true;
                        self.capture_pending = None;
                    }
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

    fn open_output(&self) -> Result<Active> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No default audio output device")?;
        let supported = device.default_output_config()?;
        let format = supported.sample_format();
        let config = supported.config();
        let sample_rate = config.sample_rate.0;
        let capacity = sample_rate as usize * MAX_RECORD_SECONDS;
        let (control, commands) = RingBuffer::new(64);
        let (retired, reclaim) = RingBuffer::new(65);
        let (microphone, input) = RingBuffer::new((sample_rate as usize / 4).max(1));
        let (recorded, take) = RingBuffer::new(capacity + 64);
        let (meters, snapshot) = triple_buffer::triple_buffer(&empty_snapshot());
        let (waveform, peaks) = triple_buffer::triple_buffer(&None);
        let (spectrum, spectrum_reader) = triple_buffer::triple_buffer(&None);
        let graph = Graph {
            spectrum: SpectrumTap::new(spectrum),
            tracks: self.mixer(sample_rate),
            control: commands,
            retired,
            input,
            recorded,
            meters,
            waveform: LiveWaveform::new(waveform, sample_rate),
            sample_rate,
            cursor: (self.initial_seek * sample_rate as f32).round() as usize,
            playing: false,
            recording: None,
            input_monitoring: self.input_monitoring,
            recording_truncated: self.recording_truncated,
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
            retired: reclaim,
            recorded: take,
            meters: snapshot,
            waveform: peaks,
            spectrum: spectrum_reader,
            spectrum_analyzer: SpectrumAnalyzer::new(sample_rate),
            spectrum_bins: [0.0; SPECTRUM_BINS],
            failed,
            sample_rate,
        })
    }
}

impl Active {
    fn send(&mut self, command: Control) -> Result<()> {
        while self.retired.pop().is_ok() {}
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
    fn seeking_and_edits_follow_the_visible_clip() -> Result<()> {
        let mut engine = Engine::new();
        let id = TrackId(0);
        let slot = engine.slot(id)?;
        engine.tracks[slot].as_mut().unwrap().clip = Some(Beat {
            samples: (0..5).map(|i| (i as f32 * 0.125, 0.0)).collect(),
            sample_rate: 4,
        });

        engine.send_command(EngineCommand::Seek(1.0))?;
        assert_eq!(engine.meter_snapshot().playhead_sec, 1.0);
        engine.send_command(EngineCommand::SetClipTrim(id, 0.25, 1.0))?;
        assert_eq!(engine.meter_snapshot().playhead_sec, 0.75);
        assert_eq!(
            engine.clip_waveform(id),
            Some((0.75, vec![0.125, 0.25, 0.375]))
        );
        assert_eq!(
            engine.tracks[slot]
                .as_ref()
                .unwrap()
                .clip
                .as_ref()
                .unwrap()
                .samples
                .len(),
            5
        );

        engine.send_command(EngineCommand::DeleteClipRange(id, 0.25, 0.5))?;
        assert_eq!(engine.analysis_input(id)?, (4, vec![0.0625, 0.1875]));
        assert_eq!(engine.mixer(4).len(), 2);
        engine.send_command(EngineCommand::ClearClip(id))?;
        assert_eq!(engine.meter_snapshot().playhead_sec, 0.0);
        assert!(engine.clip_waveform(id).is_none());
        assert_eq!(engine.track_name(id), Some("Beat"));
        Ok(())
    }

    #[test]
    fn analysis_uses_requested_track_id() -> Result<()> {
        let mut engine = Engine::new();
        let id = TrackId(42);
        engine.send_command(EngineCommand::AddTrack {
            id,
            name: "Second vocal".into(),
            kind: TrackKind::Vocal,
        })?;
        let slot = engine.slot(id)?;
        engine.tracks[slot].as_mut().unwrap().clip = Some(Beat {
            samples: vec![(0.25, 0.75)],
            sample_rate: 48_000,
        });

        assert_eq!(engine.analysis_input(id)?, (48_000, vec![0.5]));
        assert!(engine.analysis_input(TrackId(1)).is_err());
        assert!(engine.analysis_input(TrackId(99)).is_err());
        Ok(())
    }

    #[test]
    fn changing_track_kind_updates_bypass_without_resetting_parameters() -> Result<()> {
        let mut engine = Engine::new();
        let id = TrackId(0);
        let slot = engine.slot(id)?;
        let mut params = engine.tracks[slot].as_ref().unwrap().settings.params;
        params.hpf_hz = 135.0;
        engine.send_command(EngineCommand::SetTrackParams(id, params))?;

        engine.send_command(EngineCommand::SetTrackKind(id, TrackKind::Vocal))?;
        let params = engine.tracks[slot].as_ref().unwrap().settings.params;
        assert!(!params.bypass);
        assert_eq!(params.hpf_hz, 135.0);

        engine.send_command(EngineCommand::SetTrackKind(id, TrackKind::Audio))?;
        assert!(engine.tracks[slot].as_ref().unwrap().settings.params.bypass);
        Ok(())
    }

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
            engine.send_command(EngineCommand::LoadBeat(input.clone()))?;
            engine.send_command(EngineCommand::SetBeatGainDb(-6.0206))?;
            engine.send_command(EngineCommand::ExportWav(output.clone()))?;
            let result = Beat::read(&output)?;
            assert_eq!(result.sample_rate, 44_100);
            assert_eq!(result.samples.len(), 4);
            for (frame, expected) in result.samples.iter().zip([0.0, 0.25, -0.25, 0.0]) {
                assert!((frame.0 - expected).abs() < 1e-6);
                assert_eq!(frame.0, frame.1);
            }
            for raw_id in 2..6 {
                let id = TrackId(raw_id);
                engine.send_command(EngineCommand::AddTrack {
                    id,
                    name: format!("Track {raw_id}"),
                    kind: TrackKind::Audio,
                })?;
                engine.send_command(EngineCommand::LoadClip(id, input.clone()))?;
            }
            assert_eq!(engine.meter_snapshot().track_count, 6);
            engine.send_command(EngineCommand::RemoveTrack(TrackId(2)))?;
            assert!(engine
                .send_command(EngineCommand::LoadClip(TrackId(2), input))
                .is_err());
            engine.send_command(EngineCommand::SetTrackMute(TrackId(3), true))?;
            engine.send_command(EngineCommand::SetTrackEnabled(TrackId(4), false))?;
            engine.send_command(EngineCommand::SetTrackSolo(TrackId(5), true))?;
            assert!(engine
                .send_command(EngineCommand::SetTrackOrder(TrackId(5), [0; 5]))
                .is_err());
            assert!(engine
                .send_command(EngineCommand::SetTrackOrder(TrackId(5), [0, 1, 2, 3, 7]))
                .is_err());
            engine.send_command(EngineCommand::SetTrackOrder(TrackId(5), [1, 0, 2, 3, 4]))?;
            engine.send_command(EngineCommand::SetTrackDeviceEnabled(TrackId(5), [false; 7]))?;
            let mixer = engine.mixer(44_100);
            let chain = &mixer.tracks[engine.slot(TrackId(5))?]
                .as_ref()
                .unwrap()
                .chain;
            assert_eq!(chain.order().map(Device::id), [1, 0, 2, 3, 4]);
            assert_eq!(chain.device_mask(), [false; 7]);
            engine.send_command(EngineCommand::SetTrackGainDb(TrackId(5), -12.0412))?;
            engine.send_command(EngineCommand::ExportWav(output.clone()))?;
            let result = Beat::read(&output)?;
            for (frame, expected) in result.samples.iter().zip([0.0, 0.125, -0.125, 0.0]) {
                assert!((frame.0 - expected).abs() < 1e-6);
                assert_eq!(frame.0, frame.1);
            }
            assert_eq!(engine.meter_snapshot().tracks[4].id, TrackId(5));
            Ok(())
        })();
        std::fs::remove_dir_all(&directory)?;
        result
    }
}
