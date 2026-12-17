import type { PluginDescriptor, PluginMeter } from "../lib/ipc";

const NOTE_NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const SCALE_NAMES = ["Chromatic", "Major", "Minor", "Custom"];
const MAJOR_INTERVALS = new Set([0, 2, 4, 5, 7, 9, 11]);
const MINOR_INTERVALS = new Set([0, 2, 3, 5, 7, 8, 10]);

function freqToNoteLabel(hz: number): string {
  if (!Number.isFinite(hz) || hz < 20) return "—";
  const midi = Math.round(69 + 12 * Math.log2(hz / 440));
  const note = NOTE_NAMES[((midi % 12) + 12) % 12];
  const octave = Math.floor(midi / 12) - 1;
  return `${note}${octave}`;
}

interface PitchCorrectHeaderProps {
  descriptor: PluginDescriptor;
  params: number[];
  meter: PluginMeter | null;
  onSetParamByKey: (key: string, value: number) => void;
}

export function PitchCorrectHeader({
  descriptor,
  params,
  meter,
  onSetParamByKey,
}: PitchCorrectHeaderProps) {
  const getByKey = (key: string, fallback: number): number => {
    const idx = descriptor.params.findIndex((p) => p.key === key);
    if (idx < 0) return fallback;
    const v = params[idx];
    return typeof v === "number" && Number.isFinite(v) ? v : descriptor.params[idx].default;
  };

  const rootNote = Math.round(getByKey("root_note", 0)) % 12;
  const scaleIdx = Math.round(getByKey("scale", 0));

  const freqHz = meter?.value_a ?? 0;
  const confidence = Math.max(0, Math.min(1, meter?.value_b ?? 0));
  const cents = Math.max(-50, Math.min(50, meter?.value_c ?? 0));
  const ratio = meter?.value_d ?? 1;
  const noteLabel = freqHz >= 20 && confidence > 0.2 ? freqToNoteLabel(freqHz) : "—";
  const centsPct = ((cents + 50) / 100) * 100;

  const isNoteInScale = (noteIdx: number): boolean => {
    if (scaleIdx === 0) return true;
    const rel = (noteIdx - rootNote + 12) % 12;
    if (scaleIdx === 1) return MAJOR_INTERVALS.has(rel);
    if (scaleIdx === 2) return MINOR_INTERVALS.has(rel);
    return true;
  };

  return (
    <div className="flex flex-col gap-2 rounded-lg border border-[var(--line-soft)] bg-[var(--bg-0)]/80 p-2.5">
      {/* Live Pitch Readout & Cents Gauge */}
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-baseline gap-2">
          <span className="font-mono text-xl font-bold tracking-tight text-[var(--accent)]">
            {noteLabel}
          </span>
          <span className="font-mono text-[11px] tabular-nums text-[var(--fg-2)]">
            {freqHz >= 20 ? `${freqHz.toFixed(1)} Hz` : "0.0 Hz"}
          </span>
          <span className="font-mono text-[10px] tabular-nums text-[var(--fg-3)]">
            ({cents >= 0 ? "+" : ""}
            {cents.toFixed(0)} ct · {ratio.toFixed(3)}x)
          </span>
        </div>

        <div className="flex items-center gap-1.5 text-[10px]">
          <span className="text-[var(--fg-3)]">CONF</span>
          <div className="h-1.5 w-16 overflow-hidden rounded-full bg-white/10">
            <div
              className="h-full rounded-full bg-sky-400 transition-[width] duration-75"
              style={{ width: `${Math.round(confidence * 100)}%` }}
            />
          </div>
          <span className="w-7 text-right font-mono tabular-nums text-[var(--fg-2)]">
            {Math.round(confidence * 100)}%
          </span>
        </div>
      </div>

      {/* Cents Deviation Bar (-50..+50) */}
      <div className="relative h-2 w-full overflow-hidden rounded-full bg-white/10">
        <div className="absolute left-1/2 top-0 h-full w-px bg-white/30" />
        <div
          className="absolute top-0 h-full w-2 -translate-x-1/2 rounded-full bg-[var(--accent)] transition-[left] duration-75"
          style={{ left: `${centsPct}%` }}
        />
      </div>

      {/* Interactive 12-Note Root & Scale Selector */}
      <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
        <div className="flex items-center gap-0.5" role="group" aria-label="Root note selector">
          {NOTE_NAMES.map((name, idx) => {
            const active = rootNote === idx;
            const inScale = isNoteInScale(idx);
            const isSharp = name.includes("#");
            return (
              <button
                key={name}
                type="button"
                onClick={() => onSetParamByKey("root_note", idx)}
                className={`h-6 min-w-[24px] rounded px-1 font-mono text-[10px] font-medium transition-colors ${
                  active
                    ? "bg-[var(--accent)] text-[var(--bg-0)]"
                    : inScale
                      ? isSharp
                        ? "bg-white/15 text-[var(--fg-1)] hover:bg-white/25"
                        : "bg-white/25 text-[var(--fg-1)] hover:bg-white/35"
                      : "bg-white/5 text-[var(--fg-3)] opacity-50 hover:opacity-80"
                }`}
              >
                {name}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-1">
          {SCALE_NAMES.map((sname, idx) => (
            <button
              key={sname}
              type="button"
              onClick={() => onSetParamByKey("scale", idx)}
              className={`h-6 rounded px-2 text-[10px] font-medium transition-colors ${
                scaleIdx === idx
                  ? "bg-[var(--accent)] text-[var(--bg-0)]"
                  : "border border-[var(--line-soft)] bg-[var(--bg-1)] text-[var(--fg-2)] hover:text-[var(--fg-1)]"
              }`}
            >
              {sname}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
