use std::{
    collections::HashMap,
    sync::mpsc::{self, RecvTimeoutError},
    time::{Duration, Instant},
};

use audio_engine::Engine;
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tokio::sync::oneshot;

type Job = Box<dyn FnOnce(&mut AudioState) + Send>;

struct Subscription {
    channel: Channel<Value>,
    awaiting_ack: bool,
}

pub struct AudioState {
    pub engine: Engine,
    channels: HashMap<u32, Subscription>,
    next_id: u32,
}

impl AudioState {
    pub fn subscribe(&mut self, channel: Channel<Value>) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.channels.insert(
            id,
            Subscription {
                channel,
                awaiting_ack: false,
            },
        );
        id
    }

    pub fn acknowledge(&mut self, id: u32) {
        if let Some(subscription) = self.channels.get_mut(&id) {
            subscription.awaiting_ack = false;
        }
    }

    pub fn unsubscribe(&mut self, id: u32) {
        self.channels.remove(&id);
    }

    pub fn waveform(&mut self) -> Option<Value> {
        self.engine.live_waveform().map(|waveform| {
            json!({
                "track": waveform.track,
                "peaks": &waveform.peaks[..waveform.len],
                "len": waveform.len,
                "frames_per_peak": waveform.frames_per_peak,
                "frame_count": waveform.frame_count,
                "sample_rate": waveform.sample_rate,
                "done": waveform.done,
            })
        })
    }

    fn emit(&mut self) {
        if self
            .channels
            .values()
            .all(|subscription| subscription.awaiting_ack)
        {
            return;
        }
        let frame = json!({
            "meters": self.engine.meter_snapshot(),
            "spectrum": self.engine.live_spectrum().as_slice(),
            "sample_rate": self.engine.output_sample_rate(),
            "waveform": self.waveform(),
        });
        self.channels.retain(|_, subscription| {
            if subscription.awaiting_ack {
                return true;
            }
            subscription.awaiting_ack = true;
            subscription.channel.send(frame.clone()).is_ok()
        });
    }
}

pub struct EngineState(mpsc::Sender<Job>);

impl EngineState {
    pub fn start() -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("oxide-engine-control".into())
            .spawn(move || {
                // Keep the CPAL streams on their owner thread. The realtime callback runs separately.
                let mut state = AudioState {
                    engine: Engine::new(),
                    channels: HashMap::new(),
                    next_id: 0,
                };
                let period = Duration::from_millis(33);
                let mut next_frame = Instant::now() + period;
                loop {
                    match receiver
                        .recv_timeout(next_frame.saturating_duration_since(Instant::now()))
                    {
                        Ok(job) => job(&mut state),
                        Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    if Instant::now() >= next_frame {
                        state.emit();
                        next_frame = Instant::now() + period;
                    }
                }
            })?;
        Ok(Self(sender))
    }

    pub async fn run<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut AudioState) -> T + Send + 'static,
    ) -> Result<T, String> {
        let (sender, receiver) = oneshot::channel();
        self.0
            .send(Box::new(move |state| {
                let _ = sender.send(f(state));
            }))
            .map_err(|error| error.to_string())?;
        receiver.await.map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use shared::{EngineCommand, TrackId, TrackKind};

    use super::EngineState;

    #[test]
    fn control_thread_preserves_sparse_track_ids_and_undo() {
        tauri::async_runtime::block_on(async {
            let engine = EngineState::start().unwrap();
            let id = TrackId(9);
            engine
                .run(move |audio| {
                    audio
                        .engine
                        .send_command(EngineCommand::AddTrack {
                            id,
                            name: "Sparse".into(),
                            kind: TrackKind::Audio,
                        })
                        .unwrap();
                })
                .await
                .unwrap();
            let meters = engine
                .run(|audio| audio.engine.meter_snapshot())
                .await
                .unwrap();
            assert!(meters.tracks[..usize::from(meters.track_count)]
                .iter()
                .any(|track| track.id == id));
            engine
                .run(|audio| audio.engine.send_command(EngineCommand::Undo).unwrap())
                .await
                .unwrap();
            let project = engine
                .run(|audio| audio.engine.project_snapshot())
                .await
                .unwrap();
            assert!(project.tracks.iter().all(|track| track.id != id));
        });
    }
}
