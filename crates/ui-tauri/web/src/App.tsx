import { type ComponentProps, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AiPanel } from "./components/AiPanel";
import { Browser } from "./components/Browser";
import { CommandPalette, type PaletteCommand } from "./components/CommandPalette";
import { MenuBar, type AppTheme } from "./components/MenuBar";
import { Mixer } from "./components/Mixer";
import { Playlist, type PlaylistSelection } from "./components/Playlist";
import { Rack } from "./components/Rack";
import { Orbit } from "lucide-react";
import { SaturnVisualizer } from "./components/SaturnVisualizer";
import { ShortcutsHelp } from "./components/ShortcutsHelp";
import { Transport } from "./components/Transport";
import { telemetrySnapshot, useMeterFlag, useTelemetry } from "./hooks/useTelemetry";
import {
  dbToLinear,
  defaultVocalChainParams,
  fetchPluginCatalog,
  fetchProjectSnapshot,
  fetchTrackClips,
  isTauriRuntime,
  loadProject,
  openFileDialog,
  saveFileDialog,
  saveProject,
  sendCommand,
  writeRecovery,
  type AuxBus,
  type ClipId,
  type EngineCommand,
  type PluginDescriptor,
  type PluginInstanceId,
  type ProjectSnapshot,
  type TrackId,
  type VocalChainParams,
} from "./lib/ipc";
import { FALLBACK_PLUGIN_CATALOG, defaultParamsForDescriptor } from "./lib/pluginCatalog";
import { broadcastProjectChanged, onProjectChanged } from "./lib/events";

function initialProject(): ProjectSnapshot {
  if (isTauriRuntime()) return { bpm: 128, tracks: [] };
  return {
    bpm: 128,
    tracks: [
      {
        id: 0,
        name: "Beat",
        kind: "Audio",
        clips: [{ id: 1, start_sec: 0, dur_sec: 8, name: "trap_beat_140.wav" }],
        params: defaultVocalChainParams(),
        order: [0, 1, 2, 3, 4],
        device_enabled: [false, false, false, false, false, false, false],
        gain: 1,
        reverb_send: 0,
        delay_send: 0,
        enabled: true,
        mute: false,
        solo: false,
      },
      {
        id: 1,
        name: "Vocal Lead",
        kind: "Vocal",
        clips: [{ id: 2, start_sec: 2, dur_sec: 6, name: "vocal_take_01.wav" }],
        params: defaultVocalChainParams(),
        order: [0, 1, 2, 3, 4],
        device_enabled: [false, false, false, false, false, false, false],
        gain: 1,
        reverb_send: 0.15,
        delay_send: 0.08,
        enabled: true,
        mute: false,
        solo: false,
      },
    ],
  };
}

const clipEdits = new Set([
  "LoadBeat", "LoadClip", "ClearClip", "MoveClip", "SplitClip", "SetClipTrim",
  "DeleteClipRange", "RemoveTrack", "Undo", "Redo",
]);

function PlaylistWithTelemetry(
  props: Omit<ComponentProps<typeof Playlist>, "playheadSec" | "liveWaveform" | "isPlaying">,
) {
  const { meters, waveform } = useTelemetry();
  return (
    <Playlist
      {...props}
      playheadSec={meters.playhead_sec}
      liveWaveform={waveform}
      isPlaying={meters.is_playing}
    />
  );
}

export function App() {
  const isRecording = useMeterFlag("is_recording");
  const recordingTruncated = useMeterFlag("recording_truncated");
  const recordingError = useMeterFlag("recording_error");
  const [project, setProject] = useState<ProjectSnapshot>(initialProject);
  const [clipPeaksByKey, setClipPeaksByKey] = useState<Record<string, number[]>>({});
  const [selectedTrackId, setSelectedTrackId] = useState<TrackId>(1);
  const [armedTrackId, setArmedTrackId] = useState<TrackId | null>(1);
  const [rangeSelection, setRangeSelection] = useState<PlaylistSelection | null>(null);
  const [checkedTrackIds, setCheckedTrackIds] = useState<Set<TrackId>>(() => new Set());
  const [, setBottomTab] = useState<"rack" | "mixer">("rack");
  const [theme, setTheme] = useState<AppTheme>(() => {
    const saved = window.localStorage.getItem("0xide-theme");
    if (
      saved === "lilac" ||
      saved === "amber" ||
      saved === "crimson" ||
      saved === "emerald" ||
      saved === "ocean"
    ) {
      return saved;
    }
    return "lilac";
  });
  const [inputMonitoring, setInputMonitoring] = useState(false);
  const [isAiThinking, setIsAiThinking] = useState(false);
  const [pluginCatalog, setPluginCatalog] = useState<PluginDescriptor[]>(FALLBACK_PLUGIN_CATALOG);
  const nextPluginInstanceIdRef = useRef<PluginInstanceId>(1);

  useEffect(() => {
    void fetchPluginCatalog().then((cat) => {
      if (cat && cat.length > 0) setPluginCatalog(cat);
    });
  }, []);
  const [aiOpen, setAiOpen] = useState(() => {
    return window.localStorage.getItem("0xide-ai-open") !== "closed";
  });
  const [browserOpen, setBrowserOpen] = useState(true);
  const [saturnOpen, setSaturnOpen] = useState(() => {
    const saved = window.localStorage.getItem("0xide-saturn");
    return saved === "open";
  });
  useEffect(() => {
    window.localStorage.setItem("0xide-saturn", saturnOpen ? "open" : "closed");
  }, [saturnOpen]);
  const [dirty, setDirty] = useState(false);
  const autosaveInFlightRef = useRef(false);
  const snapshotRequest = useRef(0);
  const peaksRequest = useRef(0);
  const wasRecording = useRef(false);
  const [statusMsg, setStatusMsg] = useState("Ready");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);

  useEffect(() => {
    document.documentElement.dataset.theme = theme === "lilac" ? "" : theme;
    window.localStorage.setItem("0xide-theme", theme);
  }, [theme]);

  useEffect(() => {
    window.localStorage.setItem("0xide-ai-open", aiOpen ? "open" : "closed");
  }, [aiOpen]);

  const syncProject = useCallback(async (refreshPeaks = true) => {
    const snapshotId = ++snapshotRequest.current;
    const peaksId = refreshPeaks ? ++peaksRequest.current : 0;
    const snap = await fetchProjectSnapshot();
    if (!snap) return;
    if (snapshotId === snapshotRequest.current) setProject(snap);
    if (!refreshPeaks || peaksId !== peaksRequest.current) return;
    const entries = await Promise.all(
      snap.tracks.filter((track) => track.clips.length > 0).map(async (track) => {
        const clips = await fetchTrackClips(track.id);
        return (clips ?? []).map((clip) => [`${track.id}:${clip.id}`, clip.peaks] as const);
      }),
    );
    if (peaksId === peaksRequest.current) setClipPeaksByKey(Object.fromEntries(entries.flat()));
  }, []);

  useEffect(() => {
    void syncProject().catch((e) => setStatusMsg(e instanceof Error ? e.message : String(e)));

  }, [syncProject]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void onProjectChanged((source) => {
      if (source === "main") return;
      void syncProject(false).catch(() => {});
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [syncProject]);

  useEffect(() => {
    if (!dirty) return;
    const id = window.setInterval(() => {
      if (autosaveInFlightRef.current) return;
      autosaveInFlightRef.current = true;
      void writeRecovery()
        .catch(() => {})
        .finally(() => {
          autosaveInFlightRef.current = false;
        });
    }, 60_000);
    return () => window.clearInterval(id);
  }, [dirty]);

  useEffect(() => {
    if (wasRecording.current && !isRecording) {
      setDirty(true);
      void syncProject().catch((e) => setStatusMsg(e instanceof Error ? e.message : String(e)));
    }
    wasRecording.current = isRecording;
  }, [isRecording, syncProject]);

  const dispatch = useCallback(
    async (cmd: EngineCommand, markDirty = true) => {
      try {
        await sendCommand(cmd);
        if (markDirty) {
          setDirty(true);
          const kind = typeof cmd === "string" ? cmd : Object.keys(cmd)[0];
          await syncProject(clipEdits.has(kind));
          void broadcastProjectChanged("main");
        }
        return true;
      } catch (e) {
        setStatusMsg(e instanceof Error ? e.message : String(e));
        if (markDirty) void syncProject(false).catch(() => {});
        return false;
      }
    },
    [syncProject],
  );

  const runAiCommands = useCallback(
    async (commands: EngineCommand[]) => {
      if (commands.length === 0) return;
      await sendCommand("BeginUndoGroup");
      let failure: unknown = null;
      try {
        for (const command of commands) await sendCommand(command);
      } catch (e) {
        failure = e;
      }
      try {
        await sendCommand("EndUndoGroup");
      } catch (e) {
        failure ??= e;
      }
      setDirty(true);
      await syncProject(true);
      broadcastProjectChanged("main");
      if (failure) {
        throw failure instanceof Error ? failure : new Error(String(failure));
      }
    },
    [syncProject],
  );

  const selectedTrack = useMemo(
    () => project.tracks.find((t) => t.id === selectedTrackId) ?? project.tracks[0],
    [project.tracks, selectedTrackId],
  );

  const handleImportAudio = async () => {
    if (!selectedTrack) return;
    try {
      const path = await openFileDialog("Import Audio (WAV/MP3)", [
        { name: "Audio", extensions: ["wav", "mp3"] },
      ]);
      if (path && await dispatch({ LoadClip: [selectedTrack.id, path] })) {
        setStatusMsg(`Audio imported to ${selectedTrack.name}`);
      }
    } catch (e) {
      setStatusMsg(e instanceof Error ? e.message : String(e));
    }
  };

  const handlePlayRange = useCallback(
    (startSec: number) => {
      const playing = telemetrySnapshot().meters.is_playing;
      void (async () => {
        if (playing) await dispatch("Stop", false);
        await dispatch({ Seek: startSec }, false);
        await dispatch("Play", false);
      })();
    },
    [dispatch],
  );

  const handlePlayToggle = useCallback(() => {
    const playing = telemetrySnapshot().meters.is_playing;
    if (playing) {
      void dispatch("Stop", false);
      return;
    }
    if (rangeSelection && rangeSelection.endSec - rangeSelection.startSec > 0.02) {
      void dispatch({ Seek: rangeSelection.startSec }, false).then(() =>
        dispatch("Play", false),
      );
    } else {
      void dispatch("Play", false);
    }
  }, [dispatch, rangeSelection]);

  const handleDeleteRange = useCallback(
    (trackId: TrackId, startSec: number, endSec: number) => {
      setRangeSelection(null);
      void dispatch({ DeleteClipRange: [trackId, startSec, endSec] }).then((ok) => {
        if (ok) {
          setStatusMsg(
            `Cut range ${startSec.toFixed(2)}s–${endSec.toFixed(2)}s on track #${trackId}`,
          );
        }
      });
    },
    [dispatch],
  );

  const handleRecordToggle = useCallback(() => {
    if (telemetrySnapshot().meters.is_recording) {
      void dispatch("StopRecord", false);
      return;
    }
    const armed = project.tracks.find((t) => t.id === armedTrackId);
    const target = armed?.id ?? selectedTrack?.id ?? project.tracks[0]?.id;
    if (target !== undefined) {
      void dispatch({ StartTrackRecord: target }, false);
    } else {
      void dispatch("StartRecord", false);
    }
  }, [dispatch, armedTrackId, project.tracks, selectedTrack]);

  const handleAddTrack = useCallback(() => {
    const nextId =
      project.tracks.reduce((max, t) => Math.max(max, t.id), -1) + 1;
    const name = `Track ${nextId + 1}`;
    setProject((prev) => ({
      ...prev,
      tracks: [
        ...prev.tracks,
        {
          id: nextId,
          name,
          kind: "Vocal",
          clips: [],
          params: defaultVocalChainParams(),
          order: [0, 1, 2, 3, 4],
          device_enabled: [false, false, false, false, false, false, false],
          gain: 0,
          reverb_send: 0,
          delay_send: 0,
          enabled: true,
          mute: false,
          solo: false,
        },
      ],
    }));
    setSelectedTrackId(nextId);
    void dispatch({ AddTrack: { id: nextId, name, kind: "Vocal" } });
  }, [dispatch, project.tracks]);

  const handleRemoveTracks = useCallback(
    (ids: TrackId[]) => {
      const removable = ids.filter(
        (id) => id >= 2 && project.tracks.some((track) => track.id === id),
      );
      if (removable.length === 0) return;
      const remaining = project.tracks.filter((track) => !removable.includes(track.id));
      setProject((prev) => ({
        ...prev,
        tracks: prev.tracks.filter((track) => !removable.includes(track.id)),
      }));
      setCheckedTrackIds((prev) => {
        const next = new Set(prev);
        removable.forEach((id) => next.delete(id));
        return next;
      });
      if (removable.includes(selectedTrackId)) {
        setSelectedTrackId(remaining[0]?.id ?? 0);
      }
      if (armedTrackId !== null && removable.includes(armedTrackId)) {
        setArmedTrackId(null);
      }
      setRangeSelection((prev) =>
        prev && removable.includes(prev.trackId) ? null : prev,
      );
      void (async () => {
        await sendCommand("BeginUndoGroup");
        let failure: unknown = null;
        try {
          for (const id of removable) await sendCommand({ RemoveTrack: id });
        } catch (e) {
          failure = e;
        }
        try {
          await sendCommand("EndUndoGroup");
        } catch (e) {
          failure ??= e;
        }
        setDirty(true);
        await syncProject(false).catch(() => {});
        broadcastProjectChanged("main");
        if (failure) {
          setStatusMsg(failure instanceof Error ? failure.message : String(failure));
        } else {
          setStatusMsg(
            removable.length === 1
              ? `Removed track #${removable[0]}`
              : `Removed ${removable.length} tracks`,
          );
        }
      })();
    },
    [armedTrackId, project.tracks, selectedTrackId, syncProject],
  );

  useEffect(() => {
    setCheckedTrackIds((prev) => {
      const ids = new Set(project.tracks.map((track) => track.id));
      const next = new Set([...prev].filter((id) => ids.has(id)));
      return next.size === prev.size ? prev : next;
    });
  }, [project.tracks]);

  const handleUpdateParams = useCallback(
    (trackId: TrackId, params: VocalChainParams) => {
      setProject((prev) => ({
        ...prev,
        tracks: prev.tracks.map((t) => (t.id === trackId ? { ...t, params } : t)),
      }));
      void dispatch({ SetTrackParams: [trackId, params] });
    },
    [dispatch],
  );

  const handleToggleMute = useCallback(
    (id: TrackId, mute: boolean) => {
      setProject((prev) => ({
        ...prev,
        tracks: prev.tracks.map((t) => (t.id === id ? { ...t, mute } : t)),
      }));
      void dispatch({ SetTrackMute: [id, mute] });
    },
    [dispatch],
  );

  const handleToggleSolo = useCallback(
    (id: TrackId, solo: boolean) => {
      setProject((prev) => ({
        ...prev,
        tracks: prev.tracks.map((t) => (t.id === id ? { ...t, solo } : t)),
      }));
      void dispatch({ SetTrackSolo: [id, solo] });
    },
    [dispatch],
  );

  const handleGainDb = useCallback(
    (id: TrackId, db: number) => {
      const linear = dbToLinear(db);
      setProject((prev) => ({
        ...prev,
        tracks: prev.tracks.map((t) => (t.id === id ? { ...t, gain: linear } : t)),
      }));
      void dispatch({ SetTrackGainDb: [id, db] });
    },
    [dispatch],
  );

  const handleSend = useCallback(
    (id: TrackId, bus: AuxBus, amount: number) => {
      setProject((prev) => ({
        ...prev,
        tracks: prev.tracks.map((t) =>
          t.id === id
            ? bus === "Reverb"
              ? { ...t, reverb_send: amount }
              : { ...t, delay_send: amount }
            : t,
        ),
      }));
      void dispatch({ SetTrackSend: [id, bus, amount] });
    },
    [dispatch],
  );

  const handleMoveClip = useCallback(
    (clipId: ClipId, targetTrackId: TrackId, startSec: number) => {
      setProject((prev) => {
        let moving = prev.tracks
          .flatMap((t) => t.clips)
          .find((c) => c.id === clipId);
        if (!moving) return prev;
        moving = { ...moving, start_sec: startSec };
        return {
          ...prev,
          tracks: prev.tracks.map((t) => {
            const without = t.clips.filter((c) => c.id !== clipId);
            return t.id === targetTrackId
              ? { ...t, clips: [...without, moving!] }
              : { ...t, clips: without };
          }),
        };
      });
      void dispatch({
        MoveClip: { clip: clipId, target_track: targetTrackId, start_sec: startSec },
      });
    },
    [dispatch],
  );

  const paletteCommands: PaletteCommand[] = useMemo(
    () => [
      { id: "play", label: "Play / Stop", shortcut: "Space", run: handlePlayToggle },
      { id: "rec", label: "Start / Stop Record", shortcut: "R", run: handleRecordToggle },
      { id: "add-track", label: "Add New Track", run: handleAddTrack },
      { id: "undo", label: "Undo", shortcut: "Ctrl+Z", run: () => void dispatch("Undo") },
      { id: "redo", label: "Redo", shortcut: "Ctrl+Shift+Z", run: () => void dispatch("Redo") },
      {
        id: "theme",
        label: "Cycle Theme (Purple / Orange / Dark Red / Emerald / Ocean)",
        run: () =>
          setTheme((t) => {
            const order: AppTheme[] = ["lilac", "amber", "crimson", "emerald", "ocean"];
            return order[(order.indexOf(t) + 1) % order.length];
          }),
      },
      {
        id: "tab-rack",
        label: "Open Chain FX",
        run: () => setBottomTab("rack"),
      },
      {
        id: "tab-mixer",
        label: "Open Mixer",
        run: () => setBottomTab("mixer"),
      },
      {
        id: "toggle-browser",
        label: browserOpen ? "Hide Browser" : "Show Browser",
        shortcut: "Ctrl+B",
        run: () => setBrowserOpen((v) => !v),
      },
      {
        id: "toggle-saturn",
        label: saturnOpen ? "Hide Saturn Visualizer" : "Show Saturn Visualizer",
        run: () => setSaturnOpen((v) => !v),
      },
      {
        id: "toggle-ai",
        label: aiOpen ? "Hide AI Chat" : "Show AI Chat",
        run: () => setAiOpen((v) => !v),
      },
    ],
    [dispatch, handleAddTrack, handlePlayToggle, handleRecordToggle, theme, browserOpen, saturnOpen, aiOpen],
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT";

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setBrowserOpen((v) => !v);
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        if (inInput) return;
        e.preventDefault();
        void dispatch(e.shiftKey ? "Redo" : "Undo");
        return;
      }
      if (e.key === "Escape") {
        if (paletteOpen) setPaletteOpen(false);
        else if (shortcutsOpen) setShortcutsOpen(false);
        else if (rangeSelection && !telemetrySnapshot().meters.is_playing) {
          setRangeSelection(null);
        } else void dispatch("Stop", false);
        return;
      }
      if (inInput) return;

      if (e.code === "Space") {
        e.preventDefault();
        handlePlayToggle();
      } else if (e.key.toLowerCase() === "r") {
        handleRecordToggle();
      } else if (e.key.toLowerCase() === "m" && selectedTrack) {
        handleToggleMute(selectedTrack.id, !selectedTrack.mute);
      } else if (e.key.toLowerCase() === "s" && selectedTrack) {
        handleToggleSolo(selectedTrack.id, !selectedTrack.solo);
      } else if (e.key.toLowerCase() === "b" && selectedTrack) {
        handleUpdateParams(selectedTrack.id, {
          ...selectedTrack.params,
          bypass: !selectedTrack.params.bypass,
        });
      } else if (e.key === "Delete" && selectedTrack) {
        if (rangeSelection) {
          handleDeleteRange(
            rangeSelection.trackId,
            rangeSelection.startSec,
            rangeSelection.endSec,
          );
        } else {
          void dispatch({ ClearClip: selectedTrack.id });
        }
      } else if (e.key === "?") {
        setShortcutsOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    dispatch,
    handlePlayToggle,
    handleRecordToggle,
    handleToggleMute,
    handleToggleSolo,
    handleUpdateParams,
    handleDeleteRange,
    paletteOpen,
    rangeSelection,
    selectedTrack,
    shortcutsOpen,
  ]);

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-transparent text-[var(--fg)]">
      <MenuBar
        theme={theme}
        dirty={dirty}
        browserOpen={browserOpen}
        aiOpen={aiOpen}
        onToggleBrowser={() => setBrowserOpen((v) => !v)}
        onToggleAi={() => setAiOpen((open) => !open)}
        onSelectTheme={setTheme}
        onOpenPalette={() => setPaletteOpen(true)}
        onOpenShortcuts={() => setShortcutsOpen(true)}
        onAction={(action) => {
          if (action === "undo") void dispatch("Undo");
          else if (action === "add-track") handleAddTrack();
          else if (action === "toggle-bottom")
            setBottomTab((t) => (t === "rack" ? "mixer" : "rack"));
          else if (action === "open-project") {
            void openFileDialog("Open 0xide Project", [
              { name: "0xide Project", extensions: ["0x"] },
            ]).then(async (path) => {
              if (!path) return;
              try {
                await loadProject(path);
                setDirty(false);
                await syncProject();
                setStatusMsg(`Project loaded: ${path}`);
              } catch (e) {
                setStatusMsg(e instanceof Error ? e.message : String(e));
              }
            }).catch((e) => setStatusMsg(e instanceof Error ? e.message : String(e)));
          } else if (action === "save-project") {
            void saveFileDialog("Save 0xide Project", "project.0x", [
              { name: "0xide Project", extensions: ["0x"] },
            ]).then(async (path) => {
              if (!path) return;
              try {
                await saveProject(path);
                setDirty(false);
                setStatusMsg(`Project saved: ${path}`);
              } catch (e) {
                setStatusMsg(e instanceof Error ? e.message : String(e));
              }
            }).catch((e) => setStatusMsg(e instanceof Error ? e.message : String(e)));
          } else if (action === "export-wav") {
            void saveFileDialog("Export WAV", "export.wav", [
              { name: "WAV Audio", extensions: ["wav"] },
            ]).then((path) => {
              if (!path) return;
              void dispatch({ ExportWav: path }, false).then((exported) => {
                if (exported) setStatusMsg(`Export WAV: ${path}`);
              });
            }).catch((e) => setStatusMsg(e instanceof Error ? e.message : String(e)));
          }
        }}
      />

      <Transport
        bpm={project.bpm}
        selectedTrackId={selectedTrack?.id ?? 0}
        inputMonitoring={inputMonitoring}
        onPlay={handlePlayToggle}
        onStop={() => void dispatch("Stop", false)}
        onRecord={handleRecordToggle}
        onRecordTrack={(id) => {
          setArmedTrackId(id);
          void dispatch({ StartTrackRecord: id }, false);
        }}
        onToggleMonitor={() => {
          const next = !inputMonitoring;
          setInputMonitoring(next);
          void dispatch({ SetInputMonitoring: next }, false);
        }}
        onSeekZero={() => void dispatch({ Seek: 0 }, false)}
        onSetBpm={(bpm) => {
          setProject((p) => ({ ...p, bpm }));
          void dispatch({ SetTempo: bpm });
        }}
      />

      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div id="browser-sidebar" className={browserOpen ? "flex shrink-0" : "hidden"}>
          <Browser
            selectedTrackId={selectedTrack?.id}
            onClose={() => setBrowserOpen(false)}
            onImport={() => void handleImportAudio()}
            onLoadClip={(trackId, path) => {
              void dispatch({ LoadClip: [trackId, path] }).then((loaded) => {
                if (loaded) setStatusMsg(`Loaded ${path} on track #${trackId}`);
              });
            }}
            onLoadBeat={(path) => {
              void dispatch({ LoadBeat: path }).then((loaded) => {
                if (loaded) setStatusMsg(`Beat loaded: ${path}`);
              });
            }}
          />
        </div>

        <main className="flex min-w-0 flex-1 flex-col gap-2 overflow-hidden p-2">
          <PlaylistWithTelemetry
            tracks={project.tracks}
            bpm={project.bpm}
            selectedTrackId={selectedTrack?.id ?? 0}
            selection={rangeSelection}
            clipPeaksByKey={clipPeaksByKey}
            onSelectTrack={setSelectedTrackId}
            onSelectionChange={setRangeSelection}
            onPlaySelection={handlePlayRange}
            onDeleteRange={handleDeleteRange}
            onAddTrack={handleAddTrack}
            onRemoveTrack={(id) => handleRemoveTracks([id])}
            checkedTrackIds={checkedTrackIds}
            onToggleTrackChecked={(id) =>
              setCheckedTrackIds((prev) => {
                const next = new Set(prev);
                if (next.has(id)) next.delete(id);
                else next.add(id);
                return next;
              })
            }
            onRemoveCheckedTracks={() => handleRemoveTracks([...checkedTrackIds])}
            onToggleTrackEnabled={(id, enabled) => {
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) =>
                  t.id === id ? { ...t, enabled } : t,
                ),
              }));
              void dispatch({ SetTrackEnabled: [id, enabled] });
            }}
            armedTrackId={armedTrackId}
            onArmTrack={setArmedTrackId}
            onSeek={(sec) => void dispatch({ Seek: sec }, false)}
            onLoadClip={(trackId, path) =>
              void dispatch({ LoadClip: [trackId, path] })
            }
            onMoveClip={handleMoveClip}
            onSplitClip={(track, clip, at_sec) =>
              void dispatch({ SplitClip: { track, clip, at_sec } })
            }
            onTrimClip={(track, startSec, endSec) =>
              void dispatch({ SetClipTrim: [track, startSec, endSec] })
            }
            onClearClip={(id) => {
              setRangeSelection(null);
              void dispatch({ ClearClip: id });
            }}
          />


        </main>

        <div id="ai-workspace" className={aiOpen ? "flex shrink-0" : "hidden"}>
          <AiPanel
            project={project}
            isThinking={isAiThinking}
            onThinkingChange={setIsAiThinking}
            onRunCommands={runAiCommands}
            onNotify={setStatusMsg}
          />
        </div>
      </div>

      {/* Bottom Unified Mixer + Chain FX (FL Studio style) */}
      <section className="glass-panel flex h-[min(42vh,392px)] shrink-0 flex-col border-x-0 border-b-0">
        <div className="min-h-0 flex-1 overflow-hidden">
          <Rack
            track={selectedTrack}
            tracks={project.tracks}
            onSelectTrack={setSelectedTrackId}
            onUpdateParams={handleUpdateParams}
            onToggleDevice={(id, enabled) => {
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) =>
                  t.id === id ? { ...t, device_enabled: enabled } : t,
                ),
              }));
              void dispatch({ SetTrackDeviceEnabled: [id, enabled] });
            }}
            onReorderDevices={(id, order) => {
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) =>
                  t.id === id ? { ...t, order } : t,
                ),
              }));
              void dispatch({ SetTrackOrder: [id, order] });
            }}
            pluginCatalog={pluginCatalog}
            onAddPlugin={(trackId, kind, params) => {
              const existingMax = project.tracks.reduce(
                (acc, t) =>
                  Math.max(
                    acc,
                    ...(t.plugins ?? []).map((pl) => pl.id),
                  ),
                0,
              );
              const nextId = Math.max(nextPluginInstanceIdRef.current, existingMax + 1);
              nextPluginInstanceIdRef.current = nextId + 1;
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) =>
                  t.id === trackId
                    ? {
                        ...t,
                        plugins: [
                          ...(t.plugins ?? []),
                          { id: nextId, kind, enabled: true, params },
                        ],
                      }
                    : t,
                ),
              }));
              void dispatch({ AddPlugin: { track: trackId, id: nextId, kind, params } });
            }}
            onRemovePlugin={(trackId, instanceId) => {
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) =>
                  t.id === trackId
                    ? {
                        ...t,
                        plugins: (t.plugins ?? []).filter((pl) => pl.id !== instanceId),
                      }
                    : t,
                ),
              }));
              void dispatch({ RemovePlugin: { track: trackId, instance: instanceId } });
            }}
            onReorderPlugins={(trackId, order) => {
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) => {
                  if (t.id !== trackId) return t;
                  const byId = new Map((t.plugins ?? []).map((pl) => [pl.id, pl]));
                  const reordered = order
                    .map((pid) => byId.get(pid))
                    .filter((pl): pl is NonNullable<typeof pl> => pl != null);
                  return { ...t, plugins: reordered };
                }),
              }));
              void dispatch({ ReorderPlugins: { track: trackId, order } });
            }}
            onTogglePlugin={(trackId, instanceId, enabled) => {
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) =>
                  t.id === trackId
                    ? {
                        ...t,
                        plugins: (t.plugins ?? []).map((pl) =>
                          pl.id === instanceId ? { ...pl, enabled } : pl,
                        ),
                      }
                    : t,
                ),
              }));
              void dispatch({ SetPluginEnabled: { track: trackId, instance: instanceId, enabled } });
            }}
            onUpdatePluginParams={(trackId, instanceId, params) => {
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) =>
                  t.id === trackId
                    ? {
                        ...t,
                        plugins: (t.plugins ?? []).map((pl) =>
                          pl.id === instanceId ? { ...pl, params } : pl,
                        ),
                      }
                    : t,
                ),
              }));
              void dispatch({ SetPluginParams: { track: trackId, instance: instanceId, params } });
            }}
            onResetPlugin={(trackId, instanceId) => {
              setProject((prev) => ({
                ...prev,
                tracks: prev.tracks.map((t) => {
                  if (t.id !== trackId) return t;
                  return {
                    ...t,
                    plugins: (t.plugins ?? []).map((pl) => {
                      if (pl.id !== instanceId) return pl;
                      const desc = pluginCatalog.find((d) => d.kind === pl.kind);
                      return desc
                        ? { ...pl, params: defaultParamsForDescriptor(desc) }
                        : pl;
                    }),
                  };
                }),
              }));
              void dispatch({ ResetPlugin: { track: trackId, instance: instanceId } });
            }}
            mixerSlot={
              <div className="flex h-full min-h-0 w-full">
                <div className="flex min-h-0 min-w-0 flex-1 overflow-hidden">
                  <Mixer
                    tracks={project.tracks}
                    selectedTrackId={selectedTrack?.id ?? 0}
                    onSelectTrack={setSelectedTrackId}
                    onGainDb={handleGainDb}
                    onMute={handleToggleMute}
                    onSolo={handleToggleSolo}
                    onSend={handleSend}
                  />
                </div>
                {saturnOpen ? (
                  <SaturnVisualizer bpm={project.bpm} onClose={() => setSaturnOpen(false)} />
                ) : (
                  <button
                    className="hidden w-8 shrink-0 items-center justify-center border-l border-[var(--edge)] text-[var(--fg-2)] transition-colors hover:text-[var(--fg)] lg:flex"
                    onClick={() => setSaturnOpen(true)}
                    title="Show Saturn visualizer"
                    aria-label="Show Saturn visualizer"
                  >
                    <Orbit size={14} />
                  </button>
                )}
              </div>
            }
          />
        </div>
      </section>

      <footer className="glass-deep flex h-6 shrink-0 items-center justify-between border-x-0 border-b-0 px-3 text-[11px] text-[var(--fg-2)]">
        <div className="flex items-center gap-3">
          <span>{statusMsg}</span>
          {recordingTruncated && (
            <span className="text-[var(--warn)]">⚠ recording-truncated</span>
          )}
          {recordingError && (
            <span className="text-[var(--negative)]">
              ⚠ Recording error — disk could not keep up (nothing was silently dropped)
            </span>
          )}
        </div>
        <div className="font-mono-num flex items-center gap-3">
          <span>Space Play</span>
          <span>⌘K Commands</span>
          <span>? Shortcuts</span>
        </div>
      </footer>

      <CommandPalette
        open={paletteOpen}
        commands={paletteCommands}
        onClose={() => setPaletteOpen(false)}
      />
      <ShortcutsHelp
        open={shortcutsOpen}
        onClose={() => setShortcutsOpen(false)}
      />
    </div>
  );
}
