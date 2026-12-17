import { Circle, Headphones, Play, RotateCcw, Square } from "lucide-react";
import { useRef, useState } from "react";
import { useMeters } from "../hooks/useTelemetry";
import type { TrackId } from "../lib/ipc";

interface TransportProps {
  bpm: number;
  selectedTrackId: TrackId;
  inputMonitoring: boolean;
  onPlay: () => void;
  onStop: () => void;
  onRecord: () => void;
  onRecordTrack: (id: TrackId) => void;
  onToggleMonitor: () => void;
  onSeekZero: () => void;
  onSetBpm: (bpm: number) => void;
}

function formatBarBeat(sec: number, bpm: number): string {
  const beatsTotal = Math.max(0, (sec * bpm) / 60);
  const bar = Math.floor(beatsTotal / 4) + 1;
  const beat = Math.floor(beatsTotal % 4) + 1;
  const sixteenth = Math.floor((beatsTotal * 4) % 4) + 1;
  return `${String(bar).padStart(3, "0")}:${beat}:${sixteenth}`;
}

function formatTime(sec: number): string {
  const s = Math.max(0, sec);
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${String(m).padStart(2, "0")}:${rem.toFixed(2).padStart(5, "0")}`;
}

export function Transport({
  bpm,
  selectedTrackId,
  inputMonitoring,
  onPlay,
  onStop,
  onRecord,
  onRecordTrack,
  onToggleMonitor,
  onSeekZero,
  onSetBpm,
}: TransportProps) {
  const meters = useMeters();
  const tapTimesRef = useRef<number[]>([]);
  const [bpmDraft, setBpmDraft] = useState<string | null>(null);

  const handleTap = () => {
    const now = performance.now();
    const taps = tapTimesRef.current.filter((t) => now - t < 2500);
    taps.push(now);
    tapTimesRef.current = taps.slice(-6);
    if (taps.length >= 2) {
      const diffs = taps.slice(1).map((t, i) => t - taps[i]);
      const avgMs = diffs.reduce((a, b) => a + b, 0) / diffs.length;
      const nextBpm = Math.max(40, Math.min(240, Math.round((60000 / avgMs) * 10) / 10));
      onSetBpm(nextBpm);
    }
  };

  const tracks = meters.tracks.slice(0, meters.track_count);
  const peakL = Math.max(0, ...tracks.map((track) => track.peak_l));
  const peakR = Math.max(0, ...tracks.map((track) => track.peak_r));
  const trackPeak = Math.max(peakL, peakR);
  const peakDb = trackPeak > 1e-4 ? (20 * Math.log10(trackPeak)).toFixed(1) : "-inf";
  const compGr = meters.comp_gr_db.toFixed(1);

  return (
    <section
      className="glass-panel flex h-12 shrink-0 items-center justify-between gap-3 border-x-0 border-t-0 px-3"
      aria-label="Transport"
    >
      <div className="flex items-center gap-1.5">
        <button className="daw-btn" onClick={onSeekZero} title="Înapoi la 00:00">
          <RotateCcw size={13} />
        </button>
        <button
          className="daw-btn"
          data-active={meters.is_playing}
          onClick={onPlay}
          title="Play (Space)"
        >
          <Play size={13} />
          Play
        </button>
        <button className="daw-btn" onClick={onStop} title="Stop (Esc)">
          <Square size={13} />
        </button>
        <button
          className="daw-btn"
          data-danger="true"
          data-active={meters.is_recording}
          onClick={onRecord}
          title="Înregistrare globală (R)"
        >
          <Circle size={12} fill={meters.is_recording ? "currentColor" : "none"} />
          Rec
        </button>
        <button
          className="daw-btn"
          data-danger="true"
          onClick={() => onRecordTrack(selectedTrackId)}
          title={`Înregistrare pe pista #${selectedTrackId}`}
        >
          ●T{selectedTrackId}
        </button>
        <button
          className="daw-btn"
          data-active={inputMonitoring}
          onClick={onToggleMonitor}
          title="Input Monitoring"
        >
          <Headphones size={13} />
        </button>
      </div>

      <div className="flex items-center gap-3">
        <div className="glass-deep flex items-center gap-1.5 rounded px-2 py-1 text-xs">
          <span className="text-[var(--fg-2)]">BPM</span>
          <input
            type="number"
            min={40}
            max={240}
            step={0.5}
            value={bpmDraft ?? bpm}
            onChange={(e) => setBpmDraft(e.target.value)}
            onBlur={() => {
              if (bpmDraft === null) return;
              const value = Number(bpmDraft);
              setBpmDraft(null);
              if (value >= 40 && value <= 240 && value !== bpm) onSetBpm(value);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              if (e.key === "Escape") {
                e.stopPropagation();
                setBpmDraft(null);
              }
            }}
            className="font-mono-num w-14 bg-transparent text-right text-[var(--fg)] outline-none"
            aria-label="Tempo BPM"
          />
          <button className="daw-btn px-1.5 py-0.5 text-[11px]" onClick={handleTap}>
            Tap
          </button>
        </div>

        <div className="glass-deep font-mono-num flex items-center gap-3 rounded px-2.5 py-1 text-xs">
          <span>{formatBarBeat(meters.playhead_sec, bpm)}</span>
          <span className="text-[var(--fg-2)]">{formatTime(meters.playhead_sec)}</span>
        </div>

        <div
          className="glass-deep font-mono-num flex items-center gap-3 rounded px-2.5 py-1 text-[11px]"
          title="Vârf maxim pe piste (dBFS) și reducerea compresorului (GR)"
        >
          <span>
            PK{" "}
            <strong
              className={
                trackPeak > 0.92
                  ? "text-[var(--negative)]"
                  : trackPeak > 0.72
                    ? "text-[var(--warn)]"
                    : "text-[var(--positive)]"
              }
            >
              {peakDb} dBFS
            </strong>
          </span>
          <span>
            GR <strong className="text-[var(--fg)]">{compGr} dB</strong>
          </span>
        </div>
      </div>

      <div className="flex w-40 flex-col gap-1" title="Maxim stereo pe piste">
        {[
          { label: "L", level: peakL },
          { label: "R", level: peakR },
        ].map(({ label, level }) => (
          <div key={label} className="flex items-center gap-1.5">
            <span className="font-mono-num w-2.5 text-[9px] text-[var(--fg-muted)]">
              {label}
            </span>
            <div className="h-2 flex-1 overflow-hidden rounded-sm border border-[var(--edge)] bg-[var(--glass-deep)]">
              <div
                className="h-full transition-[width] duration-75"
                style={{
                  width: `${Math.min(100, Math.round(level * 100))}%`,
                  background:
                    level > 0.92
                      ? "var(--negative)"
                      : level > 0.72
                        ? "var(--warn)"
                        : "var(--positive)",
                }}
              />
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}
