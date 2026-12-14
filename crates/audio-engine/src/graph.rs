use dsp::{Device, VocalChain};
use rtrb::{Consumer, Producer};
use shared::{MeterSnapshot, VocalChainParams};

use crate::{empty_snapshot, Frame};

pub(crate) enum Control {
    Play,
    Stop,
    StartRecord,
    StopRecord,
    Params(VocalChainParams),
    ChainOrder([Device; 5]),
    BeatGain(f32),
    VocalGain(f32),
}

pub(crate) enum Capture {
    Start,
    Sample(f32),
    Truncated,
}

pub(crate) struct Graph {
    pub(crate) beat: Vec<Frame>,
    pub(crate) voice: Vec<f32>,
    pub(crate) dsp: VocalChain,
    pub(crate) control: Consumer<Control>,
    pub(crate) input: Consumer<f32>,
    pub(crate) recorded: Producer<Capture>,
    pub(crate) meters: triple_buffer::Input<MeterSnapshot>,
    pub(crate) previous_peaks: MeterSnapshot,
    pub(crate) sample_rate: u32,
    pub(crate) beat_gain: f32,
    pub(crate) vocal_gain: f32,
    pub(crate) cursor: usize,
    pub(crate) voice_len: usize,
    pub(crate) playing: bool,
    pub(crate) recording: bool,
}

impl Graph {
    pub(crate) fn render<T: cpal::Sample + cpal::FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
    ) {
        while let Ok(command) = self.control.pop() {
            match command {
                Control::Play => self.playing = true,
                Control::Stop => {
                    self.playing = false;
                    self.recording = false;
                    self.cursor = 0;
                    self.dsp.reset();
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
                    self.playing = true;
                    self.cursor = 0;
                    self.voice_len = 0;
                    self.dsp.reset();
                }
                Control::StopRecord => self.recording = false,
                Control::Params(params) => self.dsp.set_params(&params),
                Control::ChainOrder(order) => {
                    self.dsp.set_order(&order);
                }
                Control::BeatGain(gain) => self.beat_gain = gain,
                Control::VocalGain(gain) => self.vocal_gain = gain,
            }
        }
        let mut snapshot = empty_snapshot();
        for output in data.chunks_exact_mut(channels) {
            let input = self.input.pop().unwrap_or(0.0);
            let mut mixed = (0.0, 0.0);
            if self.playing {
                let beat = self.beat.get(self.cursor).copied().unwrap_or_default();
                if self.recording {
                    if self.cursor < self.voice.len() && self.recorded.slots() > 1 {
                        let _ = self.recorded.push(Capture::Sample(input));
                        self.voice[self.cursor] = input;
                        self.voice_len = self.cursor + 1;
                    } else {
                        let _ = self.recorded.push(Capture::Truncated);
                        self.recording = false;
                    }
                }
                let voice = if self.cursor < self.voice_len {
                    self.voice[self.cursor]
                } else {
                    0.0
                };
                let (beat, vocal, mix) =
                    mix_frame(&mut self.dsp, beat, voice, self.beat_gain, self.vocal_gain);
                mixed = mix;
                snapshot.beat_peak_l = snapshot.beat_peak_l.max(beat.0.abs());
                snapshot.beat_peak_r = snapshot.beat_peak_r.max(beat.1.abs());
                snapshot.vocal_peak_l = snapshot.vocal_peak_l.max(vocal.0.abs());
                snapshot.vocal_peak_r = snapshot.vocal_peak_r.max(vocal.1.abs());
                self.cursor += 1;
                if !self.recording && self.cursor >= self.beat.len().max(self.voice_len) {
                    self.playing = false;
                    self.cursor = 0;
                    self.dsp.reset();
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
        // Release by 20 dB per second, independent of callback size.
        let seconds = (data.len() / channels) as f32 / self.sample_rate as f32;
        let decay = 10.0_f32.powf(-seconds);
        snapshot.beat_peak_l = snapshot
            .beat_peak_l
            .max(self.previous_peaks.beat_peak_l * decay);
        snapshot.beat_peak_r = snapshot
            .beat_peak_r
            .max(self.previous_peaks.beat_peak_r * decay);
        snapshot.vocal_peak_l = snapshot
            .vocal_peak_l
            .max(self.previous_peaks.vocal_peak_l * decay);
        snapshot.vocal_peak_r = snapshot
            .vocal_peak_r
            .max(self.previous_peaks.vocal_peak_r * decay);
        self.previous_peaks = snapshot;
        snapshot.playhead_sec = self.cursor as f32 / self.sample_rate as f32;
        snapshot.is_playing = self.playing;
        snapshot.is_recording = self.recording;
        snapshot.comp_gr_db = self.dsp.meters().comp_gr_db;
        self.meters.write(snapshot);
    }
}

pub(crate) fn mix_frame(
    chain: &mut VocalChain,
    beat: Frame,
    raw: f32,
    beat_gain: f32,
    vocal_gain: f32,
) -> (Frame, Frame, Frame) {
    let (left, right) = chain.process_frame(raw, raw);
    let beat = (beat.0 * beat_gain, beat.1 * beat_gain);
    let vocal = (left * vocal_gain, right * vocal_gain);
    let mix = (
        (beat.0 + vocal.0).clamp(-1.0, 1.0),
        (beat.1 + vocal.1).clamp(-1.0, 1.0),
    );
    (beat, vocal, mix)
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
        let mut dsp = VocalChain::new(48_000.0);
        dsp.set_params(&VocalChainParams {
            bypass: true,
            ..VocalChainParams::default()
        });
        let mut graph = Graph {
            beat: vec![(0.0, 0.0), (0.25, 0.0)],
            voice: vec![0.0; 4],
            dsp,
            control,
            input,
            recorded,
            meters,
            previous_peaks: empty_snapshot(),
            sample_rate: 48_000,
            beat_gain: 1.0,
            vocal_gain: 1.0,
            cursor: 0,
            voice_len: 0,
            playing: false,
            recording: false,
        };
        let mut output = [0.0_f32; 2];
        assert!(commands.push(Control::StartRecord).is_ok());
        graph.render(&mut output, 2);
        assert!(snapshot.read().is_recording);
        assert!(matches!(take.pop().unwrap(), Capture::Start));
        assert!(matches!(take.pop().unwrap(), Capture::Sample(0.0)));

        microphone.push(0.25).unwrap();
        graph.render(&mut output, 2);
        assert!(matches!(take.pop().unwrap(), Capture::Sample(0.25)));
        assert_eq!(output, [0.5, 0.25]);

        assert!(commands.push(Control::Stop).is_ok());
        assert!(commands.push(Control::Play).is_ok());
        graph.render(&mut [0.0_f32; 2], 2);
        graph.render(&mut output, 2);
        assert_eq!(output, [0.5, 0.25]);
        assert!(!snapshot.read().is_recording);
        graph.render(&mut output, 2);
        assert!(snapshot.read().beat_peak_l > 0.24);
        assert!(snapshot.read().beat_peak_l < 0.25);

        let mut order = dsp::DEFAULT_ORDER;
        order.swap(0, 1);
        assert!(commands.push(Control::ChainOrder(order)).is_ok());
        assert!(commands.push(Control::StartRecord).is_ok());
        graph.render(&mut [0.0_f32; 10], 2);
        assert_eq!(graph.dsp.order(), &order);
        assert!(!snapshot.read().is_recording);
        assert!(matches!(take.pop().unwrap(), Capture::Start));
        for _ in 0..4 {
            assert!(matches!(take.pop().unwrap(), Capture::Sample(_)));
        }
        assert!(matches!(take.pop().unwrap(), Capture::Truncated));
    }
}
