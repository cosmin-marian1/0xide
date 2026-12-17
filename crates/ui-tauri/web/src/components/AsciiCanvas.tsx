import { useEffect, useRef } from "react";
import {
  SPECTRUM_TICKS,
  renderPlanetGrid,
  renderReadout,
  stepAsciiState,
  type AsciiInput,
  type AsciiState,
} from "../engine/ascii";
import {
  buildHeatPalette,
  frequencyToY,
  parseCssColor,
  type Rgb,
} from "../engine/spectrogram";
import type { MeterSnapshot } from "../lib/ipc";

interface AsciiCanvasProps {
  meters: MeterSnapshot;
  spectrum: number[];
  bpm: number;
  isAiThinking: boolean;
}

const HIST_COLS = 200;
const BINS = 64;

interface SpectrumHistory {
  columns: Float32Array[];
  head: number;
  count: number;
  lastSpectrum: number[] | null;
  lastPaletteKey: string;
  image: ImageData | null;
}

function newHistory(): SpectrumHistory {
  return {
    columns: Array.from({ length: HIST_COLS }, () => new Float32Array(BINS)),
    head: 0,
    count: 0,
    lastSpectrum: null,
    lastPaletteKey: "",
    image: null,
  };
}

export function AsciiCanvas({
  meters,
  spectrum,
  bpm,
  isAiThinking,
}: AsciiCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const offscreenRef = useRef<HTMLCanvasElement | null>(null);
  const historyRef = useRef<SpectrumHistory | null>(null);
  const stateRef = useRef<AsciiState>({ phase: 0, smoothEnergy: 0 });
  const dataRef = useRef({ meters, spectrum, bpm, isAiThinking });
  const reducedRef = useRef(false);
  const drawOnceRef = useRef<(() => void) | null>(null);
  dataRef.current = { meters, spectrum, bpm, isAiThinking };

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const offscreen = document.createElement("canvas");
    offscreen.width = HIST_COLS;
    offscreen.height = BINS;
    offscreenRef.current = offscreen;
    const histCtx = offscreen.getContext("2d");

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
      const accCss = styles.getPropertyValue("--acc").trim() || "#c9a7ff";
      const fg2Css = styles.getPropertyValue("--fg-2").trim() || "#b4acc8";
      const hotCss = styles.getPropertyValue("--negative").trim() || "#fb7185";
      const posCss = styles.getPropertyValue("--positive").trim() || "#34d399";
      const bgCss =
        styles.getPropertyValue("--glass-deep").trim() || "rgba(14,11,23,0.94)";

      const acc: Rgb = parseCssColor(accCss) ?? [201, 167, 255];
      const hot: Rgb = parseCssColor(hotCss) ?? [251, 113, 133];
      const low: Rgb = parseCssColor(bgCss) ?? [14, 11, 23];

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

      // Spectrogramă: adaugă o coloană nouă la fiecare cadru de telemetrie.
      const hist = (historyRef.current ??= newHistory());
      let dirtySpectrum = false;
      if (spec.length > 0 && spec !== hist.lastSpectrum) {
        const col = hist.columns[hist.head];
        for (let b = 0; b < BINS; b++) {
          const srcIndex =
            spec.length === BINS
              ? b
              : Math.min(spec.length - 1, Math.floor((b / BINS) * spec.length));
          const raw = spec[srcIndex];
          col[b] = Number.isFinite(raw) ? Math.min(1, Math.max(0, raw)) : 0;
        }
        hist.head = (hist.head + 1) % HIST_COLS;
        hist.count = Math.min(HIST_COLS, hist.count + 1);
        hist.lastSpectrum = spec;
        dirtySpectrum = true;
      }
      const paletteKey = `${accCss}|${hotCss}|${bgCss}`;
      const paletteChanged = paletteKey !== hist.lastPaletteKey;
      if (paletteChanged) hist.lastPaletteKey = paletteKey;

      if (histCtx && (dirtySpectrum || paletteChanged || !hist.image)) {
        const palette = buildHeatPalette(low, acc, hot, 256);
        if (!hist.image) hist.image = histCtx.createImageData(HIST_COLS, BINS);
        const data = hist.image.data;
        for (let x = 0; x < HIST_COLS; x++) {
          const age = HIST_COLS - 1 - x;
          const valid = age < hist.count;
          const colIndex =
            ((hist.head - 1 - age) % HIST_COLS + HIST_COLS) % HIST_COLS;
          const column = hist.columns[colIndex];
          for (let bin = 0; bin < BINS; bin++) {
            const y = BINS - 1 - bin; // 20 Hz jos, 20 kHz sus
            const off = (y * HIST_COLS + x) * 4;
            const raw = valid ? column[bin] : 0;
            const lv = Math.round(Math.pow(raw, 0.7) * 255) * 3;
            data[off] = palette[lv];
            data[off + 1] = palette[lv + 1];
            data[off + 2] = palette[lv + 2];
            data[off + 3] = 255;
          }
        }
        histCtx.putImageData(hist.image, 0, 0);
      }

      ctx.clearRect(0, 0, width, height);
      ctx.fillStyle = bgCss;
      ctx.fillRect(0, 0, width, height);

      ctx.font = '11px "IBM Plex Mono", ui-monospace, monospace';
      ctx.textBaseline = "top";
      const charW = ctx.measureText("M").width || 6.6;
      const lineH = 11.5;

      // Stânga: planeta ASCII (44x10)
      const planetRows = 10;
      const planetCols = 44;
      const planet = renderPlanetGrid(state, input, planetCols, planetRows);
      const planetTop = Math.max(4, (height - planetRows * lineH) / 2);
      ctx.fillStyle = m.is_recording ? hotCss : ai ? posCss : accCss;
      planet.forEach((line, i) => {
        ctx.fillText(line, 10, planetTop + i * lineH);
      });

      if (width < planetCols * charW + 70) return;

      // Readout pe 4 linii
      const readoutLines = renderReadout(state, input).split("\n");
      const readoutX = 10 + planetCols * charW + 12;
      const readoutWidth = Math.max(
        ...readoutLines.map((line) => ctx.measureText(line).width),
      );
      const readoutTop = (height - readoutLines.length * lineH) / 2;
      ctx.fillStyle = fg2Css;
      readoutLines.forEach((line, i) => {
        ctx.fillText(line, readoutX, readoutTop + i * lineH);
      });

      // Dreapta: spectrogramă waterfall reală + axă verticală Hz
      const axisW = 30;
      const spectrumX = readoutX + readoutWidth + 12 + axisW;
      const available = width - spectrumX - 10;
      if (available < 120) return;
      const specTop = 10;
      const specH = height - 20;

      ctx.imageSmoothingEnabled = true;
      ctx.drawImage(
        offscreen,
        0,
        0,
        HIST_COLS,
        BINS,
        spectrumX,
        specTop,
        available,
        specH,
      );

      ctx.strokeStyle = "rgba(128,128,128,0.35)";
      ctx.lineWidth = 1;
      ctx.strokeRect(spectrumX + 0.5, specTop + 0.5, available - 1, specH - 1);

      ctx.font = '9px "IBM Plex Mono", ui-monospace, monospace';
      ctx.textBaseline = "middle";
      ctx.fillStyle = fg2Css;
      for (const tick of SPECTRUM_TICKS) {
        const y = specTop + frequencyToY(tick.hz, specH);
        const labelW = ctx.measureText(tick.label).width;
        const clampedY = Math.max(specTop + 5, Math.min(specTop + specH - 5, y));
        ctx.fillText(tick.label, spectrumX - 5 - labelW, clampedY);
      }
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
      offscreenRef.current = null;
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
        aria-label="ASCII planet, FFT spectrogram and loudness readout"
      />
    </div>
  );
}
