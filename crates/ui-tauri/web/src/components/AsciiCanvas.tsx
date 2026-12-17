import { useEffect, useRef } from "react";
import {
  renderPlanetGrid,
  renderReadout,
  renderSpectrumGrid,
  stepAsciiState,
  type AsciiInput,
  type AsciiState,
} from "../engine/ascii";
import type { MeterSnapshot } from "../lib/ipc";

interface AsciiCanvasProps {
  meters: MeterSnapshot;
  spectrum: number[];
  bpm: number;
  isAiThinking: boolean;
}

export function AsciiCanvas({
  meters,
  spectrum,
  bpm,
  isAiThinking,
}: AsciiCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const stateRef = useRef<AsciiState>({ phase: 0, smoothEnergy: 0 });
  const dataRef = useRef({ meters, spectrum, bpm, isAiThinking });
  dataRef.current = { meters, spectrum, bpm, isAiThinking };

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let raf = 0;
    let lastTime = performance.now();

    const draw = (now: number) => {
      if (document.hidden) {
        lastTime = now;
        raf = window.requestAnimationFrame(draw);
        return;
      }

      const dt = reducedMotion ? 0 : Math.min(0.05, (now - lastTime) / 1000);
      lastTime = now;

      const dpr = window.devicePixelRatio || 1;
      const width = canvas.clientWidth || 640;
      const height = canvas.clientHeight || 120;
      if (canvas.width !== Math.round(width * dpr) || canvas.height !== Math.round(height * dpr)) {
        canvas.width = Math.round(width * dpr);
        canvas.height = Math.round(height * dpr);
      }

      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const styles = getComputedStyle(document.documentElement);
      const acc = styles.getPropertyValue("--acc").trim() || "#c9a7ff";
      const fg2 = styles.getPropertyValue("--fg-2").trim() || "#b4acc8";
      const hot = styles.getPropertyValue("--negative").trim() || "#fb7185";
      const pos = styles.getPropertyValue("--positive").trim() || "#34d399";
      const bgDeep = styles.getPropertyValue("--glass-deep").trim() || "rgba(14,11,23,0.94)";

      const { meters: m, spectrum: spec, bpm: curBpm, isAiThinking: ai } = dataRef.current;
      const input: AsciiInput = {
        peakL: Math.max(m.vocal_peak_l, m.beat_peak_l),
        peakR: Math.max(m.vocal_peak_r, m.beat_peak_r),
        vocalPeakL: m.vocal_peak_l,
        vocalPeakR: m.vocal_peak_r,
        beatPeakL: m.beat_peak_l,
        beatPeakR: m.beat_peak_r,
        compGrDb: m.comp_gr_db,
        spectrum: spec,
        bpm: curBpm,
        isPlaying: m.is_playing,
        isRecording: m.is_recording,
        isAiThinking: ai,
        dt,
      };

      stateRef.current = stepAsciiState(stateRef.current, input);

      ctx.clearRect(0, 0, width, height);
      ctx.fillStyle = bgDeep;
      ctx.fillRect(0, 0, width, height);

      ctx.font = '11px "IBM Plex Mono", ui-monospace, monospace';
      ctx.textBaseline = "top";
      const charW = ctx.measureText("M").width || 6.6;
      const lineH = 11.5;

      const planet = renderPlanetGrid(stateRef.current, input, 44, 8);
      const planetW = 44 * charW + 14;
      const specCols = Math.max(16, Math.floor((width - planetW - 16) / charW));
      const specLines = renderSpectrumGrid(stateRef.current, input, specCols, 7);

      ctx.fillStyle = m.is_recording ? hot : ai ? pos : acc;
      planet.forEach((line, i) => {
        ctx.fillText(line, 10, 6 + i * lineH);
      });

      ctx.fillStyle = m.is_recording ? hot : acc;
      specLines.forEach((line, i) => {
        ctx.fillText(line, planetW, 14 + i * lineH);
      });

      ctx.fillStyle = fg2;
      ctx.fillText(renderReadout(stateRef.current, input), 10, height - 15);

      if (!reducedMotion) {
        raf = window.requestAnimationFrame(draw);
      }
    };

    raf = window.requestAnimationFrame(draw);
    return () => window.cancelAnimationFrame(raf);
  }, []);

  return (
    <div className="glass-deep relative h-[120px] w-full shrink-0 overflow-hidden rounded-md">
      <canvas
        ref={canvasRef}
        className="block h-full w-full"
        aria-label="ASCII FFT & Waveform Visualizer"
      />
    </div>
  );
}
