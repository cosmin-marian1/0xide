import { ArrowLeft, ArrowRight } from "lucide-react";
import type { TrackId, TrackSnapshot, VocalChainParams } from "../lib/ipc";

interface RackProps {
  track: TrackSnapshot | undefined;
  onUpdateParams: (trackId: TrackId, params: VocalChainParams) => void;
  onToggleDevice: (trackId: TrackId, enabled: boolean[]) => void;
  onReorderDevices: (trackId: TrackId, order: number[]) => void;
}

const DEVICE_NAMES = ["HPF", "Gate", "EQ", "De-Ess", "Comp", "Sat", "Limiter"];

export function Rack({
  track,
  onUpdateParams,
  onToggleDevice,
  onReorderDevices,
}: RackProps) {
  if (!track) {
    return (
      <div className="flex h-full items-center justify-center text-xs text-[var(--fg-2)]">
        Selectează o pistă pentru a edita lanțul FX.
      </div>
    );
  }

  const p = track.params;
  const setParam = <K extends keyof VocalChainParams>(
    key: K,
    value: VocalChainParams[K],
  ) => {
    onUpdateParams(track.id, { ...p, [key]: value });
  };

  const toggleDev = (idx: number) => {
    const next = [...track.device_enabled];
    next[idx] = !next[idx];
    onToggleDevice(track.id, next);
  };

  const moveMiddle = (pos: number, dir: -1 | 1) => {
    const target = pos + dir;
    if (target < 0 || target >= track.order.length) return;
    const next = [...track.order];
    [next[pos], next[target]] = [next[target], next[pos]];
    onReorderDevices(track.id, next);
  };

  return (
    <div className="flex h-full flex-col gap-2 overflow-x-auto p-2.5 text-xs">
      <div className="flex items-center justify-between">
        <span className="font-semibold text-[var(--fg)]">
          Chain FX — {track.name} (#{track.id})
        </span>
        <div className="flex items-center gap-1">
          {DEVICE_NAMES.map((name, idx) => (
            <button
              key={name}
              className="daw-btn px-2 py-0.5 text-[11px]"
              data-active={track.device_enabled[idx] ?? true}
              onClick={() => toggleDev(idx)}
            >
              {name}
            </button>
          ))}
        </div>
      </div>

      <div className="grid min-w-[780px] flex-1 grid-cols-4 gap-2">
        {/* Dynamics: HPF + Gate + De-Esser */}
        <div className="glass-deep flex flex-col gap-1.5 rounded p-2">
          <div className="font-medium text-[var(--fg)]">HPF / Gate / De-Ess</div>
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-[var(--fg-2)]">HPF</span>
            <input
              type="range"
              min={20}
              max={250}
              value={p.hpf_hz}
              onChange={(e) => setParam("hpf_hz", Number(e.target.value))}
              className="w-24"
            />
            <span className="font-mono-num w-12 text-right">{Math.round(p.hpf_hz)} Hz</span>
          </label>
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-[var(--fg-2)]">Gate</span>
            <input
              type="range"
              min={-80}
              max={-10}
              value={p.gate_thresh_db}
              onChange={(e) => setParam("gate_thresh_db", Number(e.target.value))}
              className="w-24"
            />
            <span className="font-mono-num w-12 text-right">{p.gate_thresh_db.toFixed(0)} dB</span>
          </label>
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-[var(--fg-2)]">De-Ess</span>
            <input
              type="range"
              min={-40}
              max={0}
              value={p.deess_thresh_db}
              onChange={(e) => setParam("deess_thresh_db", Number(e.target.value))}
              className="w-24"
            />
            <span className="font-mono-num w-12 text-right">{p.deess_thresh_db.toFixed(0)} dB</span>
          </label>
        </div>

        {/* 6-Band EQ */}
        <div className="glass-deep col-span-2 flex flex-col gap-1.5 rounded p-2">
          <div className="flex items-center justify-between">
            <span className="font-medium text-[var(--fg)]">6-Band Parametric EQ</span>
            <div className="flex items-center gap-1 text-[10px] text-[var(--fg-2)]">
              <span>Order:</span>
              {track.order.map((slot, pos) => (
                <span key={`${slot}-${pos}`} className="inline-flex items-center gap-0.5 rounded border border-[var(--edge)] px-1">
                  <button onClick={() => moveMiddle(pos, -1)} aria-label="Move left">
                    <ArrowLeft size={9} />
                  </button>
                  {DEVICE_NAMES[slot + 1] ?? slot}
                  <button onClick={() => moveMiddle(pos, 1)} aria-label="Move right">
                    <ArrowRight size={9} />
                  </button>
                </span>
              ))}
            </div>
          </div>
          <div className="grid grid-cols-6 gap-1.5">
            {p.eq_bands.map((band, i) => (
              <div key={i} className="flex flex-col items-center gap-1 rounded border border-[var(--edge)] p-1">
                <span className="font-mono-num text-[10px] text-[var(--fg-2)]">
                  {band.freq_hz >= 1000
                    ? `${(band.freq_hz / 1000).toFixed(1)}k`
                    : `${Math.round(band.freq_hz)}`}
                </span>
                <input
                  type="range"
                  min={-18}
                  max={18}
                  step={0.5}
                  value={band.gain_db}
                  onDoubleClick={() => {
                    const bands = p.eq_bands.map((b, idx) =>
                      idx === i ? { ...b, gain_db: 0 } : b,
                    );
                    setParam("eq_bands", bands);
                  }}
                  onChange={(e) => {
                    const gain_db = Number(e.target.value);
                    const bands = p.eq_bands.map((b, idx) =>
                      idx === i ? { ...b, gain_db } : b,
                    );
                    setParam("eq_bands", bands);
                  }}
                  className="w-full"
                  aria-label={`EQ band ${i + 1} gain`}
                />
                <span className="font-mono-num text-[10px] text-[var(--fg)]">
                  {band.gain_db > 0 ? `+${band.gain_db.toFixed(1)}` : band.gain_db.toFixed(1)}
                </span>
              </div>
            ))}
          </div>
        </div>

        {/* Comp / Sat / Limiter */}
        <div className="glass-deep flex flex-col gap-1.5 rounded p-2">
          <div className="font-medium text-[var(--fg)]">Comp / Sat / Limiter</div>
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-[var(--fg-2)]">Comp</span>
            <input
              type="range"
              min={-48}
              max={0}
              value={p.comp_thresh_db}
              onChange={(e) => setParam("comp_thresh_db", Number(e.target.value))}
              className="w-24"
            />
            <span className="font-mono-num w-12 text-right">{p.comp_thresh_db.toFixed(0)} dB</span>
          </label>
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-[var(--fg-2)]">Sat</span>
            <input
              type="range"
              min={0}
              max={1}
              step={0.02}
              value={p.sat_drive}
              onChange={(e) => setParam("sat_drive", Number(e.target.value))}
              className="w-24"
            />
            <span className="font-mono-num w-12 text-right">{Math.round(p.sat_drive * 100)}%</span>
          </label>
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-[var(--fg-2)]">Ceiling</span>
            <input
              type="range"
              min={-6}
              max={-0.1}
              step={0.1}
              value={p.limiter_ceiling_db}
              onChange={(e) => setParam("limiter_ceiling_db", Number(e.target.value))}
              className="w-24"
            />
            <span className="font-mono-num w-12 text-right">{p.limiter_ceiling_db.toFixed(1)} dB</span>
          </label>
        </div>
      </div>
    </div>
  );
}
