import { describe, expect, it } from "vitest";

import {
  buildHeatPalette,
  frequencyToY,
  heatColor,
  heatIndex,
  mixRgb,
  parseCssColor,
  type Rgb,
} from "./spectrogram";

const LOW: Rgb = [14, 11, 23];
const ACC: Rgb = [201, 167, 255];
const HOT: Rgb = [251, 113, 133];

describe("spectrogram engine", () => {
  it("parseCssColor acceptă hex și rgb/rgba, respinge invalidul", () => {
    expect(parseCssColor("#c9a7ff")).toEqual([201, 167, 255]);
    expect(parseCssColor("#fff")).toEqual([255, 255, 255]);
    expect(parseCssColor("rgba(14, 11, 23, 0.94)")).toEqual([14, 11, 23]);
    expect(parseCssColor("rgb(1,2,3)")).toEqual([1, 2, 3]);
    expect(parseCssColor("nu-e-culoare")).toBeNull();
    expect(parseCssColor("")).toBeNull();
  });

  it("heatColor merge low → accent → hot → alb și clampează", () => {
    expect(heatColor(0, LOW, ACC, HOT)).toEqual(LOW);
    expect(heatColor(0.55, LOW, ACC, HOT)).toEqual(ACC);
    expect(heatColor(0.85, LOW, ACC, HOT)).toEqual(HOT);
    expect(heatColor(1, LOW, ACC, HOT)).toEqual([255, 255, 255]);
    expect(heatColor(5, LOW, ACC, HOT)).toEqual([255, 255, 255]);
    expect(heatColor(-2, LOW, ACC, HOT)).toEqual(LOW);
    expect(heatColor(Number.NaN, LOW, ACC, HOT)).toEqual(LOW);
    expect(mixRgb(LOW, ACC, 0.5)).toEqual([
      Math.round(14 + (201 - 14) * 0.5),
      Math.round(11 + (167 - 11) * 0.5),
      Math.round(23 + (255 - 23) * 0.5),
    ]);
  });

  it("heatIndex crește monoton cu nivelul și tratează NaN", () => {
    expect(heatIndex(0)).toBe(0);
    expect(heatIndex(1)).toBe(255);
    expect(heatIndex(Number.NaN)).toBe(0);
    expect(heatIndex(0.25)).toBeLessThan(heatIndex(0.5));
    expect(heatIndex(0.5)).toBeLessThan(heatIndex(0.75));
  });

  it("buildHeatPalette are 256×3 intrări și capetele corecte", () => {
    const lut = buildHeatPalette(LOW, ACC, HOT);
    expect(lut.length).toBe(256 * 3);
    expect(Array.from(lut.slice(0, 3))).toEqual(Array.from(LOW));
    expect(Array.from(lut.slice(255 * 3))).toEqual([255, 255, 255]);
  });

  it("frequencyToY pune 20 kHz sus, 20 Hz jos, 2 kHz la 1/3", () => {
    expect(frequencyToY(20, 101)).toBeCloseTo(100, 9);
    expect(frequencyToY(20_000, 101)).toBeCloseTo(0, 9);
    expect(frequencyToY(2_000, 101)).toBeCloseTo(100 / 3, 9);
    expect(frequencyToY(1, 101)).toBeCloseTo(100, 9);
    expect(frequencyToY(100_000, 101)).toBeCloseTo(0, 9);
    expect(frequencyToY(500, 1)).toBe(0);
  });
});
