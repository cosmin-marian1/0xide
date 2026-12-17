// Pure ASCII visualization engine stub — matches interface agreed with @deepseek (branch t28-dsp-ascii).
// Replaced by full port of crates/ui/src/ascii_viz.rs on integration.

export const SHADE_RAMP = " .:-=+*#%@";

export interface AsciiState {
  phase: number;
  smoothEnergy: number;
}

export interface AsciiInput {
  peakL: number;
  peakR: number;
  vocalPeakL?: number;
  vocalPeakR?: number;
  beatPeakL?: number;
  beatPeakR?: number;
  compGrDb?: number;
  spectrum: readonly number[];
  bpm: number;
  isPlaying: boolean;
  isRecording: boolean;
  isAiThinking: boolean;
  dt: number;
}

export function createAsciiState(): AsciiState {
  return { phase: 0, smoothEnergy: 0 };
}

export function stepAsciiState(state: AsciiState, input: AsciiInput): AsciiState {
  const dt = Math.max(0, Math.min(input.dt, 0.1));
  const rawPeak = Math.max(
    input.peakL,
    input.peakR,
    input.vocalPeakL ?? 0,
    input.vocalPeakR ?? 0,
    input.beatPeakL ?? 0,
    input.beatPeakR ?? 0,
  );
  const speed = input.isAiThinking ? 3.2 : input.isPlaying || input.isRecording ? 1.8 : 0.45;
  const smoothEnergy = state.smoothEnergy + (rawPeak - state.smoothEnergy) * Math.min(1, dt * 10);
  return {
    phase: (state.phase + dt * speed) % (Math.PI * 200),
    smoothEnergy,
  };
}

export function renderPlanetGrid(
  state: AsciiState,
  input: AsciiInput,
  cols = 44,
  rows = 9,
): string[] {
  const lines: string[] = [];
  const cx = cols * 0.5;
  const cy = rows * 0.5;
  const rx = Math.min(cols * 0.24, rows * 1.15);
  const ry = rx * 0.46;
  const lx = Math.cos(state.phase * 0.6);
  const ly = -0.35;
  const lz = Math.sin(state.phase * 0.6) * 0.5 + 0.65;
  const lLen = Math.hypot(lx, ly, lz) || 1;
  const rampMax = SHADE_RAMP.length - 1;

  for (let y = 0; y < rows; y++) {
    let row = "";
    for (let x = 0; x < cols; x++) {
      const dx = (x - cx) / rx;
      const dy = (y - cy) / ry;
      const d2 = dx * dx + dy * dy;
      if (d2 <= 1.0) {
        const dz = Math.sqrt(Math.max(0, 1 - d2));
        const dot = (dx * lx + dy * ly + dz * lz) / lLen;
        const energyBoost = state.smoothEnergy * 0.35 + (input.isAiThinking ? 0.2 : 0);
        const lum = Math.max(0.08, Math.min(1, dot * 0.78 + 0.22 + energyBoost));
        const idx = Math.min(rampMax, Math.max(1, Math.round(lum * rampMax)));
        row += SHADE_RAMP[idx];
      } else {
        // Tilted orbital ring
        const rdx = (x - cx) / (rx * 1.75);
        const rdy = (y - cy) / (ry * 0.58) + rdx * 0.35;
        const rd = Math.hypot(rdx, rdy);
        if (Math.abs(rd - 1.0) < 0.14) {
          const shimmer = Math.sin(state.phase * 2.5 + x * 0.4) * 0.5 + 0.5;
          row += shimmer > 0.55 ? "~" : "-";
        } else {
          row += " ";
        }
      }
    }
    lines.push(row);
  }
  return lines;
}

export function renderSpectrumGrid(
  state: AsciiState,
  input: AsciiInput,
  cols: number,
  rows = 8,
): string[] {
  const safeCols = Math.max(8, cols);
  const rampMax = SHADE_RAMP.length - 1;
  const bins = input.spectrum.length > 0 ? input.spectrum : new Array(64).fill(0);
  const heights: number[] = [];

  for (let x = 0; x < safeCols; x++) {
    const binIdx = Math.min(bins.length - 1, Math.floor((x / safeCols) * bins.length));
    const base = Math.max(0, Math.min(1, bins[binIdx] ?? 0));
    const idleWave =
      !input.isPlaying && !input.isRecording
        ? (Math.sin(state.phase * 1.4 + x * 0.25) * 0.5 + 0.5) * 0.16
        : 0;
    const aiWave = input.isAiThinking
      ? (Math.sin(state.phase * 4 + x * 0.35) * 0.5 + 0.5) * 0.55
      : 0;
    heights.push(Math.max(base, idleWave, aiWave) * rows);
  }

  const lines: string[] = [];
  for (let r = rows - 1; r >= 0; r--) {
    let line = "";
    for (let x = 0; x < safeCols; x++) {
      const diff = heights[x] - r;
      if (diff <= 0) {
        line += " ";
      } else {
        const frac = Math.min(1, diff);
        const idx = Math.min(rampMax, Math.max(1, Math.round(frac * rampMax)));
        line += SHADE_RAMP[idx];
      }
    }
    lines.push(line);
  }
  return lines;
}

export function renderReadout(_state: AsciiState, input: AsciiInput): string {
  const vox = Math.max(input.vocalPeakL ?? input.peakL, input.vocalPeakR ?? input.peakR);
  const beat = Math.max(input.beatPeakL ?? 0, input.beatPeakR ?? 0);
  const comp = input.compGrDb ?? 0;
  const mode = input.isRecording
    ? "REC"
    : input.isAiThinking
      ? "AI"
      : input.isPlaying
        ? "PLAY"
        : "IDLE";
  const toDb = (lin: number) => (lin > 1e-4 ? (20 * Math.log10(lin)).toFixed(1) : "-inf");
  return `${mode}  VOX ${toDb(vox)} dB  BEAT ${toDb(beat)} dB  COMP ${comp.toFixed(1)} dB  ${input.bpm.toFixed(1)} BPM`;
}
