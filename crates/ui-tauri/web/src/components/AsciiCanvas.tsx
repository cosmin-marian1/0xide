import { useEffect, useRef } from "react";
import {
  SPECTRUM_TICKS,
  frequencyToColumn,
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
  const peaksRef = useRef<number[]>(new Array(64).fill(0));
  const dataRef = useRef({ meters, spectrum, bpm, isAiThinking });
  const reducedRef = useRef(false);
  const drawOnceRef = useRef<(() => void) | null>(null);
  dataRef.current = { meters, spectrum, bpm, isAiThinking };

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    reducedRef.current = media.matches;
    let raf = 0;
    let lastTime = performance.now();

    const draw = (now: number, advance: boolean) => {
      const dpr = window.devicePixelRatio || 1;
      const width = canvas.clientWidth || 640;
      const height = canvas.clientHeight || 160;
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
      const fg2 = styles.getPropertyValue("--fg-2").trim() || "#b4acc8";
      const hot = styles.getPropertyValue("--negative").trim() || "#fb7185";
      const pos = styles.getPropertyValue("--positive").trim() || "#34d399";
      const bgDeep =
        styles.getPropertyValue("--glass-deep").trim() || "rgba(14,11,23,0.94)";

      const {
        meters: m,
        spectrum: spec,
        bpm: curBpm,
        isAiThinking: ai,
      } = dataRef.current;
      const dt = advance && !reducedRef.current
        ? Math.min(0.05, (now - lastTime) / 1000)
        : 0;
      lastTime = now;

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
      const state = stateRef.current;

      // Peak-hold per bin (decay ~0.95 per frame la 60fps).
      const peaks = peaksRef.current;
      if (spec.length > 0) {
        if (peaks.length !== spec.length) {
          peaks.fill(0);
          peaks.length = spec.length;
        }
        const decay = advance ? Math.pow(0.95, dt * 60) : 0.8;
        for (let i = 0; i < spec.length; i++) {
          const raw = spec[i];
          const level = Number.isFinite(raw) ? Math.min(1, Math.max(0, raw)) : 0;
          const prev = Number.isFinite(peaks[i]) ? peaks[i] : 0;
          const decayed = prev * decay;
          peaks[i] = level >= decayed ? level : decayed;
        }
      }

      ctx.clearRect(0, 0, width, height);
      ctx.fillStyle = bgDeep;
      ctx.fillRect(0, 0, width, height);

      ctx.font = '11px "IBM Plex Mono", ui-monospace, monospace';
      ctx.textBaseline = "top";
      const charW = ctx.measureText("M").width || 6.6;
      const lineH = 11.5;

      // Coloana stângă: planeta ASCII (44x10) + readout pe 4 linii
      const planetRows = 10;
      const planetCols = 44;
      const planet = renderPlanetGrid(state, input, planetCols, planetRows);
      const planetTop = Math.max(4, (height - planetRows * lineH) / 2);
      ctx.fillStyle = m.is_recording ? hot : ai ? pos : acc;
      planet.forEach((line, i) => {
        ctx.fillText(line, 10, planetTop + i * lineH);
      });

      if (width < planetCols * charW + 60) return;

      const readoutLines = renderReadout(state, input).split("\n");
      const readoutX = 10 + planetCols * charW + 14;
      const readoutWidth = Math.max(
        ...readoutLines.map((line) => ctx.measureText(line).width),
      );
      const readoutTop = (height - readoutLines.length * lineH) / 2;
      ctx.fillStyle = fg2;
      readoutLines.forEach((line, i) => {
        ctx.fillText(line, readoutX, readoutTop + i * lineH);
      });

      // Dreapta: spectrul FFT real pe 64 bins (până la 2 coloane/bin), 12 rânduri + axă Hz
      const spectrumX = readoutX + readoutWidth + 14;
      const available = width - spectrumX - 10;
      if (available < charW * 16) return;
      const spectrumCols = Math.min(128, Math.floor(available / charW));
      const spectrumRows = 12;
      const specLines = renderSpectrumGrid(
        state,
        input,
        spectrumCols,
        spectrumRows,
        peaks,
      );
      const specTop = Math.max(4, (height - spectrumRows * lineH - 12) / 2);
      ctx.fillStyle = m.is_recording ? hot : acc;
      specLines.forEach((line, i) => {
        ctx.fillText(line, spectrumX, specTop + i * lineH);
      });

      // Axa de frecvențe sub bare (aceeași scală log ca analizorul: 20 Hz–20 kHz)
      const axisY = specTop + spectrumRows * lineH + 1;
      const axisW = spectrumCols * charW;
      ctx.font = '9px "IBM Plex Mono", ui-monospace, monospace';
      ctx.fillStyle = fg2;
      for (const tick of SPECTRUM_TICKS) {
        const col = frequencyToColumn(tick.hz, spectrumCols);
        const labelW = ctx.measureText(tick.label).width;
        const x = Math.min(
          spectrumX + axisW - labelW,
          Math.max(spectrumX, spectrumX + col * charW - labelW / 2),
        );
        ctx.fillText(tick.label, x, axisY);
      }
      ctx.fillStyle = fg2;
      ctx.globalAlpha = 0.35;
      ctx.fillRect(spectrumX, axisY - 1, axisW, 1);
      ctx.globalAlpha = 1;
    };

    const loop = (now: number) => {
      raf = 0;
      if (document.hidden || reducedRef.current) return;
      draw(now, true);
      raf = window.requestAnimationFrame(loop);
    };
    const start = () => {
      if (raf || document.hidden || reducedRef.current) return;
      raf = window.requestAnimationFrame(loop);
    };
    const stop = () => {
      if (raf) window.cancelAnimationFrame(raf);
      raf = 0;
    };

    drawOnceRef.current = () => {
      if (document.hidden) return;
      draw(performance.now(), false);
    };

    const onVisibility = () => {
      if (document.hidden) stop();
      else if (reducedRef.current) draw(performance.now(), false);
      else start();
    };
    const onMotionChange = (event: MediaQueryListEvent) => {
      reducedRef.current = event.matches;
      if (event.matches) {
        stop();
        draw(performance.now(), false);
      } else {
        start();
      }
    };
    const observer = new MutationObserver(() => {
      if (reducedRef.current) draw(performance.now(), false);
    });

    document.addEventListener("visibilitychange", onVisibility);
    media.addEventListener("change", onMotionChange);
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });

    if (reducedRef.current) draw(performance.now(), false);
    else start();

    return () => {
      stop();
      drawOnceRef.current = null;
      document.removeEventListener("visibilitychange", onVisibility);
      media.removeEventListener("change", onMotionChange);
      observer.disconnect();
    };
  }, []);

  useEffect(() => {
    if (reducedRef.current) drawOnceRef.current?.();
  }, [meters, spectrum, bpm, isAiThinking]);

  return (
    <div className="glass-deep relative h-[160px] w-full shrink-0 overflow-hidden rounded-md">
      <canvas
        ref={canvasRef}
        className="block h-full w-full"
        aria-label="ASCII FFT Spectrum & Waveform Visualizer"
      />
    </div>
  );
}
