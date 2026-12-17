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
import type { TrackId, TrackSnapshot, VocalChainParams } from "../lib/ipc";
import { PluginEditor } from "./PluginEditor";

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
  mixerSlot?: ReactNode;
}

export function Rack({
  track,
  tracks,
  onSelectTrack,
  onUpdateParams,
  onToggleDevice,
  onReorderDevices,
  mixerSlot,
}: RackProps) {
  const [selectedDeviceByTrack, setSelectedDeviceByTrack] = useState<Record<TrackId, number>>({});
  const [removedByTrack, setRemovedByTrack] = useState<Record<TrackId, number[]>>({});
  const [menu, setMenu] = useState<{ devId: number; x: number; y: number } | null>(null);
  const [addMenu, setAddMenu] = useState<{ x: number; y: number } | null>(null);
  const [dragDev, setDragDev] = useState<number | null>(null);
  const [dropTarget, setDropTarget] = useState<{ devId: number; after: boolean } | null>(null);
  const [floatingWindows, setFloatingWindows] = useState<FloatingPluginWindow[]>([]);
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
        Selectează o pistă pentru a edita lanțul FX.
      </div>
    );
  }

  const p = track.params;
  const removed = removedByTrack[track.id] ?? [];
  const visibleIds = [...middleOrder, 5, 6].filter((id) => !removed.includes(id));
  const selectedDevice = selectedDeviceByTrack[track.id] ?? visibleIds[0] ?? 2;
  const selectedMeta = DEVICE_META[selectedDevice] ?? DEVICE_META[2];
  const selectedEnabled = track.device_enabled[selectedDevice] ?? true;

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
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
    next[devId] = !next[devId];
    onToggleDevice(track.id, next);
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
    if (!removed.includes(devId)) {
      setRemovedByTrack((prev) => ({
        ...prev,
        [track.id]: [...(prev[track.id] ?? []), devId],
      }));
    }
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
    next[devId] = false;
    onToggleDevice(track.id, next);
    closeFloatingWindow(track.id, devId);
    const remaining = visibleIds.filter((id) => id !== devId);
    if (selectedDevice === devId && remaining.length > 0) {
      selectDevice(remaining[0]);
    }
  };

  const addDevice = (devId: number) => {
    setRemovedByTrack((prev) => ({
      ...prev,
      [track.id]: (prev[track.id] ?? []).filter((id) => id !== devId),
    }));
    const next = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
    next[devId] = true;
    onToggleDevice(track.id, next);
    selectDevice(devId);
  };

  const replaceDevice = (oldId: number, newId: number) => {
    if (oldId === newId) return;
    const nextEnabled = DEVICE_META.map((d) => track.device_enabled[d.id] ?? true);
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
    setRemovedByTrack((prev) => {
      const current = prev[track.id] ?? [];
      const withOld = current.includes(oldId) ? current : [...current, oldId];
      return { ...prev, [track.id]: withOld.filter((id) => id !== newId) };
    });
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
          aria-label="Selectează pista"
        >
          {tracks.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name} (#{t.id})
            </option>
          ))}
        </select>
        <button
          className="daw-btn px-2 py-0.5 text-[11px]"
          aria-label="Adaugă plugin"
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
            title="Bypass întreg lanțul FX (B)"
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
            const enabled = track.device_enabled[devId] ?? true;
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
                      title="Trage pentru a reordona"
                      aria-label={`Trage ${meta.name}`}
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
                    title={enabled ? `Oprește ${meta.name}` : `Pornește ${meta.name}`}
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
                        title="Mută mai sus în lanț"
                        aria-label={`Mută ${meta.name} mai sus`}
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
                        title="Mută mai jos în lanț"
                        aria-label={`Mută ${meta.name} mai jos`}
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
                    title="Opțiuni plugin"
                    aria-label={`Opțiuni ${meta.name}`}
                  >
                    <ChevronDown size={12} />
                  </button>
                </div>
              </div>
            );
          })}
          {visibleIds.length === 0 && (
            <p className="text-[10px] text-[var(--fg-muted)]">
              Lanțul e gol — adaugă un plugin din „+ Add Plugin”.
            </p>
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
              Deschide fereastra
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
            Click pe un plugin din lanț → se deschide fereastra lui proprie (poți lucra în
            continuare în aplicația principală). Trage de mânerul ⋮⋮ pentru drag &amp; drop sau
            folosește săgețile ↑/↓. Chevronul ▾ de pe fiecare plugin are Reset, Delete și
            Replace.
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
              aria-label={`Opțiuni ${DEVICE_META[menu.devId].name}`}
            >
              <div className="px-2 py-1 font-semibold text-[var(--fg)]">
                {DEVICE_META[menu.devId].name}
              </div>
              <button
                className="flex w-full items-center gap-2 rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)]"
                onClick={() => openPlugin(menu.devId)}
              >
                Deschide fereastra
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
                <Trash2 size={12} /> Delete (scoate din lanț)
              </button>
              <div className="my-1 border-t border-[var(--edge)]" />
              <div className="px-2 py-0.5 text-[10px] text-[var(--fg-muted)]">
                Înlocuiește cu…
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
              className="glass-panel fixed z-50 w-56 rounded border border-[var(--edge)] p-1 text-[11px] shadow-xl"
              style={{
                left: Math.max(8, Math.min(window.innerWidth - 240, addMenu.x)),
                top: Math.max(8, Math.min(window.innerHeight - 280, addMenu.y)),
              }}
              role="menu"
              aria-label="Adaugă plugin"
            >
              <div className="px-2 py-1 font-semibold text-[var(--fg)]">Adaugă plugin</div>
              {DEVICE_META.map((d) => {
                const isVisible = visibleIds.includes(d.id);
                const enabled = track.device_enabled[d.id] ?? true;
                return (
                  <button
                    key={d.id}
                    className="flex w-full items-center justify-between rounded px-2 py-1 text-left hover:bg-[var(--glass-hover)] disabled:opacity-40"
                    disabled={isVisible && enabled}
                    onClick={() => {
                      setAddMenu(null);
                      addDevice(d.id);
                    }}
                  >
                    <span>
                      {d.name}{" "}
                      <span className="text-[10px] text-[var(--fg-muted)]">{d.subtitle}</span>
                    </span>
                    {isVisible && enabled ? <span className="text-[10px]">✓</span> : null}
                  </button>
                );
              })}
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
              const enabled = winTrack.device_enabled[win.deviceId] ?? true;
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
                            (d) => winTrack.device_enabled[d.id] ?? true,
                          );
                          next[win.deviceId] = !next[win.deviceId];
                          onToggleDevice(win.trackId, next);
                        }}
                      >
                        {enabled ? "Enabled" : "Bypassed"}
                      </button>
                      <button
                        className="daw-btn px-2 py-0.5 text-[11px]"
                        title="Resetează pluginul la valorile implicite"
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
                        aria-label={`Închide ${meta.name}`}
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
    </div>
  );
}
