import { Channel, invoke } from "@tauri-apps/api/core";
import {
  defaultMeterSnapshot,
  isTauriRuntime,
  type MeterSnapshot,
  type WaveformPeaks,
} from "./ipc";

export interface TelemetryFrame {
  meters: MeterSnapshot;
  spectrum: number[];
  sample_rate?: number;
  waveform?: WaveformPeaks | null;
}

export type TelemetryListener = (frame: TelemetryFrame) => void;

export function subscribeTelemetry(onFrame: TelemetryListener): () => void {
  if (isTauriRuntime()) {
    let active = true;
    let subId: number | null = null;
    const channel = new Channel<TelemetryFrame>();

    channel.onmessage = (msg) => {
      if (!active) return;
      onFrame(msg);
      if (subId !== null) {
        void invoke("acknowledge_telemetry", { id: subId }).catch(() => {});
      }
    };

    invoke<number>("subscribe_telemetry", { channel })
      .then((id) => {
        if (!active) {
          void invoke("unsubscribe_telemetry", { id }).catch(() => {});
          return;
        }
        subId = id;
        // Acknowledge once immediately to handle any race on the first frame
        void invoke("acknowledge_telemetry", { id }).catch(() => {});
      })
      .catch(() => {
        // Fallback polling if telemetry subscription is unavailable
        const poll = async () => {
          if (!active) return;
          try {
            const [meters, spectrum] = await Promise.all([
              invoke<MeterSnapshot>("meters"),
              invoke<number[]>("live_spectrum"),
            ]);
            if (active) onFrame({ meters, spectrum, waveform: null });
          } catch {
            // ignore transient IPC errors
          }
          if (active) window.setTimeout(poll, 33);
        };
        void poll();
      });

    return () => {
      active = false;
      if (subId !== null) {
        const id = subId;
        subId = null;
        void invoke("unsubscribe_telemetry", { id }).catch(() => {});
      }
    };
  }

  // Browser preview fallback (30 Hz synthetic meters)
  let t = 0;
  const id = window.setInterval(() => {
    if (document.hidden) return;
    t += 0.033;
    const meters = defaultMeterSnapshot();
    const spectrum = Array.from({ length: 64 }, (_, i) => {
      const f = i / 64;
      return Math.max(0, (Math.sin(t * 2 + f * 9) * 0.5 + 0.5) * (1 - f * 0.65) * 0.18);
    });
    onFrame({ meters, spectrum, waveform: null });
  }, 33);

  return () => window.clearInterval(id);
}
