use dsp::plugins::{PluginMeter, PluginRack};
use dsp::{Delay, Device, Reverb, VocalChain, DEFAULT_ORDER, SPECTRUM_FFT_SIZE};
use rtrb::{Consumer, Producer};
use shared::plugins::{PluginInstanceId, MAX_PLUGIN_INSTANCES, MAX_PLUGIN_PARAMS};
use shared::{
    MeterSnapshot, TrackId, TrackMeter, VocalChainParams, WaveformPeaks, MAX_TRACKS,
    MAX_WAVEFORM_PEAKS,
};

use crate::{empty_snapshot, Frame};

pub(crate) enum Control {
    Play,
    Stop,
    Seek(f32),
    Tempo(f32),
    StartRecord(usize, Box<RenderTrack>, Producer<Frame>),
    InputMonitoring(bool),
    StopRecord,
    Replace(usize, Option<Box<RenderTrack>>),
    MoveClips([(usize, Box<RenderTrack>); 2]),
    Settings(usize, Settings),
    PluginRack(usize, PluginRack),
    PluginParams(usize, PluginInstanceId, [f32; MAX_PLUGIN_PARAMS], usize),
    RestoreTracks {
        tracks: [Option<Option<Box<RenderTrack>>>; MAX_TRACKS],
        reset_transport: bool,
        bpm: f32,
    },
}

pub(crate) struct RenderCommand {
    pub(crate) control: Control,
    pub(crate) compensation: Option<Box<Compensation>>,
}

pub(crate) enum Retired {
    Track(Box<RenderTrack>),
    Rack(PluginRack),
    Compensation(Box<Compensation>),
}

pub(crate) enum Capture {
    Start(TrackId),
    Stop,
    Error,
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Settings {
    pub(crate) params: VocalChainParams,
    #[serde(with = "crate::persistence::device_order")]
    pub(crate) order: [Device; 5],
    pub(crate) device_enabled: [bool; 7],
    pub(crate) gain: f32,
    pub(crate) reverb_send: f32,
    pub(crate) delay_send: f32,
    pub(crate) enabled: bool,
    pub(crate) mute: bool,
    pub(crate) solo: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            params: VocalChainParams {
                bypass: true,
                ..VocalChainParams::default()
            },
            order: DEFAULT_ORDER,
            device_enabled: [false; 7],
            gain: 1.0,
            reverb_send: 0.0,
            delay_send: 0.0,
            enabled: true,
            mute: false,
            solo: false,
        }
    }
}

pub(crate) struct RenderTrack {
    id: TrackId,
    pub(crate) frames: Vec<Frame>,
    pub(crate) frame_len: usize,
    clips: Vec<(usize, Vec<Frame>)>,
    pub(crate) settings: Settings,
    pub(crate) chain: VocalChain,
    pub(crate) plugins: PluginRack,
    meter: TrackMeter,
    current_gain: f32,
    gain_step: f32,
    gain_frames_remaining: u32,
}

impl RenderTrack {
    pub(crate) fn new(id: TrackId, frames: Vec<Frame>, settings: Settings, rate: u32) -> Self {
        let mut chain = VocalChain::new(rate as f32);
        chain.set_params(&settings.params);
        chain.set_order(&settings.order);
        chain.set_device_mask(settings.device_enabled);
        Self {
            id,
            frame_len: frames.len(),
            clips: Vec::new(),
            frames,
            settings,
            chain,
            plugins: PluginRack::new(rate as f32),
            current_gain: settings.gain,
            gain_step: 0.0,
            gain_frames_remaining: 0,
            meter: TrackMeter {
                id,
                ..TrackMeter::default()
            },
        }
    }
    pub(crate) fn set_clips(&mut self, clips: Vec<(usize, Vec<Frame>)>) {
        self.frame_len = clips
            .iter()
            .map(|(start, frames)| start + frames.len())
            .max()
            .unwrap_or(0);
        self.clips = clips;
    }

    fn frame_at(&self, index: usize) -> Frame {
        if let Some(frame) = self.frames.get(index) {
            return *frame;
        }
        let mut frame = (0.0, 0.0);
        for (start, frames) in &self.clips {
            if let Some(sample) = index
                .checked_sub(*start)
                .and_then(|offset| frames.get(offset))
            {
                frame.0 += sample.0;
                frame.1 += sample.1;
            }
        }
        frame
    }
}

#[derive(Default)]
struct TrackDelay {
    frames: Vec<Frame>,
    cursor: usize,
}

impl TrackDelay {
    fn process(&mut self, frame: Frame) -> Frame {
        if self.frames.is_empty() {
            return frame;
        }
        let delayed = std::mem::replace(&mut self.frames[self.cursor], frame);
        self.cursor = (self.cursor + 1) % self.frames.len();
        delayed
    }
}

pub(crate) struct Compensation {
    delays: [TrackDelay; MAX_TRACKS],
    latency: usize,
}

impl Compensation {
    pub(crate) fn new(latencies: [Option<u32>; MAX_TRACKS]) -> Self {
        let latency = latencies.iter().flatten().copied().max().unwrap_or(0) as usize;
        Self {
            delays: latencies.map(|value| TrackDelay {
                frames: vec![(0.0, 0.0); value.map_or(0, |value| latency - value as usize)],
                cursor: 0,
            }),
            latency,
        }
    }

    fn reset(&mut self) {
        for delay in &mut self.delays {
            delay.frames.fill((0.0, 0.0));
            delay.cursor = 0;
        }
    }
}

pub(crate) struct Mixer {
    pub(crate) tracks: [Option<Box<RenderTrack>>; MAX_TRACKS],
    pub(crate) compensation: Box<Compensation>,
    bpm: f32,
    reverb: Reverb,
    delay: Delay,
    tail_frames: u32,
    tail_remaining: u32,
}

#[cfg(test)]
impl From<Control> for RenderCommand {
    fn from(control: Control) -> Self {
        Self {
            control,
            compensation: None,
        }
    }
}

impl Mixer {
    pub(crate) fn empty(sample_rate: u32) -> Self {
        let mut reverb = Reverb::new(sample_rate as f32);
        reverb.set(0.65, 0.45, 1.0);
        let mut delay = Delay::new(sample_rate as f32);
        delay.set(250.0, 0.35, 1.0);
        Self {
            tracks: std::array::from_fn(|_| None),
            compensation: Box::new(Compensation::new([None; MAX_TRACKS])),
            bpm: 128.0,
            reverb,
            delay,
            tail_frames: sample_rate.saturating_mul(3),
            tail_remaining: 0,
        }
    }

    pub(crate) fn has_tail(&self) -> bool {
        self.tail_remaining > 0
    }

    pub(crate) fn set_tempo(&mut self, bpm: f32) {
        self.bpm = bpm;
        for track in self.tracks.iter_mut().flatten() {
            track.plugins.set_tempo_bpm(bpm);
        }
    }

    pub(crate) fn latencies(&self) -> [Option<u32>; MAX_TRACKS] {
        std::array::from_fn(|slot| {
            self.tracks[slot]
                .as_ref()
                .map(|track| track.plugins.latency_samples())
        })
    }

    pub(crate) fn render_len(&self) -> usize {
        self.len().saturating_add(self.compensation.latency)
    }

    pub(crate) fn len(&self) -> usize {
        self.tracks
            .iter()
            .flatten()
            .map(|track| track.frame_len)
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn soloed(&self) -> bool {
        self.tracks
            .iter()
            .flatten()
            .any(|t| t.settings.enabled && !t.settings.mute && t.settings.solo)
    }

    pub(crate) fn frame(
        &mut self,
        index: usize,
        hidden_slot: Option<usize>,
        soloed: bool,
        recording_input: Option<(usize, f32)>,
    ) -> Frame {
        let mut mix = (0.0, 0.0);
        let mut reverb_in = (0.0, 0.0);
        let mut delay_in = (0.0, 0.0);
        for (slot, track) in self.tracks.iter_mut().enumerate() {
            let Some(track) = track else { continue };
            let settings = track.settings;
            if track.gain_frames_remaining > 0 {
                track.gain_frames_remaining -= 1;
                track.current_gain = if track.gain_frames_remaining == 0 {
                    settings.gain
                } else {
                    track.current_gain + track.gain_step
                };
            }
            if hidden_slot == Some(slot) {
                continue;
            }
            let live_recording = recording_input
                .filter(|(rec_slot, _)| *rec_slot == slot)
                .map(|(_, sample)| (sample, sample));
            let has_audio = index < track.frame_len || live_recording.is_some();
            let (left, right) = live_recording.unwrap_or_else(|| {
                if index < track.frame_len {
                    track.frame_at(index)
                } else {
                    (0.0, 0.0)
                }
            });
            let (left, right) = track.chain.process_frame(left, right);
            let frame = track.plugins.process_frame(left, right);
            let (left, right) = self.compensation.delays[slot].process(frame);
            if settings.enabled && !settings.mute && (!soloed || settings.solo) {
                let left = left * track.current_gain;
                let right = right * track.current_gain;
                mix.0 += left;
                mix.1 += right;
                if has_audio || self.compensation.latency != 0 {
                    reverb_in.0 += left * settings.reverb_send;
                    reverb_in.1 += right * settings.reverb_send;
                    delay_in.0 += left * settings.delay_send;
                    delay_in.1 += right * settings.delay_send;
                }
                track.meter.peak_l = track.meter.peak_l.max(left.abs());
                track.meter.peak_r = track.meter.peak_r.max(right.abs());
            }
        }
        if reverb_in != (0.0, 0.0) || delay_in != (0.0, 0.0) {
            self.tail_remaining = self.tail_frames;
        } else if self.has_tail() {
            self.tail_remaining -= 1;
            if !self.has_tail() {
                self.reverb.reset();
                self.delay.reset();
            }
        }
        if self.has_tail() {
            let reverb = self.reverb.process(reverb_in.0, reverb_in.1);
            let delay = self.delay.process(delay_in.0, delay_in.1);
            mix.0 += reverb.0 + delay.0;
            mix.1 += reverb.1 + delay.1;
        }
        (mix.0.clamp(-1.0, 1.0), mix.1.clamp(-1.0, 1.0))
    }

    fn reset(&mut self) {
        self.compensation.reset();
        if self.has_tail() {
            self.reverb.reset();
            self.delay.reset();
            self.tail_remaining = 0;
        }
        for track in self.tracks.iter_mut().flatten() {
            track.chain.reset();
            let mut ids = [0; MAX_PLUGIN_INSTANCES];
            let count = track.plugins.len();
            for (slot, id) in track.plugins.ids().enumerate() {
                ids[slot] = id;
            }
            for id in &ids[..count] {
                let _ = track.plugins.reset(*id);
            }
            track.current_gain = track.settings.gain;
            track.gain_frames_remaining = 0;
        }
    }
}

pub(crate) struct LiveWaveform {
    output: triple_buffer::Input<Option<WaveformPeaks>>,
    take: Option<WaveformPeaks>,
    changed: bool,
    sample_rate: u32,
}

impl LiveWaveform {
    pub(crate) fn new(
        output: triple_buffer::Input<Option<WaveformPeaks>>,
        sample_rate: u32,
    ) -> Self {
        Self {
            output,
            take: None,
            changed: false,
            sample_rate,
        }
    }

    fn start(&mut self, track: TrackId) {
        self.take = Some(WaveformPeaks {
            track,
            peaks: [0.0; MAX_WAVEFORM_PEAKS],
            len: 0,
            frames_per_peak: 256,
            frame_count: 0,
            sample_rate: self.sample_rate,
            done: false,
        });
        self.changed = true;
    }

    fn add(&mut self, sample: f32) {
        let take = self.take.as_mut().unwrap();
        let mut bin = (take.frame_count / take.frames_per_peak) as usize;
        if bin == MAX_WAVEFORM_PEAKS {
            for index in 0..MAX_WAVEFORM_PEAKS / 2 {
                take.peaks[index] = take.peaks[index * 2].max(take.peaks[index * 2 + 1]);
            }
            take.peaks[MAX_WAVEFORM_PEAKS / 2..].fill(0.0);
            take.frames_per_peak *= 2;
            bin /= 2;
        }
        take.peaks[bin] = take.peaks[bin].max(sample.abs());
        take.len = bin + 1;
        take.frame_count += 1;
        self.changed = true;
    }

    fn finish(&mut self) {
        if let Some(take) = &mut self.take {
            take.done = true;
            self.changed = true;
        }
    }

    fn clear_track(&mut self, id: TrackId) {
        if self.take.as_ref().is_some_and(|take| take.track == id) {
            self.take = None;
            self.changed = true;
        }
    }

    fn publish(&mut self) {
        if self.changed {
            self.output.write(self.take);
            self.changed = false;
        }
    }
}

pub(crate) struct SpectrumTap {
    output: triple_buffer::Input<Option<[f32; SPECTRUM_FFT_SIZE]>>,
    block: [f32; SPECTRUM_FFT_SIZE],
    len: usize,
}

impl SpectrumTap {
    pub(crate) fn new(output: triple_buffer::Input<Option<[f32; SPECTRUM_FFT_SIZE]>>) -> Self {
        Self {
            output,
            block: [0.0; SPECTRUM_FFT_SIZE],
            len: 0,
        }
    }

    fn push(&mut self, frame: Frame) {
        self.block[self.len] = (frame.0 + frame.1) * 0.5;
        self.len += 1;
        if self.len == self.block.len() {
            self.output.write(Some(self.block));
            self.len = 0;
        }
    }

    fn clear(&mut self) {
        self.len = 0;
        self.output.write(None);
    }
}

type TrackPluginMeters = [Option<(PluginInstanceId, PluginMeter)>; MAX_PLUGIN_INSTANCES];
pub(crate) type PluginMeters = [Option<(TrackId, TrackPluginMeters)>; MAX_TRACKS];

pub(crate) struct Graph {
    pub(crate) spectrum: SpectrumTap,
    pub(crate) tracks: Mixer,
    pub(crate) control: Consumer<RenderCommand>,
    pub(crate) retired: Producer<Retired>,
    pub(crate) input: Consumer<f32>,
    pub(crate) recorded: Producer<Capture>,
    pub(crate) recording_sink: Option<Producer<Frame>>,
    pub(crate) meters: triple_buffer::Input<MeterSnapshot>,
    pub(crate) plugin_meters: triple_buffer::Input<PluginMeters>,
    pub(crate) waveform: LiveWaveform,
    pub(crate) sample_rate: u32,
    pub(crate) cursor: usize,
    pub(crate) playing: bool,
    pub(crate) recording: Option<usize>,
    pub(crate) input_monitoring: bool,
    pub(crate) recording_error: bool,
}

impl Graph {
    fn finish_recording(&mut self) {
        if self.recording.take().is_some() {
            self.recording_sink = None;
            let _ = self.recorded.push(Capture::Stop);
            self.waveform.finish();
        }
    }

    pub(crate) fn render<T: cpal::Sample + cpal::FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
    ) {
        // Leave commands queued when the control thread has not reclaimed old tracks.
        let mut propagate_tempo = false;
        while self.retired.slots() > MAX_TRACKS {
            let Ok(RenderCommand {
                control,
                compensation,
            }) = self.control.pop()
            else {
                break;
            };
            if let Some(compensation) = compensation {
                let old = std::mem::replace(&mut self.tracks.compensation, compensation);
                let _ = self.retired.push(Retired::Compensation(old));
            }
            propagate_tempo |= matches!(
                &control,
                Control::Tempo(_)
                    | Control::StartRecord(..)
                    | Control::Replace(..)
                    | Control::MoveClips(..)
                    | Control::RestoreTracks { .. }
                    | Control::PluginRack(..)
            );
            match control {
                Control::Tempo(bpm) => self.tracks.bpm = bpm,
                Control::Play => self.playing = true,
                Control::Stop => {
                    self.playing = false;
                    self.finish_recording();
                    self.cursor = 0;
                    self.tracks.reset();
                    self.spectrum.clear();
                }
                Control::Seek(seconds) => {
                    let frame = (f64::from(seconds) * f64::from(self.sample_rate)).round() as usize;
                    self.cursor = frame.min(self.tracks.len());
                    self.tracks.reset();
                    self.spectrum.clear();
                }
                Control::StartRecord(slot, track, sink) => {
                    for _ in 0..self.input.slots() {
                        let _ = self.input.pop();
                    }
                    let id = track.id;
                    if let Some(old) = self.tracks.tracks[slot].replace(track) {
                        let _ = self.retired.push(Retired::Track(old));
                    }
                    let _ = self.recorded.push(Capture::Start(id));
                    self.recording = Some(slot);
                    self.recording_sink = Some(sink);
                    self.recording_error = false;
                    self.waveform.start(id);
                    self.playing = true;
                    self.cursor = 0;
                    self.tracks.reset();
                    self.spectrum.clear();
                }
                Control::InputMonitoring(enabled) => self.input_monitoring = enabled,
                Control::StopRecord => self.finish_recording(),
                Control::Replace(slot, next) => {
                    if let Some(old) = std::mem::replace(&mut self.tracks.tracks[slot], next) {
                        self.waveform.clear_track(old.id);
                        let _ = self.retired.push(Retired::Track(old));
                    }
                }
                Control::MoveClips(tracks) => {
                    for (slot, next) in tracks {
                        if let Some(old) = self.tracks.tracks[slot].replace(next) {
                            self.waveform.clear_track(old.id);
                            let _ = self.retired.push(Retired::Track(old));
                        }
                    }
                }
                Control::RestoreTracks {
                    tracks,
                    reset_transport,
                    bpm,
                } => {
                    self.tracks.bpm = bpm;
                    for (slot, next) in tracks.into_iter().enumerate() {
                        if let Some(next) = next {
                            if let Some(old) =
                                std::mem::replace(&mut self.tracks.tracks[slot], next)
                            {
                                self.waveform.clear_track(old.id);
                                let _ = self.retired.push(Retired::Track(old));
                            }
                        }
                    }
                    if reset_transport {
                        self.playing = false;
                        self.cursor = 0;
                        self.tracks.reset();
                        self.spectrum.clear();
                    } else {
                        self.cursor = self.cursor.min(self.tracks.len());
                    }
                }
                Control::PluginParams(slot, id, params, len) => {
                    if let Some(track) = &mut self.tracks.tracks[slot] {
                        if track.plugins.ids().any(|instance| instance == id) {
                            let _ = track.plugins.set_params(id, &params[..len]);
                        }
                    }
                }
                Control::PluginRack(slot, mut rack) => {
                    if let Some(track) = &mut self.tracks.tracks[slot] {
                        std::mem::swap(&mut track.plugins, &mut rack);
                    }
                    let _ = self.retired.push(Retired::Rack(rack));
                }
                Control::Settings(slot, settings) => {
                    if let Some(track) = &mut self.tracks.tracks[slot] {
                        if track.settings.params != settings.params {
                            track.chain.set_params(&settings.params);
                        }
                        if track.settings.order != settings.order {
                            track.chain.set_order(&settings.order);
                        }
                        if track.settings.device_enabled != settings.device_enabled {
                            track.chain.set_device_mask(settings.device_enabled);
                        }
                        if track.settings.gain != settings.gain {
                            // Ramp over 5 ms, including when a new value interrupts a ramp.
                            let frames = (self.sample_rate / 200).max(1);
                            track.gain_step = (settings.gain - track.current_gain) / frames as f32;
                            track.gain_frames_remaining = frames;
                        }
                        track.settings = settings;
                    }
                }
            }
        }

        if propagate_tempo {
            self.tracks.set_tempo(self.tracks.bpm);
        }

        let seconds = (data.len() / channels) as f32 / self.sample_rate as f32;
        let decay = 10.0_f32.powf(-seconds);
        for track in self.tracks.tracks.iter_mut().flatten() {
            track.meter.peak_l *= decay;
            track.meter.peak_r *= decay;
            track.meter.peak_hold *= 10.0_f32.powf(-seconds * 0.2);
        }

        let soloed = self.tracks.soloed();
        let clip_len = self.tracks.render_len();
        for output in data.chunks_exact_mut(channels) {
            let input = self.input.pop().unwrap_or(0.0);
            let mut mixed = (0.0, 0.0);
            if self.playing {
                let mut hidden_slot = None;
                let mut recording_input = None;
                if let Some(slot) = self.recording {
                    let pushed = self
                        .recording_sink
                        .as_mut()
                        .is_some_and(|sink| sink.push((input, input)).is_ok());
                    if pushed {
                        self.waveform.add(input);
                        if self.input_monitoring {
                            recording_input = Some((slot, input));
                        } else {
                            hidden_slot = Some(slot);
                        }
                    } else {
                        self.recording = None;
                        self.recording_sink = None;
                        self.recording_error = true;
                        self.waveform.finish();
                        let _ = self.recorded.push(Capture::Error);
                    }
                }
                mixed = self
                    .tracks
                    .frame(self.cursor, hidden_slot, soloed, recording_input);
                self.spectrum.push(mixed);
                self.cursor += 1;
                if self.recording.is_none() && self.cursor >= clip_len && !self.tracks.has_tail() {
                    self.playing = false;
                    self.cursor = 0;
                    self.tracks.reset();
                }
            }
            if channels == 1 {
                output[0] = T::from_sample((mixed.0 + mixed.1) * 0.5);
            } else {
                output[0] = T::from_sample(mixed.0);
                output[1] = T::from_sample(mixed.1);
                output[2..].fill(T::from_sample(0.0));
            }
        }

        let mut snapshot = empty_snapshot();
        for track in self.tracks.tracks.iter_mut().flatten() {
            let meter = &mut track.meter;
            meter.peak_hold = meter.peak_hold.max(meter.peak_l.max(meter.peak_r));
            snapshot.tracks[usize::from(snapshot.track_count)] = *meter;
            snapshot.track_count += 1;
            match track.id {
                TrackId(0) => {
                    snapshot.beat_peak_l = meter.peak_l;
                    snapshot.beat_peak_r = meter.peak_r;
                }
                TrackId(1) => {
                    snapshot.vocal_peak_l = meter.peak_l;
                    snapshot.vocal_peak_r = meter.peak_r;
                    snapshot.comp_gr_db = track.chain.meters().comp_gr_db;
                }
                _ => {}
            }
        }
        snapshot.playhead_sec = self.cursor as f32 / self.sample_rate as f32;
        snapshot.is_playing = self.playing;
        snapshot.is_recording = self.recording.is_some();
        snapshot.recording_error = self.recording_error;
        self.meters.write(snapshot);
        let mut plugin_snapshot = [None; MAX_TRACKS];
        for (index, track) in self.tracks.tracks.iter().enumerate() {
            if let Some(track) = track {
                let mut meters = [None; MAX_PLUGIN_INSTANCES];
                for (slot, id) in track.plugins.ids().enumerate() {
                    meters[slot] = track.plugins.meter(id).map(|meter| (id, meter));
                }
                plugin_snapshot[index] = Some((track.id, meters));
            }
        }
        self.plugin_meters.write(plugin_snapshot);
        self.waveform.publish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    #[test]
    fn compensation_aligns_dry_audio_with_a_delayed_track() {
        let mut mixer = Mixer::empty(48_000);
        use shared::plugins::{default_params, descriptor, PLUGIN_KIND_PITCH_CORRECT};

        for (slot, amplitude) in [0.25, 0.5].into_iter().enumerate() {
            mixer.tracks[slot] = Some(Box::new(RenderTrack::new(
                TrackId(slot as u32),
                vec![(amplitude, amplitude)],
                Settings::default(),
                48_000,
            )));
        }
        let kind = PLUGIN_KIND_PITCH_CORRECT;
        let mut params = default_params(kind).unwrap();
        let mix_index = descriptor(kind)
            .unwrap()
            .params
            .iter()
            .position(|param| param.key == "mix")
            .unwrap();
        params[mix_index] = 0.0;
        let rack = &mut mixer.tracks[1].as_mut().unwrap().plugins;
        rack.add(1, dsp::plugins::create_plugin(kind, &params).unwrap())
            .unwrap();
        let latency = rack.latency_samples() as usize;
        assert_eq!(latency, 1023);
        *mixer.compensation = Compensation::new(mixer.latencies());
        assert_eq!(mixer.render_len(), latency + 1);
        for index in 0..latency {
            assert_eq!(mixer.frame(index, None, false, None), (0.0, 0.0));
        }
        assert_eq!(mixer.frame(latency, None, false, None), (0.75, 0.75));
    }

    #[test]
    fn aux_delay_receives_post_fader_audio_and_renders_after_clip_end() {
        let rate = 48_000;
        let mut mixer = Mixer::empty(rate);
        let settings = Settings {
            gain: 0.5,
            delay_send: 0.5,
            ..Settings::default()
        };
        mixer.tracks[0] = Some(Box::new(RenderTrack::new(
            TrackId(0),
            vec![(0.5, 0.0)],
            settings,
            rate,
        )));

        assert_eq!(mixer.frame(0, None, false, None), (0.25, 0.0));
        assert!(mixer.has_tail());
        for index in 1..12_000 {
            assert_eq!(mixer.frame(index, None, false, None), (0.0, 0.0));
        }
        assert_eq!(mixer.frame(12_000, None, false, None), (0.125, 0.0));
        mixer.reset();
        assert!(!mixer.has_tail());
        assert_eq!(mixer.frame(0, None, true, None), (0.0, 0.0));
        assert!(!mixer.has_tail());
    }

    struct TestGraph {
        graph: Graph,
        commands: rtrb::Producer<RenderCommand>,
        microphone: rtrb::Producer<f32>,
        take: rtrb::Consumer<Capture>,
        snapshot: triple_buffer::Output<MeterSnapshot>,
        peaks: triple_buffer::Output<Option<WaveformPeaks>>,
    }

    #[test]
    fn new_racks_receive_live_and_restored_tempo() {
        use std::sync::{
            atomic::{AtomicU32, Ordering},
            Arc,
        };

        struct ObserveTempo(Arc<AtomicU32>);

        impl dsp::plugins::DspPlugin for ObserveTempo {
            fn prepare(&mut self, _: f32) {}
            fn reset(&mut self) {}
            fn set_params(&mut self, _: &[f32]) {}
            fn process_frame(&mut self, left: f32, right: f32) -> Frame {
                (left, right)
            }
            fn set_tempo_bpm(&mut self, bpm: f32) {
                self.0.store(bpm.to_bits(), Ordering::Relaxed);
            }
            fn latency_samples(&self) -> u32 {
                0
            }
            fn meter(&self) -> PluginMeter {
                PluginMeter::default()
            }
        }

        let mut fixture = test_graph();
        let observed = Arc::new(AtomicU32::new(0));
        let mut rack = PluginRack::new(48_000.0);
        rack.add(1, Box::new(ObserveTempo(observed.clone())))
            .unwrap();
        assert!(fixture.commands.push(Control::Tempo(150.0).into()).is_ok());
        assert!(fixture
            .commands
            .push(Control::PluginRack(0, rack).into())
            .is_ok());
        fixture.graph.render(&mut [0.0_f32; 2], 2);
        assert_eq!(f32::from_bits(observed.load(Ordering::Relaxed)), 150.0);

        let restore = Control::RestoreTracks {
            tracks: std::array::from_fn(|_| None),
            reset_transport: false,
            bpm: 96.0,
        };
        assert!(fixture.commands.push(restore.into()).is_ok());
        fixture.graph.render(&mut [0.0_f32; 2], 2);
        assert_eq!(f32::from_bits(observed.load(Ordering::Relaxed)), 96.0);
    }

    fn test_graph() -> TestGraph {
        let (commands, control) = RingBuffer::new(16);
        let (microphone, input) = RingBuffer::new(16);
        let (recorded, take) = RingBuffer::new(16);
        let (meters, snapshot) = triple_buffer::triple_buffer(&empty_snapshot());
        let (waveform, peaks) = triple_buffer::triple_buffer(&None);
        let (retired, _reclaimed) = RingBuffer::new(MAX_TRACKS + 8);
        let mut tracks = Mixer::empty(48_000);
        tracks.tracks[0] = Some(Box::new(RenderTrack::new(
            TrackId(0),
            vec![(0.25, 0.25)],
            Settings::default(),
            48_000,
        )));
        tracks.tracks[1] = Some(Box::new(RenderTrack::new(
            TrackId(1),
            Vec::new(),
            Settings::default(),
            48_000,
        )));
        let (spectrum, _) = triple_buffer::triple_buffer(&None);
        let graph = Graph {
            spectrum: SpectrumTap::new(spectrum),
            tracks,
            retired,
            control,
            input,
            recorded,
            recording_sink: None,
            meters,
            plugin_meters: triple_buffer::triple_buffer(&[None; MAX_TRACKS]).0,
            waveform: LiveWaveform::new(waveform, 48_000),
            sample_rate: 48_000,
            recording_error: false,
            cursor: 0,
            playing: false,
            recording: None,
            input_monitoring: false,
        };
        TestGraph {
            graph,
            commands,
            microphone,
            take,
            snapshot,
            peaks,
        }
    }

    #[test]
    fn capture_streams_frames_to_ring_and_monitors_input() {
        let TestGraph {
            mut graph,
            mut commands,
            mut microphone,
            mut take,
            mut snapshot,
            mut peaks,
        } = test_graph();
        let (record_sink, mut recorded_frames) = RingBuffer::<Frame>::new(16);
        let capture = RenderTrack::new(TrackId(1), Vec::new(), Settings::default(), 48_000);
        assert!(commands
            .push((Control::StartRecord(1, Box::new(capture), record_sink)).into())
            .is_ok());
        let mut output = [0.0_f32; 2];
        graph.render(&mut output, 2);
        assert!(snapshot.read().is_recording);
        assert_eq!(output, [0.25, 0.25]);
        assert_eq!(peaks.read().unwrap().frame_count, 1);
        assert!(matches!(take.pop().unwrap(), Capture::Start(TrackId(1))));
        assert_eq!(recorded_frames.pop(), Ok((0.0, 0.0)));

        microphone.push(0.5).unwrap();
        graph.render(&mut output, 2);
        assert_eq!(output, [0.0, 0.0]);
        assert_eq!(recorded_frames.pop(), Ok((0.5, 0.5)));
        assert_eq!(peaks.read().unwrap().frame_count, 2);

        assert!(commands
            .push((Control::InputMonitoring(true)).into())
            .is_ok());
        microphone.push(0.25).unwrap();
        graph.render(&mut output, 2);
        assert_eq!(output, [0.25, 0.25]);
        assert_eq!(recorded_frames.pop(), Ok((0.25, 0.25)));
        assert_eq!(peaks.read().unwrap().frame_count, 3);
        assert!(!snapshot.read().recording_error);

        assert!(commands.push((Control::Stop).into()).is_ok());
        graph.render(&mut output, 2);
        assert!(matches!(take.pop().unwrap(), Capture::Stop));
        assert!(!snapshot.read().is_recording);
        assert!(peaks.read().unwrap().done);
    }

    #[test]
    fn capture_overflow_sets_error_and_stops_recording() {
        let TestGraph {
            mut graph,
            mut commands,
            microphone,
            mut take,
            mut snapshot,
            mut peaks,
        } = test_graph();
        drop(microphone);
        let (record_sink, _recorded_frames) = RingBuffer::<Frame>::new(2);
        let capture = RenderTrack::new(TrackId(1), Vec::new(), Settings::default(), 48_000);
        assert!(commands
            .push((Control::StartRecord(1, Box::new(capture), record_sink)).into())
            .is_ok());
        let mut output = [0.0_f32; 2];
        graph.render(&mut output, 2);
        assert!(matches!(take.pop().unwrap(), Capture::Start(TrackId(1))));
        graph.render(&mut output, 2);
        assert!(!snapshot.read().recording_error);
        graph.render(&mut output, 2);
        assert!(matches!(take.pop().unwrap(), Capture::Error));
        assert!(snapshot.read().recording_error);
        assert!(!snapshot.read().is_recording);
        assert!(peaks.read().unwrap().done);
    }

    #[test]
    fn gain_ramp_smooths_steps() {
        let mut mixer = Mixer::empty(48_000);
        let settings = Settings::default();
        mixer.tracks[0] = Some(Box::new(RenderTrack::new(
            TrackId(0),
            vec![(0.5, 0.5); 512],
            settings,
            48_000,
        )));
        assert_eq!(mixer.frame(0, None, false, None), (0.5, 0.5));
        {
            let track = mixer.tracks[0].as_mut().unwrap();
            let ramp_frames = 240u32;
            track.gain_step = (0.0 - track.current_gain) / ramp_frames as f32;
            track.gain_frames_remaining = ramp_frames;
            track.settings.gain = 0.0;
        }
        let mut levels = Vec::new();
        for _ in 0..240 {
            levels.push(mixer.frame(0, None, false, None).0);
        }
        assert!((levels[0] - 0.5 * (239.0 / 240.0)).abs() < 1e-6);
        assert!(levels.windows(2).all(|pair| pair[0] >= pair[1]));
        assert_eq!(*levels.last().unwrap(), 0.0);
    }
}

#[cfg(test)]
#[test]
fn live_waveform_compacts_across_the_full_take() {
    let (writer, mut reader) = triple_buffer::triple_buffer(&None);
    let mut waveform = LiveWaveform::new(writer, 48_000);
    waveform.start(TrackId(1));
    for index in 0..=MAX_WAVEFORM_PEAKS * 256 {
        let sample = match index {
            256 => -0.75,
            n if n == MAX_WAVEFORM_PEAKS * 256 => 0.5,
            _ => 0.0,
        };
        waveform.add(sample);
    }
    waveform.publish();
    let take = reader.read().unwrap();
    assert_eq!(take.frames_per_peak, 512);
    assert_eq!(take.len, MAX_WAVEFORM_PEAKS / 2 + 1);
    assert_eq!(take.peaks[0], 0.75);
    assert_eq!(take.peaks[take.len - 1], 0.5);
    assert!(!take.done);
}
