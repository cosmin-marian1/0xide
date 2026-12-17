import { useEffect, useRef, useState } from "react";
import { defaultMeterSnapshot, type MeterSnapshot } from "../lib/ipc";
import { subscribeTelemetry, type TelemetryFrame } from "../lib/telemetry";

export function useTelemetry(): TelemetryFrame {
  const [frame, setFrame] = useState<TelemetryFrame>(() => ({
    meters: defaultMeterSnapshot(),
    spectrum: new Array(64).fill(0),
  }));
  const latestRef = useRef<TelemetryFrame>(frame);
  const dirtyRef = useRef(false);

  useEffect(() => {
    const unsub = subscribeTelemetry((next) => {
      latestRef.current = next;
      dirtyRef.current = true;
    });

    let raf = 0;
    const tick = () => {
      if (!document.hidden && dirtyRef.current) {
        dirtyRef.current = false;
        setFrame(latestRef.current);
      }
      raf = window.requestAnimationFrame(tick);
    };
    raf = window.requestAnimationFrame(tick);

    return () => {
      unsub();
      window.cancelAnimationFrame(raf);
    };
  }, []);

  return frame;
}

export function useMeters(): MeterSnapshot {
  return useTelemetry().meters;
}
