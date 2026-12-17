import { useEffect, useRef, useState } from "react";
import {
  fetchEqResponse,
  type EqResponseCurve,
  type VocalChainParams,
} from "../lib/ipc";

interface EqSpectrumProps {
  params: VocalChainParams;
  eqEnabled: boolean;
  spectrum: readonly number[];
  sampleRate: number;
  onChangeParams: (next: VocalChainParams) => void;
}

const LOG_MIN = Math.log10(20);
const LOG_MAX = Math.log10(20000);
const FREQ_TICKS = [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000];
const DB_TICKS = [12, 6, 0, -6, -12];

function freqToX(hz: number, w: number): number {
  const clamped = Math.max(20, Math.min(20000, hz));
  return ((Math.log10(clamped) - LOG_MIN) / (LOG_MAX - LOG_MIN)) * w;
}

function xToFreq(x: number, w: number): number {
  const frac = Math.max(0, Math.min(1, x / Math.max(1, w)));
  return Math.pow(10, LOG_MIN + frac * (LOG_MAX - LOG_MIN));
}

function dbToY(db: number, h: number): number {
  const clamped = Math.max(-18, Math.min(18, db));
  return ((18 - clamped) / 36) * h;
}

function yToDb(y: number, h: number): number {
  const frac = Math.max(0, Math.min(1, y / Math.max(1, h)));
  return 18 - frac * 36;
}

export function EqSpectrum({
  params,
  eqEnabled,
  spectrum,
  sampleRate,
  onChangeParams,
}: EqSpectrumProps) {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [curve, setCurve] = useState<EqResponseCurve | null>(null);
  const [draggingBand, setDraggingBand] = useState<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    void fetchEqResponse(params, eqEnabled)
      .then((res) => {
        if (!cancelled) setCurve(res);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [params, eqEnabled, sampleRate]);

  const W = 520;
  const H = 120;

  // Build FFT spectrum area path (64 log-spaced bins across 20Hz..20kHz)
  const specPath = (() => {
    if (spectrum.length === 0) return "";
    const pts = spectrum.map((v, i) => {
      const x = (i / Math.max(1, spectrum.length - 1)) * W;
      const amp = Math.max(0, Math.min(1, v));
      const y = H - amp * (H - 8);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    });
    return `M 0,${H} L ${pts.join(" L ")} L ${W},${H} Z`;
  })();

  // Build DSP EQ response curve path
  const eqPath = (() => {
    if (!curve || curve.frequencies_hz.length === 0) return "";
    const pts = curve.frequencies_hz.map((f, i) => {
      const x = freqToX(f, W);
      const y = dbToY(curve.gain_db[i] ?? 0, H);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    });
    return `M ${pts.join(" L ")}`;
  })();

  const eqFillPath = eqPath ? `${eqPath} L ${W},${dbToY(0, H).toFixed(1)} L 0,${dbToY(0, H).toFixed(1)} Z` : "";

  const updateBandFromPointer = (bandIdx: number, clientX: number, clientY: number) => {
    const svg = svgRef.current;
    if (!svg) return;
    const rect = svg.getBoundingClientRect();
    const x = ((clientX - rect.left) / Math.max(1, rect.width)) * W;
    const y = ((clientY - rect.top) / Math.max(1, rect.height)) * H;
    const freq_hz = Math.round(xToFreq(x, W));
    const gain_db = Math.round(yToDb(y, H) * 2) / 2;
    const eq_bands = params.eq_bands.map((b, i) =>
      i === bandIdx ? { ...b, freq_hz, gain_db } : b,
    );
    onChangeParams({ ...params, eq_bands });
  };

  return (
    <div className="relative h-full w-full overflow-hidden rounded bg-[var(--bg)]">
      <svg
        ref={svgRef}
        viewBox={`0 0 ${W} ${H}`}
        preserveAspectRatio="none"
        className="block h-full w-full select-none"
        onPointerMove={(e) => {
          if (draggingBand !== null) {
            updateBandFromPointer(draggingBand, e.clientX, e.clientY);
          }
        }}
        onPointerUp={() => setDraggingBand(null)}
        onPointerLeave={() => setDraggingBand(null)}
      >
        {/* Frequency vertical grid */}
        {FREQ_TICKS.map((hz) => {
          const x = freqToX(hz, W);
          return (
            <g key={hz}>
              <line
                x1={x}
                x2={x}
                y1={0}
                y2={H}
                stroke="var(--edge)"
                strokeWidth="0.6"
                opacity="0.55"
              />
              <text
                x={x + 2}
                y={H - 3}
                fill="var(--fg-muted)"
                fontSize="8"
                fontFamily="IBM Plex Mono, monospace"
              >
                {hz >= 1000 ? `${hz / 1000}k` : hz}
              </text>
            </g>
          );
        })}

        {/* dB horizontal grid */}
        {DB_TICKS.map((db) => {
          const y = dbToY(db, H);
          return (
            <g key={db}>
              <line
                x1={0}
                x2={W}
                y1={y}
                y2={y}
                stroke={db === 0 ? "var(--fg-muted)" : "var(--edge)"}
                strokeWidth={db === 0 ? "0.9" : "0.5"}
                opacity={db === 0 ? "0.6" : "0.45"}
              />
              {db !== 0 && (
                <text
                  x={3}
                  y={y - 2}
                  fill="var(--fg-muted)"
                  fontSize="7.5"
                  fontFamily="IBM Plex Mono, monospace"
                >
                  {db > 0 ? `+${db}` : db}
                </text>
              )}
            </g>
          );
        })}

        {/* Live FFT spectrum */}
        {specPath && (
          <path d={specPath} fill="var(--acc)" opacity="0.16" />
        )}

        {/* EQ response curve */}
        {eqFillPath && (
          <path d={eqFillPath} fill="var(--acc)" opacity={eqEnabled && !params.bypass ? "0.14" : "0.04"} />
        )}
        {eqPath && (
          <path
            d={eqPath}
            fill="none"
            stroke="var(--acc)"
            strokeWidth="1.8"
            opacity={eqEnabled && !params.bypass ? "0.95" : "0.35"}
          />
        )}

        {/* 6 draggable EQ nodes */}
        {params.eq_bands.map((band, i) => {
          const cx = freqToX(band.freq_hz, W);
          const cy = dbToY(band.gain_db, H);
          const active = draggingBand === i;
          return (
            <g
              key={i}
              className="cursor-grab active:cursor-grabbing"
              onPointerDown={(e) => {
                e.stopPropagation();
                (e.target as Element).setPointerCapture(e.pointerId);
                setDraggingBand(i);
              }}
              onDoubleClick={(e) => {
                e.stopPropagation();
                const eq_bands = params.eq_bands.map((b, idx) =>
                  idx === i ? { ...b, gain_db: 0 } : b,
                );
                onChangeParams({ ...params, eq_bands });
              }}
              onWheel={(e) => {
                e.preventDefault();
                const q = Math.max(0.3, Math.min(12, +(band.q + (e.deltaY < 0 ? 0.3 : -0.3)).toFixed(2)));
                const eq_bands = params.eq_bands.map((b, idx) =>
                  idx === i ? { ...b, q } : b,
                );
                onChangeParams({ ...params, eq_bands });
              }}
            >
              <circle
                cx={cx}
                cy={cy}
                r={active ? 6.5 : 5}
                fill={active ? "var(--acc)" : "var(--glass)"}
                stroke="var(--acc)"
                strokeWidth="1.6"
              />
              <text
                x={cx}
                y={cy + 2.5}
                textAnchor="middle"
                fill={active ? "var(--bg)" : "var(--fg)"}
                fontSize="7"
                fontWeight="600"
                fontFamily="IBM Plex Mono, monospace"
                className="pointer-events-none"
              >
                {i + 1}
              </text>
            </g>
          );
        })}
      </svg>
    </div>
  );
}
