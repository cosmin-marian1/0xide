import { describe, expect, it } from "vitest";

import {
  SHADE_RAMP,
  SPECTRUM_TICKS,
  TAU,
  asciiBar,
  frequencyToColumn,
  initialAsciiState,
  renderPlanetGrid,
  renderReadout,
  renderSpectrumGrid,
  spectrumCols,
  stepAsciiState,
  type AsciiInput,
  type AsciiState,
} from "./ascii";

function baseInput(overrides: Partial<AsciiInput> = {}): AsciiInput {
  return {
    peakL: 0.5,
    peakR: 0.5,
    spectrum: new Array(64).fill(0),
    bpm: 120,
    isPlaying: true,
    isRecording: false,
    isAiThinking: false,
    dt: 1 / 60,
    ...overrides,
  };
}

function countNonSpace(grid: readonly string[]): number {
  let n = 0;
  for (const line of grid) for (const ch of line) if (ch !== " ") n++;
  return n;
}

describe("ascii engine (port ascii_viz.rs)", () => {
  it("SHADE_RAMP e exact cel din Rust", () => {
    expect(SHADE_RAMP).toBe(" .:-=+*#%@");
  });

  it("starea inițială e phase=0, smoothEnergy=0", () => {
    expect(initialAsciiState()).toEqual({ phase: 0, smoothEnergy: 0 });
  });

  it("stepAsciiState: idle țintește 0.08, play ține min 0.18 din peak", () => {
    const idle = stepAsciiState(initialAsciiState(), {
      ...baseInput(),
      isPlaying: false,
      dt: 1,
    });
    expect(idle.smoothEnergy).toBeCloseTo(0.08, 12);

    const quietPlay = stepAsciiState(initialAsciiState(), {
      ...baseInput({ peakL: 0.01, peakR: 0.02, dt: 1 }),
    });
    expect(quietPlay.smoothEnergy).toBeCloseTo(0.18, 12);

    const loudPlay = stepAsciiState(initialAsciiState(), {
      ...baseInput({ peakL: 1.0, peakR: 0.3, dt: 1 }),
    });
    expect(loudPlay.smoothEnergy).toBeCloseTo(1.0, 12);
  });

  it("stepAsciiState: peak e clampat 0..1 și include vocal/beat", () => {
    const s = stepAsciiState(initialAsciiState(), {
      ...baseInput({
        beatPeakR: 0.9,
        vocalPeakL: 0.01,
        dt: 1,
      }),
    });
    expect(s.smoothEnergy).toBeCloseTo(0.9, 12);

    const over = stepAsciiState(initialAsciiState(), {
      ...baseInput({ peakL: 5, peakR: 5, dt: 1 }),
    });
    expect(over.smoothEnergy).toBeCloseTo(1, 12);

    const neg = stepAsciiState(initialAsciiState(), {
      ...baseInput({ peakL: -5, peakR: -5, dt: 1 }),
    });
    expect(neg.smoothEnergy).toBeCloseTo(0.18, 12);
  });

  it("stepAsciiState: factorul dt*8 e clampat la [0.05, 1]", () => {
    const tiny = stepAsciiState(initialAsciiState(), {
      ...baseInput({ peakL: 0, peakR: 0, isPlaying: true, dt: 0 }),
    });
    expect(tiny.smoothEnergy).toBeCloseTo(0.18 * 0.05, 12);

    const huge = stepAsciiState(initialAsciiState(), {
      ...baseInput({ peakL: 0, peakR: 0, isPlaying: true, dt: 10 }),
    });
    expect(huge.smoothEnergy).toBeCloseTo(0.18, 12);
  });

  it("stepAsciiState: viteza depinde de bpm (clamp 0.5..2.5) și energie", () => {
    const input = baseInput({ bpm: 120, isPlaying: true, dt: 1 });
    const at120 = stepAsciiState(initialAsciiState(), input);
    // factor dt = 1 -> smooth = max(peak, 0.18) = 0.5
    const speed = 1.0 * (0.45 + 0.5 * 1.4);
    expect(at120.phase).toBeCloseTo(speed, 12);

    const slow = stepAsciiState(initialAsciiState(), {
      ...input,
      bpm: 30,
    });
    expect(slow.phase).toBeCloseTo(0.5 * (0.45 + 0.5 * 1.4), 12);

    const fast = stepAsciiState(initialAsciiState(), {
      ...input,
      bpm: 600,
    });
    expect(fast.phase).toBeCloseTo(2.5 * (0.45 + 0.5 * 1.4), 12);
  });

  it("stepAsciiState: phase se înfășoară în [0, TAU) și e pur", () => {
    const state: AsciiState = { phase: TAU - 0.1, smoothEnergy: 0.2 };
    const before = { ...state };
    const next = stepAsciiState(state, baseInput({ dt: 1 }));
    expect(state).toEqual(before);
    expect(next).not.toBe(state);
    expect(next.phase).toBeGreaterThanOrEqual(0);
    expect(next.phase).toBeLessThan(TAU);
  });

  it("renderPlanetGrid: 44x9, doar caractere din ramp/inel/spațiu, determinist", () => {
    const state: AsciiState = { phase: 0.7, smoothEnergy: 0.55 };
    const input = baseInput();
    const grid = renderPlanetGrid(state, input);
    expect(grid).toHaveLength(9);
    for (const line of grid) expect(line).toHaveLength(44);
    const allowed = new Set([...SHADE_RAMP, "*", "-"]);
    for (const line of grid) {
      for (const ch of line) expect(allowed.has(ch)).toBe(true);
    }
    expect(renderPlanetGrid(state, input)).toEqual(grid);
  });

  it("renderPlanetGrid: centrul e luminat la '@' când lumină e frontală", () => {
    const grid = renderPlanetGrid(
      { phase: Math.PI / 2, smoothEnergy: 0 },
      baseInput(),
    );
    expect(grid[4][22]).toBe("@");
  });

  it("renderPlanetGrid: energia schimbă pulsația (reacție la beat)", () => {
    const input = baseInput();
    const low = renderPlanetGrid({ phase: 0.3, smoothEnergy: 0 }, input);
    const high = renderPlanetGrid({ phase: 0.3, smoothEnergy: 1 }, input);
    expect(high).not.toEqual(low);
    expect(countNonSpace(high)).toBeGreaterThan(0);
    expect(countNonSpace(low)).toBeGreaterThan(0);
  });

  it("renderPlanetGrid: suportă dimensiuni custom", () => {
    const grid = renderPlanetGrid(
      { phase: 0, smoothEnergy: 0 },
      baseInput(),
      20,
      5,
    );
    expect(grid).toHaveLength(5);
    for (const line of grid) expect(line).toHaveLength(20);
  });

  it("spectrumCols: lățime → coloane clamp 24..88", () => {
    expect(spectrumCols(0)).toBe(24);
    expect(spectrumCols(320)).toBe(41);
    expect(spectrumCols(196)).toBe(24);
    expect(spectrumCols(203)).toBe(25);
    expect(spectrumCols(1000)).toBe(88);
  });

  it("renderSpectrumGrid: bare reale din spectru (64 bins) — nivel 1 umple toată coloana", () => {
    const state: AsciiState = { phase: 1.2, smoothEnergy: 0.9 };
    const spectrum = new Array(64).fill(0);
    spectrum[10] = 1;
    spectrum[20] = 0.5;
    const input = baseInput({ spectrum });
    const grid = renderSpectrumGrid(state, input, 64, 8);
    expect(grid).toHaveLength(8);
    for (const line of grid) expect(line).toHaveLength(64);
    // coloana 10 (bin 10 = 1.0): toate cele 8 rânduri, umbrită de sus în jos
    expect(grid.map((line) => line[10]).join("")).toBe("@%#*+=-:");
    // coloana 20 (bin 20 = 0.5): doar rândurile cu prag <= 0.5
    expect(grid.slice(0, 4).every((line) => line[20] === " ")).toBe(true);
    expect(grid.slice(4).every((line) => line[20] !== " ")).toBe(true);
    // coloanele fără semnal rămân goale
    expect(grid.every((line) => line[11] === " " && line[63] === " ")).toBe(true);
  });

  it("renderSpectrumGrid: spectru zerou = gol, valori invalide/în afara limitelor clampate", () => {
    const state: AsciiState = { phase: 0, smoothEnergy: 0 };
    const silent = new Array(64).fill(0);
    silent[0] = 5;
    silent[1] = -2;
    silent[2] = Number.NaN;
    const grid = renderSpectrumGrid(state, baseInput({ spectrum: silent }), 64, 4);
    expect(grid[0][0]).toBe("@");
    expect(grid[3][0]).toBe(":");
    expect(grid.every((line) => line[1] === " " && line[2] === " " && line[3] === " ")).toBe(true);
    // coloana care mapează bin 0 (5 → clamp 1) e plină
    expect(grid.every((line) => line[0] !== " ")).toBe(true);
  });

  it("renderSpectrumGrid: fallback la formula originală fără spectrum", () => {
    const state: AsciiState = { phase: 1.2, smoothEnergy: 0.9 };
    const input = baseInput({ spectrum: undefined, vocalPeakL: 0.4, beatPeakL: 0.6 });
    const grid = renderSpectrumGrid(state, input, 32);
    expect(grid).toHaveLength(8);
    for (const line of grid) {
      expect(line).toHaveLength(32);
      for (const ch of line) expect([" ", "#", "=", ":"]).toContain(ch);
    }
    // threshold 0 pe ultimul rând → wave >= 0 mereu adevărat
    expect(grid[7].includes(" ")).toBe(false);
    expect(renderSpectrumGrid(state, input, 32)).toEqual(grid);
  });

  it("renderSpectrumGrid: pragurile dau '#' la vârf, ':' în jos, spațiu sub prag", () => {
    const state: AsciiState = { phase: 0, smoothEnergy: 1 };
    const grid = renderSpectrumGrid(
      state,
      baseInput({ spectrum: undefined, vocalPeakL: 1, beatPeakL: 1 }),
      64,
      8,
    );
    const chars = new Set(grid.join(""));
    expect(chars.has("#")).toBe(true);
    expect(chars.has("=")).toBe(true);
    expect(chars.has(":")).toBe(true);
    expect(chars.has(" ")).toBe(true);
  });

  it("asciiBar: clamp, umplere cu rotunjire și capete", () => {
    expect(asciiBar(0, 16)).toBe("[................]");
    expect(asciiBar(1, 16)).toBe("[################]");
    expect(asciiBar(0.5, 16)).toBe("[########........]");
    expect(asciiBar(2, 4)).toBe("[####]");
    expect(asciiBar(-1, 4)).toBe("[....]");
  });

  it("renderReadout: VOCAL/BEAT/COMP/PHASE ca în ascii_viz.rs", () => {
    const out = renderReadout(
      { phase: 0, smoothEnergy: 0 },
      baseInput({
        vocalPeakL: 0.5,
        vocalPeakR: 0.25,
        beatPeakL: 0.25,
        beatPeakR: 0.75,
        compGrDb: -6,
      }),
      8,
    );
    expect(out).toBe(
      [
        "VOCAL  [####....]",
        "BEAT   [######..]",
        "COMP   [####....]",
        "PHASE  0.00 rad",
      ].join("\n"),
    );
  });

  it("renderReadout: fallback la peakL/peakR fără câmpuri vocal/beat", () => {
    const out = renderReadout(
      { phase: 1.5, smoothEnergy: 0 },
      baseInput({ peakL: 0.5, peakR: 0.5 }),
      4,
    );
    expect(out).toBe(
      [
        "VOCAL  [##..]",
        "BEAT   [##..]",
        "COMP   [....]",
        "PHASE  1.50 rad",
      ].join("\n"),
    );
  });

  it("frequencyToColumn: scală log 20 Hz–20 kHz + ticks ordonate", () => {
    expect(frequencyToColumn(20, 64)).toBeCloseTo(0, 9);
    expect(frequencyToColumn(20_000, 64)).toBeCloseTo(64, 9);
    expect(frequencyToColumn(2_000, 60)).toBeCloseTo(40, 9);
    expect(frequencyToColumn(5, 64)).toBe(0);
    expect(frequencyToColumn(50_000, 64)).toBe(64);
    expect(SPECTRUM_TICKS.map((t) => t.label)).toEqual([
      "20", "50", "100", "200", "500", "1k", "2k", "5k", "10k", "20k",
    ]);
    for (let i = 1; i < SPECTRUM_TICKS.length; i++) {
      expect(SPECTRUM_TICKS[i].hz).toBeGreaterThan(SPECTRUM_TICKS[i - 1].hz);
    }
  });

  it("renderSpectrumGrid: peak-hold desenează '^' deasupra barei pe același bin", () => {
    const state: AsciiState = { phase: 0, smoothEnergy: 0 };
    const spectrum = new Array(64).fill(0);
    const peaks = new Array(64).fill(0);
    spectrum[10] = 0.4;
    peaks[10] = 0.8;
    const grid = renderSpectrumGrid(
      state,
      baseInput({ spectrum }),
      64,
      8,
      peaks,
    );
    // peak 0.8 → rândul 1 (prag 0.857 > 0.4, deci celula e goală → marker)
    expect(grid[1][10]).toBe("^");
    // bara umple rândurile cu prag <= 0.4 (5..7)
    expect(grid.slice(2, 5).every((line) => line[10] === " ")).toBe(true);
    expect(grid.slice(5).every((line) => line[10] !== " ")).toBe(true);
    // restul coloanelor rămân goale
    expect(grid.every((line) => line[11] === " ")).toBe(true);
  });
});
