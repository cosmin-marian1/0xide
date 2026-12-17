import { FileAudio, Play, Search } from "lucide-react";
import { useMemo, useState } from "react";
import type { TrackId } from "../lib/ipc";

interface BrowserProps {
  selectedTrackId: TrackId;
  onLoadClip: (trackId: TrackId, path: string) => void;
  onLoadBeat: (path: string) => void;
}

const SAMPLE_LIBRARY = [
  { name: "trap_beat_140.wav", path: "samples/trap_beat_140.wav", kind: "beat" },
  { name: "lofi_chords_88.wav", path: "samples/lofi_chords_88.wav", kind: "beat" },
  { name: "vocal_take_01.wav", path: "samples/vocal_take_01.wav", kind: "vocal" },
  { name: "vocal_adlib_02.wav", path: "samples/vocal_adlib_02.wav", kind: "vocal" },
  { name: "808_sub_c.wav", path: "samples/808_sub_c.wav", kind: "beat" },
];

export function Browser({ selectedTrackId, onLoadClip, onLoadBeat }: BrowserProps) {
  const [query, setQuery] = useState("");
  const [customPath, setCustomPath] = useState("");
  const [previewing, setPreviewing] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return SAMPLE_LIBRARY;
    return SAMPLE_LIBRARY.filter((item) => item.name.toLowerCase().includes(q));
  }, [query]);

  return (
    <aside className="glass-panel flex w-56 shrink-0 flex-col gap-2 border-y-0 border-l-0 p-2.5">
      <div className="flex items-center justify-between text-xs font-semibold text-[var(--fg)]">
        <span>Browser</span>
        <span className="font-mono-num text-[11px] text-[var(--fg-2)]">T{selectedTrackId}</span>
      </div>

      <div className="relative">
        <Search
          size={13}
          className="pointer-events-none absolute left-2 top-1/2 -translate-y-1/2 text-[var(--fg-2)]"
        />
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Caută sample..."
          className="daw-input w-full pl-7"
          aria-label="Caută în browser"
        />
      </div>

      <div className="flex gap-1">
        <input
          type="text"
          value={customPath}
          onChange={(e) => setCustomPath(e.target.value)}
          placeholder="/cale/fisier.wav"
          className="daw-input min-w-0 flex-1"
          aria-label="Cale fișier audio"
        />
        <button
          className="daw-btn px-2"
          disabled={!customPath.trim()}
          onClick={() => {
            onLoadClip(selectedTrackId, customPath.trim());
            setCustomPath("");
          }}
        >
          Load
        </button>
      </div>

      <ul className="flex flex-1 flex-col gap-1 overflow-y-auto pr-0.5 text-xs">
        {filtered.map((item) => (
          <li
            key={item.path}
            draggable
            onDragStart={(e) => {
              e.dataTransfer.setData("text/0xide-audio-path", item.path);
              e.dataTransfer.effectAllowed = "copy";
            }}
            className="glass-deep group flex items-center justify-between gap-1 rounded px-2 py-1.5 hover:border-[var(--acc)]"
          >
            <button
              className="flex min-w-0 flex-1 items-center gap-1.5 text-left"
              onDoubleClick={() =>
                item.kind === "beat"
                  ? onLoadBeat(item.path)
                  : onLoadClip(selectedTrackId, item.path)
              }
              title="Dublu-click sau trage în Playlist"
            >
              <FileAudio size={13} className="shrink-0 text-[var(--acc)]" />
              <span className="truncate text-[var(--fg)]">{item.name}</span>
            </button>
            <button
              className="daw-btn px-1.5 py-0.5"
              data-active={previewing === item.path}
              onClick={() =>
                setPreviewing((cur) => (cur === item.path ? null : item.path))
              }
              title="Preview"
            >
              <Play size={11} />
            </button>
          </li>
        ))}
        {filtered.length === 0 && (
          <li className="py-4 text-center text-[var(--fg-2)]">Niciun fișier găsit</li>
        )}
      </ul>
    </aside>
  );
}
