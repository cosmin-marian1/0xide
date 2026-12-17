import { useSyncExternalStore } from "react";
import { defaultMeterSnapshot, type MeterSnapshot } from "../lib/ipc";
import { subscribeTelemetry, type TelemetryFrame } from "../lib/telemetry";

const listeners = new Set<() => void>();
let frame: TelemetryFrame = { meters: defaultMeterSnapshot(), spectrum: new Array(64).fill(0) };
let latest = frame;
let animation = 0;
let disconnect: (() => void) | undefined;

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  disconnect ??= subscribeTelemetry((next) => {
    latest = next;
    if (animation !== 0) return;
    animation = window.requestAnimationFrame(() => {
      animation = 0;
      frame = latest;
      for (const notify of listeners) notify();
    });
  });
  return () => {
    listeners.delete(listener);
    if (listeners.size !== 0) return;
    disconnect?.();
    disconnect = undefined;
    window.cancelAnimationFrame(animation);
    animation = 0;
  };
}

export function telemetrySnapshot(): TelemetryFrame {
  return frame;
}

export function useTelemetry(): TelemetryFrame {
  return useSyncExternalStore(subscribe, telemetrySnapshot);
}

export function useMeterFlag(key: "is_recording" | "recording_truncated" | "recording_error"): boolean {
  return useSyncExternalStore(subscribe, () => frame.meters[key]);
}

export function useMeters(): MeterSnapshot {
  return useSyncExternalStore(subscribe, () => frame.meters);
}
