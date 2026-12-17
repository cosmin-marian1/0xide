import { describe, expect, it, beforeEach } from "vitest";
import {
  FALLBACK_PLUGIN_CATALOG,
  clampParamValue,
  defaultParamsForDescriptor,
  deleteUserPreset,
  formatParamValue,
  loadUserPresets,
  normalizedToParam,
  paramToNormalized,
  saveUserPreset,
} from "./pluginCatalog";

describe("pluginCatalog helpers", () => {
  beforeEach(() => {
    const store = new Map<string, string>();
    (globalThis as unknown as { window: { localStorage: Storage } }).window = {
      localStorage: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => {
          store.set(k, v);
        },
        removeItem: (k: string) => {
          store.delete(k);
        },
        clear: () => store.clear(),
        key: (i: number) => Array.from(store.keys())[i] ?? null,
        get length() {
          return store.size;
        },
      },
    };
  });

  it("contains all 20 suite plugins with unique kinds 100..119", () => {
    expect(FALLBACK_PLUGIN_CATALOG).toHaveLength(20);
    const kinds = FALLBACK_PLUGIN_CATALOG.map((d) => d.kind).sort((a, b) => a - b);
    expect(kinds[0]).toBe(100);
    expect(kinds[kinds.length - 1]).toBe(119);
    expect(new Set(kinds).size).toBe(20);
  });

  it("round-trips linear, log, and discrete tapers", () => {
    const linear = {
      key: "mix",
      name: "Mix",
      unit: "%",
      min: 0,
      max: 100,
      default: 50,
      taper: "linear" as const,
      description: "",
    };
    expect(normalizedToParam(linear, paramToNormalized(linear, 75))).toBeCloseTo(75, 4);

    const log = {
      key: "xover1_hz",
      name: "Xover 1",
      unit: "Hz",
      min: 60,
      max: 500,
      default: 180,
      taper: "log" as const,
      description: "",
    };
    expect(normalizedToParam(log, paramToNormalized(log, 180))).toBeCloseTo(180, 3);

    const discrete = {
      key: "scale",
      name: "Scale",
      unit: "",
      min: 0,
      max: 3,
      default: 0,
      taper: "discrete" as const,
      description: "",
    };
    expect(clampParamValue(discrete, 2.4)).toBe(2);
    expect(clampParamValue(discrete, Number.NaN)).toBe(0);
    expect(formatParamValue(discrete, 2)).toBe("2");
  });

  it("persists and deletes user presets in localStorage", () => {
    const desc = FALLBACK_PLUGIN_CATALOG[1];
    const defaults = defaultParamsForDescriptor(desc);
    expect(defaults).toHaveLength(desc.params.length);

    saveUserPreset(desc.kind, "Punchy Rap", [80, 60, 50, 50, 100, 100]);
    expect(loadUserPresets(desc.kind)).toHaveLength(1);
    expect(loadUserPresets(desc.kind)[0].name).toBe("Punchy Rap");

    deleteUserPreset(desc.kind, "Punchy Rap");
    expect(loadUserPresets(desc.kind)).toHaveLength(0);
  });
});
