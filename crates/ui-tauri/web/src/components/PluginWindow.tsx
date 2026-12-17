import { RotateCcw, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  BASE_PARAMS,
  DEFAULT_ORDER,
  DEVICE_META,
  cloneParams,
  resetDeviceParams,
} from "../lib/plugins";
import { onProjectChanged, broadcastProjectChanged } from "../lib/events";
import {
  fetchProjectSnapshot,
  isTauriRuntime,
  sendCommand,
  type TrackId,
  type TrackSnapshot,
  type VocalChainParams,
} from "../lib/ipc";
import { PluginEditor } from "./PluginEditor";

declare global {
  interface Window {
    __OXIDE_PLUGIN__?: { device?: number; track?: number };
  }
}

function readWindowConfig(): { deviceId: number; trackId: TrackId } {
  const injected = window.__OXIDE_PLUGIN__;
  if (injected && Number.isFinite(Number(injected.device))) {
    return {
      deviceId: Math.max(0, Math.min(6, Number(injected.device))),
      trackId: Number(injected.track ?? 0),
    };
  }
  const search = new URLSearchParams(window.location.search);
  const device = Number(search.get("plugin") ?? 2);
  const track = Number(search.get("track") ?? 1);
  return {
    deviceId: Number.isFinite(device) ? Math.max(0, Math.min(6, device)) : 2,
    trackId: Number.isFinite(track) ? track : 1,
  };
}

function fallbackTrack(trackId: TrackId): TrackSnapshot {
  return {
    id: trackId,
    name: "Vocal Lead",
    kind: "Vocal",
    clips: [],
    params: cloneParams(BASE_PARAMS),
    order: [...DEFAULT_ORDER],
    device_enabled: [true, true, true, true, true, true, true],
    gain: 1,
    reverb_send: 0,
    delay_send: 0,
    enabled: true,
    mute: false,
    solo: false,
  };
}

function closeWindow() {
  if (isTauriRuntime()) {
    void getCurrentWindow().close().catch(() => {});
  } else {
    window.close();
  }
}

export function PluginWindow() {
  const { deviceId, trackId } = useMemo(readWindowConfig, []);
  const meta = DEVICE_META[deviceId] ?? DEVICE_META[2];
  const ownLabel = isTauriRuntime() ? getCurrentWindow().label : "";
  const [track, setTrack] = useState<TrackSnapshot | null>(null);
  const [params, setParams] = useState<VocalChainParams>(() => cloneParams(BASE_PARAMS));
  const [selectedBand, setSelectedBand] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const paramsRef = useRef(params);
  paramsRef.current = params;

  const loadFromEngine = useCallback(async () => {
    try {
      const snap = await fetchProjectSnapshot();
      if (!snap) {
        if (!isTauriRuntime()) {
          const mock = fallbackTrack(trackId);
          setTrack(mock);
          setParams(mock.params);
          setError(null);
        } else {
          setError("Nu am putut citi proiectul.");
        }
        return;
      }
      const found = snap.tracks.find((t) => t.id === trackId);
      if (!found) {
        setError(`Pista #${trackId} nu mai există.`);
        return;
      }
      setTrack(found);
      setParams(found.params);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [trackId]);

  useEffect(() => {
    void loadFromEngine();
    let unlisten: (() => void) | null = null;
    void onProjectChanged((source) => {
      if (source && source === ownLabel) return;
      void loadFromEngine();
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [loadFromEngine, ownLabel]);

  const updateParams = useCallback(
    (next: VocalChainParams) => {
      setParams(next);
      setTrack((prev) => (prev ? { ...prev, params: next } : prev));
      setError(null);
      void (async () => {
        try {
          await sendCommand({ SetTrackParams: [trackId, next] });
          await broadcastProjectChanged(ownLabel);
        } catch (e) {
          setError(e instanceof Error ? e.message : String(e));
        }
      })();
    },
    [ownLabel, trackId],
  );

  const enabled = track?.device_enabled[deviceId] ?? true;

  const toggleEnabled = () => {
    if (!track) return;
    const mask = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
    mask[deviceId] = !mask[deviceId];
    setTrack({ ...track, device_enabled: mask });
    void (async () => {
      try {
        await sendCommand({ SetTrackDeviceEnabled: [trackId, mask] });
        await broadcastProjectChanged(ownLabel);
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    })();
  };

  const resetPlugin = () => {
    updateParams(resetDeviceParams(paramsRef.current, deviceId));
  };

  if (loading) {
    return (
      <div className="flex h-screen w-screen items-center justify-center bg-[var(--bg)] text-xs text-[var(--fg-2)]">
        Se încarcă {meta.name}…
      </div>
    );
  }

  if (!track) {
    return (
      <div className="flex h-screen w-screen flex-col items-center justify-center gap-3 bg-[var(--bg)] p-4 text-xs text-[var(--fg-2)]">
        <span>{error ?? "Pista nu a fost găsită."}</span>
        <button className="daw-btn px-2 py-1" onClick={closeWindow}>
          Închide
        </button>
      </div>
    );
  }

  return (
    <div className="flex h-screen w-screen flex-col gap-1.5 overflow-hidden bg-[var(--bg)] p-2.5 text-xs text-[var(--fg)]">
      <header className="glass-deep flex shrink-0 items-center gap-2 rounded border border-[var(--edge)] px-2 py-1.5">
        <span className="font-semibold text-[var(--fg)]">{meta.name}</span>
        <span className="text-[11px] text-[var(--fg-muted)]">{meta.subtitle}</span>
        <span className="font-mono-num text-[10px] text-[var(--fg-2)]">
          {track.name} (#{track.id})
        </span>
        <div className="ml-auto flex items-center gap-1">
          <button
            className="daw-btn px-2 py-0.5 text-[11px]"
            data-active={enabled}
            onClick={toggleEnabled}
            title={enabled ? "Bypass plugin" : "Activează plugin"}
          >
            {enabled ? "Enabled" : "Bypassed"}
          </button>
          <button
            className="daw-btn px-2 py-0.5 text-[11px]"
            onClick={resetPlugin}
            title="Resetează pluginul la valorile implicite"
          >
            <RotateCcw size={12} /> Reset
          </button>
          <button
            className="daw-btn px-1.5 py-0.5"
            onClick={closeWindow}
            aria-label="Închide fereastra pluginului"
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {error && (
        <div className="shrink-0 rounded border border-[var(--negative)] px-2 py-1 text-[11px] text-[var(--negative)]">
          {error}
        </div>
      )}

      <main className="min-h-0 flex-1 overflow-y-auto">
        <PluginEditor
          track={track}
          deviceId={deviceId}
          params={params}
          onChangeParams={updateParams}
          selectedBand={selectedBand}
          onSelectBand={setSelectedBand}
        />
      </main>
    </div>
  );
}
