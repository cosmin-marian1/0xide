import type { ReactNode } from "react";
import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  GripVertical,
  Plus,
  Power,
  RotateCcw,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { createPortal } from "react-dom";
import {
  DEVICE_META,
  MIDDLE_IDS,
  DEFAULT_ORDER,
  PRESET_NEUTRAL,
  PRESET_PODCAST,
  PRESET_VOCAL,
  cloneParams,
  describeParams,
  resetDeviceParams,
} from "../lib/plugins";
import type {
  PluginDescriptor,
  PluginInstanceId,
  TrackId,
  TrackSnapshot,
  VocalChainParams,
} from "../lib/ipc";
import {
  FALLBACK_PLUGIN_CATALOG,
  defaultParamsForDescriptor,
} from "../lib/pluginCatalog";
import { PluginEditor } from "./PluginEditor";
import { PluginInstanceEditor } from "./PluginInstanceEditor";

interface FloatingSuiteWindow {
  trackId: TrackId;
  instanceId: PluginInstanceId;
  x: number;
  y: number;
  z: number;
}

interface FloatingPluginWindow {
  trackId: TrackId;
  deviceId: number;
  x: number;
  y: number;
  z: number;
}

function deviceWindowWidth(deviceId: number): number {
  if (deviceId === 2) return 660;
  if (deviceId === 4) return 540;
  if (deviceId === 3 || deviceId === 5) return 480;
  return 420;
}

interface RackProps {
  track: TrackSnapshot | undefined;
  tracks: TrackSnapshot[];
  onSelectTrack: (id: TrackId) => void;
  onUpdateParams: (trackId: TrackId, params: VocalChainParams) => void;
  onToggleDevice: (trackId: TrackId, enabled: boolean[]) => void;
  onReorderDevices: (trackId: TrackId, order: number[]) => void;
  pluginCatalog?: PluginDescriptor[];
  onAddPlugin?: (trackId: TrackId, kind: number, params: number[]) => void;
  onRemovePlugin?: (trackId: TrackId, instanceId: PluginInstanceId) => void;
  onReorderPlugins?: (trackId: TrackId, order: PluginInstanceId[]) => void;
  onTogglePlugin?: (trackId: TrackId, instanceId: PluginInstanceId, enabled: boolean) => void;
  onUpdatePluginParams?: (trackId: TrackId, instanceId: PluginInstanceId, params: number[]) => void;
  onResetPlugin?: (trackId: TrackId, instanceId: PluginInstanceId) => void;
  mixerSlot?: ReactNode;
}

export function Rack({
  track,
  tracks,
  onSelectTrack,
  onUpdateParams,
  onToggleDevice,
  onReorderDevices,
  pluginCatalog = FALLBACK_PLUGIN_CATALOG,
  onAddPlugin,
  onRemovePlugin,
  onReorderPlugins,
  onTogglePlugin,
  onUpdatePluginParams,
  onResetPlugin,
  mixerSlot,
}: RackProps) {
  const [selectedDeviceByTrack, setSelectedDeviceByTrack] = useState<Record<TrackId, number>>({});
  const [menu, setMenu] = useState<{ devId: number; x: number; y: number } | null>(null);
  const [addMenu, setAddMenu] = useState<{ x: number; y: number } | null>(null);
  const [dragDev, setDragDev] = useState<number | null>(null);
  const [dropTarget, setDropTarget] = useState<{ devId: number; after: boolean } | null>(null);
  const [floatingWindows, setFloatingWindows] = useState<FloatingPluginWindow[]>([]);
  const [floatingSuiteWindows, setFloatingSuiteWindows] = useState<FloatingSuiteWindow[]>([]);
  const [suiteSearch, setSuiteSearch] = useState("");
  const [dragSuiteId, setDragSuiteId] = useState<PluginInstanceId | null>(null);
  const [selectedBandByWindow, setSelectedBandByWindow] = useState<Record<string, number>>({});
  const nextZRef = useRef(60);
  const dragWindowRef = useRef<{
    key: string;
    pointerId: number;
    startClientX: number;
    startClientY: number;
    startX: number;
    startY: number;
  } | null>(null);

  const middleOrder = useMemo(() => {
    if (!track) return DEFAULT_ORDER;
    const order = track.order.filter((id) => MIDDLE_IDS.includes(id));
    return order.length === MIDDLE_IDS.length ? order : DEFAULT_ORDER;
  }, [track]);

  useEffect(() => {
    setMenu(null);
    setAddMenu(null);
  }, [track?.id]);

  if (!track) {
    return (
      <div className="flex h-full items-center justify-center text-xs text-[var(--fg-2)]">
        Select a track to edit its FX chain.
      </div>
    );
  }

  const p = track.params;
  const visibleIds = [...middleOrder, 5, 6].filter((id) => track.device_enabled[id] ?? false);
  const selectedDevice = selectedDeviceByTrack[track.id] ?? visibleIds[0] ?? 2;
  const selectedMeta = DEVICE_META[selectedDevice] ?? DEVICE_META[2];
  const selectedEnabled = track.device_enabled[selectedDevice] ?? false;

  const selectDevice = (devId: number) => {
    setSelectedDeviceByTrack((prev) => ({ ...prev, [track.id]: devId }));
  };

  const openPlugin = (devId: number) => {
    setMenu(null);
    setAddMenu(null);
    selectDevice(devId);
    const trackId = track.id;
    const key = `${trackId}:${devId}`;
    setFloatingWindows((prev) => {
      const z = ++nextZRef.current;
      if (prev.some((w) => `${w.trackId}:${w.deviceId}` === key)) {
        return prev.map((w) =>
          `${w.trackId}:${w.deviceId}` === key ? { ...w, z } : w,
        );
      }
      const width = Math.min(deviceWindowWidth(devId), Math.max(320, window.innerWidth - 16));
      const offset = (prev.length % 6) * 26;
      const x = Math.max(
        8,
        Math.min(
          window.innerWidth - width - 8,
          Math.round((window.innerWidth - width) / 2) + offset,
        ),
      );
      const y = Math.max(54, Math.min(window.innerHeight - 200, 84 + offset));
      return [...prev, { trackId, deviceId: devId, x, y, z }];
    });
  };

  const focusFloatingWindow = (trackId: TrackId, deviceId: number) => {
    const key = `${trackId}:${deviceId}`;
    const z = ++nextZRef.current;
    setFloatingWindows((prev) =>
      prev.map((w) => (`${w.trackId}:${w.deviceId}` === key ? { ...w, z } : w)),
    );
  };

  const closeFloatingWindow = (trackId: TrackId, deviceId: number) => {
    setFloatingWindows((prev) =>
      prev.filter((w) => !(w.trackId === trackId && w.deviceId === deviceId)),
    );
  };

  const openSuitePlugin = (instanceId: PluginInstanceId) => {
    setMenu(null);
    setAddMenu(null);
    const trackId = track.id;
    const key = `suite:${trackId}:${instanceId}`;
    setFloatingSuiteWindows((prev) => {
      const z = ++nextZRef.current;
      if (prev.some((w) => `suite:${w.trackId}:${w.instanceId}` === key)) {
        return prev.map((w) =>
          `suite:${w.trackId}:${w.instanceId}` === key ? { ...w, z } : w,
        );
      }
      const width = Math.min(540, Math.max(340, window.innerWidth - 16));
      const offset = ((prev.length + floatingWindows.length) % 6) * 26;
      const x = Math.max(
        8,
        Math.min(
          window.innerWidth - width - 8,
          Math.round((window.innerWidth - width) / 2) + offset,
        ),
      );
      const y = Math.max(54, Math.min(window.innerHeight - 240, 84 + offset));
      return [...prev, { trackId, instanceId, x, y, z }];
    });
  };

  const focusSuiteWindow = (trackId: TrackId, instanceId: PluginInstanceId) => {
    const z = ++nextZRef.current;
    setFloatingSuiteWindows((prev) =>
      prev.map((w) =>
        w.trackId === trackId && w.instanceId === instanceId ? { ...w, z } : w,
      ),
    );
  };

  const closeSuiteWindow = (trackId: TrackId, instanceId: PluginInstanceId) => {
    setFloatingSuiteWindows((prev) =>
      prev.filter((w) => !(w.trackId === trackId && w.instanceId === instanceId)),
    );
  };

  const startSuiteDrag = (
    win: FloatingSuiteWindow,
    event: ReactPointerEvent<HTMLDivElement>,
  ) => {
    if ((event.target as HTMLElement).closest("button")) return;
    const key = `suite:${win.trackId}:${win.instanceId}`;
    event.currentTarget.setPointerCapture(event.pointerId);
    dragWindowRef.current = {
      key,
      pointerId: event.pointerId,
      startClientX: event.clientX,
      startClientY: event.clientY,
      startX: win.x,
      startY: win.y,
    };
    event.stopPropagation();
  };

  const moveSuiteDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragWindowRef.current;
    if (!drag || drag.pointerId !== event.pointerId || !drag.key.startsWith("suite:")) return;
    const dx = event.clientX - drag.startClientX;
    const dy = event.clientY - drag.startClientY;
    setFloatingSuiteWindows((prev) =>
      prev.map((w) =>
        `suite:${w.trackId}:${w.instanceId}` === drag.key
          ? {
              ...w,
              x: Math.max(4, Math.min(window.innerWidth - 140, drag.startX + dx)),
              y: Math.max(4, Math.min(window.innerHeight - 36, drag.startY + dy)),
            }
          : w,
      ),
    );
  };

  const startFloatingDrag = (
    win: FloatingPluginWindow,
    event: ReactPointerEvent<HTMLDivElement>,
  ) => {
    if ((event.target as HTMLElement).closest("button")) return;
    const key = `${win.trackId}:${win.deviceId}`;
    event.currentTarget.setPointerCapture(event.pointerId);
    dragWindowRef.current = {
      key,
      pointerId: event.pointerId,
      startClientX: event.clientX,
      startClientY: event.clientY,
      startX: win.x,
      startY: win.y,
    };
    event.stopPropagation();
  };

  const moveFloatingDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragWindowRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const dx = event.clientX - drag.startClientX;
    const dy = event.clientY - drag.startClientY;
    setFloatingWindows((prev) =>
      prev.map((w) =>
        `${w.trackId}:${w.deviceId}` === drag.key
          ? {
              ...w,
              x: Math.max(4, Math.min(window.innerWidth - 140, drag.startX + dx)),
              y: Math.max(4, Math.min(window.innerHeight - 36, drag.startY + dy)),
            }
          : w,
      ),
    );
  };

  const endFloatingDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragWindowRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    dragWindowRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  };

  const setParam = <K extends keyof VocalChainParams>(
    key: K,
    value: VocalChainParams[K],
  ) => {
    onUpdateParams(track.id, { ...p, [key]: value });
  };

  const toggleDev = (devId: number) => {
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? false);
    next[devId] = !next[devId];
    onToggleDevice(track.id, next);
    if (!next[devId]) closeFloatingWindow(track.id, devId);
  };

  const moveMiddle = (pos: number, dir: -1 | 1) => {
    const target = pos + dir;
    if (target < 0 || target >= middleOrder.length) return;
    const next = [...middleOrder];
    [next[pos], next[target]] = [next[target], next[pos]];
    onReorderDevices(track.id, next);
  };

  const dropMiddle = (dragId: number, targetId: number, after: boolean) => {
    if (dragId === targetId) return;
    if (!MIDDLE_IDS.includes(dragId) || !MIDDLE_IDS.includes(targetId)) return;
    const next = [...middleOrder];
    const from = next.indexOf(dragId);
    if (from < 0) return;
    next.splice(from, 1);
    const targetPos = next.indexOf(targetId);
    if (targetPos < 0) return;
    next.splice(targetPos + (after ? 1 : 0), 0, dragId);
    onReorderDevices(track.id, next);
  };

  const removeDevice = (devId: number) => {
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? false);
    next[devId] = false;
    onToggleDevice(track.id, next);
    closeFloatingWindow(track.id, devId);
    const remaining = visibleIds.filter((id) => id !== devId);
    if (selectedDevice === devId && remaining.length > 0) {
      selectDevice(remaining[0]);
    }
  };

  const addDevice = (devId: number) => {
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? false);
    next[devId] = true;
    onToggleDevice(track.id, next);
    selectDevice(devId);
  };

  const replaceDevice = (oldId: number, newId: number) => {
    if (oldId === newId) return;
    const nextEnabled = DEVICE_META.map((d) => track.device_enabled[d.id] ?? false);
    nextEnabled[oldId] = false;
    nextEnabled[newId] = true;
    onToggleDevice(track.id, nextEnabled);
    if (MIDDLE_IDS.includes(oldId) && MIDDLE_IDS.includes(newId)) {
      const nextOrder = [...middleOrder];
      const a = nextOrder.indexOf(oldId);
      const b = nextOrder.indexOf(newId);
      if (a >= 0 && b >= 0) {
        [nextOrder[a], nextOrder[b]] = [nextOrder[b], nextOrder[a]];
        onReorderDevices(track.id, nextOrder);
      }
    }
    closeFloatingWindow(track.id, oldId);
    selectDevice(newId);
    setMenu(null);
  };

  const resetPlugin = (devId: number) => {
    onUpdateParams(track.id, resetDeviceParams(p, devId));
    setMenu(null);
  };

  const applyPreset = (preset: VocalChainParams) => {
    onUpdateParams(track.id, cloneParams(preset));
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2.5 text-xs">
      {/* Header: pistă, add plugin, presets, bypass */}
      <div className="flex shrink-0 flex-wrap items-center gap-2">
        <span className="font-semibold text-[var(--fg)]">
          Chain FX — <span className="text-[var(--acc)]">{track.name}</span> (#{track.id})
        </span>
        <select
          value={track.id}
          onChange={(e) => onSelectTrack(Number(e.target.value))}
          className="daw-input py-0.5 text-[11px]"
          aria-label="Select track"
        >
          {tracks.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name} (#{t.id})
            </option>
          ))}
        </select>
        <button
          className="daw-btn px-2 py-0.5 text-[11px]"
          aria-label="Add plugin"
          onClick={(e) => {
            const r = e.currentTarget.getBoundingClientRect();
            setMenu(null);
            setAddMenu({ x: r.left, y: r.bottom + 4 });
          }}
        >
          <Plus size={12} /> Add Plugin
        </button>
        <div className="ml-auto flex items-center gap-1">
          <button className="daw-btn px-2 py-0.5 text-[11px]" onClick={() => applyPreset(PRESET_NEUTRAL)}>
            Neutral
          </button>
          <button className="daw-btn px-2 py-0.5 text-[11px]" onClick={() => applyPreset(PRESET_VOCAL)}>
            Vocal
          </button>
          <button className="daw-btn px-2 py-0.5 text-[11px]" onClick={() => applyPreset(PRESET_PODCAST)}>
            Podcast
          </button>
          <button
            className="daw-btn px-2 py-0.5 text-[11px]"
            data-danger="true"
            data-active={p.bypass}
            onClick={() => setParam("bypass", !p.bypass)}
            title="Bypass entire FX chain (B)"
          >
            {p.bypass ? "Bypassed" : "A/B Bypass: OFF"}
          </button>
        </div>
      </div>

      {/* Corp: listă verticală plugin-uri (drag & drop) + sumar plugin selectat */}
      <div className="flex min-h-0 flex-1 gap-2.5">
        <div className="glass-deep flex w-64 shrink-0 flex-col gap-0.5 overflow-y-auto rounded p-2">
          {visibleIds.map((devId) => {
            const meta = DEVICE_META[devId];
            const enabled = track.device_enabled[devId] ?? false;
            const isSelected = selectedDevice === devId;
            const orderPos = middleOrder.indexOf(devId);
            const isMiddle = orderPos >= 0;
            const isDropTarget = dropTarget?.devId === devId;
            return (
              <div
                key={devId}
                draggable={isMiddle}
                onDragStart={(e) => {
                  if (!isMiddle) return;
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", String(devId));
                  setDragDev(devId);
                  setMenu(null);
                }}
                onDragOver={(e) => {
                  if (!isMiddle || dragDev === null || dragDev === devId) return;
                  if (!MIDDLE_IDS.includes(dragDev)) return;
                  e.preventDefault();
                  e.dataTransfer.dropEffect = "move";
                  const rect = e.currentTarget.getBoundingClientRect();
                  const after = e.clientY > rect.top + rect.height / 2;
                  setDropTarget({ devId, after });
                }}
                onDragLeave={() => {
                  setDropTarget((prev) => (prev?.devId === devId ? null : prev));
                }}
                onDrop={(e) => {
                  if (dragDev === null) return;
                  e.preventDefault();
                  const rect = e.currentTarget.getBoundingClientRect();
                  const after = e.clientY > rect.top + rect.height / 2;
                  dropMiddle(dragDev, devId, after);
                  setDragDev(null);
                  setDropTarget(null);
                }}
                onDragEnd={() => {
                  setDragDev(null);
                  setDropTarget(null);
                }}
                onClick={() => openPlugin(devId)}
                className={`relative flex cursor-pointer items-center justify-between gap-1 rounded border px-2 py-1 transition-colors ${
                  isSelected
                    ? "border-[var(--acc)] bg-[var(--acc-soft)] text-[var(--fg)]"
                    : "border-transparent text-[var(--fg-2)] hover:bg-[var(--glass-hover)]"
                } ${isDropTarget ? (dropTarget?.after ? "border-b-2 border-b-[var(--acc)]" : "border-t-2 border-t-[var(--acc)]") : ""}`}
              >
                <div className="flex min-w-0 items-center gap-1.5">
                  {isMiddle ? (
                    <span
                      className="cursor-grab text-[var(--fg-muted)] active:cursor-grabbing"
                      title="Drag to reorder"
                      aria-label={`Drag ${meta.name}`}
                    >
                      <GripVertical size={13} />
                    </span>
                  ) : (
                    <span className="w-[13px] shrink-0" />
                  )}
                  <button
                    className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-sm border ${
                      enabled
                        ? "border-[var(--acc)] bg-[var(--acc-soft)] text-[var(--acc)]"
                        : "border-[var(--edge)] text-[var(--fg-muted)]"
                    }`}
                    onClick={(e) => {
                      e.stopPropagation();
                      toggleDev(devId);
                    }}
                    title={enabled ? `Disable ${meta.name}` : `Enable ${meta.name}`}
                    aria-label={`Toggle ${meta.name}`}
                  >
                    <Power size={10} />
                  </button>
                  <div className="min-w-0">
                    <div className={`truncate font-medium ${!enabled ? "opacity-50" : ""}`}>
                      {meta.name}
                    </div>
                    <div className="truncate text-[10px] text-[var(--fg-muted)]">
                      {meta.subtitle}
                    </div>
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-0.5">
                  {isMiddle && (
                    <>
                      <button
                        className="rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--glass-deep)] hover:text-[var(--fg)] disabled:opacity-30"
                        disabled={orderPos === 0}
                        onClick={(e) => {
                          e.stopPropagation();
                          moveMiddle(orderPos, -1);
                        }}
                        title="Move up in chain"
                        aria-label={`Move ${meta.name} up`}
                      >
                        <ArrowUp size={10} />
                      </button>
                      <button
                        className="rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--glass-deep)] hover:text-[var(--fg)] disabled:opacity-30"
                        disabled={orderPos === middleOrder.length - 1}
                        onClick={(e) => {
                          e.stopPropagation();
                          moveMiddle(orderPos, 1);
                        }}
                        title="Move down in chain"
                        aria-label={`Move ${meta.name} down`}
                      >
                        <ArrowDown size={10} />
                      </button>
                    </>
                  )}
                  <button
                    className="rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--glass-deep)] hover:text-[var(--fg)]"
                    onClick={(e) => {
                      e.stopPropagation();
                      const r = e.currentTarget.getBoundingClientRect();
                      setAddMenu(null);
                      setMenu(
                        menu?.devId === devId
                          ? null
                          : {
                              devId,
                              x: Math.max(8, Math.min(window.innerWidth - 240, r.right - 232)),
                              y: Math.max(8, Math.min(window.innerHeight - 260, r.bottom + 4)),
                            },
                      );
                    }}
                    title="Plugin options"
                    aria-label={`Options for ${meta.name}`}
                  >
                    <ChevronDown size={12} />
                  </button>
                </div>
              </div>
            );
          })}
          {visibleIds.length === 0 && (track.plugins?.length ?? 0) === 0 && (
            <p className="text-[10px] text-[var(--fg-muted)]">
              Chain is empty — add a plugin from “+ Add Plugin”.
            </p>
          )}
          {(track.plugins?.length ?? 0) > 0 && (
            <div className="mt-1 flex flex-col gap-1 border-t border-[var(--edge)] pt-1.5">
              <span className="px-1 text-[9px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                0xide Plugin Suite ({track.plugins?.length ?? 0}/16)
              </span>
              {(track.plugins ?? []).map((inst) => {
                const desc = pluginCatalog.find((d) => d.kind === inst.kind);
                const label = desc?.name ?? `Plugin #${inst.kind}`;
                const category = desc?.category ?? "FX";
                return (
                  <div
                    key={inst.id}
                    draggable
                    onDragStart={(e) => {
                      setDragSuiteId(inst.id);
                      e.dataTransfer.effectAllowed = "move";
                      e.dataTransfer.setData("text/plain", String(inst.id));
                    }}
                    onDragOver={(e) => {
                      if (dragSuiteId !== null && dragSuiteId !== inst.id) {
                        e.preventDefault();
                      }
                    }}
                    onDrop={(e) => {
                      e.preventDefault();
                      if (dragSuiteId === null || dragSuiteId === inst.id) return;
                      const ids = (track.plugins ?? []).map((x) => x.id);
                      const from = ids.indexOf(dragSuiteId);
                      const to = ids.indexOf(inst.id);
                      if (from >= 0 && to >= 0) {
                        ids.splice(from, 1);
                        ids.splice(to, 0, dragSuiteId);
                        onReorderPlugins?.(track.id, ids);
                      }
                      setDragSuiteId(null);
                    }}
                    onDragEnd={() => setDragSuiteId(null)}
                    onClick={() => openSuitePlugin(inst.id)}
                    className={`group flex cursor-pointer items-center gap-1.5 rounded border px-1.5 py-1 text-[11px] transition-colors ${
                      inst.enabled
                        ? "border-[var(--edge)] bg-[var(--glass)] hover:border-[var(--acc)]"
                        : "border-transparent bg-[var(--glass-deep)] opacity-55 hover:opacity-80"
                    }`}
                  >
                    <GripVertical size={11} className="shrink-0 cursor-grab text-[var(--fg-muted)]" />
                    <button
                      type="button"
                      className={`rounded p-0.5 ${
                        inst.enabled ? "text-[var(--acc)]" : "text-[var(--fg-muted)]"
                      }`}
                      title={inst.enabled ? "Bypass plugin" : "Enable plugin"}
                      aria-label={`Toggle ${label}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        onTogglePlugin?.(track.id, inst.id, !inst.enabled);
                      }}
                    >
                      <Power size={11} />
                    </button>
                    <span className="min-w-0 flex-1 truncate font-medium text-[var(--fg)]">
                      {label}
                    </span>
                    <span className="rounded bg-[var(--glass-deep)] px-1 py-0 text-[9px] text-[var(--fg-muted)]">
                      {category}
                    </span>
                    <button
                      type="button"
                      className="rounded p-0.5 text-[var(--fg-muted)] hover:text-[var(--negative)]"
                      title={`Remove ${label}`}
                      aria-label={`Remove ${label}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        closeSuiteWindow(track.id, inst.id);
                        onRemovePlugin?.(track.id, inst.id);
                      }}
                    >
                      <Trash2 size={11} />
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* Mixer combinat (FL Studio style) sau sumar plugin */}
        {mixerSlot ? (
          <div className="glass-deep flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded">
            {mixerSlot}
          </div>
        ) : (
        <div className="glass-deep flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-y-auto rounded p-2.5">
          <div className="flex items-center justify-between gap-2 border-b border-[var(--edge)] pb-1.5">
            <div className="flex min-w-0 items-center gap-2">
              <span className="font-semibold text-[var(--fg)]">{selectedMeta.name}</span>
              <span className="truncate text-[11px] text-[var(--fg-muted)]">
                {selectedMeta.subtitle}
              </span>
              <span
                className={`rounded border px-1.5 py-0 text-[10px] ${
                  selectedEnabled
                    ? "border-[var(--acc)] text-[var(--acc)]"
                    : "border-[var(--edge)] text-[var(--fg-muted)]"
                }`}
              >
                {selectedEnabled ? "Enabled" : "Bypassed"}
              </span>
            </div>
            <button
              className="daw-btn px-2 py-0.5 text-[11px]"
              data-active="true"
              onClick={() => openPlugin(selectedDevice)}
            >
              Open plugin
            </button>
          </div>
          <ul className="m-0 flex list-none flex-col gap-1 p-0 font-mono-num text-[11px] text-[var(--fg-2)]">
            {describeParams(selectedDevice, p).map((line) => (
              <li key={line} className="rounded bg-[var(--glass-deep)] px-2 py-1">
                {line}
              </li>
            ))}
          </ul>
          <p className="mt-auto text-[10px] leading-relaxed text-[var(--fg-muted)]">
            Click a plugin in the chain to open its floating window (you can keep working in
            the main app). Drag the ⋮⋮ handle for drag &amp; drop or use the ↑/↓ arrows.
            The ▾ chevron on each plugin has Reset, Delete and Replace.
          </p>
        </div>
        )}
      </div>

      {/* Meniul chevronului (Reset / Delete / Replace) */}
      {menu &&
        createPortal(
          <>
            <div
              className="fixed inset-0 z-40"
              onPointerDown={() => setMenu(null)}
              onClick={() => setMenu(null)}
            />
            <div
              className="glass-panel fixed z-50 w-56 rounded border border-[var(--edge)] p-1 text-[11px] shadow-xl"
              style={{ left: menu.x, top: menu.y }}
              role="menu"
              aria-label={`Options for ${DEVICE_META[menu.devId].name}`}
            >
              <div className="px-2 py-1 font-semibold text-[var(--fg)]">
                {DEVICE_META[menu.devId].name}
              </div>
              <button
                className="flex w-full items-center gap-2 rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)]"
                onClick={() => openPlugin(menu.devId)}
              >
                Open plugin
              </button>
              <button
                className="flex w-full items-center gap-2 rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)]"
                onClick={() => resetPlugin(menu.devId)}
              >
                <RotateCcw size={12} /> Reset plugin
              </button>
              <button
                className="flex w-full items-center gap-2 rounded px-2 py-1 text-left text-[var(--negative)] hover:bg-[var(--glass-hover)]"
                onClick={() => {
                  const id = menu.devId;
                  setMenu(null);
                  removeDevice(id);
                }}
              >
                <Trash2 size={12} /> Delete (remove from chain)
              </button>
              <div className="my-1 border-t border-[var(--edge)]" />
              <div className="px-2 py-0.5 text-[10px] text-[var(--fg-muted)]">
                Replace with…
              </div>
              <div className="grid grid-cols-2 gap-0.5">
                {DEVICE_META.filter((d) => d.id !== menu.devId).map((d) => (
                  <button
                    key={d.id}
                    className="rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)]"
                    onClick={() => replaceDevice(menu.devId, d.id)}
                  >
                    {d.name}
                  </button>
                ))}
              </div>
            </div>
          </>,
          document.body,
        )}

      {/* Meniul Add Plugin */}
      {addMenu &&
        createPortal(
          <>
            <div
              className="fixed inset-0 z-40"
              onPointerDown={() => setAddMenu(null)}
              onClick={() => setAddMenu(null)}
            />
            <div
              className="glass-panel fixed z-50 flex max-h-[380px] w-64 flex-col rounded border border-[var(--edge)] p-1.5 text-[11px] shadow-xl"
              style={{
                left: Math.max(8, Math.min(window.innerWidth - 268, addMenu.x)),
                top: Math.max(8, Math.min(window.innerHeight - 390, addMenu.y)),
              }}
              role="menu"
              aria-label="Add plugin"
            >
              <input
                type="text"
                value={suiteSearch}
                onChange={(e) => setSuiteSearch(e.target.value)}
                placeholder="Search plugins..."
                autoFocus
                className="mb-1.5 h-6 w-full rounded border border-[var(--edge)] bg-[var(--glass-deep)] px-2 text-[11px] text-[var(--fg)] outline-none focus:border-[var(--acc)]"
              />
              <div className="min-h-0 flex-1 overflow-y-auto pr-0.5">
                {(() => {
                  const q = suiteSearch.trim().toLowerCase();
                  const filteredStock = DEVICE_META.filter(
                    (d) => !q || d.name.toLowerCase().includes(q) || d.subtitle.toLowerCase().includes(q),
                  );
                  const filteredSuite = pluginCatalog.filter(
                    (d) =>
                      !q ||
                      d.name.toLowerCase().includes(q) ||
                      d.category.toLowerCase().includes(q) ||
                      d.description.toLowerCase().includes(q),
                  );
                  const categories = Array.from(new Set(filteredSuite.map((d) => d.category)));
                  const rackFull = (track.plugins?.length ?? 0) >= 16;
                  return (
                    <>
                      {filteredStock.length > 0 && (
                        <div className="mb-1.5">
                          <div className="px-2 py-0.5 text-[9px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                            Stock Chain
                          </div>
                          {filteredStock.map((d) => {
                            const isVisible = visibleIds.includes(d.id);
                            return (
                              <button
                                key={d.id}
                                className="flex w-full items-center justify-between rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)] disabled:opacity-40"
                                disabled={isVisible}
                                onClick={() => {
                                  setAddMenu(null);
                                  setSuiteSearch("");
                                  addDevice(d.id);
                                }}
                              >
                                <span>
                                  {d.name}{" "}
                                  <span className="text-[10px] text-[var(--fg-muted)]">{d.subtitle}</span>
                                </span>
                                {isVisible ? <span className="text-[10px]">✓</span> : null}
                              </button>
                            );
                          })}
                        </div>
                      )}
                      {categories.map((cat) => (
                        <div key={cat} className="mb-1.5">
                          <div className="px-2 py-0.5 text-[9px] font-semibold uppercase tracking-wider text-[var(--acc)]">
                            {cat}
                          </div>
                          {filteredSuite
                            .filter((d) => d.category === cat)
                            .map((d) => (
                              <button
                                key={d.kind}
                                disabled={rackFull}
                                title={d.description}
                                className="flex w-full items-center justify-between rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)] disabled:opacity-40"
                                onClick={() => {
                                  setAddMenu(null);
                                  setSuiteSearch("");
                                  onAddPlugin?.(track.id, d.kind, defaultParamsForDescriptor(d));
                                }}
                              >
                                <span className="truncate">{d.name}</span>
                                <span className="text-[9px] text-[var(--fg-muted)]">Suite</span>
                              </button>
                            ))}
                        </div>
                      ))}
                    </>
                  );
                })()}
              </div>
            </div>
          </>,
          document.body,
        )}

      {/* Ferestre plutitoare in-app (stil FL Studio), non-modale și mereu deasupra UI-ului */}
      {floatingWindows.length > 0 &&
        createPortal(
          <>
            {floatingWindows.map((win) => {
              const winTrack = tracks.find((t) => t.id === win.trackId);
              if (!winTrack) return null;
              const meta = DEVICE_META[win.deviceId] ?? DEVICE_META[2];
              const key = `${win.trackId}:${win.deviceId}`;
              const enabled = winTrack.device_enabled[win.deviceId] ?? false;
              const width = Math.min(
                deviceWindowWidth(win.deviceId),
                Math.max(320, window.innerWidth - 16),
              );
              const band = selectedBandByWindow[key] ?? 0;
              return (
                <div
                  key={key}
                  role="dialog"
                  aria-label={`${meta.name} — ${winTrack.name}`}
                  className="plugin-window glass-panel fixed flex max-h-[calc(100vh-16px)] flex-col gap-2 overflow-hidden rounded-xl p-2.5 text-xs"
                  style={{ left: win.x, top: win.y, width, zIndex: win.z }}
                  onPointerDown={() => focusFloatingWindow(win.trackId, win.deviceId)}
                >
                  <div
                    className="flex shrink-0 cursor-grab touch-none select-none items-center gap-2 border-b border-[var(--edge)] pb-1.5 active:cursor-grabbing"
                    onPointerDown={(e) => startFloatingDrag(win, e)}
                    onPointerMove={moveFloatingDrag}
                    onPointerUp={endFloatingDrag}
                    onPointerCancel={endFloatingDrag}
                  >
                    <span className="font-semibold text-[var(--fg)]">{meta.name}</span>
                    <span className="text-[11px] text-[var(--fg-muted)]">{meta.subtitle}</span>
                    <span className="font-mono-num text-[10px] text-[var(--fg-2)]">
                      {winTrack.name} (#{winTrack.id})
                    </span>
                    <div className="ml-auto flex items-center gap-1">
                      <button
                        className="daw-btn px-2 py-0.5 text-[11px]"
                        data-active={enabled}
                        onClick={(e) => {
                          e.stopPropagation();
                          const next = DEVICE_META.map(
                            (d) => winTrack.device_enabled[d.id] ?? false,
                          );
                          next[win.deviceId] = !next[win.deviceId];
                          onToggleDevice(win.trackId, next);
                        }}
                      >
                        {enabled ? "Enabled" : "Bypassed"}
                      </button>
                      <button
                        className="daw-btn px-2 py-0.5 text-[11px]"
                        title="Reset plugin to defaults"
                        onClick={(e) => {
                          e.stopPropagation();
                          onUpdateParams(
                            win.trackId,
                            resetDeviceParams(winTrack.params, win.deviceId),
                          );
                        }}
                      >
                        <RotateCcw size={12} /> Reset
                      </button>
                      <button
                        className="daw-btn px-1.5 py-0.5"
                        onClick={() => closeFloatingWindow(win.trackId, win.deviceId)}
                        aria-label={`Close ${meta.name}`}
                      >
                        <X size={14} />
                      </button>
                    </div>
                  </div>
                  <div className="min-h-0 flex-1 overflow-y-auto">
                    <PluginEditor
                      track={winTrack}
                      deviceId={win.deviceId}
                      params={winTrack.params}
                      onChangeParams={(next) => onUpdateParams(win.trackId, next)}
                      selectedBand={band}
                      onSelectBand={(index) =>
                        setSelectedBandByWindow((prev) => ({ ...prev, [key]: index }))
                      }
                    />
                  </div>
                </div>
              );
            })}
          </>,
          document.body,
        )}
      {/* Ferestre plutitoare pentru 0xide Plugin Suite */}
      {floatingSuiteWindows.length > 0 &&
        createPortal(
          <>
            {floatingSuiteWindows.map((win) => {
              const winTrack = tracks.find((t) => t.id === win.trackId);
              const inst = winTrack?.plugins?.find((x) => x.id === win.instanceId);
              if (!winTrack || !inst) return null;
              const desc = pluginCatalog.find((d) => d.kind === inst.kind);
              if (!desc) return null;
              const key = `suite:${win.trackId}:${win.instanceId}`;
              const width = Math.min(540, Math.max(340, window.innerWidth - 16));
              return (
                <div
                  key={key}
                  role="dialog"
                  aria-label={`${desc.name} — ${winTrack.name}`}
                  className="plugin-window glass-panel fixed flex max-h-[calc(100vh-16px)] flex-col overflow-hidden rounded-xl text-xs"
                  style={{ left: win.x, top: win.y, width, zIndex: win.z }}
                  onPointerDown={() => focusSuiteWindow(win.trackId, win.instanceId)}
                >
                  <div
                    className="flex shrink-0 cursor-grab touch-none select-none items-center gap-2 border-b border-[var(--edge)] px-3 py-2 active:cursor-grabbing"
                    onPointerDown={(e) => startSuiteDrag(win, e)}
                    onPointerMove={moveSuiteDrag}
                    onPointerUp={endFloatingDrag}
                    onPointerCancel={endFloatingDrag}
                  >
                    <span className="font-semibold text-[var(--fg)]">{desc.name}</span>
                    <span className="rounded bg-[var(--glass-deep)] px-1.5 py-0.5 text-[10px] text-[var(--acc)]">
                      {desc.category}
                    </span>
                    <span className="font-mono-num text-[10px] text-[var(--fg-2)]">
                      {winTrack.name} (#{winTrack.id})
                    </span>
                    <div className="ml-auto flex items-center gap-1">
                      <button
                        className="daw-btn px-2 py-0.5 text-[11px]"
                        data-active={inst.enabled}
                        onClick={(e) => {
                          e.stopPropagation();
                          onTogglePlugin?.(win.trackId, win.instanceId, !inst.enabled);
                        }}
                      >
                        {inst.enabled ? "Enabled" : "Bypassed"}
                      </button>
                      <button
                        className="daw-btn px-1.5 py-0.5"
                        onClick={() => closeSuiteWindow(win.trackId, win.instanceId)}
                        aria-label={`Close ${desc.name}`}
                      >
                        <X size={14} />
                      </button>
                    </div>
                  </div>
                  <div className="min-h-0 flex-1 overflow-y-auto">
                    <PluginInstanceEditor
                      trackId={win.trackId}
                      instance={inst}
                      descriptor={desc}
                      onUpdateParams={(next) =>
                        onUpdatePluginParams?.(win.trackId, win.instanceId, next)
                      }
                      onReset={() => onResetPlugin?.(win.trackId, win.instanceId)}
                    />
                  </div>
                </div>
              );
            })}
          </>,
          document.body,
        )}
    </div>
  );
}
