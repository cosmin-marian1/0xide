import type { VocalChainParams } from "./ipc";

function clamp(v: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(v)) return fallback;
  return Math.max(min, Math.min(max, v));
}

export function clampVocalParams(p: VocalChainParams): VocalChainParams {
  return {
    bypass: Boolean(p.bypass),
    hpf_hz: clamp(p.hpf_hz, 20, 250, 20),
    gate_thresh_db: clamp(p.gate_thresh_db, -80, -10, -60),
    eq_bands: p.eq_bands.slice(0, 6).map((b) => ({
      freq_hz: clamp(b.freq_hz, 20, 20000, 1000),
      gain_db: clamp(b.gain_db, -18, 18, 0),
      q: clamp(b.q, 0.3, 12, 1),
      enabled: Boolean(b.enabled),
    })),
    deess_freq_hz: clamp(p.deess_freq_hz, 4000, 10000, 6500),
    deess_thresh_db: clamp(p.deess_thresh_db, -40, 0, 0),
    comp_thresh_db: clamp(p.comp_thresh_db, -48, 0, -18),
    comp_ratio: clamp(p.comp_ratio, 1, 12, 2),
    comp_attack_ms: clamp(p.comp_attack_ms, 1, 100, 10),
    comp_release_ms: clamp(p.comp_release_ms, 20, 500, 100),
    comp_makeup_db: clamp(p.comp_makeup_db, -6, 18, 0),
    sat_drive: clamp(p.sat_drive, 0, 1, 0),
    sat_mix: clamp(p.sat_mix, 0, 1, 0),
    limiter_ceiling_db: clamp(p.limiter_ceiling_db, -6, -0.1, -1),
  };
}

export interface ParamDiffRow {
  label: string;
  before: string;
  after: string;
}

export function diffVocalParams(
  current: VocalChainParams,
  suggested: VocalChainParams,
): ParamDiffRow[] {
  const rows: ParamDiffRow[] = [];
  const check = (label: string, a: number, b: number, unit: string, digits = 1) => {
    if (Math.abs(a - b) > 0.01) {
      rows.push({
        label,
        before: `${a.toFixed(digits)}${unit}`,
        after: `${b.toFixed(digits)}${unit}`,
      });
    }
  };
  check("HPF", current.hpf_hz, suggested.hpf_hz, " Hz", 0);
  check("Gate", current.gate_thresh_db, suggested.gate_thresh_db, " dB");
  check("De-Ess Freq", current.deess_freq_hz, suggested.deess_freq_hz, " Hz", 0);
  check("De-Ess Thresh", current.deess_thresh_db, suggested.deess_thresh_db, " dB");
  check("Comp Thresh", current.comp_thresh_db, suggested.comp_thresh_db, " dB");
  check("Comp Ratio", current.comp_ratio, suggested.comp_ratio, ":1");
  check("Comp Attack", current.comp_attack_ms, suggested.comp_attack_ms, " ms", 0);
  check("Comp Release", current.comp_release_ms, suggested.comp_release_ms, " ms", 0);
  check("Comp Makeup", current.comp_makeup_db, suggested.comp_makeup_db, " dB");
  check("Sat Drive", current.sat_drive * 100, suggested.sat_drive * 100, "%", 0);
  check("Sat Mix", current.sat_mix * 100, suggested.sat_mix * 100, "%", 0);
  check("Limiter", current.limiter_ceiling_db, suggested.limiter_ceiling_db, " dB");

  current.eq_bands.forEach((b, i) => {
    const s = suggested.eq_bands[i];
    if (!s) return;
    if (Math.abs(b.gain_db - s.gain_db) > 0.05) {
      rows.push({
        label: `EQ ${i + 1} (${Math.round(s.freq_hz)} Hz)`,
        before: `${b.gain_db.toFixed(1)} dB`,
        after: `${s.gain_db.toFixed(1)} dB`,
      });
    }
  });
  return rows;
}
