use dsp::{Device, VocalChain, DEFAULT_ORDER};
use rtrb::{Consumer, Producer};
use shared::{
    MeterSnapshot, TrackId, TrackMeter, VocalChainParams, WaveformPeaks, MAX_TRACKS,
    MAX_WAVEFORM_PEAKS,
};

use crate::{empty_snapshot, Frame};

pub(crate) enum Control {
    Play,
    Stop,
    StartRecord,
    StopRecord,
    Replace(usize, Option<Box<RenderTrack>>),
    Settings(usize, Settings),
}

pub(crate) enum Capture {
    Start,
    Sample(f32),
    Stop,
    Truncated,
}

#[derive(Clone, Copy)]
pub(crate) struct Settings {
    pub(crate) params: VocalChainParams,
    pub(crate) order: [Device; 5],
    pub(crate) device_enabled: [bool; 7],
    pub(crate) gain: f32,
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
            enabled: true,
            mute: false,
            solo: false,
        }
    }
}

pub(crate) struct RenderTrack {
    id: TrackId,
    frames: Vec<Frame>,
    pub(crate) settings: Settings,
    pub(crate) chain: VocalChain,
    meter: TrackMeter,
}

impl RenderTrack {
    pub(crate) fn new(id: TrackId, frames: Vec<Frame>, settings: Settings, rate: u32) -> Self {
        let mut chain = VocalChain::new(rate as f32);
        chain.set_params(&settings.params);
        chain.set_order(&settings.order);
        chain.set_device_mask(settings.device_enabled);
        Self {
            id,
            frames,
            settings,
            chain,
            meter: TrackMeter {
                id,
                ..TrackMeter::default()
            },
        }
    }
}

pub(crate) struct Mixer {
    pub(crate) tracks: [Option<Box<RenderTrack>>; MAX_TRACKS],
}

impl Mixer {
    pub(crate) fn empty() -> Self {
        Self {
            tracks: std::array::from_fn(|_| None),
        }
    }

    pub(crate) fn len(&self, take_len: Option<usize>) -> usize {
        self.tracks
            .iter()
            .enumerate()
            .filter_map(|(slot, track)| {
                let track = track.as_ref()?;
                Some(if slot == 1 {
                    take_len.unwrap_or(track.frames.len())
                } else {
                    track.frames.len()
                })
            })
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn soloed(&self) -> bool {
        self.tracks
            .iter()
            .flatten()
            .any(|t| t.settings.enabled && !t.settings.mute && t.settings.solo)
    }

    pub(crate) fn frame(&mut self, index: usize, take: Option<f32>, soloed: bool) -> Frame {
        let mut mix = (0.0, 0.0);
        for (slot, track) in self.tracks.iter_mut().enumerate() {
            let Some(track) = track else { continue };
            let (left, right) = match (slot, take) {
                (1, Some(sample)) => (sample, sample),
                _ => track.frames.get(index).copied().unwrap_or_default(),
            };
            let (left, right) = track.chain.process_frame(left, right);
            let settings = track.settings;
            if settings.enabled && !settings.mute && (!soloed || settings.solo) {
                let left = left * settings.gain;
                let right = right * settings.gain;
                mix.0 += left;
                mix.1 += right;
                track.meter.peak_l = track.meter.peak_l.max(left.abs());
                track.meter.peak_r = track.meter.peak_r.max(right.abs());
            }
        }
        (mix.0.clamp(-1.0, 1.0), mix.1.clamp(-1.0, 1.0))
    }

    fn reset(&mut self) {
        for track in self.tracks.iter_mut().flatten() {
            track.chain.reset();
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

    fn start(&mut self) {
        self.take = Some(WaveformPeaks {
            track: TrackId(1),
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

    fn clear(&mut self) {
        self.take = None;
        self.changed = true;
    }

    fn publish(&mut self) {
        if self.changed {
            self.output.write(self.take);
            self.changed = false;
        }
    }
}

pub(crate) struct Graph {
    pub(crate) tracks: Mixer,
    pub(crate) voice: Vec<f32>,
    pub(crate) control: Consumer<Control>,
    pub(crate) retired: Producer<Box<RenderTrack>>,
    pub(crate) input: Consumer<f32>,
    pub(crate) recorded: Producer<Capture>,
    pub(crate) meters: triple_buffer::Input<MeterSnapshot>,
    pub(crate) waveform: LiveWaveform,
    pub(crate) sample_rate: u32,
    pub(crate) cursor: usize,
    pub(crate) voice_len: usize,
    pub(crate) use_take: bool,
    pub(crate) playing: bool,
    pub(crate) recording: bool,
    pub(crate) recording_truncated: bool,
}

impl Graph {
    fn finish_recording(&mut self) {
        if self.recording {
            let _ = self.recorded.push(Capture::Stop);
            self.recording = false;
            self.waveform.finish();
        }
    }

    pub(crate) fn render<T: cpal::Sample + cpal::FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
    ) {
        // Leave commands queued when the control thread has not reclaimed old tracks.
        while self.retired.slots() > 0 {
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
                }
                Control::StartRecord => {
                    for _ in 0..self.input.slots() {
                        let _ = self.input.pop();
                    }
                    if self.recorded.slots() < 2 {
                        continue;
                    }
                    let _ = self.recorded.push(Capture::Start);
                    self.recording = true;
                    self.waveform.start();
                    self.recording_truncated = false;
                    self.playing = true;
                    self.cursor = 0;
                    self.voice_len = 0;
                    self.use_take = true;
                    self.tracks.reset();
                }
                Control::StopRecord => self.finish_recording(),
                Control::Replace(slot, next) => {
                    if let Some(old) = std::mem::replace(&mut self.tracks.tracks[slot], next) {
                        let _ = self.retired.push(old);
                    }
                    if slot == 1 {
                        self.use_take = false;
                        self.waveform.clear();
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
        let clip_len = self.tracks.len(self.use_take.then_some(0));
        for output in data.chunks_exact_mut(channels) {
            let input = self.input.pop().unwrap_or(0.0);
            let mut mixed = (0.0, 0.0);
            if self.playing {
                if self.recording {
                    if self.cursor < self.voice.len() && self.recorded.slots() > 1 {
                        let _ = self.recorded.push(Capture::Sample(input));
                        self.voice[self.cursor] = input;
                        self.waveform.add(input);
                        self.voice_len = self.cursor + 1;
                    } else {
                        let _ = self.recorded.push(Capture::Truncated);
                        self.recording = false;
                        self.recording_truncated = true;
                        self.waveform.finish();
                    }
                }
                let take = self.use_take.then(|| {
                    if self.cursor < self.voice_len {
                        self.voice[self.cursor]
                    } else {
                        0.0
                    }
                });
                mixed = self.tracks.frame(self.cursor, take, soloed);
                self.cursor += 1;
                let len = if self.use_take {
                    clip_len.max(self.voice_len)
                } else {
                    clip_len
                };
                if !self.recording && self.cursor >= len {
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
        snapshot.is_recording = self.recording;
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
    fn capture_and_replay_use_the_same_mix() {
        let (mut commands, control) = RingBuffer::new(4);
        let (mut microphone, input) = RingBuffer::new(4);
        let (recorded, mut take) = RingBuffer::new(8);
        let (meters, mut snapshot) = triple_buffer::triple_buffer(&empty_snapshot());
        let (waveform, mut peaks) = triple_buffer::triple_buffer(&None);
        let (retired, _reclaimed) = RingBuffer::new(8);
        let mut tracks = Mixer::empty();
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
        let mut graph = Graph {
            tracks,
            retired,
            voice: vec![0.0; 4],
            control,
            input,
            recorded,
            meters,
            waveform: LiveWaveform::new(waveform, 48_000),
            sample_rate: 48_000,
            recording_truncated: false,
            use_take: true,
            cursor: 0,
            voice_len: 0,
            playing: false,
            recording: false,
        };
        let mut output = [0.0_f32; 2];
        assert!(commands.push(Control::StartRecord).is_ok());
        graph.render(&mut output, 2);
        assert!(snapshot.read().is_recording);
        assert_eq!(peaks.read().unwrap().frame_count, 1);
        assert!(matches!(take.pop().unwrap(), Capture::Start));
        assert!(matches!(take.pop().unwrap(), Capture::Sample(0.0)));

        microphone.push(0.25).unwrap();
        graph.render(&mut output, 2);
        assert!(matches!(take.pop().unwrap(), Capture::Sample(0.25)));
        assert_eq!(output, [0.5, 0.25]);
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
        assert!(commands
            .push(Control::Settings(
                1,
                Settings {
                    order,
                    ..Settings::default()
                }
            ))
            .is_ok());
        assert!(commands.push(Control::StartRecord).is_ok());
        graph.render(&mut [0.0_f32; 10], 2);
        assert_eq!(
            graph.tracks.tracks[1].as_ref().unwrap().chain.order(),
            &order
        );
        assert!(!snapshot.read().is_recording);
        assert!(matches!(take.pop().unwrap(), Capture::Start));
        for _ in 0..4 {
            assert!(matches!(take.pop().unwrap(), Capture::Sample(_)));
        }
        assert!(matches!(take.pop().unwrap(), Capture::Truncated));
        assert!(peaks.read().unwrap().done);
    }
}

#[cfg(test)]
#[test]
fn live_waveform_compacts_across_the_full_take() {
    let (writer, mut reader) = triple_buffer::triple_buffer(&None);
    let mut waveform = LiveWaveform::new(writer, 48_000);
    waveform.start();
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
