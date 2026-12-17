import { Plus, Scissors, Trash2, ZoomIn, ZoomOut } from "lucide-react";
import { memo, useEffect, useRef, useState } from "react";
import type { ClipId, TrackId, TrackSnapshot, WaveformPeaks } from "../lib/ipc";

type SnapMode = "off" | "1/16" | "1/8" | "beat" | "bar";

interface PlaylistProps {
  tracks: TrackSnapshot[];
  bpm: number;
  playheadSec: number;
  selectedTrackId: TrackId;
  clipPeaksByKey: Record<string, number[]>;
  liveWaveform: WaveformPeaks | null | undefined;
  onSelectTrack: (id: TrackId) => void;
  onAddTrack: () => void;
  onImport: () => void;
  onRemoveTrack: (id: TrackId) => void;
  onToggleTrackEnabled: (id: TrackId, enabled: boolean) => void;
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
  selectedTrackId,
  clipPeaksByKey,
  liveWaveform,
  onSelectTrack,
  onAddTrack,
  onImport,
  onRemoveTrack,
  onToggleTrackEnabled,
  onSeek,
  onLoadClip,
  onMoveClip,
  onSplitClip,
  onTrimClip,
  onClearClip,
}: PlaylistProps) {
  const [pxPerSec, setPxPerSec] = useState(56);
  const [snap, setSnap] = useState<SnapMode>("beat");
  const [dragClip, setDragClip] = useState<{ clipId: ClipId; offsetSec: number } | null>(null);
  const [scrollLeft, setScrollLeft] = useState(0);
  const [viewportWidth, setViewportWidth] = useState(1200);
  const [trackHeaderWidth, setTrackHeaderWidth] = useState(176);
  const viewportRef = useRef<HTMLDivElement>(null);
  const trackHeaderRef = useRef<HTMLDivElement>(null);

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
  const hasAnyClips = tracks.some((t) => t.clips.length > 0);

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

  return (
    <section className="glass-panel flex min-h-0 flex-1 flex-col overflow-hidden rounded-md">
      <div className="flex h-8 shrink-0 items-center justify-between border-b border-[var(--edge)] px-2.5 text-xs">
        <div className="flex items-center gap-2">
          <span className="font-semibold text-[var(--fg)]">Playlist</span>
          <button className="daw-btn py-0.5" onClick={onAddTrack} title="Adaugă pistă">
            <Plus size={12} />
            Track
          </button>
        </div>

        <div className="flex items-center gap-2">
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
        className="flex min-h-0 flex-1 overflow-auto"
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
                className={`flex h-16 shrink-0 cursor-pointer flex-col justify-between border-b border-[var(--edge)] px-2 py-1.5 text-xs ${
                  selected
                    ? "bg-[var(--acc-soft)] shadow-[inset_3px_0_0_var(--acc)]"
                    : "hover:bg-[var(--glass-hover)]"
                }`}
              >
                <div className="flex items-center justify-between gap-1">
                  <span className="truncate font-medium text-[var(--fg)]">
                    {track.name}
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
                  <div className="flex gap-1">
                    <button
                      className="daw-btn px-1 py-0 text-[10px]"
                      onClick={(e) => {
                        e.stopPropagation();
                        onClearClip(track.id);
                      }}
                      title="Curăță clip"
                    >
                      Clr
                    </button>
                    {tracks.length > 1 && (
                      <button
                        className="daw-btn px-1 py-0 text-[10px]"
                        onClick={(e) => {
                          e.stopPropagation();
                          onRemoveTrack(track.id);
                        }}
                        title="Șterge pistă"
                      >
                        <Trash2 size={10} />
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
            const trackSelected = track.id === selectedTrackId;
            return (
            <div
              key={track.id}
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
              className={`relative h-16 border-b border-[var(--edge)] ${
                trackSelected
                  ? "bg-[color-mix(in_srgb,var(--acc)_8%,transparent)] shadow-[inset_0_1px_0_0_var(--acc-soft)]"
                  : ""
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
                    draggable
                    onDragStart={(event) => {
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
                          title="Trim început (+0.25s)"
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
                          title="Trim final (-0.25s)"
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

            </div>
            );
          })}

          {/* Playhead */}
          <div
            className="pointer-events-none absolute top-6 bottom-0 z-10 w-px bg-[var(--acc)]"
            style={{ left: playheadSec * pxPerSec }}
          />

          {!hasAnyClips && tracks.length > 0 && (
            <div className="absolute left-5 flex flex-col items-start gap-1.5 text-xs"
              style={{ top: 40 + tracks.length * 64 }}>
              <button type="button" className="daw-btn" data-active="true" onClick={onImport}>
                Importă audio
              </button>
              <span className="text-[var(--fg-2)]">WAV / MP3 · sau apasă R pentru înregistrare</span>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
