import { ArrowDown, ArrowUp, Power } from "lucide-react";
import { useState } from "react";
import type { TrackId, TrackSnapshot, VocalChainParams } from "../lib/ipc";
import { EqSpectrum } from "./EqSpectrum";

interface RackProps {
  track: TrackSnapshot | undefined;
  onUpdateParams: (trackId: TrackId, params: VocalChainParams) => void;
  onToggleDevice: (trackId: TrackId, enabled: boolean[]) => void;
  onReorderDevices: (trackId: TrackId, order: number[]) => void;
}

const DEVICE_META = [
  { id: 0, name: "HPF", subtitle: "High-Pass Filter" },
  { id: 1, name: "Gate", subtitle: "Noise Gate" },
  { id: 2, name: "EQ", subtitle: "6-Band Parametric" },
  { id: 3, name: "De-Ess", subtitle: "Sibilance Control" },
  { id: 4, name: "Comp", subtitle: "Dynamics Compressor" },
  { id: 5, name: "Sat", subtitle: "Analog Saturation" },
  { id: 6, name: "Limiter", subtitle: "True Ceiling Limiter" },
] as const;

interface ParamSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  defaultValue: number;
  display: string;
  onChange: (value: number) => void;
}

function ParamSlider({
  label,
  value,
  min,
  max,
  step = 1,
  defaultValue,
  display,
  onChange,
}: ParamSliderProps) {
  return (
    <label className="glass-deep flex flex-col gap-1.5 rounded p-2.5 text-xs">
      <div className="flex items-center justify-between">
        <span className="text-[var(--fg-2)]">{label}</span>
        <span className="font-mono-num font-medium text-[var(--fg)]">{display}</span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onDoubleClick={() => onChange(defaultValue)}
        onChange={(e) => onChange(Number(e.target.value))}
        className="w-full"
        title="Dublu-click pentru reset"
      />
    </label>
  );
}

export function Rack({
  track,
  onUpdateParams,
  onToggleDevice,
  onReorderDevices,
}: RackProps) {
  const [selectedDevice, setSelectedDevice] = useState<number>(2); // Default to EQ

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

  const toggleDev = (devId: number) => {
    const next = [...track.device_enabled];
    next[devId] = !next[devId];
    onToggleDevice(track.id, next);
  };

  const moveMiddle = (pos: number, dir: -1 | 1) => {
    const target = pos + dir;
    if (target < 0 || target >= track.order.length) return;
    const next = [...track.order];
    [next[pos], next[target]] = [next[target], next[pos]];
    onReorderDevices(track.id, next);
  };

  // Ordered chain: HPF (0), middle 5 from track.order (slot + 1), Limiter (6)
  const orderedChain: Array<{ devId: number; orderPos: number | null }> = [
    { devId: 0, orderPos: null },
    ...track.order.map((slot, pos) => ({ devId: slot + 1, orderPos: pos })),
    { devId: 6, orderPos: null },
  ];

  const activeMeta = DEVICE_META[selectedDevice] ?? DEVICE_META[2];
  const activeEnabled = track.device_enabled[selectedDevice] ?? true;

  return (
    <div className="flex h-full min-h-0 gap-2.5 overflow-hidden p-2.5 text-xs">
      {/* Left: Signal Chain Strip (7 selectable plugins, no horizontal scroll) */}
      <div className="glass-deep flex w-56 shrink-0 flex-col gap-1 overflow-y-auto rounded p-2">
        <div className="mb-1 flex items-center justify-between border-b border-[var(--edge)] pb-1.5">
          <span className="truncate font-semibold text-[var(--fg)]">
            {track.name} (#{track.id})
          </span>
          <button
            className="daw-btn px-1.5 py-0.5 text-[10px]"
            data-danger="true"
            data-active={p.bypass}
            onClick={() => setParam("bypass", !p.bypass)}
            title="Bypass întreg lanțul FX (B)"
          >
            {p.bypass ? "Bypassed" : "Active"}
          </button>
        </div>

        {orderedChain.map(({ devId, orderPos }) => {
          const meta = DEVICE_META[devId];
          if (!meta) return null;
          const enabled = track.device_enabled[devId] ?? true;
          const isSelected = selectedDevice === devId;
          return (
            <div
              key={devId}
              onClick={() => setSelectedDevice(devId)}
              className={`flex cursor-pointer items-center justify-between gap-1 rounded border px-2 py-1 transition-colors ${
                isSelected
                  ? "border-[var(--acc)] bg-[var(--acc-soft)] text-[var(--fg)]"
                  : "border-transparent bg-transparent text-[var(--fg-2)] hover:bg-[var(--glass-hover)]"
              }`}
            >
              <div className="flex min-w-0 items-center gap-1.5">
                <button
                  className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-sm border ${
                    enabled
                      ? "border-[var(--acc)] bg-[var(--acc-soft)] text-[var(--acc)]"
                      : "border-[var(--edge)] text-[var(--fg-muted)]"
                  }`}
                  onClick={(e) => {
                    e.stopPropagation();
                    toggleDev(devId);
                  }}
                  title={enabled ? `Oprește ${meta.name}` : `Pornește ${meta.name}`}
                  aria-label={`Toggle ${meta.name}`}
                >
                  <Power size={10} />
                </button>
                <span className={`truncate font-medium ${!enabled ? "opacity-50" : ""}`}>
                  {meta.name}
                </span>
              </div>

              {orderPos !== null && (
                <div className="flex shrink-0 items-center gap-0.5">
                  <button
                    className="rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--glass-deep)] hover:text-[var(--fg)] disabled:opacity-30"
                    disabled={orderPos === 0}
                    onClick={(e) => {
                      e.stopPropagation();
                      moveMiddle(orderPos, -1);
                    }}
                    title="Mută mai sus în lanț"
                    aria-label={`Move ${meta.name} up`}
                  >
                    <ArrowUp size={10} />
                  </button>
                  <button
                    className="rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--glass-deep)] hover:text-[var(--fg)] disabled:opacity-30"
                    disabled={orderPos === track.order.length - 1}
                    onClick={(e) => {
                      e.stopPropagation();
                      moveMiddle(orderPos, 1);
                    }}
                    title="Mută mai jos în lanț"
                    aria-label={`Move ${meta.name} down`}
                  >
                    <ArrowDown size={10} />
                  </button>
                </div>
              )}
            </div>
          );
        })}
      </div>

      {/* Right: Full Editor for Selected Plugin */}
      <div className="glass-deep flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-y-auto rounded p-2.5">
        <div className="flex shrink-0 items-center justify-between border-b border-[var(--edge)] pb-1.5">
          <div className="flex items-center gap-2">
            <span className="font-semibold text-[var(--fg)]">{activeMeta.name}</span>
            <span className="text-[11px] text-[var(--fg-muted)]">{activeMeta.subtitle}</span>
          </div>
          <button
            className="daw-btn px-2 py-0.5 text-[11px]"
            data-active={activeEnabled}
            onClick={() => toggleDev(selectedDevice)}
          >
            {activeEnabled ? "Enabled" : "Bypassed"}
          </button>
        </div>

        {/* 0: HPF */}
        {selectedDevice === 0 && (
          <div className="grid max-w-md grid-cols-1 gap-2">
            <ParamSlider
              label="Cutoff Frequency"
              value={p.hpf_hz}
              min={20}
              max={250}
              step={1}
              defaultValue={20}
              display={`${Math.round(p.hpf_hz)} Hz`}
              onChange={(v) => setParam("hpf_hz", v)}
            />
          </div>
        )}

        {/* 1: Gate */}
        {selectedDevice === 1 && (
          <div className="grid max-w-md grid-cols-1 gap-2">
            <ParamSlider
              label="Threshold"
              value={p.gate_thresh_db}
              min={-80}
              max={-10}
              step={0.5}
              defaultValue={-60}
              display={`${p.gate_thresh_db.toFixed(1)} dB`}
              onChange={(v) => setParam("gate_thresh_db", v)}
            />
          </div>
        )}

        {/* 2: 6-Band Parametric EQ + Live FFT Spectrum */}
        {selectedDevice === 2 && (
          <div className="flex min-h-0 flex-1 flex-col gap-2">
            <div className="min-h-[120px] flex-1">
              <EqSpectrum
                params={p}
                eqEnabled={activeEnabled}
                onChangeParams={(next) => onUpdateParams(track.id, next)}
              />
            </div>
            <div className="grid shrink-0 grid-cols-6 gap-1.5">
              {p.eq_bands.map((band, i) => (
                <div
                  key={i}
                  className="flex items-center justify-between rounded border border-[var(--edge)] px-1.5 py-1 text-[10px]"
                >
                  <button
                    className={`font-mono-num font-semibold ${
                      band.enabled ? "text-[var(--acc)]" : "text-[var(--fg-muted)] line-through"
                    }`}
                    onClick={() => {
                      const eq_bands = p.eq_bands.map((b, idx) =>
                        idx === i ? { ...b, enabled: !b.enabled } : b,
                      );
                      setParam("eq_bands", eq_bands);
                    }}
                    title="Activează/dezactivează banda"
                  >
                    B{i + 1}
                  </button>
                  <span className="font-mono-num text-[var(--fg-2)]">
                    {band.freq_hz >= 1000
                      ? `${(band.freq_hz / 1000).toFixed(1)}k`
                      : `${Math.round(band.freq_hz)}`}
                  </span>
                  <span className="font-mono-num text-[var(--fg)]">
                    {band.gain_db > 0 ? `+${band.gain_db.toFixed(1)}` : band.gain_db.toFixed(1)}
                  </span>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* 3: De-Esser */}
        {selectedDevice === 3 && (
          <div className="grid max-w-2xl grid-cols-2 gap-2">
            <ParamSlider
              label="Center Frequency"
              value={p.deess_freq_hz}
              min={4000}
              max={10000}
              step={50}
              defaultValue={6500}
              display={`${(p.deess_freq_hz / 1000).toFixed(2)} kHz`}
              onChange={(v) => setParam("deess_freq_hz", v)}
            />
            <ParamSlider
              label="Threshold"
              value={p.deess_thresh_db}
              min={-40}
              max={0}
              step={0.5}
              defaultValue={0}
              display={`${p.deess_thresh_db.toFixed(1)} dB`}
              onChange={(v) => setParam("deess_thresh_db", v)}
            />
          </div>
        )}

        {/* 4: Compressor (all 5 DSP controls) */}
        {selectedDevice === 4 && (
          <div className="grid grid-cols-3 gap-2">
            <ParamSlider
              label="Threshold"
              value={p.comp_thresh_db}
              min={-48}
              max={0}
              step={0.5}
              defaultValue={-18}
              display={`${p.comp_thresh_db.toFixed(1)} dB`}
              onChange={(v) => setParam("comp_thresh_db", v)}
            />
            <ParamSlider
              label="Ratio"
              value={p.comp_ratio}
              min={1}
              max={12}
              step={0.1}
              defaultValue={2}
              display={`${p.comp_ratio.toFixed(1)}:1`}
              onChange={(v) => setParam("comp_ratio", v)}
            />
            <ParamSlider
              label="Makeup Gain"
              value={p.comp_makeup_db}
              min={-6}
              max={18}
              step={0.5}
              defaultValue={0}
              display={`${p.comp_makeup_db > 0 ? "+" : ""}${p.comp_makeup_db.toFixed(1)} dB`}
              onChange={(v) => setParam("comp_makeup_db", v)}
            />
            <ParamSlider
              label="Attack"
              value={p.comp_attack_ms}
              min={1}
              max={100}
              step={1}
              defaultValue={10}
              display={`${Math.round(p.comp_attack_ms)} ms`}
              onChange={(v) => setParam("comp_attack_ms", v)}
            />
            <ParamSlider
              label="Release"
              value={p.comp_release_ms}
              min={20}
              max={500}
              step={5}
              defaultValue={100}
              display={`${Math.round(p.comp_release_ms)} ms`}
              onChange={(v) => setParam("comp_release_ms", v)}
            />
          </div>
        )}

        {/* 5: Saturation */}
        {selectedDevice === 5 && (
          <div className="grid max-w-2xl grid-cols-2 gap-2">
            <ParamSlider
              label="Drive"
              value={p.sat_drive}
              min={0}
              max={1}
              step={0.01}
              defaultValue={0}
              display={`${Math.round(p.sat_drive * 100)}%`}
              onChange={(v) => setParam("sat_drive", v)}
            />
            <ParamSlider
              label="Wet / Dry Mix"
              value={p.sat_mix}
              min={0}
              max={1}
              step={0.01}
              defaultValue={0}
              display={`${Math.round(p.sat_mix * 100)}%`}
              onChange={(v) => setParam("sat_mix", v)}
            />
          </div>
        )}

        {/* 6: Limiter */}
        {selectedDevice === 6 && (
          <div className="grid max-w-md grid-cols-1 gap-2">
            <ParamSlider
              label="Ceiling"
              value={p.limiter_ceiling_db}
              min={-6}
              max={-0.1}
              step={0.1}
              defaultValue={-1}
              display={`${p.limiter_ceiling_db.toFixed(1)} dB`}
              onChange={(v) => setParam("limiter_ceiling_db", v)}
            />
          </div>
        )}
      </div>
    </div>
  );
}
