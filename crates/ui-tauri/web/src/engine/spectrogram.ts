// Spectrogramă waterfall reală din bins FFT (fără DOM în funcțiile pure).

export type Rgb = readonly [number, number, number];

export const SPECTROGRAM_MIN_HZ = 20;
export const SPECTROGRAM_MAX_HZ = 20_000;

const WHITE: Rgb = [255, 255, 255];

/** Parsează `#rgb`, `#rrggbb`, `rgb(...)`, `rgba(...)` în RGB 0..255. */
export function parseCssColor(value: string): Rgb | null {
  const s = value.trim();
  if (!s) return null;
  if (s.startsWith("#")) {
    const hex = s.slice(1);
    if (hex.length === 3) {
      const r = parseInt(hex[0] + hex[0], 16);
      const g = parseInt(hex[1] + hex[1], 16);
      const b = parseInt(hex[2] + hex[2], 16);
      return Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)
        ? [r, g, b]
        : null;
    }
    if (hex.length >= 6) {
      const r = parseInt(hex.slice(0, 2), 16);
      const g = parseInt(hex.slice(2, 4), 16);
      const b = parseInt(hex.slice(4, 6), 16);
      return Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)
        ? [r, g, b]
        : null;
    }
    return null;
  }
  const match = s.match(/^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)/i);
  if (!match) return null;
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return [clamp(Number(match[1])), clamp(Number(match[2])), clamp(Number(match[3]))];
}

export function mixRgb(a: Rgb, b: Rgb, t: number): Rgb {
  const k = Math.max(0, Math.min(1, Number.isFinite(t) ? t : 0));
  return [
    Math.round(a[0] + (b[0] - a[0]) * k),
    Math.round(a[1] + (b[1] - a[1]) * k),
    Math.round(a[2] + (b[2] - a[2]) * k),
  ];
}

/** Paletă heat: low (fundal) → accent (lilac) → hot (roșu/warn) → alb la clip. */
export function heatColor(level: number, low: Rgb, accent: Rgb, hot: Rgb): Rgb {
  const lv = Number.isFinite(level) ? Math.max(0, Math.min(1, level)) : 0;
  if (lv <= 0) return low;
  if (lv < 0.55) return mixRgb(low, accent, lv / 0.55);
  if (lv < 0.85) return mixRgb(accent, hot, (lv - 0.55) / 0.3);
  return mixRgb(hot, WHITE, (lv - 0.85) / 0.15);
}

/** Index în LUT-ul de 256 culori; gamma 0.7 ridică nivelurile mici pentru vizibilitate. */
export function heatIndex(level: number, max = 255): number {
  const lv = Number.isFinite(level) ? Math.max(0, Math.min(1, level)) : 0;
  return Math.round(Math.pow(lv, 0.7) * max);
}

/** Construiește LUT RGB (size * 3 bytes) din cei 3 tokeni. */
export function buildHeatPalette(
  low: Rgb,
  accent: Rgb,
  hot: Rgb,
  size = 256,
): Uint8Array {
  const lut = new Uint8Array(size * 3);
  for (let i = 0; i < size; i++) {
    const color = heatColor(i / (size - 1), low, accent, hot);
    lut[i * 3] = color[0];
    lut[i * 3 + 1] = color[1];
    lut[i * 3 + 2] = color[2];
  }
  return lut;
}

/** Y (0 = sus = 20 kHz, height-1 = jos = 20 Hz) pentru o frecvență, scară log. */
export function frequencyToY(hz: number, height: number): number {
  const clamped = Math.max(
    SPECTROGRAM_MIN_HZ,
    Math.min(SPECTROGRAM_MAX_HZ, hz),
  );
  const ratio = Math.log(SPECTROGRAM_MAX_HZ / SPECTROGRAM_MIN_HZ);
  const frac = Math.log(clamped / SPECTROGRAM_MIN_HZ) / ratio;
  return (1 - frac) * (Math.max(1, height) - 1);
}
