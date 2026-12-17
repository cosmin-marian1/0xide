import { useRef } from "react";
import { useMeters } from "../hooks/useTelemetry";
import {
  linearToDb,
  sendCommand,
  type AuxBus,
  type TrackId,
  type TrackSnapshot,
} from "../lib/ipc";

interface MixerProps {
  tracks: TrackSnapshot[];
  selectedTrackId: TrackId;
  onSelectTrack: (id: TrackId) => void;
  onGainDb: (id: TrackId, db: number) => void;
  onMute: (id: TrackId, mute: boolean) => void;
  onSolo: (id: TrackId, solo: boolean) => void;
  onSend: (id: TrackId, bus: AuxBus, amount: number) => void;
}

export function Mixer({
  tracks,
  selectedTrackId,
  onSelectTrack,
  onGainDb,
  onMute,
  onSolo,
  onSend,
}: MixerProps) {
  const meters = useMeters();
  const groupOpenRef = useRef(false);
  const beginDrag = () => {
    if (groupOpenRef.current) return;
    groupOpenRef.current = true;
    void sendCommand("BeginUndoGroup").catch(() => {});
  };
  const endDrag = () => {
    if (!groupOpenRef.current) return;
    groupOpenRef.current = false;
    void sendCommand("EndUndoGroup").catch(() => {});
  };
  return (
    <div className="flex h-full gap-2 overflow-x-auto p-2.5 text-xs">
      {tracks.map((track) => {
        const tm = meters.tracks.find((m) => m.id === track.id);
        const peak = Math.min(1, Math.max(tm?.peak_l ?? 0, tm?.peak_r ?? 0));
        const selected = track.id === selectedTrackId;
        const gainDb = linearToDb(track.gain);

        return (
          <div
            key={track.id}
            onClick={() => onSelectTrack(track.id)}
            className={`glass-deep flex w-32 shrink-0 flex-col justify-between gap-1.5 rounded p-2 transition-colors ${
              selected
                ? "border-[var(--acc)] bg-[var(--track-selected)] shadow-[inset_0_1px_0_0_var(--lens-rim)]"
                : "hover:bg-[var(--glass-hover)]"
            }`}
          >
            <div className="flex items-center justify-between gap-1">
              <span className="truncate font-medium text-[var(--fg)]">{track.name}</span>
              <span className="font-mono-num text-[10px] text-[var(--fg-2)]">#{track.id}</span>
            </div>

            <div className="flex items-center gap-1">
              <button
                className="daw-btn flex-1 py-0.5 text-[11px]"
                data-danger="true"
                data-active={track.mute}
                onClick={(e) => {
                  e.stopPropagation();
                  onMute(track.id, !track.mute);
                }}
              >
                M
              </button>
              <button
                className="daw-btn flex-1 py-0.5 text-[11px]"
                data-active={track.solo}
                onClick={(e) => {
                  e.stopPropagation();
                  onSolo(track.id, !track.solo);
                }}
              >
                S
              </button>
            </div>

            <div className="flex flex-col gap-1">
              <div className="flex justify-between text-[10px] text-[var(--fg-2)]">
                <span>Gain</span>
                <span className="font-mono-num">
                  {gainDb <= -60 ? "-inf" : `${gainDb.toFixed(1)} dB`}
                </span>
              </div>
              <input
                type="range"
                min={-60}
                max={12}
                step={0.5}
                value={gainDb}
                onPointerDown={beginDrag}
                onPointerUp={endDrag}
                onPointerCancel={endDrag}
                onBlur={endDrag}
                onKeyDown={(e) => {
                  if (e.key.startsWith("Arrow")) beginDrag();
                }}
                onKeyUp={endDrag}
                onDoubleClick={() => onGainDb(track.id, 0)}
                onChange={(e) => onGainDb(track.id, Number(e.target.value))}
                aria-label={`${track.name} gain`}
              />
            </div>

            <div className="grid grid-cols-2 gap-1 text-[10px]">
              <label className="flex flex-col gap-0.5 text-[var(--fg-2)]">
                Rev
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={track.reverb_send}
                  onPointerDown={beginDrag}
                  onPointerUp={endDrag}
                  onPointerCancel={endDrag}
                  onBlur={endDrag}
                  onKeyDown={(e) => {
                    if (e.key.startsWith("Arrow")) beginDrag();
                  }}
                  onKeyUp={endDrag}
                  onDoubleClick={() => onSend(track.id, "Reverb", 0)}
                  onChange={(e) => onSend(track.id, "Reverb", Number(e.target.value))}
                />
              </label>
              <label className="flex flex-col gap-0.5 text-[var(--fg-2)]">
                Dly
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={track.delay_send}
                  onPointerDown={beginDrag}
                  onPointerUp={endDrag}
                  onPointerCancel={endDrag}
                  onBlur={endDrag}
                  onKeyDown={(e) => {
                    if (e.key.startsWith("Arrow")) beginDrag();
                  }}
                  onKeyUp={endDrag}
                  onDoubleClick={() => onSend(track.id, "Delay", 0)}
                  onChange={(e) => onSend(track.id, "Delay", Number(e.target.value))}
                />
              </label>
            </div>

            <div className="h-1.5 w-full overflow-hidden rounded-sm bg-[var(--bg)]">
              <div
                className="h-full transition-[width] duration-75"
                style={{
                  width: `${Math.round(peak * 100)}%`,
                  background:
                    peak > 0.92
                      ? "var(--negative)"
                      : peak > 0.72
                        ? "var(--warn)"
                        : "var(--positive)",
                }}
              />
            </div>
          </div>
        );
      })}
    </div>
  );
}
