import {
  Circle,
  Play,
  Plus,
  Scissors,
  SplitSquareHorizontal,
  SquareDashedMousePointer,
  Trash2,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import {
  memo,
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import type { ClipId, TrackId, TrackSnapshot, WaveformPeaks } from "../lib/ipc";

type SnapMode = "off" | "1/16" | "1/8" | "beat" | "bar";

export interface PlaylistSelection {
  trackId: TrackId;
  startSec: number;
  endSec: number;
}

interface PlaylistProps {
  tracks: TrackSnapshot[];
  bpm: number;
  playheadSec: number;
  isPlaying: boolean;
  selectedTrackId: TrackId;
  selection: PlaylistSelection | null;
  clipPeaksByKey: Record<string, number[]>;
  liveWaveform: WaveformPeaks | null | undefined;
  onSelectTrack: (id: TrackId) => void;
  onSelectionChange: (selection: PlaylistSelection | null) => void;
  onPlaySelection: (startSec: number) => void;
  onDeleteRange: (trackId: TrackId, startSec: number, endSec: number) => void;
  onAddTrack: () => void;
  onRemoveTrack: (id: TrackId) => void;
  checkedTrackIds: ReadonlySet<TrackId>;
  onToggleTrackChecked: (id: TrackId) => void;
  onRemoveCheckedTracks: () => void;
  onToggleTrackEnabled: (id: TrackId, enabled: boolean) => void;
  armedTrackId: TrackId | null;
  onArmTrack: (id: TrackId | null) => void;
  onSeek: (sec: number) => void;
  onLoadClip: (trackId: TrackId, path: string) => void;
  onMoveClip: (clipId: ClipId, targetTrackId: TrackId, startSec: number) => void;
  onSplitClip: (trackId: TrackId, clipId: ClipId, atSec: number) => void;
  onTrimClip: (trackId: TrackId, startSec: number, endSec: number) => void;
  onClearClip: (trackId: TrackId) => void;
}

function snapSeconds(sec: number, bpm: number, mode: SnapMode): number {
  if (mode === "off") return Math.max(0, sec);
  const beatSec = 60 / Math.max(40, bpm);
  const step =
    mode === "bar"
      ? beatSec * 4
      : mode === "beat"
        ? beatSec
        : mode === "1/8"
          ? beatSec / 2
          : beatSec / 4;
  return Math.max(0, Math.round(sec / step) * step);
}

const WaveformSvg = memo(function WaveformSvg({
  peaks,
  clipOffset,
  fullWidth,
  width,
  color,
}: {
  peaks: readonly number[];
  clipOffset: number;
  fullWidth: number;
  width: number;
  color: string;
}) {
  if (peaks.length === 0 || width <= 0) return null;
  const clampedW = Math.min(4096, Math.max(1, width));
  const count = Math.max(2, Math.min(1024, Math.ceil(clampedW / 2)));
  const first = Math.floor(clipOffset / fullWidth * peaks.length);
  const end = Math.min(peaks.length, Math.ceil((clipOffset + clampedW) / fullWidth * peaks.length));
  const stride = Math.max(1, Math.ceil((end - first) / count));
  const amplitudes: number[] = [];
  for (let start = first; start < end; start += stride) {
    let peak = 0;
    for (let i = start; i < Math.min(start + stride, end); i++) {
      peak = Math.max(peak, Math.abs(peaks[i]));
    }
    amplitudes.push(Math.min(1, peak));
  }
  if (amplitudes.length === 0) return null;
  if (amplitudes.length === 1) amplitudes.push(amplitudes[0]);

  const last = amplitudes.length - 1;
  const upper = amplitudes.map((peak, i) => `${i},${20 - 18 * peak}`);
  const lower = amplitudes.map((peak, i) => `${i},${20 + 18 * peak}`).reverse();
  return (
    <svg
      viewBox={`0 0 ${last} 40`}
      preserveAspectRatio="none"
      className="pointer-events-none absolute left-0 bottom-0 h-[78%]"
      style={{ width: clampedW }}
      aria-hidden="true"
    >
      <line x1="0" x2={last} y1="20" y2="20" stroke={color} opacity="0.35" vectorEffect="non-scaling-stroke" />
      <polygon points={upper.concat(lower).join(" ")} fill={color} opacity="0.72" />
    </svg>
  );
});

export function Playlist({
  tracks,
  bpm,
  playheadSec,
  isPlaying,
  selectedTrackId,
  selection,
  clipPeaksByKey,
  liveWaveform,
  onSelectTrack,
  onSelectionChange,
  onPlaySelection,
  onDeleteRange,
  onAddTrack,
  onRemoveTrack,
  checkedTrackIds,
  onToggleTrackChecked,
  onRemoveCheckedTracks,
  onToggleTrackEnabled,
  armedTrackId,
  onArmTrack,
  onSeek,
  onLoadClip,
  onMoveClip,
  onSplitClip,
  onTrimClip,
  onClearClip,
}: PlaylistProps) {
  const [pxPerSec, setPxPerSec] = useState(56);
  const [snap, setSnap] = useState<SnapMode>("beat");
  const [tool, setTool] = useState<"move" | "select">("move");
  const [dragClip, setDragClip] = useState<{ clipId: ClipId; offsetSec: number } | null>(null);
  const [scrollLeft, setScrollLeft] = useState(0);
  const [viewportWidth, setViewportWidth] = useState(1200);
  const [trackHeaderWidth, setTrackHeaderWidth] = useState(176);
  const viewportRef = useRef<HTMLDivElement>(null);
  const trackHeaderRef = useRef<HTMLDivElement>(null);
  const dragSelectionRef = useRef<{
    pointerId: number;
    trackId: TrackId;
    anchorSec: number;
  } | null>(null);
  const lastLoopSeekRef = useRef(0);

  const minDuration = Math.max(32, playheadSec + 2);
  const totalSecs = Math.max(minDuration, ...tracks.flatMap((track) =>
    track.clips.map((clip) => clip.start_sec + clip.dur_sec + 2),
  ));
  const viewWidth = Math.max(1, viewportWidth - trackHeaderWidth);
  const timelineWidth = Math.max(totalSecs * pxPerSec, viewWidth);
  const timelineHeight = 24 + tracks.length * 64;
  const beatSec = 60 / Math.max(40, bpm);
  const barPx = beatSec * 4 * pxPerSec;
  const barCount = Math.ceil(timelineWidth / barPx);

  // Viewport-bounded window (prevents >32767px Cairo surfaces on Wayland/WebKitGTK)
  const visibleLeft = Math.max(0, scrollLeft - 120);
  const visibleRight = Math.min(timelineWidth, scrollLeft + viewWidth + 120);
  const visibleWidth = Math.max(1, visibleRight - visibleLeft);
  const liveWidth = liveWaveform
    ? Math.max(24, liveWaveform.frame_count / Math.max(1, liveWaveform.sample_rate) * pxPerSec)
    : 0;
  const firstBar = Math.max(0, Math.floor(visibleLeft / barPx));
  const lastBar = Math.min(barCount - 1, Math.ceil(visibleRight / barPx));
  const snapDivisions = snap === "1/16" ? 16 : snap === "1/8" ? 8 : snap === "beat" ? 4 : 1;
  const gridDivisions = barPx / snapDivisions >= 14 ? snapDivisions : barPx / 4 >= 14 ? 4 : 1;
  const gridStep = barPx / gridDivisions;
  const firstGridLine = Math.max(0, Math.ceil(visibleLeft / gridStep));
  const lastGridLine = Math.floor(visibleRight / gridStep);

  useEffect(() => {
    const viewport = viewportRef.current;
    if (!viewport) return;
    const syncMetrics = () => {
      setViewportWidth(viewport.clientWidth || 1200);
      setTrackHeaderWidth(trackHeaderRef.current?.offsetWidth || 176);
      setScrollLeft(viewport.scrollLeft);
    };
    syncMetrics();
    const ro = new ResizeObserver(syncMetrics);
    ro.observe(viewport);
    if (trackHeaderRef.current) ro.observe(trackHeaderRef.current);
    const onScroll = () => setScrollLeft(viewport.scrollLeft);
    viewport.addEventListener("scroll", onScroll, { passive: true });
    const zoomWithWheel = (event: WheelEvent) => {
      if (!(event.ctrlKey || event.metaKey)) return;
      event.preventDefault();
      setPxPerSec((zoom) => Math.max(24, Math.min(180, zoom + (event.deltaY < 0 ? 10 : -10))));
    };
    viewport.addEventListener("wheel", zoomWithWheel, { passive: false });
    return () => {
      ro.disconnect();
      viewport.removeEventListener("scroll", onScroll);
      viewport.removeEventListener("wheel", zoomWithWheel);
    };
  }, []);

  // Play selected range in loop while playing.
  useEffect(() => {
    if (!isPlaying || !selection) return;
    if (selection.endSec - selection.startSec < 0.03) return;
    if (playheadSec >= selection.endSec - 0.005) {
      const now = performance.now();
      if (now - lastLoopSeekRef.current < 120) return;
      lastLoopSeekRef.current = now;
      onSeek(selection.startSec);
    }
  }, [isPlaying, playheadSec, selection, onSeek]);

  const secondsAt = (lane: HTMLElement, clientX: number) =>
    Math.max(0, (clientX - lane.getBoundingClientRect().left) / pxPerSec);
  const snapSelectionSeconds = (sec: number) =>
    snap === "off" ? Math.max(0, sec) : snapSeconds(sec, bpm, snap);

  const handleLanePointerDown = (
    track: TrackSnapshot,
    event: ReactPointerEvent<HTMLDivElement>,
  ) => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement;
    if (target.closest("button")) return;
    const clipEl = target.closest("[data-clip='true']");
    if (clipEl && tool !== "select" && !event.shiftKey) return;
    const lane = event.currentTarget;
    const sec = snapSelectionSeconds(secondsAt(lane, event.clientX));
    lane.setPointerCapture(event.pointerId);
    dragSelectionRef.current = {
      pointerId: event.pointerId,
      trackId: track.id,
      anchorSec: sec,
    };
    onSelectTrack(track.id);
    onSelectionChange({ trackId: track.id, startSec: sec, endSec: sec });
    event.stopPropagation();
  };

  const handleLanePointerMove = (
    track: TrackSnapshot,
    event: ReactPointerEvent<HTMLDivElement>,
  ) => {
    const drag = dragSelectionRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const sec = snapSelectionSeconds(secondsAt(event.currentTarget, event.clientX));
    const startSec = Math.min(drag.anchorSec, sec);
    const endSec = Math.max(drag.anchorSec, sec);
    onSelectionChange({ trackId: track.id, startSec, endSec });
  };

  const handleLanePointerUp = (
    track: TrackSnapshot,
    event: ReactPointerEvent<HTMLDivElement>,
  ) => {
    const drag = dragSelectionRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const lane = event.currentTarget;
    if (lane.hasPointerCapture(event.pointerId)) {
      lane.releasePointerCapture(event.pointerId);
    }
    dragSelectionRef.current = null;
    const sec = snapSelectionSeconds(secondsAt(lane, event.clientX));
    if (Math.abs(sec - drag.anchorSec) < 0.03) {
      onSelectionChange(null);
      onSeek(sec);
      return;
    }
    const startSec = Math.min(drag.anchorSec, sec);
    const endSec = Math.max(drag.anchorSec, sec);
    onSelectionChange({ trackId: track.id, startSec, endSec });
  };

  const handleLanePointerCancel = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragSelectionRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    dragSelectionRef.current = null;
  };

  const selectionDuration =
    selection ? Math.max(0, selection.endSec - selection.startSec) : 0;
  const selectedTrack =
    tracks.find((track) => track.id === selectedTrackId) ?? tracks[0];
  const selForSelected =
    selection && selectedTrack && selection.trackId === selectedTrack.id
      ? selection
      : null;
  const hasSelectedSel =
    !!selForSelected && selForSelected.endSec - selForSelected.startSec > 0.02;
  const clipAtTime = (track: TrackSnapshot | undefined, sec: number) =>
    track?.clips.find(
      (clip) => sec > clip.start_sec + 0.02 && sec < clip.start_sec + clip.dur_sec - 0.02,
    );
  const playheadClipSelected = clipAtTime(selectedTrack, playheadSec);
  const selectionClipSelected = selForSelected
    ? clipAtTime(selectedTrack, selForSelected.startSec)
    : undefined;
  const splitPointSelected = playheadClipSelected
    ? playheadSec
    : selectionClipSelected && selForSelected
      ? selForSelected.startSec
      : null;

  return (
    <section className="glass-panel flex min-h-0 flex-1 flex-col overflow-hidden rounded-md">
      <div className="flex h-8 shrink-0 items-center justify-between border-b border-[var(--edge)] px-2.5 text-xs">
        <div className="flex items-center gap-2">
          <span className="font-semibold text-[var(--fg)]">Playlist</span>
          <button className="daw-btn py-0.5" onClick={onAddTrack} title="Add track">
            <Plus size={12} />
            Track
          </button>
          {tracks.some((t) => checkedTrackIds.has(t.id)) && (
            <button
              className="daw-btn px-2 py-0.5 text-[11px] text-[var(--negative)]"
              data-danger="true"
              onClick={onRemoveCheckedTracks}
              title="Delete checked tracks"
              aria-label="Delete checked tracks"
            >
              <Trash2 size={11} />
              Delete checked ({tracks.filter((t) => checkedTrackIds.has(t.id)).length})
            </button>
          )}
          {selectedTrack && (
            <div className="flex items-center gap-0.5">
              <button
                className="daw-btn px-2 py-0.5 text-[11px]"
                disabled={!hasSelectedSel || !selectedTrack}
                onClick={() => {
                  if (selForSelected && selectedTrack) {
                    onDeleteRange(selectedTrack.id, selForSelected.startSec, selForSelected.endSec);
                    onSelectionChange(null);
                  }
                }}
                title="Cut: remove the selected range from the selected track clip"
                aria-label="Cut selection"
              >
                <Scissors size={11} />
                Cut
              </button>
              <button
                className="daw-btn px-2 py-0.5 text-[11px]"
                disabled={splitPointSelected === null}
                onClick={() => {
                  if (splitPointSelected === null || !selectedTrack) return;
                  const clip = clipAtTime(selectedTrack, splitPointSelected);
                  if (clip) onSplitClip(selectedTrack.id, clip.id, splitPointSelected);
                }}
                title="Split: split clip at playhead (or selection start)"
                aria-label="Split clip"
              >
                <SplitSquareHorizontal size={11} />
                Split
              </button>
              <button
                className="daw-btn px-2 py-0.5 text-[11px]"
                disabled={!selectedTrack || (selectedTrack.clips.length === 0 && !hasSelectedSel)}
                onClick={() => {
                  if (!selectedTrack) return;
                  if (hasSelectedSel && selForSelected) {
                    onDeleteRange(selectedTrack.id, selForSelected.startSec, selForSelected.endSec);
                    onSelectionChange(null);
                  } else {
                    onClearClip(selectedTrack.id);
                  }
                }}
                title="Delete: removes the selection or the selected track clip"
                aria-label="Delete selection or clip"
              >
                <Trash2 size={11} />
                Delete
              </button>
            </div>
          )}
        </div>

        <div className="flex items-center gap-2">
          {selection && selectionDuration > 0.02 && (
            <div className="glass-deep flex items-center gap-1 rounded-full py-0.5 pl-2 pr-1 text-[10px] text-[var(--acc)]">
              <span className="font-mono-num">
                {selection.startSec.toFixed(2)}s – {selection.endSec.toFixed(2)}s (
                {selectionDuration.toFixed(2)}s)
              </span>
              <button
                className="daw-btn p-0.5"
                onClick={() => onPlaySelection(selection.startSec)}
                title="Play selection (Space)"
                aria-label="Play selection"
              >
                <Play size={10} />
              </button>
              <button
                className="daw-btn p-0.5"
                onClick={() => onSelectionChange(null)}
                title="Clear selection (Esc)"
                aria-label="Clear selection"
              >
                <X size={10} />
              </button>
            </div>
          )}
          <button
            className="daw-btn items-center px-2 py-0.5 text-[11px]"
            data-active={tool === "select"}
            onClick={() => setTool((t) => (t === "select" ? "move" : "select"))}
            title="Range select mode: drag on a track (or Shift+drag anytime)"
            aria-label="Range select mode"
          >
            <SquareDashedMousePointer size={12} />
            Select
          </button>
          <label className="flex items-center gap-1 text-[11px] text-[var(--fg-2)]">
            Snap
            <select
              value={snap}
              onChange={(e) => setSnap(e.target.value as SnapMode)}
              className="daw-input py-0.5 text-[11px]"
              aria-label="Snap grid"
            >
              <option value="off">Off</option>
              <option value="1/16">1/16</option>
              <option value="1/8">1/8</option>
              <option value="beat">Beat</option>
              <option value="bar">Bar</option>
            </select>
          </label>
          <button
            className="daw-btn px-1.5 py-0.5"
            onClick={() => setPxPerSec((z) => Math.max(24, z - 12))}
            title="Zoom out"
          >
            <ZoomOut size={12} />
          </button>
          <button
            className="daw-btn px-1.5 py-0.5"
            onClick={() => setPxPerSec((z) => Math.min(180, z + 12))}
            title="Zoom in"
          >
            <ZoomIn size={12} />
          </button>
        </div>
      </div>

      <div
        ref={viewportRef}
        className="flex min-h-0 flex-1 overflow-auto bg-[var(--bg)]"
      >
        {/* Track headers */}
        <div
          ref={trackHeaderRef}
          className="sticky left-0 z-30 flex w-44 shrink-0 flex-col border-r border-[var(--edge)] bg-[var(--bg)]"
          style={{ minHeight: timelineHeight }}
        >
          <div className="sticky top-0 z-10 h-6 shrink-0 border-b border-[var(--edge)] bg-[var(--glass-deep)] px-2 text-[10px] leading-6 text-[var(--fg-2)]">
            Tracks ({tracks.length})
          </div>
          {tracks.map((track) => {
            const selected = track.id === selectedTrackId;
            return (
              <div
                key={track.id}
                onClick={() => onSelectTrack(track.id)}
                className={`flex h-16 shrink-0 cursor-pointer flex-col justify-between border-b border-[var(--edge)] px-2 py-1.5 text-xs transition-colors ${
                  selected
                    ? "border-l-2 border-l-[var(--acc)] bg-[var(--track-selected)]"
                    : "hover:bg-[var(--glass-hover)]"
                }`}
              >
                <div className="flex items-center justify-between gap-1">
                  <span className="flex min-w-0 items-center gap-1">
                    {track.id >= 2 && (
                      <input
                        type="checkbox"
                        className="h-3 w-3 shrink-0 accent-[var(--acc)]"
                        checked={checkedTrackIds.has(track.id)}
                        onClick={(e) => e.stopPropagation()}
                        onChange={() => onToggleTrackChecked(track.id)}
                        title={`Select ${track.name} for deletion`}
                        aria-label={`Select ${track.name}`}
                      />
                    )}
                    <span className="truncate font-medium text-[var(--fg)]">
                      {track.name}
                    </span>
                  </span>
                  <span className="font-mono-num text-[10px] text-[var(--fg-2)]">
                    #{track.id}
                  </span>
                </div>
                <div className="flex items-center justify-between gap-1">
                  <button
                    className="daw-btn px-1.5 py-0 text-[10px]"
                    data-active={track.enabled}
                    onClick={(e) => {
                      e.stopPropagation();
                      onToggleTrackEnabled(track.id, !track.enabled);
                    }}
                  >
                    {track.enabled ? "ON" : "OFF"}
                  </button>
                  <div className="flex items-center gap-1">
                    <button
                      className="daw-btn px-1 py-0 text-[10px] text-[var(--negative)]"
                      data-danger="true"
                      data-active={armedTrackId === track.id}
                      aria-pressed={armedTrackId === track.id}
                      onClick={(e) => {
                        e.stopPropagation();
                        onSelectTrack(track.id);
                        onArmTrack(armedTrackId === track.id ? null : track.id);
                      }}
                      title={
                        armedTrackId === track.id
                          ? "Mic record armed (click to disarm)"
                          : `Arm ${track.name} for mic recording`
                      }
                      aria-label={`Arm mic recording on ${track.name}`}
                    >
                      <Circle
                        size={9}
                        fill={armedTrackId === track.id ? "currentColor" : "none"}
                      />
                    </button>
                    {track.id >= 2 && tracks.length > 1 && (
                      <button
                        className="daw-btn px-1 py-0 text-[10px]"
                        onClick={(e) => {
                          e.stopPropagation();
                          onRemoveTrack(track.id);
                        }}
                        title="Delete track"
                        aria-label={`Delete track ${track.name}`}
                      >
                        <X size={10} />
                      </button>
                    )}
                  </div>
                </div>
              </div>
            );
          })}
        </div>

        {/* Timeline lanes */}
        <div className="relative shrink-0" style={{ width: timelineWidth, minHeight: timelineHeight }}>
          {/* Ruler */}
          <div
            className="sticky top-0 z-20 h-6 cursor-pointer border-b border-[var(--edge)] bg-[var(--glass-deep)]"
            onClick={(e) => {
              const rect = e.currentTarget.getBoundingClientRect();
              const rawSec = (e.clientX - rect.left) / pxPerSec;
              onSeek(snapSeconds(rawSec, bpm, snap));
            }}
          >
            {Array.from({ length: Math.max(0, lastBar - firstBar + 1) }, (_, idx) => {
              const i = firstBar + idx;
              return (
                <div
                  key={i}
                  className="font-mono-num absolute top-0 h-full border-l border-[var(--edge)] pl-1 text-[10px] leading-6 text-[var(--fg-2)]"
                  style={{ left: i * barPx }}
                >
                  {i + 1}
                </div>
              );
            })}
          </div>

          <div
            className="pointer-events-none absolute top-6 bottom-0"
            style={{ left: visibleLeft, width: visibleWidth }}
            aria-hidden="true"
          >
            {Array.from({ length: Math.max(0, lastGridLine - firstGridLine + 1) }, (_, index) => {
              const tick = firstGridLine + index;
              return (
                <span
                  key={tick}
                  className={`absolute inset-y-0 w-px bg-[var(--edge)] ${tick % gridDivisions === 0 ? "" : "opacity-45"}`}
                  style={{ left: Math.round(tick * gridStep) - visibleLeft }}
                />
              );
            })}
          </div>

          {/* Track lanes */}
          {tracks.map((track) => {
            const selForTrack =
              selection && selection.trackId === track.id ? selection : null;
            const selVisible =
              !!selForTrack && selForTrack.endSec - selForTrack.startSec > 0.005;
            return (
              <div
                key={track.id}
                onPointerDown={(e) => handleLanePointerDown(track, e)}
                onPointerMove={(e) => handleLanePointerMove(track, e)}
                onPointerUp={(e) => handleLanePointerUp(track, e)}
                onPointerCancel={handleLanePointerCancel}
                onClick={() => onSelectTrack(track.id)}
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                const audioPath = e.dataTransfer.getData("text/0xide-audio-path");
                if (audioPath) {
                  onLoadClip(track.id, audioPath);
                  return;
                }
                if (dragClip) {
                  const rect = e.currentTarget.getBoundingClientRect();
                  const startSec = snapSeconds(
                    (e.clientX - rect.left) / pxPerSec - dragClip.offsetSec,
                    bpm,
                    snap,
                  );
                  onMoveClip(dragClip.clipId, track.id, startSec);
                  setDragClip(null);
                }
              }}
              className={`relative h-16 border-b border-[var(--edge)] transition-colors ${
                track.id === selectedTrackId ? "bg-[var(--track-selected-lane)]" : ""
              }`}
            >
              {track.clips.map((clip) => {
                const peaks = clipPeaksByKey[`${track.id}:${clip.id}`] ?? [];
                const canTrim = track.clips.length === 1;
                const endSec = clip.start_sec + clip.dur_sec;
                const clipLeft = clip.start_sec * pxPerSec;
                const clipWidth = Math.max(44, clip.dur_sec * pxPerSec);
                const visClipStart = Math.max(clipLeft, visibleLeft);
                const visClipEnd = Math.min(clipLeft + clipWidth, visibleRight);
                const visClipW = Math.max(0, visClipEnd - visClipStart);
                if (visClipW <= 0) return null;
                const clipOffset = visClipStart - clipLeft;
                return (
                  <div
                    key={clip.id}
                    data-clip="true"
                    draggable={tool === "move"}
                    onDragStart={(event) => {
                      if (tool !== "move") {
                        event.preventDefault();
                        return;
                      }
                      event.dataTransfer.setData("text/0xide-clip-id", String(clip.id));
                      event.dataTransfer.effectAllowed = "move";
                      const left = event.currentTarget.getBoundingClientRect().left;
                      setDragClip({ clipId: clip.id, offsetSec: (event.clientX - left + clipOffset) / pxPerSec });
                    }}
                    onDragEnd={() => setDragClip(null)}
                    className="group absolute top-1.5 h-13 cursor-grab overflow-hidden rounded border border-[var(--edge)] border-t-2 border-t-[var(--acc)] bg-[var(--acc-soft)] text-xs active:cursor-grabbing"
                    style={{
                      left: visClipStart,
                      width: visClipW,
                    }}
                  >
                    <WaveformSvg
                      peaks={peaks}
                      clipOffset={clipOffset}
                      fullWidth={clipWidth}
                      width={visClipW}
                      color="var(--acc)"
                    />
                    <span className="pointer-events-none absolute inset-x-1.5 top-1 z-10 truncate font-medium text-[var(--fg)]">
                      {clip.name}
                    </span>
                    <div className="pointer-events-none absolute right-0.5 bottom-0.5 z-10 flex items-center gap-0.5 opacity-0 transition-opacity group-hover:pointer-events-auto group-hover:opacity-100 group-focus-within:pointer-events-auto group-focus-within:opacity-100">
                      {canTrim && (
                        <button
                          className="daw-btn px-1 py-0.5 text-[10px]"
                          title="Trim start (+0.25s)"
                          onClick={(event) => {
                            event.stopPropagation();
                            const start = Math.min(0.25, clip.dur_sec - 0.1);
                            if (start > 0) onTrimClip(track.id, start, clip.dur_sec);
                          }}
                        >
                          [
                        </button>
                      )}
                      <button
                        className="daw-btn px-1 py-0.5 text-[10px]"
                        title="Split la playhead"
                        onClick={(e) => {
                          e.stopPropagation();
                          const splitAt =
                            playheadSec > clip.start_sec && playheadSec < endSec
                              ? playheadSec
                              : clip.start_sec + clip.dur_sec / 2;
                          onSplitClip(track.id, clip.id, splitAt);
                        }}
                      >
                        <Scissors size={10} />
                      </button>
                      {canTrim && (
                        <button
                          className="daw-btn px-1 py-0.5 text-[10px]"
                          title="Trim end (-0.25s)"
                          onClick={(e) => {
                            e.stopPropagation();
                            const nextEnd = Math.max(0.1, clip.dur_sec - 0.25);
                            if (nextEnd < clip.dur_sec) onTrimClip(track.id, 0, nextEnd);
                          }}
                        >
                          ]
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}

              {liveWaveform &&
                liveWaveform.track === track.id &&
                liveWaveform.len > 0 &&
                liveWidth > visibleLeft && (
                  <div
                    className="pointer-events-none absolute top-1.5 h-13 overflow-hidden rounded border border-[var(--negative)] bg-[color-mix(in_srgb,var(--negative)_14%,transparent)]"
                    style={{ left: visibleLeft, width: Math.min(liveWidth, visibleRight) - visibleLeft }}
                  >
                    <WaveformSvg
                      peaks={liveWaveform.peaks.slice(0, liveWaveform.len)}
                      clipOffset={visibleLeft}
                      fullWidth={liveWidth}
                      width={Math.min(liveWidth, visibleRight) - visibleLeft}
                      color="var(--negative)"
                    />
                  </div>
                )}

              {selVisible && selForTrack && (
                <div
                  className="pointer-events-none absolute inset-y-0 z-[6] border-x border-[var(--acc)] bg-[color-mix(in_srgb,var(--acc)_22%,transparent)] shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--acc)_28%,transparent)]"
                  style={{
                    left: selForTrack.startSec * pxPerSec,
                    width: Math.max(2, (selForTrack.endSec - selForTrack.startSec) * pxPerSec),
                  }}
                  aria-hidden="true"
                >
                  <span className="absolute left-0 top-0 h-full w-0.5 -translate-x-1/2 bg-[var(--acc)]" />
                  <span className="absolute right-0 top-0 h-full w-0.5 translate-x-1/2 bg-[var(--acc)]" />
                </div>
              )}
            </div>
            );
          })}

          {/* Playhead */}
          <div
            className="pointer-events-none absolute top-6 bottom-0 z-10 w-px bg-[var(--acc)]"
            style={{ left: playheadSec * pxPerSec }}
          />

        </div>
      </div>
    </section>
  );
}
