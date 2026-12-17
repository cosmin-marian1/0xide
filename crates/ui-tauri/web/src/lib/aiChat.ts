import { clampVocalParams } from "./ai";
import {
  defaultVocalChainParams,
  type ChainParamsPatch,
  type ChatAction,
  type EqBand,
  type EqBandPatch,
  type EngineCommand,
  type TrackId,
  type TrackSnapshot,
  type VocalChainParams,
} from "./ipc";

export interface ChatCommandsResult {
  commands: EngineCommand[];
  rejected: string[];
}

function mergeBand(current: EqBand, patch: EqBandPatch): EqBand {
  return {
    freq_hz: patch.freq_hz ?? current.freq_hz,
    gain_db: patch.gain_db ?? current.gain_db,
    q: patch.q ?? current.q,
    enabled: patch.enabled ?? current.enabled,
  };
}

function mergeParamsPatch(
  current: VocalChainParams,
  patch: ChainParamsPatch,
): VocalChainParams {
  const eq_bands =
    patch.eq_bands == null
      ? current.eq_bands.map((band) => ({ ...band }))
      : patch.eq_bands.map((band, index) => mergeBand(current.eq_bands[index], band));
  return {
    bypass: patch.bypass ?? current.bypass,
    hpf_hz: patch.hpf_hz ?? current.hpf_hz,
    gate_thresh_db: patch.gate_thresh_db ?? current.gate_thresh_db,
    eq_bands,
    deess_freq_hz: patch.deess_freq_hz ?? current.deess_freq_hz,
    deess_thresh_db: patch.deess_thresh_db ?? current.deess_thresh_db,
    comp_thresh_db: patch.comp_thresh_db ?? current.comp_thresh_db,
    comp_ratio: patch.comp_ratio ?? current.comp_ratio,
    comp_attack_ms: patch.comp_attack_ms ?? current.comp_attack_ms,
    comp_release_ms: patch.comp_release_ms ?? current.comp_release_ms,
    comp_makeup_db: patch.comp_makeup_db ?? current.comp_makeup_db,
    sat_drive: patch.sat_drive ?? current.sat_drive,
    sat_mix: patch.sat_mix ?? current.sat_mix,
    limiter_ceiling_db: patch.limiter_ceiling_db ?? current.limiter_ceiling_db,
  };
}

function cloneParams(params: VocalChainParams): VocalChainParams {
  return {
    ...params,
    eq_bands: params.eq_bands.map((band) => ({ ...band })),
  };
}

export function chatActionsToCommands(
  actions: ChatAction[],
  tracks: TrackSnapshot[],
): ChatCommandsResult {
  const commands: EngineCommand[] = [];
  const rejected: string[] = [];
  let nextId = tracks.reduce((max, track) => Math.max(max, track.id), -1) + 1;
  const trackIds = new Set(tracks.map((track) => track.id));
  const paramsByTrack = new Map<TrackId, VocalChainParams>();
  const touchedParams = new Set<TrackId>();
  for (const track of tracks) paramsByTrack.set(track.id, cloneParams(track.params));

  const requireTrack = (track: TrackId): boolean => {
    if (trackIds.has(track)) return true;
    rejected.push(`Unknown track #${track}`);
    return false;
  };
  const updateParams = (
    track: TrackId,
    merge: (current: VocalChainParams) => VocalChainParams,
  ) => {
    const current = paramsByTrack.get(track);
    if (!current) {
      rejected.push(`Unknown track #${track}`);
      return;
    }
    const next = clampVocalParams(merge(current));
    paramsByTrack.set(track, next);
    touchedParams.add(track);
  };

  for (const action of actions) {
    switch (action.op) {
      case "set_bpm":
        commands.push({ SetTempo: action.bpm });
        break;
      case "add_track": {
        if (trackIds.size >= 16) {
          rejected.push("Track limit reached");
          break;
        }
        const id = nextId++;
        trackIds.add(id);
        paramsByTrack.set(id, defaultVocalChainParams());
        commands.push({ AddTrack: { id, name: action.name, kind: action.kind } });
        break;
      }
      case "remove_track":
        if (!requireTrack(action.track)) break;
        trackIds.delete(action.track);
        paramsByTrack.delete(action.track);
        touchedParams.delete(action.track);
        commands.push({ RemoveTrack: action.track });
        break;
      case "set_track_name":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackName: [action.track, action.name] });
        break;
      case "set_track_kind":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackKind: [action.track, action.kind] });
        break;
      case "set_track_enabled":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackEnabled: [action.track, action.enabled] });
        break;
      case "set_track_mute":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackMute: [action.track, action.mute] });
        break;
      case "set_track_solo":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackSolo: [action.track, action.solo] });
        break;
      case "set_track_gain_db":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackGainDb: [action.track, action.gain_db] });
        break;
      case "set_track_send":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackSend: [action.track, action.bus, action.amount] });
        break;
      case "set_chain_params":
        if (!requireTrack(action.track)) break;
        if (!action.params) {
          rejected.push("set_chain_params: missing params object");
          break;
        }
        if (action.params.eq_bands != null && action.params.eq_bands.length !== 6) {
          rejected.push("set_chain_params: eq_bands must contain exactly 6 entries");
          break;
        }
        updateParams(action.track, (current) => mergeParamsPatch(current, action.params));
        break;
      case "set_eq_band":
        if (!requireTrack(action.track)) break;
        if (!Number.isInteger(action.band) || action.band < 0 || action.band > 5) {
          rejected.push(`set_eq_band: invalid band ${action.band}`);
          break;
        }
        updateParams(action.track, (current) => ({
          ...current,
          eq_bands: current.eq_bands.map((band, index) =>
            index === action.band
              ? mergeBand(band, {
                  freq_hz: action.freq_hz,
                  gain_db: action.gain_db,
                  q: action.q,
                  enabled: action.enabled,
                })
              : { ...band },
          ),
        }));
        break;
      case "set_order":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackOrder: [action.track, action.order] });
        break;
      case "set_device_enabled":
        if (!requireTrack(action.track)) break;
        commands.push({ SetTrackDeviceEnabled: [action.track, action.device_enabled] });
        break;
      case "load_clip":
        if (!requireTrack(action.track)) break;
        commands.push({ LoadClip: [action.track, action.path] });
        break;
      case "clear_clip":
        if (!requireTrack(action.track)) break;
        commands.push({ ClearClip: action.track });
        break;
      case "split_clip":
        if (!requireTrack(action.track)) break;
        commands.push({
          SplitClip: { track: action.track, clip: action.clip, at_sec: action.at_sec },
        });
        break;
      case "move_clip":
        if (!requireTrack(action.target_track)) break;
        commands.push({
          MoveClip: {
            clip: action.clip,
            target_track: action.target_track,
            start_sec: action.start_sec,
          },
        });
        break;
      case "trim_clip":
        if (!requireTrack(action.track)) break;
        commands.push({ SetClipTrim: [action.track, action.start_sec, action.end_sec] });
        break;
      case "delete_clip_range":
        if (!requireTrack(action.track)) break;
        commands.push({
          DeleteClipRange: [action.track, action.start_sec, action.end_sec],
        });
        break;
      case "add_plugin": {
        if (!requireTrack(action.track)) break;
        const maxInst = tracks.reduce(
          (acc, t) => Math.max(acc, ...(t.plugins ?? []).map((p) => p.id)),
          0,
        );
        const newInstId = maxInst + commands.length + 1;
        commands.push({
          AddPlugin: {
            track: action.track,
            id: newInstId,
            kind: action.kind,
            params: action.params ?? [],
          },
        });
        break;
      }
      case "remove_plugin":
        if (!requireTrack(action.track)) break;
        commands.push({
          RemovePlugin: { track: action.track, instance: action.instance },
        });
        break;
      case "reorder_plugins":
        if (!requireTrack(action.track)) break;
        commands.push({
          ReorderPlugins: { track: action.track, order: action.order },
        });
        break;
      case "set_plugin_enabled":
        if (!requireTrack(action.track)) break;
        commands.push({
          SetPluginEnabled: {
            track: action.track,
            instance: action.instance,
            enabled: action.enabled,
          },
        });
        break;
      case "set_plugin_params":
        if (!requireTrack(action.track)) break;
        commands.push({
          SetPluginParams: {
            track: action.track,
            instance: action.instance,
            params: action.params,
          },
        });
        break;
      case "reset_plugin":
        if (!requireTrack(action.track)) break;
        commands.push({
          ResetPlugin: { track: action.track, instance: action.instance },
        });
        break;
      default:
        rejected.push(`Unsupported action: ${JSON.stringify(action)}`);
    }
  }
  for (const track of tracks) {
    if (!touchedParams.has(track.id) || !trackIds.has(track.id)) continue;
    const params = paramsByTrack.get(track.id);
    if (params) commands.push({ SetTrackParams: [track.id, params] });
  }
  return { commands, rejected };
}

export function chatActionLabel(action: ChatAction): string {
  const pct = (value: number) => `${Math.round(value * 100)}%`;
  const fixed = (value: number, digits = 1) => value.toFixed(digits);
  switch (action.op) {
    case "set_bpm":
      return `Tempo → ${fixed(action.bpm, 0)} BPM`;
    case "add_track":
      return `Add track "${action.name}" (${action.kind})`;
    case "remove_track":
      return `Remove track #${action.track}`;
    case "set_track_name":
      return `Rename track #${action.track} → "${action.name}"`;
    case "set_track_kind":
      return `Track #${action.track} kind → ${action.kind}`;
    case "set_track_enabled":
      return `Track #${action.track} ${action.enabled ? "enabled" : "disabled"}`;
    case "set_track_mute":
      return `Track #${action.track} mute ${action.mute ? "on" : "off"}`;
    case "set_track_solo":
      return `Track #${action.track} solo ${action.solo ? "on" : "off"}`;
    case "set_track_gain_db":
      return `Track #${action.track}: Gain → ${fixed(action.gain_db)} dB`;
    case "set_track_send":
      return `Track #${action.track}: ${action.bus} send → ${pct(action.amount)}`;
    case "set_chain_params":
      return `Track #${action.track}: FX ${Object.keys(action.params).join(", ")}`;
    case "set_eq_band": {
      const changes = (["freq_hz", "gain_db", "q", "enabled"] as const)
        .filter((key) => action[key] !== undefined)
        .map((key) => `${key} ${String(action[key])}`);
      return `Track #${action.track}: EQ band ${action.band + 1} (${changes.join(", ")})`;
    }
    case "set_order":
      return `Track #${action.track}: FX order → [${action.order.join(",")}]`;
    case "set_device_enabled":
      return `Track #${action.track}: device switches updated`;
    case "load_clip":
      return `Track #${action.track}: load clip ${action.path.split(/[\\/]/).pop() ?? action.path}`;
    case "clear_clip":
      return `Track #${action.track}: clear clip`;
    case "split_clip":
      return `Track #${action.track}: split clip #${action.clip} at ${fixed(action.at_sec, 2)}s`;
    case "move_clip":
      return `Move clip #${action.clip} → track #${action.target_track} @ ${fixed(action.start_sec, 2)}s`;
    case "trim_clip":
      return `Track #${action.track}: trim to ${fixed(action.start_sec, 2)}–${fixed(action.end_sec, 2)}s`;
    case "delete_clip_range":
      return `Track #${action.track}: delete ${fixed(action.start_sec, 2)}–${fixed(action.end_sec, 2)}s`;
    case "add_plugin":
      return `Track #${action.track}: add plugin kind #${action.kind}`;
    case "remove_plugin":
      return `Track #${action.track}: remove plugin #${action.instance}`;
    case "reorder_plugins":
      return `Track #${action.track}: reorder plugins [${action.order.join(", ")}]`;
    case "set_plugin_enabled":
      return `Track #${action.track}: ${action.enabled ? "enable" : "bypass"} plugin #${action.instance}`;
    case "set_plugin_params":
      return `Track #${action.track}: update plugin #${action.instance} params`;
    case "reset_plugin":
      return `Track #${action.track}: reset plugin #${action.instance}`;
  }
}
