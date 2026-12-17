import { describe, expect, it } from "vitest";
import {
  SATURN_RAMP,
  renderSaturnGrid,
  saturnCoverage,
  saturnSpan,
} from "./saturn";

describe("saturn ascii engine", () => {
  it("generează grila 60×26 doar cu caractere din ramp și spațiu", () => {
    const grid = renderSaturnGrid(0.4, 0.3);
    expect(grid).toHaveLength(26);
    for (const line of grid) expect(line).toHaveLength(60);
    for (const line of grid) {
      for (const ch of line) expect(SATURN_RAMP.includes(ch)).toBe(true);
    }
    expect(grid.join("")).toContain("@");
    expect(saturnCoverage(grid)).toBeGreaterThan(0.08);
  });

  it("faza rotește planeta/inelele (grilă diferită la faze diferite)", () => {
    const a = renderSaturnGrid(0, 0.3);
    const b = renderSaturnGrid(1.3, 0.3);
    expect(a).not.toEqual(b);
  });

  it("energia extinde inelele spre exterior", () => {
    const low = renderSaturnGrid(0.7, 0);
    const high = renderSaturnGrid(0.7, 1);
    expect(saturnSpan(high)).toBeGreaterThanOrEqual(saturnSpan(low));
    expect(saturnCoverage(high)).toBeGreaterThan(saturnCoverage(low));
  });

  it("bass-ul extinde inelele mai mult decât energia generală", () => {
    const calm = renderSaturnGrid(0.7, 0.15, { bass: 0 });
    const bassy = renderSaturnGrid(0.7, 0.15, { bass: 1 });
    expect(saturnSpan(bassy)).toBeGreaterThan(saturnSpan(calm));
  });

  it("suportă dimensiuni custom și energie/phase invalide", () => {
    const grid = renderSaturnGrid(Number.NaN, 5, { cols: 40, rows: 18 });
    expect(grid).toHaveLength(18);
    for (const line of grid) expect(line).toHaveLength(40);
    expect(saturnCoverage(grid)).toBeGreaterThan(0.05);
  });
});
