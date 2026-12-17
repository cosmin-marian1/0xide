import type { VocalChainParams } from "./ipc";

export const DEVICE_META = [
  { id: 0, name: "HPF", subtitle: "High-Pass Filter" },
  { id: 1, name: "Gate", subtitle: "Noise Gate" },
  { id: 2, name: "EQ", subtitle: "6-Band Parametric" },
  { id: 3, name: "De-Ess", subtitle: "Sibilance Control" },
  { id: 4, name: "Comp", subtitle: "Dynamics Compressor" },
  { id: 5, name: "Sat", subtitle: "Analog Saturation" },
  { id: 6, name: "Limiter", subtitle: "True Ceiling Limiter" },
] as const;

export const MIDDLE_IDS = [0, 1, 2, 3, 4];
export const DEFAULT_ORDER = [...MIDDLE_IDS];

export const BASE_PARAMS: VocalChainParams = {
  bypass: false,
  hpf_hz: 20,
  gate_thresh_db: -60,
  eq_bands: [250, 500, 1_000, 2_500, 5_000, 10_000].map((freq_hz) => ({
    freq_hz,
    gain_db: 0,
    q: 1,
    enabled: true,
  })),
  deess_freq_hz: 6_500,
  deess_thresh_db: 0,
  comp_thresh_db: -18,
  comp_ratio: 2,
  comp_attack_ms: 10,
  comp_release_ms: 100,
  comp_makeup_db: 0,
  sat_drive: 0,
  sat_mix: 0,
  limiter_ceiling_db: -1,
};

export function cloneParams(p: VocalChainParams): VocalChainParams {
  return { ...p, eq_bands: p.eq_bands.map((band) => ({ ...band })) };
}

function makePreset(overrides: Partial<VocalChainParams>): VocalChainParams {
  return { ...cloneParams(BASE_PARAMS), ...overrides };
}

export const PRESET_NEUTRAL = makePreset({
  hpf_hz: 20,
  gate_thresh_db: -80,
  deess_thresh_db: 0,
  comp_thresh_db: 0,
  comp_ratio: 1,
  comp_makeup_db: 0,
  sat_drive: 0,
  sat_mix: 0,
  eq_bands: BASE_PARAMS.eq_bands.map((band) => ({ ...band, gain_db: 0 })),
});

export const PRESET_VOCAL = makePreset({
  hpf_hz: 80,
  gate_thresh_db: -55,
  eq_bands: [
    { freq_hz: 120, gain_db: -2, q: 1, enabled: false },
    { freq_hz: 300, gain_db: -1.5, q: 1, enabled: true },
    { freq_hz: 900, gain_db: -1, q: 1.2, enabled: true },
    { freq_hz: 3_000, gain_db: 1.5, q: 1, enabled: true },
    { freq_hz: 6_000, gain_db: 0, q: 1, enabled: false },
    { freq_hz: 12_000, gain_db: 1, q: 1, enabled: true },
  ],
  deess_freq_hz: 6_500,
  deess_thresh_db: -24,
  comp_thresh_db: -18,
  comp_ratio: 3,
  comp_attack_ms: 10,
  comp_release_ms: 120,
  comp_makeup_db: 4,
  sat_drive: 0.15,
  sat_mix: 0.1,
  limiter_ceiling_db: -1,
});

export const PRESET_PODCAST: VocalChainParams = {
  ...cloneParams(PRESET_VOCAL),
  hpf_hz: 85,
  gate_thresh_db: -46,
  comp_thresh_db: -20,
  comp_ratio: 3,
  comp_makeup_db: 3.5,
  sat_drive: 0.08,
  sat_mix: 0.15,
  limiter_ceiling_db: -1,
};

export function formatHz(v: number): string {
  return v >= 1_000 ? `${(v / 1_000).toFixed(2)} kHz` : `${Math.round(v)} Hz`;
}

/** Resetează doar pluginul `devId` la valorile din contract/preset default. */
export function resetDeviceParams(
  p: VocalChainParams,
  devId: number,
): VocalChainParams {
  const next = cloneParams(p);
  switch (devId) {
    case 0:
      next.hpf_hz = BASE_PARAMS.hpf_hz;
      break;
    case 1:
      next.gate_thresh_db = BASE_PARAMS.gate_thresh_db;
      break;
    case 2:
      next.eq_bands = cloneParams(BASE_PARAMS).eq_bands;
      break;
    case 3:
      next.deess_freq_hz = BASE_PARAMS.deess_freq_hz;
      next.deess_thresh_db = BASE_PARAMS.deess_thresh_db;
      break;
    case 4:
      next.comp_thresh_db = BASE_PARAMS.comp_thresh_db;
      next.comp_ratio = BASE_PARAMS.comp_ratio;
      next.comp_attack_ms = BASE_PARAMS.comp_attack_ms;
      next.comp_release_ms = BASE_PARAMS.comp_release_ms;
      next.comp_makeup_db = BASE_PARAMS.comp_makeup_db;
      break;
    case 5:
      next.sat_drive = BASE_PARAMS.sat_drive;
      next.sat_mix = BASE_PARAMS.sat_mix;
      break;
    case 6:
      next.limiter_ceiling_db = BASE_PARAMS.limiter_ceiling_db;
      break;
    default:
      break;
  }
  return next;
}

export function describeParams(devId: number, p: VocalChainParams): string[] {
  switch (devId) {
    case 0:
      return [`Cutoff: ${Math.round(p.hpf_hz)} Hz (12 dB/oct Q 0.707)`];
    case 1:
      return [`Threshold: ${p.gate_thresh_db.toFixed(1)} dB`];
    case 2:
      return p.eq_bands.map(
        (b, i) =>
          `B${i + 1}: ${formatHz(b.freq_hz)}, ${b.gain_db >= 0 ? "+" : ""}${b.gain_db.toFixed(1)} dB, Q ${b.q.toFixed(1)}${b.enabled ? "" : " (off)"}`,
      );
    case 3:
      return [
        `Freq: ${formatHz(p.deess_freq_hz)}`,
        `Threshold: ${p.deess_thresh_db.toFixed(1)} dB`,
      ];
    case 4:
      return [
        `Threshold: ${p.comp_thresh_db.toFixed(1)} dB`,
        `Ratio: ${p.comp_ratio.toFixed(1)}:1`,
        `Attack: ${p.comp_attack_ms.toFixed(1)} ms`,
        `Release: ${p.comp_release_ms.toFixed(0)} ms`,
        `Makeup: ${p.comp_makeup_db.toFixed(1)} dB`,
      ];
    case 5:
      return [
        `Drive: ${Math.round(p.sat_drive * 100)}%`,
        `Mix: ${Math.round(p.sat_mix * 100)}%`,
      ];
    default:
      return [`Ceiling: ${p.limiter_ceiling_db.toFixed(1)} dBTP`];
  }
}
