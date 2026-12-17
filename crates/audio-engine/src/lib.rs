mod graph;
mod persistence;
mod recording;
mod wav;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::{ops::Range, path::Path};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use dsp::plugins::{create_plugin, PluginMeter, PluginRack};
pub use dsp::SPECTRUM_BINS;
use dsp::{is_valid_order, Device, SpectrumAnalyzer, DEFAULT_ORDER, SPECTRUM_FFT_SIZE};
use graph::{
    Capture, Compensation, Control, Graph, LiveWaveform, Mixer, PluginMeters, RenderCommand,
    RenderTrack, Retired, Settings, SpectrumTap,
};
use recording::{RecordingSink, RecordingSummary};
use rtrb::{Consumer, Producer, RingBuffer};
use shared::plugins::{
    clamp_params, default_params, PluginInstanceId, PluginInstanceSettings, MAX_PLUGIN_INSTANCES,
    MAX_PLUGIN_PARAMS,
};
use shared::{
    AuxBus, ClipId, EngineCommand, MeterSnapshot, TrackId, TrackKind, TrackMeter, VocalChainParams,
    WaveformPeaks, MAX_TRACKS,
};
use wav::Beat;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Frame = (f32, f32);

const OFFLINE_RATE: u32 = 48_000;

pub struct Engine {
    project: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    undo_group_open: bool,
    undo_group_snapshot: Option<Project>,
    clips_before_capture: Vec<Clip>,
    recording_truncated: bool,
    recording_error: bool,
    capture_pending: Option<usize>,
    capture_sink: Option<RecordingSink>,
    input_monitoring: bool,
    active: Option<Active>,
    initial_seek: f32,
}

#[derive(Clone, PartialEq)]
struct Project {
    tracks: [Option<Track>; MAX_TRACKS],
    bpm: f32,
    next_clip_id: u64,
}

#[derive(Clone, PartialEq)]
struct Track {
    id: TrackId,
    name: String,
    kind: TrackKind,
    clips: Vec<Clip>,
    settings: Settings,
    plugins: Vec<PluginInstanceSettings>,
}

impl Track {
    fn new(id: TrackId, name: String, kind: TrackKind) -> Self {
        Self {
            id,
            name,
            kind,
            clips: Vec::new(),
            plugins: Vec::new(),
            settings: Settings {
                params: match kind {
                    TrackKind::Audio => Settings::default().params,
                    TrackKind::Vocal => dsp::vocal(),
                },
                ..Settings::default()
            },
        }
    }

    fn renderer(&self, clips: &[Clip], rate: u32) -> Box<RenderTrack> {
        let mut track = RenderTrack::new(self.id, Vec::new(), self.settings, rate);
        track.set_clips(render_clips(clips, rate));
        track.plugins = build_plugin_rack(&self.plugins, rate).expect("validated project rack");
        Box::new(track)
    }
}

fn plugin_index(plugins: &[PluginInstanceSettings], id: PluginInstanceId) -> Result<usize> {
    plugins
        .iter()
        .position(|plugin| plugin.id == id)
        .ok_or_else(|| format!("Unknown plugin instance {id}").into())
}

fn build_plugin_rack(plugins: &[PluginInstanceSettings], rate: u32) -> Result<PluginRack> {
    let mut rack = PluginRack::new(rate as f32);
    for instance in plugins {
        rack.add(instance.id, create_plugin(instance.kind, &instance.params)?)?;
        rack.set_enabled(instance.id, instance.enabled)?;
    }
    Ok(rack)
}

#[derive(Clone)]
struct Clip {
    id: ClipId,
    source: Arc<Beat>,
    range: Range<usize>,
    start: f64,
    name: Arc<str>,
}

impl PartialEq for Clip {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && Arc::ptr_eq(&self.source, &other.source)
            && self.range == other.range
            && self.start == other.start
            && self.name == other.name
    }
}

impl Clip {
    fn new(id: ClipId, source: Beat, name: &str) -> Self {
        Self {
            id,
            range: 0..source.samples.len(),
            source: Arc::new(source),
            start: 0.0,
            name: name.into(),
        }
    }

    fn duration(&self) -> f64 {
        self.range.len() as f64 / f64::from(self.source.sample_rate)
    }
}

pub struct ProjectSnapshot {
    pub bpm: f32,
    pub tracks: Vec<TrackSnapshot>,
}

pub struct TrackSnapshot {
    pub id: TrackId,
    pub name: String,
    pub kind: TrackKind,
    pub clips: Vec<ClipSnapshot>,
    pub plugins: Vec<PluginInstanceSettings>,
    pub plugin_latency_samples: Option<u32>,
    pub params: VocalChainParams,
    pub order: [u8; 5],
    pub device_enabled: [bool; 7],
    pub gain: f32,
    pub reverb_send: f32,
    pub delay_send: f32,
    pub enabled: bool,
    pub mute: bool,
    pub solo: bool,
}

pub struct ClipSnapshot {
    pub id: ClipId,
    pub start_sec: f32,
    pub dur_sec: f32,
    pub name: String,
}

pub struct ClipPreview {
    pub id: ClipId,
    pub start_sec: f32,
    pub dur_sec: f32,
    pub peaks: Vec<f32>,
    pub name: String,
}

fn render_clips(clips: &[Clip], rate: u32) -> Vec<(usize, Vec<Frame>)> {
    let mut groups: Vec<Clip> = Vec::new();
    for clip in clips {
        if let Some(previous) = groups.last_mut().filter(|previous| {
            Arc::ptr_eq(&previous.source, &clip.source)
                && previous.range.end == clip.range.start
                && (previous.start + previous.duration() - clip.start).abs() < 1e-10
        }) {
            previous.range.end = clip.range.end;
        } else {
            groups.push(clip.clone());
        }
    }
    groups
        .into_iter()
        .filter(|clip| !clip.range.is_empty())
        .map(|clip| {
            let start = (clip.start * f64::from(rate)).round() as usize;
            let frames = clip.source.at_rate(&clip.source.samples[clip.range], rate);
            (start, frames)
        })
        .collect()
}

fn peaks(frames: &[Frame]) -> Vec<f32> {
    frames
        .chunks(frames.len().div_ceil(shared::MAX_WAVEFORM_PEAKS).max(1))
        .map(|chunk| {
            chunk
                .iter()
                .map(|(l, r)| l.abs().max(r.abs()))
                .fold(0.0, f32::max)
        })
        .collect()
}

struct Active {
    _output: cpal::Stream,
    input: Option<cpal::Stream>,
    microphone: Option<Producer<f32>>,
    control: Producer<RenderCommand>,
    retired: Consumer<Retired>,
    rack_latencies: [Option<u32>; MAX_TRACKS],
    recorded: Consumer<Capture>,
    meters: triple_buffer::Output<MeterSnapshot>,
    plugin_meters: triple_buffer::Output<PluginMeters>,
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
            project: Project {
                tracks,
                bpm: 128.0,
                next_clip_id: 0,
            },
            undo: Vec::new(),
            redo: Vec::new(),
            undo_group_open: false,
            undo_group_snapshot: None,
            clips_before_capture: Vec::new(),
            recording_truncated: false,
            recording_error: false,
            capture_pending: None,
            capture_sink: None,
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

    fn flush_undo_group(&mut self) {
        self.undo_group_open = false;
        if let Some(initial) = self.undo_group_snapshot.take() {
            if initial != self.history_snapshot() {
                self.remember(initial);
            }
        }
    }

    pub fn send_command(&mut self, command: EngineCommand) -> Result<()> {
        self.drain_recording();
        match command {
            EngineCommand::BeginUndoGroup => {
                if !self.undo_group_open {
                    self.undo_group_open = true;
                    self.undo_group_snapshot = None;
                }
                return Ok(());
            }
            EngineCommand::EndUndoGroup => {
                self.flush_undo_group();
                return Ok(());
            }
            EngineCommand::Undo => {
                self.flush_undo_group();
                return self.restore_history(false);
            }
            EngineCommand::Redo => {
                self.flush_undo_group();
                return self.restore_history(true);
            }
            EngineCommand::Play
            | EngineCommand::Stop
            | EngineCommand::Seek(_)
            | EngineCommand::StartRecord
            | EngineCommand::StartTrackRecord(_)
            | EngineCommand::StopRecord
            | EngineCommand::SetInputMonitoring(_)
            | EngineCommand::ExportWav(_) => return self.apply_command(command),
            _ => {}
        }
        let previous = self.history_snapshot();
        self.apply_command(command)?;
        if previous != self.history_snapshot() {
            if self.undo_group_open {
                if self.undo_group_snapshot.is_none() {
                    self.undo_group_snapshot = Some(previous);
                }
            } else {
                self.remember(previous);
            }
        }
        Ok(())
    }

    fn history_snapshot(&self) -> Project {
        let mut project = self.project.clone();
        if let Some(slot) = self.capture_pending {
            project.tracks[slot].as_mut().unwrap().clips = self.clips_before_capture.clone();
        }
        project
    }

    fn remember(&mut self, previous: Project) {
        const HISTORY_LIMIT: usize = 100;
        if self.undo.len() == HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(previous);
        self.redo.clear();
    }

    fn restore_history(&mut self, redo: bool) -> Result<()> {
        if self.capture_pending.is_some() {
            return Err("Stop recording before restoring history".into());
        }
        let history = if redo { &mut self.redo } else { &mut self.undo };
        let Some(next) = history.last().cloned() else {
            return Ok(());
        };
        if let Some(active) = &self.active {
            let rate = active.sample_rate;
            let tracks = std::array::from_fn(|slot| {
                (next.tracks[slot] != self.project.tracks[slot]).then(|| {
                    next.tracks[slot]
                        .as_ref()
                        .map(|track| track.renderer(&track.clips, rate))
                })
            });
            if tracks.iter().any(Option::is_some) || next.bpm != self.project.bpm {
                self.update(Control::RestoreTracks {
                    tracks,
                    reset_transport: false,
                    bpm: next.bpm,
                })?;
            }
        }
        let mut next = next;
        next.next_clip_id = self.project.next_clip_id;
        let previous = std::mem::replace(&mut self.project, next);
        self.initial_seek = self.initial_seek.min(self.clip_duration());
        if redo {
            self.redo.pop();
            self.undo.push(previous);
        } else {
            self.undo.pop();
            self.redo.push(previous);
        }
        Ok(())
    }

    fn apply_command(&mut self, command: EngineCommand) -> Result<()> {
        match command {
            EngineCommand::Undo
            | EngineCommand::Redo
            | EngineCommand::BeginUndoGroup
            | EngineCommand::EndUndoGroup => unreachable!(),
            EngineCommand::AddTrack { id, name, kind } => self.add_track(id, name, kind),
            EngineCommand::SetTrackKind(id, kind) => {
                let slot = self.slot(id)?;
                if self.capture_pending == Some(slot) {
                    return Err("Stop recording before changing the track type".into());
                }
                if self.project.tracks[slot].as_ref().unwrap().kind != kind {
                    self.change_settings(id, |settings| {
                        settings.params.bypass = kind == TrackKind::Audio;
                    })?;
                }
                self.project.tracks[slot].as_mut().unwrap().kind = kind;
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
                self.replace_clips(slot, Vec::new())
            }
            EngineCommand::SplitClip {
                track,
                clip,
                at_sec,
            } => self.split_clip(track, clip, at_sec),
            EngineCommand::MoveClip {
                clip,
                target_track,
                start_sec,
            } => self.move_clip(clip, target_track, start_sec),
            EngineCommand::SetClipTrim(id, start, end) => self.edit_clip(id, start, end, false),
            EngineCommand::DeleteClipRange(id, start, end) => self.edit_clip(id, start, end, true),
            EngineCommand::SetTempo(bpm) => {
                if !(40.0..=240.0).contains(&bpm) {
                    return Err("tempo must be between 40 and 240 BPM".into());
                }
                if self.project.bpm != bpm {
                    self.update(Control::Tempo(bpm))?;
                    self.project.bpm = bpm;
                }
                Ok(())
            }
            EngineCommand::Seek(seconds) => {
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
            EngineCommand::SetTrackName(id, name) => {
                let slot = self.slot(id)?;
                if self.capture_pending == Some(slot) {
                    return Err("Stop recording before renaming the track".into());
                }
                let name = name.trim();
                if name.is_empty() {
                    return Err("Track name cannot be empty".into());
                }
                if name.chars().count() > 64 {
                    return Err("Track name must be at most 64 characters".into());
                }
                self.project.tracks[slot].as_mut().unwrap().name = name.to_owned();
                Ok(())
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
            EngineCommand::AddPlugin {
                track,
                id,
                kind,
                params,
            } => self.change_plugins(track, |plugins| {
                if plugins.len() >= MAX_PLUGIN_INSTANCES
                    || plugins.iter().any(|entry| entry.id == id)
                {
                    return Err("Plugin rack is full or instance ID is already in use".into());
                }
                let params = if params.is_empty() {
                    default_params(kind)
                } else {
                    clamp_params(kind, &params)
                }
                .ok_or("Unknown plugin kind or invalid parameter count")?;
                plugins.push(PluginInstanceSettings {
                    id,
                    kind,
                    enabled: true,
                    params,
                });
                Ok(())
            }),
            EngineCommand::RemovePlugin { track, instance } => {
                self.change_plugins(track, |plugins| {
                    let index = plugin_index(plugins, instance)?;
                    plugins.remove(index);
                    Ok(())
                })
            }
            EngineCommand::ReorderPlugins { track, order } => {
                self.change_plugins(track, |plugins| {
                    if order.len() != plugins.len() {
                        return Err("Plugin order must contain each instance once".into());
                    }
                    let mut reordered = Vec::with_capacity(order.len());
                    for id in order {
                        if reordered
                            .iter()
                            .any(|entry: &PluginInstanceSettings| entry.id == id)
                        {
                            return Err("Duplicate instance in plugin order".into());
                        }
                        reordered.push(plugins[plugin_index(plugins, id)?].clone());
                    }
                    *plugins = reordered;
                    Ok(())
                })
            }
            EngineCommand::SetPluginEnabled {
                track,
                instance,
                enabled,
            } => self.change_plugins(track, |plugins| {
                let index = plugin_index(plugins, instance)?;
                plugins[index].enabled = enabled;
                Ok(())
            }),
            EngineCommand::SetPluginParams {
                track,
                instance,
                params,
            } => self.set_plugin_params(track, instance, &params),
            EngineCommand::ResetPlugin { track, instance } => {
                self.change_plugins(track, |plugins| {
                    let index = plugin_index(plugins, instance)?;
                    let plugin = &mut plugins[index];
                    plugin.params = default_params(plugin.kind).ok_or("Unknown plugin kind")?;
                    Ok(())
                })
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
            EngineCommand::LoadBeat(path) => self.load_clip(TrackId(0), &path),
            EngineCommand::ExportWav(path) => self.export_wav(&path),
            EngineCommand::UpdateVocalParams(params) => {
                self.apply_command(EngineCommand::SetTrackParams(TrackId(1), params))
            }
            EngineCommand::SetBeatGainDb(db) => {
                self.apply_command(EngineCommand::SetTrackGainDb(TrackId(0), db))
            }
            EngineCommand::SetVocalGainDb(db) => {
                self.apply_command(EngineCommand::SetTrackGainDb(TrackId(1), db))
            }
        }
    }

    fn start_track_record(&mut self, id: TrackId) -> Result<()> {
        if self.capture_pending.is_some() {
            return Err("The previous capture is still active".into());
        }
        let slot = self.slot(id)?;
        self.start()?;
        let sample_rate = self.active.as_ref().unwrap().sample_rate;
        let (sink, sink_producer) = RecordingSink::start(sample_rate)?;
        let renderer = self.project.tracks[slot]
            .as_ref()
            .unwrap()
            .renderer(&[], sample_rate);
        let active = self.active_mut()?;
        if active.control.is_full() {
            return Err("Audio command queue is full".into());
        }
        active.start_input()?;
        active.send(Control::StartRecord(slot, renderer, sink_producer))?;
        self.clips_before_capture = self.project.tracks[slot].as_ref().unwrap().clips.clone();
        self.capture_pending = Some(slot);
        self.capture_sink = Some(sink);
        self.recording_error = false;
        self.recording_truncated = false;
        Ok(())
    }

    pub fn track_name(&self, id: TrackId) -> Option<&str> {
        self.project
            .tracks
            .iter()
            .flatten()
            .find(|track| track.id == id)
            .map(|track| track.name.as_str())
    }

    fn slot(&self, id: TrackId) -> Result<usize> {
        self.project
            .tracks
            .iter()
            .position(|track| track.as_ref().is_some_and(|track| track.id == id))
            .ok_or_else(|| format!("Unknown track {}", id.0).into())
    }

    fn add_track(&mut self, id: TrackId, name: String, kind: TrackKind) -> Result<()> {
        if self.slot(id).is_ok() {
            return Err(format!("Track {} already exists", id.0).into());
        }
        let slot = self
            .project
            .tracks
            .iter()
            .position(Option::is_none)
            .ok_or("Track limit reached")?;
        let track = Track::new(id, name, kind);
        if let Some(active) = &self.active {
            let renderer = track.renderer(&[], active.sample_rate);
            self.update(Control::Replace(slot, Some(renderer)))?;
        }
        self.project.tracks[slot] = Some(track);
        Ok(())
    }

    fn remove_track(&mut self, id: TrackId) -> Result<()> {
        let slot = self.slot(id)?;
        if self.capture_pending == Some(slot) {
            return Err("Stop recording before removing the track".into());
        }
        if slot < 2 {
            return Err("Beat and Vocal tracks cannot be removed".into());
        }
        self.update(Control::Replace(slot, None))?;
        self.project.tracks[slot] = None;
        Ok(())
    }

    fn set_plugin_params(
        &mut self,
        track: TrackId,
        id: PluginInstanceId,
        params: &[f32],
    ) -> Result<()> {
        let slot = self.slot(track)?;
        let plugins = &self.project.tracks[slot].as_ref().unwrap().plugins;
        let index = plugin_index(plugins, id)?;
        let params =
            clamp_params(plugins[index].kind, params).ok_or("Invalid plugin parameters")?;
        if plugins[index].params == params {
            return Ok(());
        }
        if let Some(active) = &self.active {
            let mut next = plugins.clone();
            next[index].params.clone_from(&params);
            let rack = build_plugin_rack(&next, active.sample_rate)?;
            if Some(rack.latency_samples()) != active.rack_latencies[slot] {
                self.update(Control::PluginRack(slot, rack))?;
            } else {
                let mut block = [0.0; MAX_PLUGIN_PARAMS];
                block[..params.len()].copy_from_slice(&params);
                self.update(Control::PluginParams(slot, id, block, params.len()))?;
            }
        }
        self.project.tracks[slot].as_mut().unwrap().plugins[index].params = params;
        Ok(())
    }

    fn change_plugins(
        &mut self,
        id: TrackId,
        change: impl FnOnce(&mut Vec<PluginInstanceSettings>) -> Result<()>,
    ) -> Result<()> {
        let slot = self.slot(id)?;
        let current = &self.project.tracks[slot].as_ref().unwrap().plugins;
        let mut plugins = current.clone();
        change(&mut plugins)?;
        if *current == plugins {
            return Ok(());
        }
        if let Some(active) = &self.active {
            let rack = build_plugin_rack(&plugins, active.sample_rate)?;
            self.update(Control::PluginRack(slot, rack))?;
        }
        self.project.tracks[slot].as_mut().unwrap().plugins = plugins;
        Ok(())
    }

    fn change_settings(&mut self, id: TrackId, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let slot = self.slot(id)?;
        let mut settings = self.project.tracks[slot].as_ref().unwrap().settings;
        change(&mut settings);
        self.update(Control::Settings(slot, settings))?;
        self.project.tracks[slot].as_mut().unwrap().settings = settings;
        Ok(())
    }

    /// Update the effect order for both playback and offline export.
    pub fn set_chain_order(&mut self, order: [Device; 5]) -> Result<()> {
        self.send_command(EngineCommand::SetTrackOrder(
            TrackId(1),
            order.map(Device::id),
        ))
    }

    fn set_track_chain_order(&mut self, id: TrackId, order: [Device; 5]) -> Result<()> {
        if !is_valid_order(&order) {
            return Err("Invalid track effect order".into());
        }
        self.change_settings(id, |settings| settings.order = order)
    }

    pub fn output_sample_rate(&self) -> u32 {
        self.active
            .as_ref()
            .map_or(OFFLINE_RATE, |active| active.sample_rate)
    }

    pub fn plugin_meters(&mut self, track: TrackId) -> Vec<(PluginInstanceId, PluginMeter)> {
        let Some(active) = &mut self.active else {
            return Vec::new();
        };
        active
            .plugin_meters
            .read()
            .iter()
            .flatten()
            .find(|(id, _)| *id == track)
            .map(|(_, meters)| meters.iter().flatten().copied().collect())
            .unwrap_or_default()
    }

    pub fn meter_snapshot(&mut self) -> MeterSnapshot {
        self.drain_recording();
        if let Some(active) = &mut self.active {
            return *active.meters.read();
        }
        let mut snapshot = empty_snapshot();
        snapshot.playhead_sec = self.initial_seek;
        snapshot.recording_error = self.recording_error;
        for track in self.project.tracks.iter().flatten() {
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
        let track = self.project.tracks[slot].as_ref().unwrap();
        let rate = track
            .clips
            .first()
            .ok_or("Record or load a vocal take before analyzing")?
            .source
            .sample_rate;
        let rendered = render_clips(&track.clips, rate);
        let len = rendered
            .iter()
            .map(|(start, frames)| start + frames.len())
            .max()
            .unwrap_or(0);
        if len == 0 {
            return Err("Record or load a vocal take before analyzing".into());
        }
        let mut samples = vec![0.0; len];
        for (start, frames) in rendered {
            for (output, (left, right)) in samples[start..].iter_mut().zip(frames) {
                *output += (left + right) * 0.5;
            }
        }
        Ok((rate, samples))
    }

    pub fn load_beat(&mut self, path: &Path) -> Result<()> {
        self.send_command(EngineCommand::LoadBeat(path.to_path_buf()))
    }

    pub fn project_snapshot(&mut self) -> ProjectSnapshot {
        self.drain_recording();
        let tracks = self
            .project
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(slot, track)| track.as_ref().map(|track| (slot, track)))
            .map(|(slot, track)| TrackSnapshot {
                id: track.id,
                name: track.name.clone(),
                kind: track.kind,
                clips: track
                    .clips
                    .iter()
                    .map(|clip| ClipSnapshot {
                        id: clip.id,
                        start_sec: clip.start as f32,
                        dur_sec: clip.duration() as f32,
                        name: clip.name.to_string(),
                    })
                    .collect(),
                plugins: track.plugins.clone(),
                plugin_latency_samples: self
                    .active
                    .as_ref()
                    .and_then(|active| active.rack_latencies[slot]),
                params: track.settings.params,
                order: track.settings.order.map(Device::id),
                device_enabled: track.settings.device_enabled,
                gain: track.settings.gain,
                reverb_send: track.settings.reverb_send,
                delay_send: track.settings.delay_send,
                enabled: track.settings.enabled,
                mute: track.settings.mute,
                solo: track.settings.solo,
            })
            .collect();

        ProjectSnapshot {
            bpm: self.project.bpm,
            tracks,
        }
    }

    pub fn track_clips(&mut self, id: TrackId) -> Vec<ClipPreview> {
        self.drain_recording();
        self.slot(id)
            .ok()
            .into_iter()
            .flat_map(|slot| &self.project.tracks[slot].as_ref().unwrap().clips)
            .map(|clip| ClipPreview {
                id: clip.id,
                start_sec: clip.start as f32,
                dur_sec: clip.duration() as f32,
                peaks: peaks(&clip.source.samples[clip.range.clone()]),
                name: clip.name.to_string(),
            })
            .collect()
    }

    pub fn clip_waveform(&mut self, id: TrackId) -> Option<(f32, Vec<f32>)> {
        self.track_clips(id)
            .into_iter()
            .next()
            .map(|clip| (clip.dur_sec, clip.peaks))
    }

    fn clip_duration(&self) -> f32 {
        self.project
            .tracks
            .iter()
            .flatten()
            .flat_map(|track| &track.clips)
            .map(|clip| (clip.start + clip.duration()) as f32)
            .fold(0.0, f32::max)
    }

    fn allocate_clip_id(&mut self) -> ClipId {
        let id = ClipId(self.project.next_clip_id);
        self.project.next_clip_id += 1;
        id
    }

    fn load_clip(&mut self, id: TrackId, path: &Path) -> Result<()> {
        let slot = self.editable_clip_slot(id)?;
        let source = Beat::read(path)?;
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        let clip = Clip::new(self.allocate_clip_id(), source, &name);
        self.replace_clips(slot, vec![clip])
    }

    fn editable_clip_slot(&mut self, id: TrackId) -> Result<usize> {
        let slot = self.slot(id)?;
        if self.capture_pending == Some(slot) {
            return Err("Stop recording before editing this clip".into());
        }
        Ok(slot)
    }

    fn replace_clips(&mut self, slot: usize, clips: Vec<Clip>) -> Result<()> {
        if let Some(active) = &self.active {
            let renderer = self.project.tracks[slot]
                .as_ref()
                .unwrap()
                .renderer(&clips, active.sample_rate);
            self.update(Control::Replace(slot, Some(renderer)))?;
        }
        self.project.tracks[slot].as_mut().unwrap().clips = clips;
        self.initial_seek = self.initial_seek.min(self.clip_duration());
        Ok(())
    }

    fn split_clip(&mut self, track: TrackId, id: ClipId, at_sec: f32) -> Result<()> {
        let slot = self.editable_clip_slot(track)?;
        let clips = &self.project.tracks[slot].as_ref().unwrap().clips;
        let index = clips
            .iter()
            .position(|clip| clip.id == id)
            .ok_or("Unknown clip")?;
        let clip = &clips[index];
        let offset =
            ((f64::from(at_sec) - clip.start) * f64::from(clip.source.sample_rate)).round();
        if !offset.is_finite() || offset <= 0.0 || offset >= clip.range.len() as f64 {
            return Err("Split position must be inside the clip".into());
        }
        let mut right = clip.clone();
        let split = right.range.start + offset as usize;
        right.range.start = split;
        right.start += offset / f64::from(clip.source.sample_rate);
        right.id = self.allocate_clip_id();
        let clips = &mut self.project.tracks[slot].as_mut().unwrap().clips;
        clips[index].range.end = split;
        clips.insert(index + 1, right);
        Ok(())
    }

    fn move_clip(&mut self, id: ClipId, target: TrackId, start_sec: f32) -> Result<()> {
        // Leave headroom for frame arithmetic on every supported device sample rate.
        if !start_sec.is_finite() || !(0.0..=86_400.0).contains(&start_sec) {
            return Err("Clip position must be between zero and 24 hours".into());
        }
        let target = self.editable_clip_slot(target)?;
        let (source, index) = self
            .project
            .tracks
            .iter()
            .enumerate()
            .find_map(|(slot, track)| {
                track
                    .as_ref()?
                    .clips
                    .iter()
                    .position(|clip| clip.id == id)
                    .map(|index| (slot, index))
            })
            .ok_or("Unknown clip")?;
        if self.capture_pending == Some(source) {
            return Err("Stop recording before editing this clip".into());
        }
        let source_track = self.project.tracks[source].as_ref().unwrap();
        let mut source_clips = source_track.clips.clone();
        let mut moved = source_clips.remove(index);
        moved.start = f64::from(start_sec);
        if source == target {
            source_clips.insert(index, moved);
            return self.replace_clips(source, source_clips);
        }
        let target_track = self.project.tracks[target].as_ref().unwrap();
        let mut target_clips = target_track.clips.clone();
        target_clips.push(moved);
        if let Some(active) = &self.active {
            let rate = active.sample_rate;
            let source_render = source_track.renderer(&source_clips, rate);
            let target_render = target_track.renderer(&target_clips, rate);
            self.update(Control::MoveClips([
                (source, source_render),
                (target, target_render),
            ]))?;
        }
        self.project.tracks[source].as_mut().unwrap().clips = source_clips;
        self.project.tracks[target].as_mut().unwrap().clips = target_clips;
        self.initial_seek = self.initial_seek.min(self.clip_duration());
        Ok(())
    }

    fn edit_clip(&mut self, id: TrackId, start: f32, end: f32, delete: bool) -> Result<()> {
        let slot = self.editable_clip_slot(id)?;
        let track = self.project.tracks[slot].as_ref().unwrap();
        let [clip] = track.clips.as_slice() else {
            return Err("Range edits require exactly one clip on the track".into());
        };
        let mut clip = clip.clone();
        let visible = clip.range.clone();
        if !start.is_finite() || !end.is_finite() || start >= end {
            return Err("Select a valid clip range".into());
        }
        let to_frame = |seconds: f32| {
            ((f64::from(seconds) * f64::from(clip.source.sample_rate)).round() as usize)
                .min(visible.len())
        };
        let range = visible.start + to_frame(start)..visible.start + to_frame(end);
        if range.is_empty() {
            return Err("Select a nonempty clip range".into());
        }
        if delete {
            let mut samples = clip.source.samples.clone();
            samples.drain(range.clone());
            clip.range.end -= range.len();
            if clip.range.is_empty() {
                return self.replace_clips(slot, Vec::new());
            }
            clip.source = Arc::new(Beat {
                samples,
                sample_rate: clip.source.sample_rate,
            });
        } else {
            clip.range = range;
        }
        self.replace_clips(slot, vec![clip])
    }

    fn mixer(&self, sample_rate: u32) -> Mixer {
        let mut mixer = Mixer::empty(sample_rate);
        for (slot, track) in self.project.tracks.iter().enumerate() {
            if let Some(track) = track {
                mixer.tracks[slot] = Some(track.renderer(&track.clips, sample_rate));
            }
        }
        *mixer.compensation = Compensation::new(mixer.latencies());
        mixer.set_tempo(self.project.bpm);
        mixer
    }

    pub fn export_wav(&mut self, path: &Path) -> Result<()> {
        self.drain_recording();
        let sample_rate = self.active.as_ref().map_or_else(
            || {
                self.project
                    .tracks
                    .iter()
                    .flatten()
                    .find_map(|track| track.clips.first())
                    .map_or(OFFLINE_RATE, |clip| clip.source.sample_rate)
            },
            |active| active.sample_rate,
        );
        let mut mixer = self.mixer(sample_rate);
        if mixer.len() == 0 {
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
        let len = mixer.render_len();
        let mut index = 0;
        while index < len || mixer.has_tail() {
            let mix = mixer.frame(index, None, soloed, None);
            for sample in [mix.0, mix.1] {
                writer.write_sample((sample * 8_388_607.0).round() as i32)?;
            }
            index += 1;
        }
        writer.finalize()?;
        Ok(())
    }

    fn drain_recording(&mut self) {
        let mut ended = false;
        let mut event_error = false;
        if let Some(active) = &mut self.active {
            while let Ok(event) = active.recorded.pop() {
                match event {
                    Capture::Start(id) => {
                        if let Some(slot) = self.capture_pending {
                            if let Some(track) = &self.project.tracks[slot] {
                                debug_assert_eq!(track.id, id);
                            }
                        }
                    }
                    Capture::Stop => ended = true,
                    Capture::Error => {
                        ended = true;
                        event_error = true;
                    }
                }
            }
        }
        if ended {
            if let Some(slot) = self.capture_pending.take() {
                self.finalize_recording(slot, event_error);
            }
        }
    }

    fn finalize_recording(&mut self, slot: usize, event_error: bool) {
        let mut error = None;
        let mut recorded = None;
        if let Some(mut sink) = self.capture_sink.take() {
            let summary: RecordingSummary = sink.finish();
            if let Some(message) = summary.error {
                error = Some(message);
            }
            match Beat::read(&summary.path) {
                Ok(beat) if !beat.samples.is_empty() => recorded = Some(beat),
                Ok(_) => {}
                Err(err) => {
                    if error.is_none() {
                        error = Some(format!(
                            "recording ({} Hz, {} frames): {err}",
                            summary.sample_rate, summary.frames
                        ));
                    }
                }
            }
            let _ = std::fs::remove_file(&summary.path);
        }
        if event_error && error.is_none() {
            error = Some("Recording buffer overflowed — disk could not keep up".into());
        }
        if error.is_some() {
            self.recording_error = true;
        }
        let mut previous = self.project.clone();
        previous.tracks[slot].as_mut().unwrap().clips =
            std::mem::take(&mut self.clips_before_capture);
        let previous_clips = previous.tracks[slot].as_ref().unwrap().clips.clone();
        let changed = if let Some(beat) = recorded {
            let id = ClipId(self.project.next_clip_id);
            self.project.next_clip_id += 1;
            self.project.tracks[slot].as_mut().unwrap().clips =
                vec![Clip::new(id, beat, "Recording")];
            true
        } else {
            self.project.tracks[slot].as_mut().unwrap().clips = previous_clips;
            false
        };
        if changed {
            let renderer = self.active.as_ref().map(|active| {
                let rate = active.sample_rate;
                let track = self.project.tracks[slot].as_ref().unwrap();
                track.renderer(&track.clips, rate)
            });
            if let Some(renderer) = renderer {
                let _ = self.update(Control::Replace(slot, Some(renderer)));
            }
            self.remember(previous);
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
            {
                let active = self.active_mut()?;
                active.send(control)?;
                if let Some(input) = &active.input {
                    input.pause()?;
                }
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(750);
            loop {
                self.drain_recording();
                if self.capture_pending.is_none() || std::time::Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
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
        const COMMAND_CAPACITY: usize = 64;
        let (control, commands) = RingBuffer::new(COMMAND_CAPACITY);
        let (retired, reclaim) = RingBuffer::new((COMMAND_CAPACITY + 1) * (MAX_TRACKS + 1));
        let (microphone, input) = RingBuffer::new((sample_rate as usize / 4).max(1));
        let (recorded, take) = RingBuffer::new(64);
        let (meters, snapshot) = triple_buffer::triple_buffer(&empty_snapshot());
        let (plugin_meters, plugin_snapshot) = triple_buffer::triple_buffer(&[None; MAX_TRACKS]);
        let (waveform, peaks) = triple_buffer::triple_buffer(&None);
        let (spectrum, spectrum_reader) = triple_buffer::triple_buffer(&None);
        let mixer = self.mixer(sample_rate);
        let rack_latencies = mixer.latencies();
        let graph = Graph {
            spectrum: SpectrumTap::new(spectrum),
            tracks: mixer,
            control: commands,
            retired,
            input,
            recorded,
            recording_sink: None,
            meters,
            plugin_meters,
            waveform: LiveWaveform::new(waveform, sample_rate),
            sample_rate,
            cursor: (self.initial_seek * sample_rate as f32).round() as usize,
            playing: false,
            recording: None,
            input_monitoring: self.input_monitoring,
            recording_error: self.recording_error,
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
            rack_latencies,
            recorded: take,
            meters: snapshot,
            plugin_meters: plugin_snapshot,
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
        while let Ok(retired) = self.retired.pop() {
            match retired {
                Retired::Rack(rack) => drop(rack),
                Retired::Compensation(compensation) => drop(compensation),
                Retired::Track(track) => drop(track),
            }
        }
        let mut latencies = self.rack_latencies;
        match &command {
            Control::Replace(slot, next) => {
                latencies[*slot] = next.as_ref().map(|track| track.plugins.latency_samples());
            }
            Control::StartRecord(slot, next, _) => {
                latencies[*slot] = Some(next.plugins.latency_samples());
            }
            Control::MoveClips(tracks) => {
                for (slot, track) in tracks {
                    latencies[*slot] = Some(track.plugins.latency_samples());
                }
            }
            Control::RestoreTracks { tracks, .. } => {
                for (slot, track) in tracks.iter().enumerate() {
                    if let Some(track) = track {
                        latencies[slot] =
                            track.as_ref().map(|track| track.plugins.latency_samples());
                    }
                }
            }
            Control::PluginRack(slot, rack) => {
                latencies[*slot] = Some(rack.latency_samples());
            }
            _ => {}
        }
        let compensation =
            (latencies != self.rack_latencies).then(|| Box::new(Compensation::new(latencies)));
        self.control
            .push(RenderCommand {
                control: command,
                compensation,
            })
            .map_err(|_| "Audio command queue is full")?;
        self.rack_latencies = latencies;
        Ok(())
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
    fn plugin_commands_preserve_order_and_participate_in_undo() -> Result<()> {
        let mut engine = Engine::new();
        let track = TrackId(0);
        for id in [1, 2] {
            engine.send_command(EngineCommand::AddPlugin {
                track,
                id,
                kind: 107,
                params: Vec::new(),
            })?;
        }
        assert!(engine
            .send_command(EngineCommand::ReorderPlugins {
                track,
                order: vec![1, 1],
            })
            .is_err());
        engine.send_command(EngineCommand::ReorderPlugins {
            track,
            order: vec![2, 1],
        })?;
        engine.send_command(EngineCommand::SetPluginEnabled {
            track,
            instance: 2,
            enabled: false,
        })?;
        let snapshot = engine.project_snapshot();
        assert_eq!(snapshot.tracks[0].plugins[0].id, 2);
        assert!(!snapshot.tracks[0].plugins[0].enabled);
        engine.send_command(EngineCommand::Undo)?;
        assert!(engine.project_snapshot().tracks[0].plugins[0].enabled);
        engine.send_command(EngineCommand::Redo)?;
        assert!(!engine.project_snapshot().tracks[0].plugins[0].enabled);
        Ok(())
    }

    #[test]
    fn history_replays_project_edits_and_discards_redo_after_a_new_edit() {
        let mut engine = Engine::new();
        let id = TrackId(8);
        engine
            .send_command(EngineCommand::AddTrack {
                id,
                name: "Test".into(),
                kind: TrackKind::Audio,
            })
            .unwrap();
        engine.send_command(EngineCommand::SetTempo(96.0)).unwrap();
        assert!(engine
            .send_command(EngineCommand::SetTempo(f32::NAN))
            .is_err());

        engine.send_command(EngineCommand::Undo).unwrap();
        assert_eq!(engine.project_snapshot().bpm, 128.0);
        engine.send_command(EngineCommand::Undo).unwrap();
        assert_eq!(engine.track_name(id), None);
        engine.send_command(EngineCommand::Redo).unwrap();
        assert_eq!(engine.track_name(id), Some("Test"));

        engine.send_command(EngineCommand::SetTempo(110.0)).unwrap();
        engine.send_command(EngineCommand::Redo).unwrap();
        assert_eq!(engine.project_snapshot().bpm, 110.0);
    }

    #[test]
    fn seeking_and_edits_follow_the_visible_clip() -> Result<()> {
        let mut engine = Engine::new();
        let id = TrackId(0);
        let slot = engine.slot(id)?;
        let clip_id = engine.allocate_clip_id();
        engine.project.tracks[slot].as_mut().unwrap().clips = vec![Clip::new(
            clip_id,
            Beat {
                samples: (0..5).map(|i| (i as f32 * 0.125, 0.0)).collect(),
                sample_rate: 4,
            },
            "Test",
        )];

        engine.send_command(EngineCommand::Seek(1.0))?;
        assert_eq!(engine.meter_snapshot().playhead_sec, 1.0);
        engine.send_command(EngineCommand::SetClipTrim(id, 0.25, 1.0))?;
        assert_eq!(engine.meter_snapshot().playhead_sec, 0.75);
        assert_eq!(
            engine.clip_waveform(id),
            Some((0.75, vec![0.125, 0.25, 0.375]))
        );
        assert_eq!(
            engine.project.tracks[slot].as_ref().unwrap().clips[0]
                .source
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
    fn split_and_move_preserve_sources_and_mix_on_target_tracks() -> Result<()> {
        let mut engine = Engine::new();
        let source = TrackId(0);
        let target = TrackId(2);
        engine.add_track(target, "Target".into(), TrackKind::Audio)?;
        let clip = engine.allocate_clip_id();
        let slot = engine.slot(source)?;
        engine.replace_clips(
            slot,
            vec![Clip::new(
                clip,
                Beat {
                    samples: vec![(0.125, 0.125), (0.25, 0.25), (0.5, 0.5), (0.625, 0.625)],
                    sample_rate: 48_000,
                },
                "Ramp",
            )],
        )?;
        fn render(engine: &Engine, rate: u32) -> Vec<Frame> {
            let mut mixer = engine.mixer(rate);
            (0..mixer.len())
                .map(|frame| mixer.frame(frame, None, false, None))
                .collect()
        }
        let frames = render(&engine, 44_100);
        assert!(engine.split_clip(source, clip, 0.0).is_err());
        engine.split_clip(source, clip, 2.0 / 48_000.0)?;
        assert_eq!(render(&engine, 44_100), frames);
        let clips = engine.track_clips(source);
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[0].id, clip);
        assert_eq!(clips[1].start_sec, 2.0 / 48_000.0);
        let right = clips[1].id;

        assert!(engine.move_clip(right, TrackId(99), 0.0).is_err());
        assert_eq!(engine.track_clips(source).len(), 2);
        engine.move_clip(right, source, 1.0 / 48_000.0)?;
        assert_eq!(
            render(&engine, 48_000),
            [(0.125, 0.125), (0.75, 0.75), (0.625, 0.625)]
        );

        engine.send_command(EngineCommand::SetTrackGainDb(target, -6.0206))?;
        engine.move_clip(right, target, 4.0 / 48_000.0)?;
        assert_eq!(engine.track_clips(source).len(), 1);
        assert_eq!(engine.track_clips(target)[0].id, right);
        let frames = render(&engine, 48_000);
        assert_eq!(
            &frames[..4],
            &[(0.125, 0.125), (0.25, 0.25), (0.0, 0.0), (0.0, 0.0)]
        );
        assert_eq!(frames.len(), 6);
        assert!((frames[4].0 - 0.25).abs() < 1e-6);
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
        let clip_id = engine.allocate_clip_id();
        engine.project.tracks[slot].as_mut().unwrap().clips = vec![Clip::new(
            clip_id,
            Beat {
                samples: vec![(0.25, 0.75)],
                sample_rate: 48_000,
            },
            "Test",
        )];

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
        let mut params = engine.project.tracks[slot]
            .as_ref()
            .unwrap()
            .settings
            .params;
        params.hpf_hz = 135.0;
        engine.send_command(EngineCommand::SetTrackParams(id, params))?;

        engine.send_command(EngineCommand::SetTrackKind(id, TrackKind::Vocal))?;
        let params = engine.project.tracks[slot]
            .as_ref()
            .unwrap()
            .settings
            .params;
        assert!(!params.bypass);
        assert_eq!(params.hpf_hz, 135.0);

        engine.send_command(EngineCommand::SetTrackKind(id, TrackKind::Audio))?;
        assert!(
            engine.project.tracks[slot]
                .as_ref()
                .unwrap()
                .settings
                .params
                .bypass
        );
        Ok(())
    }

    #[test]
    fn streaming_recording_is_saved_and_autosaved_in_project() -> Result<()> {
        let directory = std::env::temp_dir().join(format!("0xide-record-{}", std::process::id()));
        std::fs::create_dir_all(directory.join("auto"))?;
        let result = (|| {
            let rate = 8_000;
            let mut engine = Engine::new();
            let (sink, mut producer) = RecordingSink::start(rate)?;
            for index in 0..1_000 {
                let sample = index as f32 / 4_000.0;
                if producer.push((sample, -sample)).is_err() {
                    return Err("recording ring overflowed in test".into());
                }
            }
            drop(producer);
            engine.capture_sink = Some(sink);
            engine.clips_before_capture = engine.project.tracks[1].as_ref().unwrap().clips.clone();
            engine.finalize_recording(1, false);
            assert!(!engine.recording_error);
            let track = engine.project.tracks[1].as_ref().unwrap();
            assert_eq!(track.clips.len(), 1);
            assert_eq!(track.clips[0].source.samples.len(), 1_000);
            assert_eq!(track.clips[0].source.sample_rate, rate);
            assert_eq!(engine.analysis_input(TrackId(1))?.0, rate);

            let project = directory.join("project.0x");
            engine.save_project(&project)?;
            let autosave = engine.autosave_project(&directory.join("auto/project.0x"))?;
            autosave.join().unwrap()?;

            let mut loaded = Engine::new();
            loaded.load_project(&project)?;
            assert_eq!(
                loaded.project.tracks[1].as_ref().unwrap().clips[0]
                    .source
                    .samples
                    .len(),
                1_000
            );
            let mut auto = Engine::new();
            auto.load_project(&directory.join("auto/project.0x"))?;
            assert_eq!(
                auto.project.tracks[1].as_ref().unwrap().clips[0]
                    .source
                    .samples
                    .len(),
                1_000
            );
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&directory);
        result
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

    #[test]
    fn undo_group_coalesces_200_slider_updates_into_single_step_preserving_prior_history(
    ) -> Result<()> {
        let mut engine = Engine::new();
        let initial_bpm = engine.project_snapshot().bpm;
        let initial_gain = engine.project_snapshot().tracks[0].gain;

        // Prior history entry that must survive a 200-update drag
        engine.send_command(EngineCommand::SetTempo(135.0))?;
        assert!((engine.project_snapshot().bpm - 135.0).abs() < 1e-4);

        // Simulate a 200-update slider drag ending at -6.0 dB
        engine.send_command(EngineCommand::BeginUndoGroup)?;
        for i in 1..=200 {
            let db = -26.0 + (i as f32) * 0.1;
            engine.send_command(EngineCommand::SetTrackGainDb(TrackId(0), db))?;
        }
        engine.send_command(EngineCommand::EndUndoGroup)?;

        // Live gain reflects the final dragged value
        let after_drag_gain = engine.project_snapshot().tracks[0].gain;
        assert!((after_drag_gain - initial_gain).abs() > 1e-3);

        // Single Undo reverts the entire 200-update drag
        engine.send_command(EngineCommand::Undo)?;
        assert!((engine.project_snapshot().tracks[0].gain - initial_gain).abs() < 1e-6);
        assert!((engine.project_snapshot().bpm - 135.0).abs() < 1e-4);

        // Prior history entry is still intact
        engine.send_command(EngineCommand::Undo)?;
        assert!((engine.project_snapshot().bpm - initial_bpm).abs() < 1e-4);
        Ok(())
    }
}
