use dsp::{Delay, Device, Reverb, VocalChain, DEFAULT_ORDER, SPECTRUM_FFT_SIZE};
use rtrb::{Consumer, Producer};
use shared::{
    MeterSnapshot, TrackId, TrackMeter, VocalChainParams, WaveformPeaks, MAX_TRACKS,
    MAX_WAVEFORM_PEAKS,
};

use crate::{empty_snapshot, Frame};

pub(crate) enum Control {
    Play,
    Stop,
    Seek(f32),
    StartRecord(usize, Box<RenderTrack>),
    InputMonitoring(bool),
    StopRecord,
    Replace(usize, Option<Box<RenderTrack>>),
    MoveClips([(usize, Box<RenderTrack>); 2]),
    Settings(usize, Settings),
    RestoreTracks {
        tracks: [Option<Option<Box<RenderTrack>>>; MAX_TRACKS],
        reset_transport: bool,
    },
}

pub(crate) enum Capture {
    Start(TrackId),
    Sample(f32),
    Stop,
    Truncated,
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
            device_enabled: [true; 7],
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

pub(crate) struct Mixer {
    pub(crate) tracks: [Option<Box<RenderTrack>>; MAX_TRACKS],
    reverb: Reverb,
    delay: Delay,
    tail_frames: u32,
    tail_remaining: u32,
}

impl Mixer {
    pub(crate) fn empty(sample_rate: u32) -> Self {
        let mut reverb = Reverb::new(sample_rate as f32);
        reverb.set(0.65, 0.45, 1.0);
        let mut delay = Delay::new(sample_rate as f32);
        delay.set(250.0, 0.35, 1.0);
        Self {
            tracks: std::array::from_fn(|_| None),
            reverb,
            delay,
            tail_frames: sample_rate.saturating_mul(3),
            tail_remaining: 0,
        }
    }

    pub(crate) fn has_tail(&self) -> bool {
        self.tail_remaining > 0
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
            let (left, right) = if index < track.frame_len {
                track.frame_at(index)
            } else {
                (0.0, 0.0)
            };
            let (left, right) = track.chain.process_frame(left, right);
            if settings.enabled && !settings.mute && (!soloed || settings.solo) {
                let left = left * track.current_gain;
                let right = right * track.current_gain;
                mix.0 += left;
                mix.1 += right;
                if index < track.frame_len {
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
        if self.has_tail() {
            self.reverb.reset();
            self.delay.reset();
            self.tail_remaining = 0;
        }
        for track in self.tracks.iter_mut().flatten() {
            track.chain.reset();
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

pub(crate) struct Graph {
    pub(crate) spectrum: SpectrumTap,
    pub(crate) tracks: Mixer,
    pub(crate) control: Consumer<Control>,
    pub(crate) retired: Producer<Box<RenderTrack>>,
    pub(crate) input: Consumer<f32>,
    pub(crate) recorded: Producer<Capture>,
    pub(crate) meters: triple_buffer::Input<MeterSnapshot>,
    pub(crate) waveform: LiveWaveform,
    pub(crate) sample_rate: u32,
    pub(crate) cursor: usize,
    pub(crate) playing: bool,
    pub(crate) recording: Option<usize>,
    pub(crate) input_monitoring: bool,
    pub(crate) recording_truncated: bool,
}

impl Graph {
    fn finish_recording(&mut self) {
        if self.recording.take().is_some() {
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
        while self.retired.slots() >= MAX_TRACKS {
            let Ok(command) = self.control.pop() else {
                break;
            };
            match command {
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
                Control::StartRecord(slot, track) => {
                    for _ in 0..self.input.slots() {
                        let _ = self.input.pop();
                    }
                    let id = track.id;
                    if let Some(old) = self.tracks.tracks[slot].replace(track) {
                        let _ = self.retired.push(old);
                    }
                    let _ = self.recorded.push(Capture::Start(id));
                    self.recording = Some(slot);
                    self.waveform.start(id);
                    self.recording_truncated = false;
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
                        let _ = self.retired.push(old);
                    }
                }
                Control::MoveClips(tracks) => {
                    for (slot, next) in tracks {
                        if let Some(old) = self.tracks.tracks[slot].replace(next) {
                            self.waveform.clear_track(old.id);
                            let _ = self.retired.push(old);
                        }
                    }
                }
                Control::RestoreTracks {
                    tracks,
                    reset_transport,
                } => {
                    for (slot, next) in tracks.into_iter().enumerate() {
                        if let Some(next) = next {
                            if let Some(old) =
                                std::mem::replace(&mut self.tracks.tracks[slot], next)
                            {
                                self.waveform.clear_track(old.id);
                                let _ = self.retired.push(old);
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

        let seconds = (data.len() / channels) as f32 / self.sample_rate as f32;
        let decay = 10.0_f32.powf(-seconds);
        for track in self.tracks.tracks.iter_mut().flatten() {
            track.meter.peak_l *= decay;
            track.meter.peak_r *= decay;
            track.meter.peak_hold *= 10.0_f32.powf(-seconds * 0.2);
        }

        let soloed = self.tracks.soloed();
        let mut clip_len = self.tracks.len();
        for output in data.chunks_exact_mut(channels) {
            let input = self.input.pop().unwrap_or(0.0);
            let mut mixed = (0.0, 0.0);
            if self.playing {
                let mut hidden_slot = None;
                if let Some(slot) = self.recording {
                    let track = self.tracks.tracks[slot].as_mut().unwrap();
                    if self.cursor < track.frames.len() && self.recorded.slots() > 1 {
                        let _ = self.recorded.push(Capture::Sample(input));
                        track.frames[self.cursor] = (input, input);
                        track.frame_len = self.cursor + 1;
                        clip_len = clip_len.max(track.frame_len);
                        self.waveform.add(input);
                        if !self.input_monitoring {
                            hidden_slot = Some(slot);
                        }
                    } else {
                        let _ = self.recorded.push(Capture::Truncated);
                        self.recording = None;
                        self.recording_truncated = true;
                        self.waveform.finish();
                    }
                }
                mixed = self.tracks.frame(self.cursor, hidden_slot, soloed);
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
        snapshot.recording_truncated = self.recording_truncated;
        self.meters.write(snapshot);
        self.waveform.publish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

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

        assert_eq!(mixer.frame(0, None, false), (0.25, 0.0));
        assert!(mixer.has_tail());
        for index in 1..12_000 {
            assert_eq!(mixer.frame(index, None, false), (0.0, 0.0));
        }
        assert_eq!(mixer.frame(12_000, None, false), (0.125, 0.0));
        mixer.reset();
        assert!(!mixer.has_tail());
        assert_eq!(mixer.frame(0, None, true), (0.0, 0.0));
        assert!(!mixer.has_tail());
    }

    #[test]
    fn capture_and_replay_use_the_same_mix() {
        let (mut commands, control) = RingBuffer::new(4);
        let (mut microphone, input) = RingBuffer::new(4);
        let (recorded, mut take) = RingBuffer::new(8);
        let (meters, mut snapshot) = triple_buffer::triple_buffer(&empty_snapshot());
        let (waveform, mut peaks) = triple_buffer::triple_buffer(&None);
        let (retired, _reclaimed) = RingBuffer::new(MAX_TRACKS + 8);
        let mut tracks = Mixer::empty(48_000);
        tracks.tracks[0] = Some(Box::new(RenderTrack::new(
            TrackId(0),
            vec![(0.0, 0.0), (0.25, 0.0)],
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
        let mut graph = Graph {
            spectrum: SpectrumTap::new(spectrum),
            tracks,
            retired,
            control,
            input,
            recorded,
            meters,
            waveform: LiveWaveform::new(waveform, 48_000),
            sample_rate: 48_000,
            recording_truncated: false,
            cursor: 0,
            playing: false,
            recording: None,
            input_monitoring: false,
        };
        let mut output = [0.0_f32; 2];
        let mut capture =
            RenderTrack::new(TrackId(1), vec![(0.0, 0.0); 4], Settings::default(), 48_000);
        capture.frame_len = 0;
        assert!(commands
            .push(Control::StartRecord(1, Box::new(capture)))
            .is_ok());
        graph.render(&mut output, 2);
        assert!(snapshot.read().is_recording);
        assert_eq!(peaks.read().unwrap().frame_count, 1);
        assert!(matches!(take.pop().unwrap(), Capture::Start(TrackId(1))));
        assert!(matches!(take.pop().unwrap(), Capture::Sample(0.0)));

        microphone.push(0.25).unwrap();
        graph.render(&mut output, 2);
        assert!(matches!(take.pop().unwrap(), Capture::Sample(0.25)));
        assert_eq!(output, [0.25, 0.0]);
        assert_eq!(peaks.read().unwrap().peaks[0], 0.25);

        assert!(commands.push(Control::Stop).is_ok());
        assert!(commands.push(Control::Play).is_ok());
        graph.render(&mut [0.0_f32; 2], 2);
        graph.render(&mut output, 2);
        assert_eq!(output, [0.5, 0.25]);
        assert!(matches!(take.pop().unwrap(), Capture::Stop));
        assert!(!snapshot.read().is_recording);
        graph.render(&mut output, 2);
        assert!(snapshot.read().beat_peak_l > 0.24);
        assert!(snapshot.read().beat_peak_l < 0.25);

        let mut order = dsp::DEFAULT_ORDER;
        order.swap(0, 1);
        let mut capture = RenderTrack::new(
            TrackId(8),
            vec![(0.0, 0.0); 4],
            Settings {
                order,
                ..Settings::default()
            },
            48_000,
        );
        capture.frame_len = 0;
        assert!(commands.push(Control::InputMonitoring(true)).is_ok());
        assert!(commands
            .push(Control::StartRecord(2, Box::new(capture)))
            .is_ok());
        graph.render(&mut [0.0_f32; 2], 2);
        microphone.push(0.125).unwrap();
        graph.render(&mut output, 2);
        assert_eq!(output, [0.625, 0.375]);
        assert_eq!(peaks.read().unwrap().track, TrackId(8));
        graph.render(&mut [0.0_f32; 6], 2);
        assert_eq!(
            graph.tracks.tracks[2].as_ref().unwrap().chain.order(),
            &order
        );
        assert_eq!(
            graph.tracks.tracks[1].as_ref().unwrap().frames[1],
            (0.25, 0.25)
        );
        assert!(!snapshot.read().is_recording);
        assert!(matches!(take.pop().unwrap(), Capture::Start(TrackId(8))));
        for _ in 0..4 {
            assert!(matches!(take.pop().unwrap(), Capture::Sample(_)));
        }
        assert!(matches!(take.pop().unwrap(), Capture::Truncated));
        assert!(peaks.read().unwrap().done);

        let settings = Settings::default();
        let track = RenderTrack::new(TrackId(0), vec![(0.5, 0.5); 512], settings, 48_000);
        assert!(commands
            .push(Control::Replace(0, Some(Box::new(track))))
            .is_ok());
        assert!(commands.push(Control::Replace(1, None)).is_ok());
        assert!(commands.push(Control::Replace(2, None)).is_ok());
        assert!(commands.push(Control::Play).is_ok());
        graph.render(&mut output, 2);
        assert_eq!(output, [0.5, 0.5]);

        let quiet = Settings {
            gain: 0.0,
            ..settings
        };
        assert!(commands.push(Control::Settings(0, quiet)).is_ok());
        let mut ramp = [0.0_f32; 480];
        graph.render(&mut ramp, 2);
        assert!((ramp[0] - 0.5 * (239.0 / 240.0)).abs() < 1e-6);
        assert!(ramp.as_chunks::<2>().0.iter().all(|frame| frame[0] == frame[1]));
        assert!(ramp.iter().is_sorted_by(|a, b| a >= b));
        assert_eq!(ramp[478..], [0.0, 0.0]);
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
