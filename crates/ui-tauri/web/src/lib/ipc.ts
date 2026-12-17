import { invoke } from "@tauri-apps/api/core";

export type TrackId = number;
export type ClipId = number;
export type PluginInstanceId = number;
export type TrackKind = "Audio" | "Vocal";
export type AuxBus = "Reverb" | "Delay";
export type Provider = "Ollama" | "OpenAiCompatible";
export type PluginParamTaper = "linear" | "log" | "discrete";

export interface PluginParamDescriptor {
  key: string;
  name: string;
  unit: string;
  min: number;
  max: number;
  default: number;
  taper: PluginParamTaper;
  description: string;
}

export interface PluginDescriptor {
  kind: number;
  name: string;
  category: string;
  params: PluginParamDescriptor[];
  description: string;
  use_cases: string;
}

export interface PluginInstanceSettings {
  id: PluginInstanceId;
  kind: number;
  enabled: boolean;
  params: number[];
}

export interface PluginMeter {
  id: PluginInstanceId;
  active: boolean;
  gain_reduction_db: number;
  input_peak: number;
  output_peak: number;
  value_a: number;
  value_b: number;
  value_c: number;
  value_d: number;
}

export interface EqBand {
  freq_hz: number;
  gain_db: number;
  q: number;
  enabled: boolean;
}

export interface VocalChainParams {
  bypass: boolean;
  hpf_hz: number;
  gate_thresh_db: number;
  eq_bands: EqBand[];
  deess_freq_hz: number;
  deess_thresh_db: number;
  comp_thresh_db: number;
  comp_ratio: number;
  comp_attack_ms: number;
  comp_release_ms: number;
  comp_makeup_db: number;
  sat_drive: number;
  sat_mix: number;
  limiter_ceiling_db: number;
}

export interface TrackMeter {
  id: TrackId;
  peak_l: number;
  peak_r: number;
  peak_hold: number;
}

export interface MeterSnapshot {
  vocal_peak_l: number;
  vocal_peak_r: number;
  beat_peak_l: number;
  beat_peak_r: number;
  comp_gr_db: number;
  playhead_sec: number;
  is_playing: boolean;
  is_recording: boolean;
  tracks: TrackMeter[];
  track_count: number;
  recording_truncated: boolean;
  recording_error: boolean;
}

export interface WaveformPeaks {
  track: TrackId;
  peaks: number[];
  len: number;
  frames_per_peak: number;
  frame_count: number;
  sample_rate: number;
  done: boolean;
}

export interface ClipSnapshot {
  id: ClipId;
  start_sec: number;
  dur_sec: number;
  name: string;
}

export interface UiClip extends ClipSnapshot {
  peaks: number[];
}

export interface TrackSnapshot {
  id: TrackId;
  name: string;
  kind: TrackKind;
  clips: ClipSnapshot[];
  params: VocalChainParams;
  order: number[];
  device_enabled: boolean[];
  plugins?: PluginInstanceSettings[];
  gain: number;
  reverb_send: number;
  delay_send: number;
  enabled: boolean;
  mute: boolean;
  solo: boolean;
}

export interface ProjectSnapshot {
  bpm: number;
  tracks: TrackSnapshot[];
}

export interface AudioAnalysisReport {
  sample_rate: number;
  duration_sec: number;
  integrated_lufs: number;
  true_peak_db: number;
  rms_db: number;
  crest_factor_db: number;
  noise_floor_db: number;
  band_sub_db: number;
  band_mud_db: number;
  band_boxy_db: number;
  band_presence_db: number;
  band_sibilance_db: number;
  band_air_db: number;
}

export interface AiEngineerRequest {
  provider: Provider;
  base_url: string | null;
  api_key: string | null;
  model: string;
  user_prompt: string;
  current_params: VocalChainParams;
  analysis: AudioAnalysisReport;
}

export interface AiEngineerResponse {
  suggested_params: VocalChainParams;
  explanation: string;
}

export type EngineCommand =
  | "Play"
  | "Stop"
  | "Undo"
  | "Redo"
  | "BeginUndoGroup"
  | "EndUndoGroup"
  | "StartRecord"
  | "StopRecord"
  | { Seek: number }
  | { SetTempo: number }
  | { StartTrackRecord: TrackId }
  | { SetInputMonitoring: boolean }
  | { LoadBeat: string }
  | { UpdateVocalParams: VocalChainParams }
  | { SetBeatGainDb: number }
  | { SetVocalGainDb: number }
  | { ExportWav: string }
  | { AddTrack: { id: TrackId; name: string; kind: TrackKind } }
  | { SetTrackKind: [TrackId, TrackKind] }
  | { RemoveTrack: TrackId }
  | { LoadClip: [TrackId, string] }
  | { ClearClip: TrackId }
  | { SplitClip: { track: TrackId; clip: ClipId; at_sec: number } }
  | { MoveClip: { clip: ClipId; target_track: TrackId; start_sec: number } }
  | { SetClipTrim: [TrackId, number, number] }
  | { DeleteClipRange: [TrackId, number, number] }
  | { SetTrackEnabled: [TrackId, boolean] }
  | { SetTrackName: [TrackId, string] }
  | { SetTrackGainDb: [TrackId, number] }
  | { SetTrackSend: [TrackId, AuxBus, number] }
  | { SetTrackMute: [TrackId, boolean] }
  | { SetTrackSolo: [TrackId, boolean] }
  | { SetTrackParams: [TrackId, VocalChainParams] }
  | { SetTrackOrder: [TrackId, number[]] }
  | { SetTrackDeviceEnabled: [TrackId, boolean[]] }
  | {
      AddPlugin: {
        track: TrackId;
        id: PluginInstanceId;
        kind: number;
        params: number[];
      };
    }
  | { RemovePlugin: { track: TrackId; instance: PluginInstanceId } }
  | { ReorderPlugins: { track: TrackId; order: PluginInstanceId[] } }
  | {
      SetPluginEnabled: {
        track: TrackId;
        instance: PluginInstanceId;
        enabled: boolean;
      };
    }
  | {
      SetPluginParams: {
        track: TrackId;
        instance: PluginInstanceId;
        params: number[];
      };
    }
  | { ResetPlugin: { track: TrackId; instance: PluginInstanceId } };

export function defaultVocalChainParams(): VocalChainParams {
  return {
    bypass: false,
    hpf_hz: 20.0,
    gate_thresh_db: -60.0,
    eq_bands: [250, 500, 1000, 2500, 5000, 10000].map((freq_hz) => ({
      freq_hz,
      gain_db: 0.0,
      q: 1.0,
      enabled: true,
    })),
    deess_freq_hz: 6500.0,
    deess_thresh_db: 0.0,
    comp_thresh_db: -18.0,
    comp_ratio: 2.0,
    comp_attack_ms: 10.0,
    comp_release_ms: 100.0,
    comp_makeup_db: 0.0,
    sat_drive: 0.0,
    sat_mix: 0.0,
    limiter_ceiling_db: -1.0,
  };
}

export function defaultMeterSnapshot(): MeterSnapshot {
  return {
    vocal_peak_l: 0,
    vocal_peak_r: 0,
    beat_peak_l: 0,
    beat_peak_r: 0,
    comp_gr_db: 0,
    playhead_sec: 0,
    is_playing: false,
    is_recording: false,
    tracks: Array.from({ length: 16 }, (_, i) => ({
      id: i,
      peak_l: 0,
      peak_r: 0,
      peak_hold: 0,
    })),
    track_count: 2,
    recording_truncated: false,
    recording_error: false,
  };
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function sendCommand(cmd: EngineCommand): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("send_command", { cmd });
}

export async function fetchMeters(): Promise<MeterSnapshot> {
  if (!isTauriRuntime()) return defaultMeterSnapshot();
  return invoke<MeterSnapshot>("meters");
}

export async function fetchLiveSpectrum(): Promise<number[]> {
  if (!isTauriRuntime()) return new Array(64).fill(0);
  return invoke<number[]>("live_spectrum");
}

export async function fetchLiveWaveform(): Promise<WaveformPeaks | null> {
  if (!isTauriRuntime()) return null;
  return invoke<WaveformPeaks | null>("live_waveform");
}

export async function fetchClipWaveform(
  track: TrackId,
): Promise<[number, number[]] | null> {
  if (!isTauriRuntime()) return null;
  return invoke<[number, number[]] | null>("clip_waveform", { track });
}

export async function fetchTrackClips(track: TrackId): Promise<UiClip[] | null> {
  if (!isTauriRuntime()) return null;
  return invoke<UiClip[] | null>("track_clips", { track });
}

export async function fetchProjectSnapshot(): Promise<ProjectSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return invoke<ProjectSnapshot | null>("project_snapshot");
}

export async function fetchPluginCatalog(): Promise<PluginDescriptor[] | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<PluginDescriptor[]>("plugin_catalog");
  } catch {
    return null;
  }
}

export async function fetchPluginMeters(track: TrackId): Promise<PluginMeter[]> {
  if (!isTauriRuntime()) return [];
  try {
    return await invoke<PluginMeter[]>("plugin_meters", { track });
  } catch {
    return [];
  }
}

/** Deschide editorul pluginului într-o fereastră Tauri proprie (sau fereastră de browser în dev). */
export async function openPluginWindow(
  track: TrackId,
  device: number,
  title: string,
): Promise<void> {
  if (!isTauriRuntime()) {
    const [width, height] =
      device === 2
        ? [660, 380]
        : device === 4
          ? [540, 230]
          : device === 3 || device === 5
            ? [480, 220]
            : [420, 190];
    window.open(
      `/?plugin=${device}&track=${track}`,
      `plugin-${track}-${device}`,
      `popup=yes,width=${width},height=${height}`,
    );
    return;
  }
  await invoke<void>("open_plugin_window", { track, device, title });
}

export async function fetchAnalysisInput(
  track: TrackId,
): Promise<[number, number[]]> {
  if (!isTauriRuntime()) return [48000, []];
  return invoke<[number, number[]]>("analysis_input", { track });
}

export async function analyzeTrack(
  track: TrackId,
): Promise<AudioAnalysisReport> {
  if (!isTauriRuntime()) {
    return {
      sample_rate: 48000,
      duration_sec: 10,
      integrated_lufs: -18,
      true_peak_db: -2,
      rms_db: -20,
      crest_factor_db: 14,
      noise_floor_db: -64,
      band_sub_db: -38,
      band_mud_db: -24,
      band_boxy_db: -26,
      band_presence_db: -22,
      band_sibilance_db: -28,
      band_air_db: -32,
    };
  }
  return invoke<AudioAnalysisReport>("analyze_track", { track });
}

export async function saveProject(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("save_project", { path });
}

export async function loadProject(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("load_project", { path });
}

export interface AudioFileEntry {
  name: string;
  path: string;
}

export async function listAudioFiles(
  directory: string,
): Promise<AudioFileEntry[]> {
  if (!isTauriRuntime()) {
    return [
      { name: "trap_beat_140.wav", path: `${directory}/trap_beat_140.wav` },
      { name: "lofi_chords_88.wav", path: `${directory}/lofi_chords_88.wav` },
      { name: "vocal_take_01.wav", path: `${directory}/vocal_take_01.wav` },
      { name: "vocal_adlib_02.wav", path: `${directory}/vocal_adlib_02.wav` },
      { name: "808_sub_c.wav", path: `${directory}/808_sub_c.wav` },
    ];
  }
  return invoke<AudioFileEntry[]>("list_audio_files", { directory });
}

export async function previewAudio(path: string): Promise<ArrayBuffer> {
  if (!isTauriRuntime()) return new ArrayBuffer(0);
  return invoke<ArrayBuffer>("preview_audio", { path });
}

export async function autosaveProject(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("autosave_project", { path });
}

export async function recoveryAvailable(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("recovery_available");
}

export async function writeRecovery(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("write_recovery");
}

export async function restoreRecovery(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("restore_recovery");
}

export function linearToDb(lin: number): number {
  if (!Number.isFinite(lin) || lin <= 1e-3) return -60;
  return Math.max(-60, Math.min(12, 20 * Math.log10(lin)));
}

export function dbToLinear(db: number): number {
  if (!Number.isFinite(db) || db <= -60) return 0;
  return Math.pow(10, Math.min(12, db) / 20);
}

export interface DialogFilter {
  name: string;
  extensions: string[];
}

export async function openFileDialog(
  title: string,
  filters: DialogFilter[],
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return window.prompt(title, "project.0x");
  }
  const res = await invoke<string | string[] | null>("plugin:dialog|open", {
    options: { title, multiple: false, directory: false, filters },
  });
  return Array.isArray(res) ? (res[0] ?? null) : res;
}

export async function openFolderDialog(title: string): Promise<string | null> {
  if (!isTauriRuntime()) {
    return window.prompt(title, ".");
  }
  const res = await invoke<string | string[] | null>("plugin:dialog|open", {
    options: { title, multiple: false, directory: true },
  });
  return Array.isArray(res) ? (res[0] ?? null) : res;
}

export async function saveFileDialog(
  title: string,
  defaultPath: string,
  filters: DialogFilter[],
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return window.prompt(title, defaultPath);
  }
  return invoke<string | null>("plugin:dialog|save", {
    options: { title, defaultPath, filters },
  });
}

export interface EqResponseCurve {
  frequencies_hz: number[];
  gain_db: number[];
  sample_rate: number;
}

export async function fetchEqResponse(
  params: VocalChainParams,
  enabled: boolean,
): Promise<EqResponseCurve> {
  if (!isTauriRuntime()) {
    const frequencies_hz = Array.from({ length: 161 }, (_, i) =>
      20 * Math.pow(1000, i / 160),
    );
    const gain_db = frequencies_hz.map((f) => {
      if (!enabled || params.bypass) return 0;
      let sum = 0;
      for (const b of params.eq_bands) {
        if (!b.enabled || Math.abs(b.gain_db) < 0.01) continue;
        const dist = Math.log2(f / Math.max(20, b.freq_hz)) * Math.max(0.5, b.q);
        sum += b.gain_db * Math.exp(-dist * dist * 1.4);
      }
      return Math.max(-18, Math.min(18, sum));
    });
    return { frequencies_hz, gain_db, sample_rate: 48000 };
  }
  return invoke<EqResponseCurve>("eq_response", { params, enabled });
}

export async function dismissRecovery(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("dismiss_recovery");
}

export interface TrackAnalysisEntry {
  track_id: TrackId;
  name: string;
  kind: TrackKind;
  gain_db: number;
  reverb_send: number;
  delay_send: number;
  params: VocalChainParams;
  order: number[];
  device_enabled: boolean[];
  analysis: AudioAnalysisReport;
}

export type MixActionOp =
  | { op: "SetChainParams"; value: VocalChainParams }
  | { op: "SetGainDb"; value: number }
  | { op: "SetSend"; value: { bus: AuxBus; amount: number } }
  | { op: "SetOrder"; value: number[] }
  | { op: "SetDeviceEnabled"; value: boolean[] };

export type MixAction = MixActionOp & {
  track: TrackId;
  reason: string;
};

export interface AiMixRequest {
  provider: Provider;
  base_url: string | null;
  api_key: string | null;
  model: string;
  user_prompt: string;
  tracks: TrackAnalysisEntry[];
  mix_analysis: AudioAnalysisReport;
}

export interface AiMixResponse {
  actions: MixAction[];
  rejected: string[];
  summary: string;
}

export type ChatRole = "user" | "assistant";

export interface AiChatMessage {
  role: ChatRole;
  content: string;
}

export interface ProjectClipContext {
  id: ClipId;
  name: string;
  start_sec: number;
  dur_sec: number;
}

export interface ProjectTrackContext {
  id: TrackId;
  name: string;
  kind: TrackKind;
  enabled: boolean;
  mute: boolean;
  solo: boolean;
  gain_db: number;
  reverb_send: number;
  delay_send: number;
  params: VocalChainParams;
  order: number[];
  device_enabled: boolean[];
  plugins?: PluginInstanceSettings[];
  clips: ProjectClipContext[];
  analysis?: AudioAnalysisReport | null;
}

export interface ProjectContext {
  bpm: number;
  tracks: ProjectTrackContext[];
}

export interface EqBandPatch {
  freq_hz?: number;
  gain_db?: number;
  q?: number;
  enabled?: boolean;
}

export interface ChainParamsPatch {
  bypass?: boolean;
  hpf_hz?: number;
  gate_thresh_db?: number;
  eq_bands?: EqBandPatch[];
  deess_freq_hz?: number;
  deess_thresh_db?: number;
  comp_thresh_db?: number;
  comp_ratio?: number;
  comp_attack_ms?: number;
  comp_release_ms?: number;
  comp_makeup_db?: number;
  sat_drive?: number;
  sat_mix?: number;
  limiter_ceiling_db?: number;
}

export type ChatAction =
  | { op: "set_bpm"; bpm: number }
  | { op: "add_track"; name: string; kind: TrackKind }
  | { op: "remove_track"; track: TrackId }
  | { op: "set_track_name"; track: TrackId; name: string }
  | { op: "set_track_kind"; track: TrackId; kind: TrackKind }
  | { op: "set_track_enabled"; track: TrackId; enabled: boolean }
  | { op: "set_track_mute"; track: TrackId; mute: boolean }
  | { op: "set_track_solo"; track: TrackId; solo: boolean }
  | { op: "set_track_gain_db"; track: TrackId; gain_db: number }
  | { op: "set_track_send"; track: TrackId; bus: AuxBus; amount: number }
  | { op: "set_chain_params"; track: TrackId; params: ChainParamsPatch }
  | {
      op: "set_eq_band";
      track: TrackId;
      band: number;
      freq_hz?: number;
      gain_db?: number;
      q?: number;
      enabled?: boolean;
    }
  | { op: "set_order"; track: TrackId; order: number[] }
  | { op: "set_device_enabled"; track: TrackId; device_enabled: boolean[] }
  | { op: "load_clip"; track: TrackId; path: string }
  | { op: "clear_clip"; track: TrackId }
  | { op: "split_clip"; track: TrackId; clip: ClipId; at_sec: number }
  | { op: "move_clip"; clip: ClipId; target_track: TrackId; start_sec: number }
  | { op: "trim_clip"; track: TrackId; start_sec: number; end_sec: number }
  | { op: "delete_clip_range"; track: TrackId; start_sec: number; end_sec: number }
  | { op: "add_plugin"; track: TrackId; kind: number; params?: number[] }
  | { op: "remove_plugin"; track: TrackId; instance: PluginInstanceId }
  | { op: "reorder_plugins"; track: TrackId; order: PluginInstanceId[] }
  | { op: "set_plugin_enabled"; track: TrackId; instance: PluginInstanceId; enabled: boolean }
  | { op: "set_plugin_params"; track: TrackId; instance: PluginInstanceId; params: number[] }
  | { op: "reset_plugin"; track: TrackId; instance: PluginInstanceId };

export interface AiChatRequest {
  provider: Provider;
  base_url: string | null;
  api_key: string | null;
  model: string;
  messages: AiChatMessage[];
  project: ProjectContext;
}

export interface AiChatResponse {
  reply: string;
  actions: ChatAction[];
  rejected: string[];
}

export async function runAiChat(req: AiChatRequest): Promise<AiChatResponse> {
  if (!isTauriRuntime()) {
    return {
      reply:
        "Offline preview: the chat is connected in the Tauri app. I can edit tempo, tracks, chain parameters, sends, devices and clips there.",
      actions: [],
      rejected: [],
    };
  }
  return invoke<AiChatResponse>("ai_chat", { req });
}

export async function runAiMixFull(req: AiMixRequest): Promise<AiMixResponse> {
  if (!isTauriRuntime()) {
    const actions: MixAction[] = req.tracks.flatMap((t): MixAction[] => {
      if (t.kind === "Vocal") {
        return [
          {
            track: t.track_id,
            op: "SetChainParams",
            value: {
              ...t.params,
              hpf_hz: Math.max(t.params.hpf_hz, 85),
              comp_thresh_db: -20,
              comp_ratio: 3.0,
            },
            reason: `Vocal cleanup & leveling for ${t.name}`,
          },
          {
            track: t.track_id,
            op: "SetSend",
            value: { bus: "Reverb", amount: 0.14 },
            reason: "Subtle vocal room depth",
          },
        ];
      }
      return [
        {
          track: t.track_id,
          op: "SetGainDb",
          value: Math.max(-60, t.gain_db - 1.5),
          reason: `Create headroom on ${t.name}`,
        },
      ];
    });
    return {
      actions,
      rejected: [],
      summary: "Offline full-mix preview suggestions.",
    };
  }
  return invoke<AiMixResponse>("ai_mix_full", { req });
}

export async function runAiMix(
  req: AiEngineerRequest,
): Promise<AiEngineerResponse> {
  if (!isTauriRuntime()) {
    const suggested = {
      ...req.current_params,
      hpf_hz: Math.max(req.current_params.hpf_hz, 85),
      comp_thresh_db: -20,
      comp_ratio: 3.2,
      comp_makeup_db: 2.0,
      sat_drive: 0.18,
      sat_mix: 0.25,
    };
    return {
      suggested_params: suggested,
      explanation:
        "Offline preview: HPF 85 Hz to clean the low end, 3.2:1 compression with +2 dB makeup and light saturation.",
    };
  }
  return invoke<AiEngineerResponse>("ai_mix", { req });
}
