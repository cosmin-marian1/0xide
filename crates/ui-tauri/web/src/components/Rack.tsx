import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  GripVertical,
  Plus,
  Power,
  RotateCcw,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import type { TrackId, TrackSnapshot, VocalChainParams } from "../lib/ipc";
import { EqSpectrum } from "./EqSpectrum";

interface RackProps {
  track: TrackSnapshot | undefined;
  tracks: TrackSnapshot[];
  onSelectTrack: (id: TrackId) => void;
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

const MIDDLE_IDS = [0, 1, 2, 3, 4];
const DEFAULT_ORDER = [...MIDDLE_IDS];

const BASE_PARAMS: VocalChainParams = {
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

function cloneParams(p: VocalChainParams): VocalChainParams {
  return { ...p, eq_bands: p.eq_bands.map((band) => ({ ...band })) };
}

function makePreset(overrides: Partial<VocalChainParams>): VocalChainParams {
  return { ...cloneParams(BASE_PARAMS), ...overrides };
}

const PRESET_NEUTRAL = makePreset({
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

const PRESET_VOCAL = makePreset({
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

const PRESET_PODCAST: VocalChainParams = {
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

function formatHz(v: number): string {
  return v >= 1_000 ? `${(v / 1_000).toFixed(2)} kHz` : `${Math.round(v)} Hz`;
}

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

interface LogFreqSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  defaultValue: number;
  onChange: (value: number) => void;
}

function LogFreqSlider({ label, value, min, max, defaultValue, onChange }: LogFreqSliderProps) {
  const ratio = Math.log(max / min);
  const pos = ratio > 0 ? Math.log(Math.max(min, Math.min(max, value)) / min) / ratio : 0;
  return (
    <label className="glass-deep flex flex-col gap-1.5 rounded p-2.5 text-xs">
      <div className="flex items-center justify-between">
        <span className="text-[var(--fg-2)]">{label}</span>
        <span className="font-mono-num font-medium text-[var(--fg)]">{formatHz(value)}</span>
      </div>
      <input
        type="range"
        min={0}
        max={1000}
        step={1}
        value={Math.round(pos * 1000)}
        onDoubleClick={() => onChange(defaultValue)}
        onChange={(e) => {
          const frac = Number(e.target.value) / 1000;
          onChange(min * Math.pow(max / min, frac));
        }}
        className="w-full"
        title="Dublu-click pentru reset"
      />
    </label>
  );
}

export function Rack({
  track,
  tracks,
  onSelectTrack,
  onUpdateParams,
  onToggleDevice,
  onReorderDevices,
}: RackProps) {
  const [selectedDeviceByTrack, setSelectedDeviceByTrack] = useState<Record<TrackId, number>>({});
  const [selectedBand, setSelectedBand] = useState(0);
  const [popupDevice, setPopupDevice] = useState<number | null>(null);
  const [removedByTrack, setRemovedByTrack] = useState<Record<TrackId, number[]>>({});
  const [menu, setMenu] = useState<{ devId: number; x: number; y: number } | null>(null);
  const [addMenu, setAddMenu] = useState<{ x: number; y: number } | null>(null);
  const [dragDev, setDragDev] = useState<number | null>(null);
  const [dropTarget, setDropTarget] = useState<{ devId: number; after: boolean } | null>(null);

  const middleOrder = useMemo(() => {
    if (!track) return DEFAULT_ORDER;
    const order = track.order.filter((id) => MIDDLE_IDS.includes(id));
    return order.length === MIDDLE_IDS.length ? order : DEFAULT_ORDER;
  }, [track]);

  useEffect(() => {
    setPopupDevice(null);
    setMenu(null);
    setAddMenu(null);
  }, [track?.id]);

  useEffect(() => {
    if (popupDevice === null) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        e.preventDefault();
        setPopupDevice(null);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [popupDevice]);

  if (!track) {
    return (
      <div className="flex h-full items-center justify-center text-xs text-[var(--fg-2)]">
        Selectează o pistă pentru a edita lanțul FX.
      </div>
    );
  }

  const p = track.params;
  const removed = removedByTrack[track.id] ?? [];
  const visibleIds = [...middleOrder, 5, 6].filter((id) => !removed.includes(id));
  const selectedDevice = selectedDeviceByTrack[track.id] ?? visibleIds[0] ?? 2;
  const selectedMeta = DEVICE_META[selectedDevice] ?? DEVICE_META[2];
  const selectedEnabled = track.device_enabled[selectedDevice] ?? true;

  const selectDevice = (devId: number) => {
    setSelectedDeviceByTrack((prev) => ({ ...prev, [track.id]: devId }));
  };

  const openPopup = (devId: number) => {
    selectDevice(devId);
    setPopupDevice(devId);
    setMenu(null);
    setAddMenu(null);
  };

  const setParam = <K extends keyof VocalChainParams>(
    key: K,
    value: VocalChainParams[K],
  ) => {
    onUpdateParams(track.id, { ...p, [key]: value });
  };

  const setEnabledMask = (next: boolean[]) => onToggleDevice(track.id, next);

  const toggleDev = (devId: number) => {
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
    next[devId] = !next[devId];
    setEnabledMask(next);
  };

  const moveMiddle = (pos: number, dir: -1 | 1) => {
    const target = pos + dir;
    if (target < 0 || target >= middleOrder.length) return;
    const next = [...middleOrder];
    [next[pos], next[target]] = [next[target], next[pos]];
    onReorderDevices(track.id, next);
  };

  const dropMiddle = (dragId: number, targetId: number, after: boolean) => {
    if (dragId === targetId) return;
    if (!MIDDLE_IDS.includes(dragId) || !MIDDLE_IDS.includes(targetId)) return;
    const next = [...middleOrder];
    const from = next.indexOf(dragId);
    if (from < 0) return;
    next.splice(from, 1);
    const targetPos = next.indexOf(targetId);
    if (targetPos < 0) return;
    next.splice(targetPos + (after ? 1 : 0), 0, dragId);
    onReorderDevices(track.id, next);
  };

  const removeDevice = (devId: number) => {
    if (!removed.includes(devId)) {
      setRemovedByTrack((prev) => ({
        ...prev,
        [track.id]: [...(prev[track.id] ?? []), devId],
      }));
    }
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
    next[devId] = false;
    setEnabledMask(next);
    if (popupDevice === devId) setPopupDevice(null);
    const remaining = visibleIds.filter((id) => id !== devId);
    if (selectedDevice === devId && remaining.length > 0) {
      selectDevice(remaining[0]);
    }
  };

  const addDevice = (devId: number) => {
    setRemovedByTrack((prev) => ({
      ...prev,
      [track.id]: (prev[track.id] ?? []).filter((id) => id !== devId),
    }));
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
    next[devId] = true;
    setEnabledMask(next);
    selectDevice(devId);
    setPopupDevice(devId);
  };

  const replaceDevice = (oldId: number, newId: number) => {
    if (oldId === newId) return;
    const nextEnabled = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
    nextEnabled[oldId] = false;
    nextEnabled[newId] = true;
    setEnabledMask(nextEnabled);
    if (MIDDLE_IDS.includes(oldId) && MIDDLE_IDS.includes(newId)) {
      const nextOrder = [...middleOrder];
      const a = nextOrder.indexOf(oldId);
      const b = nextOrder.indexOf(newId);
      if (a >= 0 && b >= 0) {
        [nextOrder[a], nextOrder[b]] = [nextOrder[b], nextOrder[a]];
        onReorderDevices(track.id, nextOrder);
      }
    }
    setRemovedByTrack((prev) => {
      const current = prev[track.id] ?? [];
      const withOld = current.includes(oldId) ? current : [...current, oldId];
      return { ...prev, [track.id]: withOld.filter((id) => id !== newId) };
    });
    selectDevice(newId);
    setPopupDevice(newId);
    setMenu(null);
  };

  const resetDevice = (devId: number) => {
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
    onUpdateParams(track.id, next);
    setMenu(null);
  };

  const applyPreset = (preset: VocalChainParams) => {
    onUpdateParams(track.id, cloneParams(preset));
  };

  const updateBand = (index: number, patch: Partial<VocalChainParams["eq_bands"][number]>) => {
    onUpdateParams(track.id, {
      ...p,
      eq_bands: p.eq_bands.map((band, i) => (i === index ? { ...band, ...patch } : band)),
    });
  };

  const describeParams = (devId: number): string[] => {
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
  };

  const renderEditor = (devId: number) => {
    switch (devId) {
      case 0:
        return (
          <div className="grid grid-cols-1 gap-2">
            <LogFreqSlider
              label="Cutoff Frequency"
              value={p.hpf_hz}
              min={20}
              max={250}
              defaultValue={BASE_PARAMS.hpf_hz}
              onChange={(v) => setParam("hpf_hz", Math.round(v))}
            />
            <p className="text-[10px] text-[var(--fg-muted)]">
              High-pass 12 dB/oct, Q 0.707 — taie sub-ul și rumble-ul.
            </p>
          </div>
        );
      case 1:
        return (
          <div className="grid grid-cols-1 gap-2">
            <ParamSlider
              label="Threshold"
              value={p.gate_thresh_db}
              min={-80}
              max={-10}
              step={0.5}
              defaultValue={BASE_PARAMS.gate_thresh_db}
              display={`${p.gate_thresh_db.toFixed(1)} dB`}
              onChange={(v) => setParam("gate_thresh_db", v)}
            />
          </div>
        );
      case 2: {
        const band = p.eq_bands[selectedBand] ?? p.eq_bands[0];
        const enabled = track.device_enabled[2] ?? true;
        return (
          <div className="flex flex-col gap-2.5">
            <div className="h-[190px] w-full overflow-hidden rounded border border-[var(--edge)]">
              <EqSpectrum
                params={p}
                eqEnabled={enabled}
                onChangeParams={(next) => onUpdateParams(track.id, next)}
              />
            </div>
            <div className="grid grid-cols-6 gap-1.5">
              {p.eq_bands.map((b, i) => (
                <button
                  key={i}
                  className={`flex items-center justify-between rounded border px-1.5 py-1 text-[10px] ${
                    selectedBand === i
                      ? "border-[var(--acc)] bg-[var(--acc-soft)]"
                      : "border-[var(--edge)]"
                  }`}
                  onClick={() => setSelectedBand(i)}
                  title={`Selectează banda ${i + 1}`}
                >
                  <span
                    className={`font-mono-num font-semibold ${
                      b.enabled ? "text-[var(--acc)]" : "text-[var(--fg-muted)] line-through"
                    }`}
                  >
                    B{i + 1}
                  </span>
                  <span className="font-mono-num text-[var(--fg-2)]">
                    {b.freq_hz >= 1000
                      ? `${(b.freq_hz / 1000).toFixed(1)}k`
                      : `${Math.round(b.freq_hz)}`}
                  </span>
                  <span className="font-mono-num text-[var(--fg)]">
                    {b.gain_db > 0 ? `+${b.gain_db.toFixed(1)}` : b.gain_db.toFixed(1)}
                  </span>
                </button>
              ))}
            </div>
            <div className="grid grid-cols-3 gap-2">
              <LogFreqSlider
                label={`B${selectedBand + 1} Frequency`}
                value={band.freq_hz}
                min={20}
                max={20_000}
                defaultValue={BASE_PARAMS.eq_bands[selectedBand]?.freq_hz ?? 1_000}
                onChange={(v) => updateBand(selectedBand, { freq_hz: Math.round(v) })}
              />
              <ParamSlider
                label={`B${selectedBand + 1} Gain`}
                value={band.gain_db}
                min={-18}
                max={18}
                step={0.5}
                defaultValue={0}
                display={`${band.gain_db >= 0 ? "+" : ""}${band.gain_db.toFixed(1)} dB`}
                onChange={(v) => updateBand(selectedBand, { gain_db: v })}
              />
              <ParamSlider
                label={`B${selectedBand + 1} Q`}
                value={band.q}
                min={0.3}
                max={12}
                step={0.1}
                defaultValue={1}
                display={band.q.toFixed(1)}
                onChange={(v) => updateBand(selectedBand, { q: v })}
              />
            </div>
            <label className="flex items-center gap-2 text-[11px]">
              <input
                type="checkbox"
                checked={band.enabled}
                onChange={(e) => updateBand(selectedBand, { enabled: e.target.checked })}
              />
              <span className="text-[var(--fg-2)]">Banda B{selectedBand + 1} activă</span>
            </label>
          </div>
        );
      }
      case 3:
        return (
          <div className="grid grid-cols-2 gap-2">
            <LogFreqSlider
              label="Center Frequency"
              value={p.deess_freq_hz}
              min={4_000}
              max={10_000}
              defaultValue={BASE_PARAMS.deess_freq_hz}
              onChange={(v) => setParam("deess_freq_hz", Math.round(v))}
            />
            <ParamSlider
              label="Threshold"
              value={p.deess_thresh_db}
              min={-40}
              max={0}
              step={0.5}
              defaultValue={BASE_PARAMS.deess_thresh_db}
              display={`${p.deess_thresh_db.toFixed(1)} dB`}
              onChange={(v) => setParam("deess_thresh_db", v)}
            />
          </div>
        );
      case 4:
        return (
          <div className="grid grid-cols-3 gap-2">
            <ParamSlider
              label="Threshold"
              value={p.comp_thresh_db}
              min={-48}
              max={0}
              step={0.5}
              defaultValue={BASE_PARAMS.comp_thresh_db}
              display={`${p.comp_thresh_db.toFixed(1)} dB`}
              onChange={(v) => setParam("comp_thresh_db", v)}
            />
            <ParamSlider
              label="Ratio"
              value={p.comp_ratio}
              min={1}
              max={12}
              step={0.1}
              defaultValue={BASE_PARAMS.comp_ratio}
              display={`${p.comp_ratio.toFixed(1)}:1`}
              onChange={(v) => setParam("comp_ratio", v)}
            />
            <ParamSlider
              label="Makeup Gain"
              value={p.comp_makeup_db}
              min={-6}
              max={18}
              step={0.5}
              defaultValue={BASE_PARAMS.comp_makeup_db}
              display={`${p.comp_makeup_db > 0 ? "+" : ""}${p.comp_makeup_db.toFixed(1)} dB`}
              onChange={(v) => setParam("comp_makeup_db", v)}
            />
            <ParamSlider
              label="Attack"
              value={p.comp_attack_ms}
              min={1}
              max={100}
              step={0.5}
              defaultValue={BASE_PARAMS.comp_attack_ms}
              display={`${p.comp_attack_ms.toFixed(1)} ms`}
              onChange={(v) => setParam("comp_attack_ms", v)}
            />
            <ParamSlider
              label="Release"
              value={p.comp_release_ms}
              min={20}
              max={500}
              step={1}
              defaultValue={BASE_PARAMS.comp_release_ms}
              display={`${p.comp_release_ms.toFixed(0)} ms`}
              onChange={(v) => setParam("comp_release_ms", v)}
            />
          </div>
        );
      case 5:
        return (
          <div className="grid grid-cols-2 gap-2">
            <ParamSlider
              label="Drive"
              value={p.sat_drive}
              min={0}
              max={1}
              step={0.01}
              defaultValue={BASE_PARAMS.sat_drive}
              display={`${Math.round(p.sat_drive * 100)}%`}
              onChange={(v) => setParam("sat_drive", v)}
            />
            <ParamSlider
              label="Wet / Dry Mix"
              value={p.sat_mix}
              min={0}
              max={1}
              step={0.01}
              defaultValue={BASE_PARAMS.sat_mix}
              display={`${Math.round(p.sat_mix * 100)}%`}
              onChange={(v) => setParam("sat_mix", v)}
            />
          </div>
        );
      default:
        return (
          <div className="grid grid-cols-1 gap-2">
            <ParamSlider
              label="Ceiling"
              value={p.limiter_ceiling_db}
              min={-6}
              max={-0.1}
              step={0.1}
              defaultValue={BASE_PARAMS.limiter_ceiling_db}
              display={`${p.limiter_ceiling_db.toFixed(1)} dBTP`}
              onChange={(v) => setParam("limiter_ceiling_db", v)}
            />
            <p className="text-[10px] text-[var(--fg-muted)]">
              True-peak limiter stereo-linked la ieșirea lanțului.
            </p>
          </div>
        );
    }
  };

  const popupMeta = popupDevice !== null ? DEVICE_META[popupDevice] : null;
  const popupEnabled = popupDevice !== null ? (track.device_enabled[popupDevice] ?? true) : true;

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2.5 text-xs">
      {/* Header: pistă, add plugin, presets, bypass */}
      <div className="flex shrink-0 flex-wrap items-center gap-2">
        <span className="font-semibold text-[var(--fg)]">
          Chain FX — <span className="text-[var(--acc)]">{track.name}</span> (#{track.id})
        </span>
        <select
          value={track.id}
          onChange={(e) => onSelectTrack(Number(e.target.value))}
          className="daw-input py-0.5 text-[11px]"
          aria-label="Selectează pista"
        >
          {tracks.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name} (#{t.id})
            </option>
          ))}
        </select>
        <button
          className="daw-btn px-2 py-0.5 text-[11px]"
          aria-label="Adaugă plugin"
          onClick={(e) => {
            const r = e.currentTarget.getBoundingClientRect();
            setMenu(null);
            setAddMenu({ x: r.left, y: r.bottom + 4 });
          }}
        >
          <Plus size={12} /> Add Plugin
        </button>
        <div className="ml-auto flex items-center gap-1">
          <button className="daw-btn px-2 py-0.5 text-[11px]" onClick={() => applyPreset(PRESET_NEUTRAL)}>
            Neutral
          </button>
          <button className="daw-btn px-2 py-0.5 text-[11px]" onClick={() => applyPreset(PRESET_VOCAL)}>
            Vocal
          </button>
          <button className="daw-btn px-2 py-0.5 text-[11px]" onClick={() => applyPreset(PRESET_PODCAST)}>
            Podcast
          </button>
          <button
            className="daw-btn px-2 py-0.5 text-[11px]"
            data-danger="true"
            data-active={p.bypass}
            onClick={() => setParam("bypass", !p.bypass)}
            title="Bypass întreg lanțul FX (B)"
          >
            {p.bypass ? "Bypassed" : "A/B Bypass: OFF"}
          </button>
        </div>
      </div>

      {/* Corp: listă verticală plugin-uri (drag & drop) + sumar plugin selectat */}
      <div className="flex min-h-0 flex-1 gap-2.5">
        <div className="glass-deep flex w-64 shrink-0 flex-col gap-1 overflow-y-auto rounded p-2">
          {visibleIds.map((devId) => {
            const meta = DEVICE_META[devId];
            const enabled = track.device_enabled[devId] ?? true;
            const isSelected = selectedDevice === devId;
            const orderPos = middleOrder.indexOf(devId);
            const isMiddle = orderPos >= 0;
            const isDropTarget = dropTarget?.devId === devId;
            return (
              <div
                key={devId}
                draggable={isMiddle}
                onDragStart={(e) => {
                  if (!isMiddle) return;
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", String(devId));
                  setDragDev(devId);
                  setMenu(null);
                }}
                onDragOver={(e) => {
                  if (!isMiddle || dragDev === null || dragDev === devId) return;
                  if (!MIDDLE_IDS.includes(dragDev)) return;
                  e.preventDefault();
                  e.dataTransfer.dropEffect = "move";
                  const rect = e.currentTarget.getBoundingClientRect();
                  const after = e.clientY > rect.top + rect.height / 2;
                  setDropTarget({ devId, after });
                }}
                onDragLeave={() => {
                  setDropTarget((prev) => (prev?.devId === devId ? null : prev));
                }}
                onDrop={(e) => {
                  if (dragDev === null) return;
                  e.preventDefault();
                  const rect = e.currentTarget.getBoundingClientRect();
                  const after = e.clientY > rect.top + rect.height / 2;
                  dropMiddle(dragDev, devId, after);
                  setDragDev(null);
                  setDropTarget(null);
                }}
                onDragEnd={() => {
                  setDragDev(null);
                  setDropTarget(null);
                }}
                onClick={() => openPopup(devId)}
                className={`relative flex cursor-pointer items-center justify-between gap-1 rounded border px-2 py-1.5 transition-colors ${
                  isSelected
                    ? "border-[var(--acc)] bg-[var(--acc-soft)] text-[var(--fg)]"
                    : "border-transparent text-[var(--fg-2)] hover:bg-[var(--glass-hover)]"
                } ${isDropTarget ? (dropTarget?.after ? "border-b-2 border-b-[var(--acc)]" : "border-t-2 border-t-[var(--acc)]") : ""}`}
              >
                <div className="flex min-w-0 items-center gap-1.5">
                  {isMiddle ? (
                    <span
                      className="cursor-grab text-[var(--fg-muted)] active:cursor-grabbing"
                      title="Trage pentru a reordona"
                      aria-label={`Trage ${meta.name}`}
                    >
                      <GripVertical size={13} />
                    </span>
                  ) : (
                    <span className="w-[13px] shrink-0" />
                  )}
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
                  <div className="min-w-0">
                    <div className={`truncate font-medium ${!enabled ? "opacity-50" : ""}`}>
                      {meta.name}
                    </div>
                    <div className="truncate text-[10px] text-[var(--fg-muted)]">
                      {meta.subtitle}
                    </div>
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-0.5">
                  {isMiddle && (
                    <>
                      <button
                        className="rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--glass-deep)] hover:text-[var(--fg)] disabled:opacity-30"
                        disabled={orderPos === 0}
                        onClick={(e) => {
                          e.stopPropagation();
                          moveMiddle(orderPos, -1);
                        }}
                        title="Mută mai sus în lanț"
                        aria-label={`Mută ${meta.name} mai sus`}
                      >
                        <ArrowUp size={10} />
                      </button>
                      <button
                        className="rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--glass-deep)] hover:text-[var(--fg)] disabled:opacity-30"
                        disabled={orderPos === middleOrder.length - 1}
                        onClick={(e) => {
                          e.stopPropagation();
                          moveMiddle(orderPos, 1);
                        }}
                        title="Mută mai jos în lanț"
                        aria-label={`Mută ${meta.name} mai jos`}
                      >
                        <ArrowDown size={10} />
                      </button>
                    </>
                  )}
                  <button
                    className="rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--glass-deep)] hover:text-[var(--fg)]"
                    onClick={(e) => {
                      e.stopPropagation();
                      const r = e.currentTarget.getBoundingClientRect();
                      setAddMenu(null);
                      setMenu(
                        menu?.devId === devId
                          ? null
                          : {
                              devId,
                              x: Math.max(8, Math.min(window.innerWidth - 240, r.right - 232)),
                              y: Math.max(8, Math.min(window.innerHeight - 260, r.bottom + 4)),
                            },
                      );
                    }}
                    title="Opțiuni plugin"
                    aria-label={`Opțiuni ${meta.name}`}
                  >
                    <ChevronDown size={12} />
                  </button>
                </div>
              </div>
            );
          })}
          {visibleIds.length === 0 && (
            <p className="text-[10px] text-[var(--fg-muted)]">
              Lanțul e gol — adaugă un plugin din „+ Add Plugin”.
            </p>
          )}
        </div>

        {/* Sumar plugin selectat + hint pop-out */}
        <div className="glass-deep flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-y-auto rounded p-2.5">
          <div className="flex items-center justify-between gap-2 border-b border-[var(--edge)] pb-1.5">
            <div className="flex min-w-0 items-center gap-2">
              <span className="font-semibold text-[var(--fg)]">{selectedMeta.name}</span>
              <span className="truncate text-[11px] text-[var(--fg-muted)]">
                {selectedMeta.subtitle}
              </span>
              <span
                className={`rounded border px-1.5 py-0 text-[10px] ${
                  selectedEnabled
                    ? "border-[var(--acc)] text-[var(--acc)]"
                    : "border-[var(--edge)] text-[var(--fg-muted)]"
                }`}
              >
                {selectedEnabled ? "Enabled" : "Bypassed"}
              </span>
            </div>
            <button
              className="daw-btn px-2 py-0.5 text-[11px]"
              data-active="true"
              onClick={() => openPopup(selectedDevice)}
            >
              Deschide editorul
            </button>
          </div>
          <ul className="m-0 flex list-none flex-col gap-1 p-0 font-mono-num text-[11px] text-[var(--fg-2)]">
            {describeParams(selectedDevice).map((line) => (
              <li key={line} className="rounded bg-[var(--glass-deep)] px-2 py-1">
                {line}
              </li>
            ))}
          </ul>
          <p className="mt-auto text-[10px] leading-relaxed text-[var(--fg-muted)]">
            Click pe un plugin din lanț → fereastra lui plutitoare (pop-out). Trage de
            mânerul ⋮⋮ pentru drag &amp; drop sau folosește săgețile ↑/↓. Chevronul ▾ de
            pe fiecare plugin are Reset, Delete și Replace.
          </p>
        </div>
      </div>

      {/* Meniul chevronului (Reset / Delete / Replace) */}
      {menu &&
        createPortal(
          <>
            <div
              className="fixed inset-0 z-40"
              onPointerDown={() => setMenu(null)}
              onClick={() => setMenu(null)}
            />
            <div
              className="glass-panel fixed z-50 w-56 rounded border border-[var(--edge)] p-1 text-[11px] shadow-xl"
              style={{ left: menu.x, top: menu.y }}
              role="menu"
              aria-label={`Opțiuni ${DEVICE_META[menu.devId].name}`}
            >
              <div className="px-2 py-1 font-semibold text-[var(--fg)]">
                {DEVICE_META[menu.devId].name}
              </div>
              <button
                className="flex w-full items-center gap-2 rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)]"
                onClick={() => openPopup(menu.devId)}
              >
                Deschide editorul
              </button>
              <button
                className="flex w-full items-center gap-2 rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)]"
                onClick={() => resetDevice(menu.devId)}
              >
                <RotateCcw size={12} /> Reset plugin
              </button>
              <button
                className="flex w-full items-center gap-2 rounded px-2 py-1 text-left text-[var(--negative)] hover:bg-[var(--glass-hover)]"
                onClick={() => {
                  const id = menu.devId;
                  setMenu(null);
                  removeDevice(id);
                }}
              >
                <Trash2 size={12} /> Delete (scoate din lanț)
              </button>
              <div className="my-1 border-t border-[var(--edge)]" />
              <div className="px-2 py-0.5 text-[10px] text-[var(--fg-muted)]">
                Înlocuiește cu…
              </div>
              <div className="grid grid-cols-2 gap-0.5">
                {DEVICE_META.filter((d) => d.id !== menu.devId).map((d) => (
                  <button
                    key={d.id}
                    className="rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)]"
                    onClick={() => replaceDevice(menu.devId, d.id)}
                  >
                    {d.name}
                  </button>
                ))}
              </div>
            </div>
          </>,
          document.body,
        )}

      {/* Meniul Add Plugin */}
      {addMenu &&
        createPortal(
          <>
            <div
              className="fixed inset-0 z-40"
              onPointerDown={() => setAddMenu(null)}
              onClick={() => setAddMenu(null)}
            />
            <div
              className="glass-panel fixed z-50 w-56 rounded border border-[var(--edge)] p-1 text-[11px] shadow-xl"
              style={{
                left: Math.max(8, Math.min(window.innerWidth - 240, addMenu.x)),
                top: Math.max(8, Math.min(window.innerHeight - 280, addMenu.y)),
              }}
              role="menu"
              aria-label="Adaugă plugin"
            >
              <div className="px-2 py-1 font-semibold text-[var(--fg)]">Adaugă plugin</div>
              {DEVICE_META.map((d) => {
                const isVisible = visibleIds.includes(d.id);
                const enabled = track.device_enabled[d.id] ?? true;
                return (
                  <button
                    key={d.id}
                    className="flex w-full items-center justify-between rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)] disabled:opacity-40"
                    disabled={isVisible && enabled}
                    onClick={() => {
                      setAddMenu(null);
                      addDevice(d.id);
                    }}
                  >
                    <span>
                      {d.name}{" "}
                      <span className="text-[10px] text-[var(--fg-muted)]">{d.subtitle}</span>
                    </span>
                    {isVisible && enabled ? <span className="text-[10px]">✓</span> : null}
                  </button>
                );
              })}
            </div>
          </>,
          document.body,
        )}

      {/* Fereastra plutitoare (pop-out) a pluginului */}
      {popupDevice !== null &&
        popupMeta &&
        createPortal(
          <div
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4"
            onPointerDown={(e) => {
              if (e.target === e.currentTarget) setPopupDevice(null);
            }}
          >
            <div
              className="glass-panel flex max-h-[90vh] w-full max-w-[840px] flex-col gap-2.5 overflow-hidden rounded-lg p-3 text-xs shadow-2xl"
              role="dialog"
              aria-modal="true"
              aria-label={`${popupMeta.name} — ${track.name}`}
            >
              <div className="flex shrink-0 items-center gap-2 border-b border-[var(--edge)] pb-2">
                <span className="font-semibold text-[var(--fg)]">{popupMeta.name}</span>
                <span className="text-[11px] text-[var(--fg-muted)]">{popupMeta.subtitle}</span>
                <span className="font-mono-num text-[10px] text-[var(--fg-2)]">
                  {track.name} (#{track.id})
                </span>
                <div className="ml-auto flex items-center gap-1">
                  <button
                    className="daw-btn px-2 py-0.5 text-[11px]"
                    data-active={popupEnabled}
                    onClick={() => toggleDev(popupDevice)}
                  >
                    {popupEnabled ? "Enabled" : "Bypassed"}
                  </button>
                  <button
                    className="daw-btn px-2 py-0.5 text-[11px]"
                    onClick={() => resetDevice(popupDevice)}
                    title="Resetează pluginul la valorile implicite"
                  >
                    <RotateCcw size={12} /> Reset
                  </button>
                  <button
                    className="daw-btn px-2 py-0.5 text-[11px] text-[var(--negative)]"
                    onClick={() => removeDevice(popupDevice)}
                    title="Scoate pluginul din lanț"
                  >
                    <Trash2 size={12} /> Delete
                  </button>
                  <button
                    className="daw-btn px-1.5 py-0.5"
                    onClick={() => setPopupDevice(null)}
                    aria-label="Închide fereastra pluginului"
                  >
                    <X size={14} />
                  </button>
                </div>
              </div>
              <div className="min-h-0 flex-1 overflow-y-auto pr-0.5">
                {renderEditor(popupDevice)}
              </div>
            </div>
          </div>,
          document.body,
        )}
    </div>
  );
}
