import { describe, expect, it } from "vitest";
import { clampVocalParams, diffVocalParams } from "./ai";
import { defaultVocalChainParams } from "./ipc";

describe("ai params clamp & diff", () => {
  it("clamps out-of-range and non-finite values", () => {
    const base = defaultVocalChainParams();
    const clamped = clampVocalParams({
      ...base,
      hpf_hz: 9999,
      comp_ratio: Number.NaN,
      limiter_ceiling_db: -20,
      eq_bands: base.eq_bands.map((b, i) =>
        i === 0 ? { ...b, gain_db: 40 } : b,
      ),
    });
    expect(clamped.hpf_hz).toBe(250);
    expect(clamped.comp_ratio).toBe(2);
    expect(clamped.limiter_ceiling_db).toBe(-6);
    expect(clamped.eq_bands[0].gain_db).toBe(18);
  });

  it("produces readable diff rows for changed parameters", () => {
    const a = defaultVocalChainParams();
    const b = { ...a, hpf_hz: 85, comp_ratio: 3.5 };
    const rows = diffVocalParams(a, b);
    expect(rows.map((r) => r.label)).toEqual(["HPF", "Comp Ratio"]);
  });
});
