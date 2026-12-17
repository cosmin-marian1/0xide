import { useEffect, useRef } from "react";
import { SATURN_RAMP, renderSaturnGrid } from "../engine/saturn";
import { telemetrySnapshot } from "../hooks/useTelemetry";

interface SaturnVisualizerProps {
  bpm?: number;
}

export function SaturnVisualizer({ bpm = 120 }: SaturnVisualizerProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const bpmRef = useRef(bpm);
  bpmRef.current = bpm;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
    let phase = 0;
    let energy = 0.05;
    let raf = 0;
    let last = performance.now();
    let lastPaint = 0;

    const paint = (now: number) => {
      const dt = Math.min(0.08, Math.max(0, (now - last) / 1000));
      last = now;
      const frame = telemetrySnapshot();
      const m = frame.meters;
      const spec = frame.spectrum;
      let specSum = 0;
      let specPeak = 0;
      for (const v of spec) {
        if (Number.isFinite(v)) {
          specSum += v;
          if (v > specPeak) specPeak = v;
        }
      }
      const specAvg = spec.length > 0 ? specSum / spec.length : 0;
      let trackPeak = 0;
      const trackCount = Math.max(0, Math.min(m.tracks.length, m.track_count));
      for (let i = 0; i < trackCount; i++) {
        const t = m.tracks[i];
        trackPeak = Math.max(trackPeak, t.peak_l, t.peak_r);
      }
      const peak = Math.max(
        m.vocal_peak_l,
        m.vocal_peak_r,
        m.beat_peak_l,
        m.beat_peak_r,
        trackPeak,
      );
      const active = m.is_playing || m.is_recording;
      const target = active
        ? Math.min(1, Math.max(0.12, peak * 0.85 + specPeak * 0.35 + specAvg * 0.5))
        : 0.05;
      energy += (target - energy) * Math.min(1, dt * 7);

      const moving = active || reduced.matches === false;
      const speed = active
        ? (0.55 + energy * 2.3) * Math.max(0.5, Math.min(2.5, bpmRef.current / 120))
        : 0.14;
      if (!reduced.matches && moving) phase = (phase + dt * speed) % (Math.PI * 2);
      energy = Math.min(1, Math.max(0, energy));

      const dpr = window.devicePixelRatio || 1;
      const width = canvas.clientWidth || 360;
      const height = canvas.clientHeight || 260;
      if (
        canvas.width !== Math.round(width * dpr) ||
        canvas.height !== Math.round(height * dpr)
      ) {
        canvas.width = Math.round(width * dpr);
        canvas.height = Math.round(height * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      const styles = getComputedStyle(document.documentElement);
      const acc = styles.getPropertyValue("--acc").trim() || "#c9a7ff";
      const fg = styles.getPropertyValue("--fg").trim() || "#f4f1fa";
      const muted = styles.getPropertyValue("--fg-muted").trim() || "#7f7696";

      const cols = 60;
      const rows = 26;
      const grid = renderSaturnGrid(phase, energy, { cols, rows, charAspect: 0.6 });

      const fontSize = Math.max(
        4,
        Math.min((width - 14) / (cols * 0.6), (height - 10) / (rows * 1.04)),
      );
      const lineH = fontSize * 1.04;
      ctx.font = `${fontSize}px "IBM Plex Mono", ui-monospace, monospace`;
      const charW = ctx.measureText("M").width || fontSize * 0.6;
      const startX = (width - cols * charW) / 2;
      const startY = (height - rows * lineH) / 2;

      ctx.clearRect(0, 0, width, height);
      ctx.textBaseline = "top";

      const buckets: Array<Array<{ x: number; y: number; ch: string }>> = [[], [], []];
      for (let r = 0; r < rows; r++) {
        const line = grid[r];
        const y = startY + r * lineH;
        for (let c = 0; c < cols; c++) {
          const ch = line[c];
          if (ch === " " || ch === undefined) continue;
          const rampIndex = SATURN_RAMP.indexOf(ch);
          const bucket = rampIndex >= 7 ? 2 : rampIndex >= 4 ? 1 : 0;
          buckets[bucket].push({ x: startX + c * charW, y, ch });
        }
      }
      const colors = [muted, acc, fg];
      for (let b = 0; b < buckets.length; b++) {
        ctx.fillStyle = colors[b];
        for (const item of buckets[b]) {
          ctx.fillText(item.ch, item.x, item.y);
        }
      }
    };

    const loop = (now: number) => {
      raf = 0;
      if (document.hidden) return;
      if (now - lastPaint >= 32) {
        lastPaint = now;
        paint(now);
      }
      raf = window.requestAnimationFrame(loop);
    };
    const start = () => {
      if (raf || document.hidden) return;
      last = performance.now();
      raf = window.requestAnimationFrame(loop);
    };
    const onVisibility = () => {
      if (document.hidden) {
        if (raf) window.cancelAnimationFrame(raf);
        raf = 0;
      } else start();
    };
    const onMotion = () => {
      paint(performance.now());
    };

    document.addEventListener("visibilitychange", onVisibility);
    reduced.addEventListener("change", onMotion);
    paint(performance.now());
    start();
    return () => {
      if (raf) window.cancelAnimationFrame(raf);
      document.removeEventListener("visibilitychange", onVisibility);
      reduced.removeEventListener("change", onMotion);
    };
  }, []);

  return (
    <div className="relative hidden h-full w-[380px] shrink-0 overflow-hidden border-l border-[var(--edge)] lg:block">
      <canvas
        ref={canvasRef}
        className="block h-full w-full"
        aria-label="Saturn ASCII visualizer"
      />
    </div>
  );
}
