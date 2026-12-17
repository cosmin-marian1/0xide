import { Channel, invoke } from "@tauri-apps/api/core";
import {
  defaultMeterSnapshot,
  isTauriRuntime,
  type MeterSnapshot,
} from "./ipc";

export interface TelemetryFrame {
  meters: MeterSnapshot;
  spectrum: number[];
}

export type TelemetryListener = (frame: TelemetryFrame) => void;

export function subscribeTelemetry(onFrame: TelemetryListener): () => void {
  if (isTauriRuntime()) {
    let active = true;
    const channel = new Channel<TelemetryFrame>();
    channel.onmessage = (msg) => {
      if (active) onFrame(msg);
    };
    invoke("subscribe_telemetry", { onEvent: channel }).catch(() => {
      // Fallback polling if subscribe_telemetry is not registered yet
      let timer: number | undefined;
      const poll = async () => {
        if (!active) return;
        try {
          const [meters, spectrum] = await Promise.all([
            invoke<MeterSnapshot>("meters"),
            invoke<number[]>("live_spectrum"),
          ]);
          if (active) onFrame({ meters, spectrum });
        } catch {
          // ignore transient IPC errors
        }
        if (active) timer = window.setTimeout(poll, 33);
      };
      poll();
      return () => {
        if (timer !== undefined) window.clearTimeout(timer);
      };
    });
    return () => {
      active = false;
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
    onFrame({ meters, spectrum });
  }, 33);

  return () => window.clearInterval(id);
}
