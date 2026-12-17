// Matematică ASCII pură pentru vizualizatorul planetă/spectru (fără DOM/canvas).
// Interfață convenită cu UI: `stepAsciiState` (bucla rAF) + grid-uri de caractere.

export const SHADE_RAMP = " .:-=+*#%@";
export const TAU = Math.PI * 2;

export interface AsciiState {
  phase: number;
  smoothEnergy: number;
}

export interface AsciiInput {
  peakL: number;
  peakR: number;
  /** Istoric spectru 64 bins (rezervat pentru ulterior; formula actuală e cea din ascii_viz.rs). */
  spectrum?: readonly number[];
  bpm: number;
  isPlaying: boolean;
  isRecording: boolean;
  isAiThinking?: boolean;
  dt: number;
  vocalPeakL?: number;
  vocalPeakR?: number;
  beatPeakL?: number;
  beatPeakR?: number;
  compGrDb?: number;
}

export function initialAsciiState(): AsciiState {
  return { phase: 0, smoothEnergy: 0 };
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

function vocalPeakLOf(input: AsciiInput): number {
  return input.vocalPeakL ?? input.peakL;
}

function vocalPeakROf(input: AsciiInput): number {
  return input.vocalPeakR ?? input.peakR;
}

function beatPeakLOf(input: AsciiInput): number {
  return input.beatPeakL ?? input.peakL;
}

function beatPeakROf(input: AsciiInput): number {
  return input.beatPeakR ?? input.peakR;
}

function energyPeak(input: AsciiInput): number {
  return clamp(
    Math.max(
      vocalPeakLOf(input),
      vocalPeakROf(input),
      beatPeakLOf(input),
      beatPeakROf(input),
    ),
    0,
    1,
  );
}

/** Pas rAF: identic cu update-ul din `AsciiVisualizer::ui`. */
export function stepAsciiState(state: AsciiState, input: AsciiInput): AsciiState {
  const peak = energyPeak(input);
  const targetEnergy = input.isPlaying ? Math.max(peak, 0.18) : 0.08;
  const smoothEnergy =
    state.smoothEnergy +
    (targetEnergy - state.smoothEnergy) * clamp(input.dt * 8.0, 0.05, 1.0);
  const speed =
    clamp(input.bpm / 120.0, 0.5, 2.5) * (0.45 + smoothEnergy * 1.4);
  const phase = (((state.phase + input.dt * speed) % TAU) + TAU) % TAU;
  return { phase, smoothEnergy };
}

/** Grila ASCII Planet (44x9 implicit), cu umbrire Lambert + inel orbital. */
export function renderPlanetGrid(
  state: AsciiState,
  _input: AsciiInput,
  cols = 44,
  rows = 9,
): string[] {
  const pulse = 1.0 + state.smoothEnergy * 0.16;
  const lightX = Math.cos(state.phase);
  const lightZ = Math.sin(state.phase);
  const lightY = -0.35;
  const radius = 0.72 * pulse;
  const radiusSq = radius * radius;
  const ringTarget = 1.18 + state.smoothEnergy * 0.22;
  const out: string[] = [];

  for (let r = 0; r < rows; r++) {
    let line = "";
    const ny = (r / (rows - 1)) * 2.0 - 1.0;
    for (let c = 0; c < cols; c++) {
      const nx = ((c / (cols - 1)) * 2.0 - 1.0) * 2.2;
      const dist2 = nx * nx + ny * ny;
      let ch: string;
      if (dist2 <= radiusSq) {
        const nz = Math.sqrt(radiusSq - dist2) / radius;
        const sx = nx / radius;
        const sy = ny / radius;
        const lambert = clamp(sx * lightX + sy * lightY + nz * lightZ, 0, 1);
        const idx = Math.min(
          Math.round(lambert * (SHADE_RAMP.length - 1)),
          SHADE_RAMP.length - 1,
        );
        ch = SHADE_RAMP[idx];
      } else {
        // Inel orbital înclinat, reactiv la energia beat/vocală.
        const rx = nx * 0.92 + ny * 0.38;
        const ry = -nx * 0.38 + ny * 0.92;
        const ringR = Math.sqrt(rx * rx + (ry * 3.2) * (ry * 3.2));
        if (Math.abs(ringR - ringTarget) < 0.11) {
          const shimmer = Math.sin(rx * 5.0 + state.phase * 2.0) * 0.5 + 0.5;
          ch = shimmer > 0.65 ? "*" : shimmer > 0.3 ? "-" : ".";
        } else if ((c * 19 + r * 37) % 53 === 0) {
          ch = ".";
        } else {
          ch = " ";
        }
      }
      line += ch;
    }
    out.push(line);
  }
  return out;
}

/** Coloanele grilei de spectru pentru lățimea canvas-ului (ca în ascii_viz.rs). */
export function spectrumCols(width: number): number {
  return Math.trunc(clamp((width - 28.0) / 7.0, 24, 88));
}

export const SPECTRUM_SHADE = "@%#*+=-:";
export const SPECTRUM_MIN_HZ = 20;
export const SPECTRUM_MAX_HZ = 20_000;
export const SPECTRUM_TICKS: readonly { hz: number; label: string }[] = [
  { hz: 20, label: "20" },
  { hz: 50, label: "50" },
  { hz: 100, label: "100" },
  { hz: 200, label: "200" },
  { hz: 500, label: "500" },
  { hz: 1_000, label: "1k" },
  { hz: 2_000, label: "2k" },
  { hz: 5_000, label: "5k" },
  { hz: 10_000, label: "10k" },
  { hz: 20_000, label: "20k" },
];

/** Coloana (0..cols) pentru o frecvență, pe scara logaritmică a analizorului 20 Hz–20 kHz. */
export function frequencyToColumn(hz: number, cols: number): number {
  const clamped = clamp(hz, SPECTRUM_MIN_HZ, SPECTRUM_MAX_HZ);
  const ratio = Math.log(SPECTRUM_MAX_HZ / SPECTRUM_MIN_HZ);
  return (Math.log(clamped / SPECTRUM_MIN_HZ) / ratio) * cols;
}

/** Grila ASCII Wave: bare verticale din spectrul FFT real (64 bins), cu fallback la formula originală. */
export function renderSpectrumGrid(
  state: AsciiState,
  input: AsciiInput,
  cols: number,
  rows = 8,
  peaks?: readonly number[],
): string[] {
  const out: string[] = [];
  const bins = input.spectrum;
  if (bins && bins.length > 0) {
    const levels: number[] = new Array(cols);
    const peakLevels: number[] = new Array(cols);
    for (let c = 0; c < cols; c++) {
      const idx = Math.min(bins.length - 1, Math.floor((c / cols) * bins.length));
      const raw = bins[idx];
      levels[c] = Number.isFinite(raw) ? clamp(raw, 0, 1) : 0;
      const peak = peaks && idx < peaks.length ? peaks[idx] : 0;
      peakLevels[c] = Number.isFinite(peak) ? clamp(peak, 0, 1) : 0;
    }
    for (let r = 0; r < rows; r++) {
      const threshold = 1.0 - r / (rows - 1);
      const shade =
        SPECTRUM_SHADE[
          Math.min(
            SPECTRUM_SHADE.length - 1,
            Math.round((r / (rows - 1)) * (SPECTRUM_SHADE.length - 1)),
          )
        ];
      let line = "";
      for (let c = 0; c < cols; c++) {
        const level = levels[c];
        const peak = peakLevels[c];
        const peakRow =
          Math.min(rows - 1, Math.max(0, Math.floor((1 - peak) * (rows - 1))));
        if (level > 0.001 && level >= threshold) {
          line += shade;
        } else if (peak > 0.001 && peak > level + 0.001 && r === peakRow) {
          line += "^";
        } else {
          line += " ";
        }
      }
      out.push(line);
    }
    return out;
  }

  const peak = Math.max(vocalPeakLOf(input), beatPeakLOf(input));
  for (let r = 0; r < rows; r++) {
    const threshold = 1.0 - r / (rows - 1);
    let line = "";
    for (let c = 0; c < cols; c++) {
      const t = c / cols;
      const wave =
        (Math.sin(t * 14.0 + state.phase * 2.0) * 0.5 + 0.5) *
          (0.35 + state.smoothEnergy * 0.65) +
        (Math.cos(t * 29.0 - state.phase * 3.0) * 0.5 + 0.5) * (peak * 0.4);
      let ch: string;
      if (wave >= threshold) {
        ch = threshold > 0.78 ? "#" : threshold > 0.45 ? "=" : ":";
      } else {
        ch = " ";
      }
      line += ch;
    }
    out.push(line);
  }
  return out;
}

/** Bara ASCII `[####....]`, ca ascii_bar din ascii_viz.rs. */
export function asciiBar(level: number, width: number): string {
  const filled = Math.min(
    Math.round(clamp(level, 0, 1) * width),
    width,
  );
  return `[${"#".repeat(filled)}${".".repeat(width - filled)}]`;
}

/** Readout-ul compact VOCAL/BEAT/COMP/PHASE (afișat în dreapta planetei). */
export function renderReadout(
  state: AsciiState,
  input: AsciiInput,
  width = 16,
): string {
  const vocal = Math.max(vocalPeakLOf(input), vocalPeakROf(input));
  const beat = Math.max(beatPeakLOf(input), beatPeakROf(input));
  const gr = clamp(Math.abs(input.compGrDb ?? 0) / 12.0, 0, 1);
  const phase = state.phase.toFixed(2).padStart(4, " ");
  return [
    `VOCAL  ${asciiBar(vocal, width)}`,
    `BEAT   ${asciiBar(beat, width)}`,
    `COMP   ${asciiBar(gr, width)}`,
    `PHASE  ${phase} rad`,
  ].join("\n");
}
