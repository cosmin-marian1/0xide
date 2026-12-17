import {
  FileAudio,
  FolderOpen,
  PanelLeftClose,
  Play,
  Search,
  Square,
  Upload,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  listAudioFiles,
  isTauriRuntime,
  openFolderDialog,
  previewAudio,
  type AudioFileEntry,
  type TrackId,
} from "../lib/ipc";

interface BrowserProps {
  selectedTrackId?: TrackId;
  onImport: () => void;
  onLoadClip: (trackId: TrackId, path: string) => void;
  onLoadBeat: (path: string) => void;
  onClose?: () => void;
}

export function Browser({
  selectedTrackId,
  onImport,
  onLoadClip,
  onLoadBeat,
  onClose,
}: BrowserProps) {
  const [directory, setDirectory] = useState(() => isTauriRuntime() ? "" : "Samples");
  const [files, setFiles] = useState<AudioFileEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [previewing, setPreviewing] = useState<string | null>(null);
  const previewRequest = useRef(0);
  const directoryRequest = useRef(0);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const urlRef = useRef<string | null>(null);

  const stopPreview = useCallback(() => {
    previewRequest.current++;
    if (audioRef.current) {
      audioRef.current.onended = null;
      audioRef.current.pause();
      audioRef.current = null;
    }
    if (urlRef.current) {
      URL.revokeObjectURL(urlRef.current);
      urlRef.current = null;
    }
    setPreviewing(null);
  }, []);

  useEffect(() => () => stopPreview(), [stopPreview]);

  const loadDir = useCallback(async (dir: string) => {
    const request = ++directoryRequest.current;
    setLoading(true);
    setError(null);
    try {
      const entries = await listAudioFiles(dir);
      if (request === directoryRequest.current) setFiles(entries);
    } catch (e) {
      if (request !== directoryRequest.current) return;
      setError(e instanceof Error ? e.message : String(e));
      setFiles([]);
    } finally {
      if (request === directoryRequest.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (directory) void loadDir(directory);
    return () => { directoryRequest.current++; };
  }, [directory, loadDir]);

  const handleChooseFolder = async () => {
    try {
      const dir = await openFolderDialog("Alege folder cu fișiere audio");
      if (dir) setDirectory(dir);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const handlePreview = async (path: string) => {
    if (previewing === path) {
      stopPreview();
      return;
    }
    stopPreview();
    const request = previewRequest.current;
    setError(null);
    setPreviewing(path);
    try {
      const buf = await previewAudio(path);
      if (request !== previewRequest.current) return;
      if (buf.byteLength === 0) {
        stopPreview();
        return;
      }
      const mime = path.toLowerCase().endsWith(".mp3") ? "audio/mpeg" : "audio/wav";
      const blob = new Blob([buf], { type: mime });
      const url = URL.createObjectURL(blob);
      urlRef.current = url;
      const audio = new Audio(url);
      audioRef.current = audio;
      audio.onended = () => stopPreview();
      await audio.play();
    } catch (e) {
      if (request !== previewRequest.current) return;
      setError(e instanceof Error ? e.message : String(e));
      stopPreview();
    }
  };

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return files;
    return files.filter((item) => item.name.toLowerCase().includes(q));
  }, [files, query]);

  return (
    <aside className="glass-panel flex w-56 shrink-0 flex-col gap-2 border-y-0 border-l-0 p-2.5">
      <div className="flex items-center justify-between gap-1 text-xs font-semibold text-[var(--fg)]">
        <span>Browser</span>
        <div className="flex items-center gap-1">
          {selectedTrackId !== undefined && (
            <span className="font-mono-num text-[11px] text-[var(--fg-2)]">T{selectedTrackId}</span>
          )}
          {onClose && (
            <button
              className="rounded p-1 text-[var(--fg-2)] transition-colors hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
              onClick={onClose}
              title="Ascunde Browserul (Ctrl+B)"
              aria-label="Ascunde Browserul"
            >
              <PanelLeftClose size={13} />
            </button>
          )}
        </div>
      </div>

      <button
        className="daw-btn w-full py-1.5"
        data-active="true"
        onClick={onImport}
        disabled={selectedTrackId === undefined}
        title="Importă WAV sau MP3 pe pista selectată"
      >
        <Upload size={13} />
        Import Audio...
      </button>

      <button
        className="flex min-w-0 items-center gap-2 rounded px-2 py-1.5 text-left text-xs text-[var(--fg-2)] hover:bg-[var(--glass-hover)] hover:text-[var(--fg)]"
        onClick={() => void handleChooseFolder()}
        title={directory || "Alege folder audio"}
      >
        <FolderOpen size={13} className="shrink-0" />
        <span className="truncate">{directory ? directory.split(/[\\/]/).filter(Boolean).at(-1) || directory : "Alege folder..."}</span>
      </button>

      <div className="daw-input flex items-center gap-1.5 py-1">
        <Search size={12} className="shrink-0 text-[var(--fg-muted)]" />
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Caută sample..."
          className="min-w-0 flex-1 bg-transparent text-xs text-[var(--fg)] outline-none placeholder:text-[var(--fg-muted)]"
          aria-label="Caută în browser"
        />
      </div>

      {error && (
        <div className="rounded border border-[var(--negative)] p-1.5 text-[11px] text-[var(--negative)]">
          {error}
        </div>
      )}

      <ul className="m-0 flex flex-1 list-none flex-col gap-1 overflow-y-auto p-0 pr-0.5 text-xs">
        {loading && (
          <li className="py-4 text-center text-[var(--fg-2)]">Se încarcă...</li>
        )}
        {!loading &&
          filtered.map((item) => {
            const isPlaying = previewing === item.path;
            return (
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
                    item.name.toLowerCase().includes("beat")
                      ? onLoadBeat(item.path)
                      : selectedTrackId !== undefined && onLoadClip(selectedTrackId, item.path)
                  }
                  title="Dublu-click sau trage în Playlist"
                >
                  <FileAudio size={13} className="shrink-0 text-[var(--acc)]" />
                  <span className="truncate text-[var(--fg)]">{item.name}</span>
                </button>
                <button
                  className="daw-btn px-1.5 py-0.5"
                  data-active={isPlaying}
                  onClick={() => void handlePreview(item.path)}
                  title={isPlaying ? "Stop preview" : "Preview audio"}
                >
                  {isPlaying ? <Square size={10} /> : <Play size={11} />}
                </button>
              </li>
            );
          })}
        {!loading && directory && filtered.length === 0 && (
          <li className="px-2 py-4 text-[11px] text-[var(--fg-2)]">
            {query ? "Niciun rezultat" : "Niciun fișier WAV sau MP3 în folder"}
          </li>
        )}
      </ul>
    </aside>
  );
}
