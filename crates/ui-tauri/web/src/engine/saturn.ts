// Saturn ASCII vizualizator: grilă pură (fără DOM) cu inele groase, rotație și puls pe energie.

export const SATURN_RAMP = " .:-=+*#%@";

export interface SaturnOptions {
  cols?: number;
  rows?: number;
  /** Lățimea unui caracter raportată la înălțimea rândului (monospace ~0.6). */
  charAspect?: number;
  /** Energie pe bass (0..1) — extinde inelele spre exterior mai agresiv. */
  bass?: number;
}

function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, v));
}

/**
 * Generează o grilă ASCII cu Saturn (sferă cu benzi + inele înclinate groase).
 * `phase` rotește planeta și inelele; `energy` (0..1) pulsează și extinde inelele spre exterior.
 */
export function renderSaturnGrid(
  phase: number,
  energy: number,
  options: SaturnOptions = {},
): string[] {
  const cols = options.cols ?? 60;
  const rows = options.rows ?? 26;
  const aspect = options.charAspect ?? 0.6;
  const e = clamp(Number.isFinite(energy) ? energy : 0, 0, 1);
  const bass = clamp(Number.isFinite(options.bass) ? (options.bass as number) : e, 0, 1);
  const ph = Number.isFinite(phase) ? phase : 0;

  const radius = 8.0;
  const tilt = -0.2;
  const cosT = Math.cos(tilt);
  const sinT = Math.sin(tilt);
  const squash = 0.36;
  const ringInner = radius * 1.24;
  const ringOuter = radius * (1.72 + e * 0.08 + bass * 0.38);

  // direcția de lumină (sus-stânga, spre cameră), normalizată
  const lx = -0.55;
  const ly = -0.62;
  const lz = 0.66;
  const lLen = Math.hypot(lx, ly, lz);
  const Lx = lx / lLen;
  const Ly = ly / lLen;
  const Lz = lz / lLen;

  const lines: string[] = [];
  for (let r = 0; r < rows; r++) {
    let line = "";
    const ny = r - (rows - 1) / 2;
    for (let c = 0; c < cols; c++) {
      const nx = (c - (cols - 1) / 2) * aspect;

      // Coordonate in planul inelului (elipsă turtită, cu roll)
      const u = nx * cosT + ny * sinT;
      const v = -nx * sinT + ny * cosT;
      const vr = v / squash;
      const ringR = Math.hypot(u, vr);
      let ringDensity = 0;
      let ringFront = false;
      if (ringR >= ringInner && ringR <= ringOuter) {
        const t = (ringR - ringInner) / (ringOuter - ringInner);
        const theta = Math.atan2(vr, u);
        const edge = Math.pow(Math.sin(Math.PI * clamp(t, 0, 1)), 0.24);
        // dungi radiale groase + variații fine concentrice
        let bands =
          0.68 + 0.32 * Math.sin(t * 13.0 + Math.sin(theta * 2.0 + ph * 0.7) * 0.7);
        bands *= 0.82 + 0.18 * Math.sin(t * 29.0 - theta * 1.4 + ph * 1.6);
        const cassini = Math.abs(t - 0.58) < 0.035 ? 0.34 : 1.0;
        const outerGap = Math.abs(t - 0.9) < 0.018 ? 0.55 : 1.0;
        const spokes = 0.82 + 0.18 * Math.sin(theta * 8.0 + ph * 2.7 + t * 9.0);
        const ripple = 0.5 + 0.5 * Math.sin(ringR * 1.3 - ph * 3.4 - t * 7.0);
        let d = bands * cassini * outerGap * spokes * edge;
        d *= 0.8 + 0.34 * e + 0.3 * bass;
        d += 0.24 * e * ripple * edge + 0.22 * bass * ripple * edge;
        ringDensity = clamp(d, 0, 1);
        ringFront = v > 0;
      }

      // Planetă
      const pr = Math.hypot(nx, ny);
      let planetDensity = 0;
      let inPlanet = false;
      if (pr <= radius) {
        inPlanet = true;
        const sx = nx / radius;
        const sy = ny / radius;
        const z = Math.sqrt(Math.max(0, 1 - sx * sx - sy * sy));
        const lon = Math.atan2(sx, z);
        const lat = sy;
        const swirl = Math.sin(
          lat * 7.2 + Math.sin(lon * 1.3 + ph * 0.85) * 0.65 + ph * 0.2,
        );
        const fine = Math.sin(lat * 24.0 + lon * 1.7 - ph * 0.8);
        const storm = Math.exp(
          -(
            (lon - ((ph * 0.7) % (Math.PI * 2))) ** 2 * 6.0 +
            (lat - 0.28) ** 2 * 18.0
          ),
        );
        const bands = 0.62 + 0.27 * swirl + 0.11 * fine + 0.22 * storm;
        const lambert = clamp(sx * Lx + sy * Ly + z * Lz, 0, 1);
        const lightTerm = 0.24 + 0.76 * Math.pow(lambert, 0.82);
        const rim = Math.pow(1 - z, 2.2) * 0.24;
        planetDensity = clamp(bands * lightTerm + rim, 0, 1);
        planetDensity = clamp(planetDensity * (0.88 + 0.26 * e), 0, 1);
      }

      let density = 0;
      if (inPlanet) {
        if (ringFront && ringDensity > 0.04) density = ringDensity;
        else density = planetDensity;
      } else if (ringDensity > 0.04) {
        density = ringDensity;
      }

      let ch = " ";
      if (density > 0.06) {
        const idx = clamp(
          Math.round(Math.pow(density, 0.72) * (SATURN_RAMP.length - 1)),
          1,
          SATURN_RAMP.length - 1,
        );
        ch = SATURN_RAMP[idx];
      }
      line += ch;
    }
    lines.push(line);
  }
  return lines;
}

/** Densitatea medie (non-spațiu) — util pentru teste / intensitate vizuală. */
export function saturnCoverage(grid: readonly string[]): number {
  let filled = 0;
  let total = 0;
  for (const line of grid) {
    for (const ch of line) {
      total++;
      if (ch !== " ") filled++;
    }
  }
  return total > 0 ? filled / total : 0;
}

/** Numărul de celule de inel pe direcția orizontală centrală (rezistă la rotație). */
export function saturnSpan(grid: readonly string[]): number {
  let min = Infinity;
  let max = -Infinity;
  grid.forEach((line, row) => {
    for (let c = 0; c < line.length; c++) {
      if (line[c] !== " ") {
        if (c < min) min = c;
        if (c > max) max = c;
        void row;
      }
    }
  });
  return Number.isFinite(min) ? max - min + 1 : 0;
}
