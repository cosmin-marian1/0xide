import type { TrackSnapshot, VocalChainParams } from "../lib/ipc";
import { BASE_PARAMS, formatHz } from "../lib/plugins";
import { EqSpectrum } from "./EqSpectrum";

interface PluginEditorProps {
  track: TrackSnapshot;
  deviceId: number;
  params: VocalChainParams;
  onChangeParams: (next: VocalChainParams) => void;
  selectedBand: number;
  onSelectBand: (index: number) => void;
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
    <label className="glass-deep flex flex-col gap-1 rounded p-2 text-[11px]">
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
    <label className="glass-deep flex flex-col gap-1 rounded p-2 text-[11px]">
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

export function PluginEditor({
  track,
  deviceId,
  params: p,
  onChangeParams,
  selectedBand,
  onSelectBand,
}: PluginEditorProps) {
  const setParam = <K extends keyof VocalChainParams>(
    key: K,
    value: VocalChainParams[K],
  ) => {
    onChangeParams({ ...p, [key]: value });
  };

  const updateBand = (
    index: number,
    patch: Partial<VocalChainParams["eq_bands"][number]>,
  ) => {
    onChangeParams({
      ...p,
      eq_bands: p.eq_bands.map((band, i) => (i === index ? { ...band, ...patch } : band)),
    });
  };

  switch (deviceId) {
    case 0:
      return (
        <div className="grid grid-cols-1 gap-1.5">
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
        <div className="grid grid-cols-1 gap-1.5">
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
        <div className="flex flex-col gap-2">
          <div
            className="w-full overflow-hidden rounded border border-[var(--edge)]"
            style={{ aspectRatio: "576 / 148" }}
          >
            <EqSpectrum
              params={p}
              eqEnabled={enabled}
              onChangeParams={onChangeParams}
            />
          </div>
          <div className="grid grid-cols-6 gap-1">
            {p.eq_bands.map((b, i) => (
              <button
                key={i}
                className={`flex items-center justify-between rounded border px-1.5 py-1 text-[10px] ${
                  selectedBand === i
                    ? "border-[var(--acc)] bg-[var(--acc-soft)]"
                    : "border-[var(--edge)]"
                }`}
                onClick={() => onSelectBand(i)}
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
          <div className="grid grid-cols-3 gap-1.5">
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
        <div className="grid grid-cols-2 gap-1.5">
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
        <div className="grid grid-cols-3 gap-1.5">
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
        <div className="grid grid-cols-2 gap-1.5">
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
        <div className="grid grid-cols-1 gap-1.5">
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
}
