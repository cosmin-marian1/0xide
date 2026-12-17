import { useEffect, useRef, useState } from "react";
import { RotateCcw, Save, Trash2 } from "lucide-react";
import {
  fetchPluginMeters,
  sendCommand,
  type PluginDescriptor,
  type PluginInstanceSettings,
  type PluginMeter,
  type PluginParamDescriptor,
  type TrackId,
} from "../lib/ipc";
import {
  clampParamValue,
  defaultParamsForDescriptor,
  deleteUserPreset,
  formatParamValue,
  loadUserPresets,
  normalizedToParam,
  paramToNormalized,
  saveUserPreset,
  type PluginUserPreset,
} from "../lib/pluginCatalog";
import { PitchCorrectHeader } from "./PitchCorrectHeader";

interface PluginInstanceEditorProps {
  trackId: TrackId;
  instance: PluginInstanceSettings;
  descriptor: PluginDescriptor;
  onUpdateParams: (params: number[]) => void;
  onReset: () => void;
}

export function PluginInstanceEditor({
  trackId,
  instance,
  descriptor,
  onUpdateParams,
  onReset,
}: PluginInstanceEditorProps) {
  const [presets, setPresets] = useState<PluginUserPreset[]>(() =>
    loadUserPresets(descriptor.kind),
  );
  const [selectedPreset, setSelectedPreset] = useState<string>("__factory__");
  const [savingName, setSavingName] = useState<string | null>(null);
  const [meter, setMeter] = useState<PluginMeter | null>(null);
  const undoGroupOpenRef = useRef(false);

  useEffect(() => {
    setPresets(loadUserPresets(descriptor.kind));
    setSelectedPreset("__factory__");
    setSavingName(null);
  }, [descriptor.kind, instance.id]);

  useEffect(() => {
    let cancelled = false;
    const timer = window.setInterval(async () => {
      const list = await fetchPluginMeters(trackId);
      if (cancelled) return;
      const found = list.find((m) => m.id === instance.id) ?? null;
      setMeter(found);
    }, 33);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [trackId, instance.id]);

  useEffect(() => {
    return () => {
      if (undoGroupOpenRef.current) {
        undoGroupOpenRef.current = false;
        void sendCommand("EndUndoGroup");
      }
    };
  }, []);

  const beginUndo = () => {
    if (!undoGroupOpenRef.current) {
      undoGroupOpenRef.current = true;
      void sendCommand("BeginUndoGroup");
    }
  };

  const endUndo = () => {
    if (undoGroupOpenRef.current) {
      undoGroupOpenRef.current = false;
      void sendCommand("EndUndoGroup");
    }
  };

  const getParamVal = (idx: number, p: PluginParamDescriptor): number => {
    const raw = instance.params[idx];
    return typeof raw === "number" && Number.isFinite(raw) ? raw : p.default;
  };

  const setParamAt = (idx: number, p: PluginParamDescriptor, val: number) => {
    const base = descriptor.params.map((dp, i) => getParamVal(i, dp));
    base[idx] = clampParamValue(p, val);
    onUpdateParams(base);
  };

  const handlePresetChange = (value: string) => {
    setSelectedPreset(value);
    if (value === "__factory__") {
      onUpdateParams(defaultParamsForDescriptor(descriptor));
      return;
    }
    const found = presets.find((p) => p.name === value);
    if (found) {
      const clamped = descriptor.params.map((dp, i) =>
        clampParamValue(dp, found.params[i] ?? dp.default),
      );
      onUpdateParams(clamped);
    }
  };

  const handleSavePreset = () => {
    if (savingName === null) {
      setSavingName("");
      return;
    }
    const trimmed = savingName.trim();
    if (!trimmed) {
      setSavingName(null);
      return;
    }
    const current = descriptor.params.map((dp, i) => getParamVal(i, dp));
    const next = saveUserPreset(descriptor.kind, trimmed, current);
    setPresets(next);
    setSelectedPreset(trimmed);
    setSavingName(null);
  };

  const handleDeletePreset = () => {
    if (selectedPreset === "__factory__") return;
    const next = deleteUserPreset(descriptor.kind, selectedPreset);
    setPresets(next);
    setSelectedPreset("__factory__");
  };

  const grPct = meter ? Math.min(100, Math.max(0, (Math.abs(meter.gain_reduction_db) / 24) * 100)) : 0;
  const outPct = meter ? Math.min(100, Math.max(0, meter.output_peak * 100)) : 0;

  return (
    <div className="flex flex-col gap-3 p-3.5 text-[var(--fg-1)]">
      {/* Description & Preset Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--line-soft)] pb-2.5">
        <div className="min-w-0 flex-1">
          <p className="truncate text-[11px] text-[var(--fg-2)]" title={descriptor.use_cases}>
            {descriptor.description}
          </p>
        </div>

        <div className="flex items-center gap-1.5">
          {savingName !== null ? (
            <div className="flex items-center gap-1">
              <input
                type="text"
                value={savingName}
                onChange={(e) => setSavingName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") handleSavePreset();
                  if (e.key === "Escape") setSavingName(null);
                }}
                placeholder="Preset name..."
                autoFocus
                className="h-6 w-28 rounded border border-[var(--accent-soft)] bg-[var(--bg-0)] px-1.5 text-[11px] text-[var(--fg-1)] outline-none"
              />
              <button
                type="button"
                onClick={handleSavePreset}
                className="flex h-6 items-center gap-1 rounded bg-[var(--accent)] px-2 text-[10px] font-medium text-[var(--bg-0)]"
              >
                Save
              </button>
            </div>
          ) : (
            <>
              <select
                aria-label="Plugin preset"
                value={selectedPreset}
                onChange={(e) => handlePresetChange(e.target.value)}
                className="h-6 rounded border border-[var(--line-soft)] bg-[var(--bg-0)] px-2 text-[11px] text-[var(--fg-1)] outline-none"
              >
                <option value="__factory__">Factory Default</option>
                {presets.map((pr) => (
                  <option key={pr.name} value={pr.name}>
                    {pr.name}
                  </option>
                ))}
              </select>
              <button
                type="button"
                onClick={handleSavePreset}
                title="Save current settings as user preset"
                className="flex h-6 w-6 items-center justify-center rounded border border-[var(--line-soft)] bg-[var(--bg-1)] text-[var(--fg-2)] hover:text-[var(--fg-1)]"
              >
                <Save className="h-3 w-3" />
              </button>
              {selectedPreset !== "__factory__" && (
                <button
                  type="button"
                  onClick={handleDeletePreset}
                  title="Delete selected user preset"
                  className="flex h-6 w-6 items-center justify-center rounded border border-[var(--line-soft)] bg-[var(--bg-1)] text-[var(--fg-2)] hover:text-rose-400"
                >
                  <Trash2 className="h-3 w-3" />
                </button>
              )}
            </>
          )}
          <button
            type="button"
            onClick={onReset}
            title="Reset all parameters to factory default"
            className="flex h-6 items-center gap-1 rounded border border-[var(--line-soft)] bg-[var(--bg-1)] px-2 text-[10px] text-[var(--fg-2)] hover:text-[var(--fg-1)]"
          >
            <RotateCcw className="h-3 w-3" />
            Reset
          </button>
        </div>
      </div>

      {/* Dedicated P01c Pitch Correct Live Visualization & Scale Keyboard */}
      {descriptor.kind === 100 && (
        <PitchCorrectHeader
          descriptor={descriptor}
          params={instance.params}
          meter={meter}
          onSetParamByKey={(key, val) => {
            const idx = descriptor.params.findIndex((p) => p.key === key);
            if (idx >= 0) setParamAt(idx, descriptor.params[idx], val);
          }}
        />
      )}

      {/* Live Meter Bar */}
      <div className="flex items-center gap-3 rounded-lg border border-[var(--line-soft)] bg-[var(--bg-0)]/70 px-2.5 py-1.5 text-[10px]">
        <div className="flex flex-1 items-center gap-2">
          <span className="w-7 text-[var(--fg-3)]">OUT</span>
          <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-white/10">
            <div
              className="h-full rounded-full bg-emerald-400 transition-[width] duration-75"
              style={{ width: `${outPct}%` }}
            />
          </div>
        </div>
        <div className="flex flex-1 items-center gap-2">
          <span className="w-6 text-[var(--fg-3)]">GR</span>
          <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-white/10">
            <div
              className="h-full rounded-full bg-amber-400 transition-[width] duration-75"
              style={{ width: `${grPct}%` }}
            />
          </div>
          <span className="w-11 text-right font-mono tabular-nums text-[var(--fg-2)]">
            {meter ? `${meter.gain_reduction_db.toFixed(1)} dB` : "0.0 dB"}
          </span>
        </div>
      </div>

      {/* Descriptor-driven Parameters Grid */}
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
        {descriptor.params.map((param, idx) => {
          const val = getParamVal(idx, param);
          const norm = paramToNormalized(param, val);
          return (
            <div
              key={param.key}
              title={param.description}
              className="flex flex-col gap-1.5 rounded-lg border border-[var(--line-soft)] bg-[var(--bg-1)]/60 p-2.5"
            >
              <div className="flex items-center justify-between gap-2">
                <span
                  onDoubleClick={() => setParamAt(idx, param, param.default)}
                  className="cursor-pointer select-none text-[11px] font-medium text-[var(--fg-1)]"
                  title={`${param.description} (double-click to reset)`}
                >
                  {param.name}
                </span>
                <div className="flex items-center gap-1">
                  <input
                    type="number"
                    aria-label={`${param.name} value`}
                    value={Number(val.toFixed(param.taper === "discrete" ? 0 : 2))}
                    min={param.min}
                    max={param.max}
                    step={param.taper === "discrete" ? 1 : (param.max - param.min) / 100}
                    onChange={(e) => {
                      const num = Number(e.target.value);
                      if (Number.isFinite(num)) setParamAt(idx, param, num);
                    }}
                    className="h-5 w-16 rounded border border-[var(--line-soft)] bg-[var(--bg-0)] px-1 text-right font-mono text-[10px] tabular-nums text-[var(--fg-1)] outline-none focus:border-[var(--accent)]"
                  />
                  {param.unit && (
                    <span className="min-w-[18px] text-[10px] text-[var(--fg-3)]">
                      {param.unit}
                    </span>
                  )}
                </div>
              </div>

              <input
                type="range"
                aria-label={param.name}
                min={0}
                max={1}
                step={param.taper === "discrete" && param.max > param.min ? 1 / (param.max - param.min) : 0.001}
                value={norm}
                onPointerDown={beginUndo}
                onPointerUp={endUndo}
                onPointerCancel={endUndo}
                onDoubleClick={() => setParamAt(idx, param, param.default)}
                onChange={(e) => {
                  const nextVal = normalizedToParam(param, Number(e.target.value));
                  setParamAt(idx, param, nextVal);
                }}
                className="h-1.5 w-full cursor-pointer accent-[var(--accent)]"
              />

              <div className="flex items-center justify-between text-[9px] text-[var(--fg-3)]">
                <span>{formatParamValue(param, param.min)}</span>
                <span>{formatParamValue(param, param.max)}</span>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
