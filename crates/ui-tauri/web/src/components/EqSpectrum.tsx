import { useCallback, useEffect, useRef, useState } from "react";
import { useTelemetry } from "../hooks/useTelemetry";
import { fetchEqResponse, sendCommand, type EqResponseCurve, type EqBand, type VocalChainParams } from "../lib/ipc";

interface EqSpectrumProps {
  params: VocalChainParams;
  eqEnabled: boolean;
  onChangeParams: (next: VocalChainParams) => void;
  selectedBand?: number;
  onSelectBand?: (index: number) => void;
}

const WIDTH = 520;
const HEIGHT = 120;
const FREQ_TICKS = [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000];
const EQ_TICKS = [18, 12, 6, 0, -6, -12, -18];
const SPECTRUM_TICKS = [0, -20, -40, -60, -80];

function frequencyX(hz: number): number {
  return Math.log10(Math.max(20, Math.min(20_000, hz)) / 20) / 3 * WIDTH;
}

function gainY(db: number): number {
  const gain = Math.max(-18, Math.min(18, db));
  return (18 - gain) / 36 * HEIGHT;
}

export function EqSpectrum({
  params,
  eqEnabled,
  onChangeParams,
  selectedBand,
  onSelectBand,
}: EqSpectrumProps) {
  const { spectrum, sample_rate } = useTelemetry();
  const svgRef = useRef<SVGSVGElement>(null);
  const drag = useRef<{ index: number; pointer: number; draft?: VocalChainParams } | null>(null);
  const [draft, setDraft] = useState<VocalChainParams | null>(null);
  const [curve, setCurve] = useState<EqResponseCurve | null>(null);
  const visibleParams = draft ?? params;

  useEffect(() => {
    let active = true;
    void fetchEqResponse(visibleParams, eqEnabled)
      .then((response) => { if (active) setCurve(response); })
      .catch(() => { if (active) setCurve(null); });
    return () => { active = false; };
  }, [visibleParams, eqEnabled, sample_rate]);

  const updateBand = useCallback((index: number, patch: Partial<EqBand>): VocalChainParams => ({
    ...visibleParams,
    eq_bands: visibleParams.eq_bands.map((band, i) => i === index ? { ...band, ...patch } : band),
  }), [visibleParams]);

  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;
    const changeQ = (event: WheelEvent) => {
      const node = (event.target as Element).closest("[data-eq-band]");
      if (!node) return;
      event.preventDefault();
      const index = Number(node.getAttribute("data-eq-band"));
      const band = visibleParams.eq_bands[index];
      const q = Math.max(0.3, Math.min(12, Math.round((band.q + (event.deltaY < 0 ? 0.3 : -0.3)) * 10) / 10));
      onChangeParams(updateBand(index, { q }));
    };
    svg.addEventListener("wheel", changeQ, { passive: false });
    return () => svg.removeEventListener("wheel", changeQ);
  }, [visibleParams, onChangeParams, updateBand]);

  const finishDrag = (pointer: number, commit: boolean) => {
    if (drag.current?.pointer !== pointer) return;
    const next = drag.current.draft;
    drag.current = null;
    setDraft(null);
    if (next && commit) onChangeParams(next);
    void sendCommand("EndUndoGroup").catch(() => {});
  };

  const spectrumLine = spectrum.map((level, index) => {
    const x = (index + 0.5) / spectrum.length * WIDTH;
    const y = (1 - Math.max(0, Math.min(1, level))) * HEIGHT;
    return `${x.toFixed(2)},${y.toFixed(2)}`;
  }).join(" L ");
  const eqLine = curve?.frequencies_hz.map((hz, index) =>
    `${frequencyX(hz).toFixed(2)},${gainY(curve.gain_db[index] ?? 0).toFixed(2)}`
  ).join(" L ");

  return (
    <div className="relative h-full min-h-32 w-full overflow-hidden rounded bg-[var(--bg)]">
      <svg
        ref={svgRef}
        viewBox="-36 -12 588 160"
        preserveAspectRatio="none"
        className="block h-full w-full select-none touch-none"
        aria-label="Spectrum analyzer and equalizer"
        onPointerMove={(event) => {
          const pending = drag.current;
          const svg = svgRef.current;
          const matrix = svg?.getScreenCTM();
          if (!pending || pending.pointer !== event.pointerId || !matrix) return;
          const point = new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix.inverse());
          const freq_hz = Math.round(20 * 1000 ** Math.max(0, Math.min(1, point.x / WIDTH)));
          const gain_db = Math.round((18 - 36 * Math.max(0, Math.min(1, point.y / HEIGHT))) * 2) / 2;
          const next = updateBand(pending.index, { freq_hz, gain_db });
          pending.draft = next;
          setDraft(next);
        }}
        onPointerUp={(event) => finishDrag(event.pointerId, true)}
        onPointerCancel={(event) => finishDrag(event.pointerId, false)}
        onLostPointerCapture={(event) => finishDrag(event.pointerId, false)}
      >
        {FREQ_TICKS.map((frequency) => {
          const x = frequencyX(frequency);
          return (
            <g key={frequency}>
              <line x1={x} x2={x} y1={0} y2={HEIGHT} stroke="var(--edge)" vectorEffect="non-scaling-stroke" />
              <text x={x} y={HEIGHT + 16} textAnchor="middle" fill="var(--fg-2)" fontSize="10">
                {frequency >= 1000 ? `${frequency / 1000}k` : frequency}
              </text>
            </g>
          );
        })}
        {SPECTRUM_TICKS.map((db) => {
          const y = -db / 80 * HEIGHT;
          return (
            <g key={db}>
              <line x1={0} x2={WIDTH} y1={y} y2={y} stroke="var(--edge)" vectorEffect="non-scaling-stroke" />
              <text x={-8} y={y + 3.5} textAnchor="end" fill="var(--fg-2)" fontSize="10">{db}</text>
            </g>
          );
        })}
        {EQ_TICKS.map((db) => (
          <text key={db} x={WIDTH + 8} y={gainY(db) + 3.5} fill="var(--acc)" fontSize="10">
            {db > 0 ? `+${db}` : db}
          </text>
        ))}
        <line x1={0} x2={WIDTH} y1={gainY(0)} y2={gainY(0)} stroke="var(--acc)" opacity="0.35" vectorEffect="non-scaling-stroke" />

        {spectrumLine && (
          <>
            <path d={`M 0,${HEIGHT} L ${spectrumLine} L ${WIDTH},${HEIGHT} Z`} fill="var(--positive)" opacity="0.14" />
            <path d={`M ${spectrumLine}`} fill="none" stroke="var(--positive)" opacity="0.65" vectorEffect="non-scaling-stroke" />
          </>
        )}
        {eqLine && (
          <path
            d={`M ${eqLine}`}
            fill="none"
            stroke="var(--acc)"
            strokeWidth="1.5"
            opacity={eqEnabled && !visibleParams.bypass ? 1 : 0.45}
            vectorEffect="non-scaling-stroke"
          />
        )}

        {visibleParams.eq_bands.map((band, index) => {
          const x = frequencyX(band.freq_hz);
          const y = gainY(band.gain_db);
          return (
            <g
              key={index}
              data-eq-band={index}
              tabIndex={0}
              role="slider"
              aria-label={`EQ band ${index + 1}`}
              aria-valuemin={-18}
              aria-valuemax={18}
              aria-valuenow={band.gain_db}
              aria-valuetext={`${band.freq_hz} Hz, ${band.gain_db} dB, Q ${band.q}`}
              className="cursor-grab focus-visible:outline focus-visible:outline-[var(--acc)] active:cursor-grabbing"
              onPointerDown={(event) => {
                if (event.button !== 0 || drag.current) return;
                onSelectBand?.(index);
                event.currentTarget.focus();
                event.currentTarget.setPointerCapture(event.pointerId);
                drag.current = { index, pointer: event.pointerId };
                void sendCommand("BeginUndoGroup").catch(() => {});
              }}
              onDoubleClick={() => onChangeParams(updateBand(index, { gain_db: 0 }))}
              onKeyDown={(event) => {
                if (event.key === "ArrowUp" || event.key === "ArrowDown") {
                  event.preventDefault();
                  const gain_db = Math.max(-18, Math.min(18, band.gain_db + (event.key === "ArrowUp" ? 0.5 : -0.5)));
                  onChangeParams(updateBand(index, { gain_db }));
                } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
                  event.preventDefault();
                  const freq_hz = Math.max(20, Math.min(20_000, Math.round(band.freq_hz * 2 ** (event.key === "ArrowRight" ? 1 / 12 : -1 / 12))));
                  onChangeParams(updateBand(index, { freq_hz }));
                }
              }}
            >
              {selectedBand === index && (
                <circle cx={x} cy={y} r={12} fill="none" stroke="var(--acc)" strokeWidth={1.4} opacity={0.65} />
              )}
              <circle cx={x} cy={y} r={7.5} fill={band.enabled ? "var(--acc)" : "var(--glass)"} stroke="var(--acc)" strokeWidth={1.2} />
              <circle cx={x} cy={y} r={16} fill="transparent" />
              <text x={x} y={y + 3.1} textAnchor="middle" fill={band.enabled ? "var(--bg)" : "var(--fg)"} fontSize="9.5" fontWeight="600" className="pointer-events-none">
                {index + 1}
              </text>
            </g>
          );
        })}
      </svg>
    </div>
  );
}
