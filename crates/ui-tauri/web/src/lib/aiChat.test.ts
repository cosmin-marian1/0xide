import { describe, expect, it } from "vitest";
import { chatActionLabel, chatActionsToCommands } from "./aiChat";
import { defaultVocalChainParams, type TrackSnapshot } from "./ipc";

function track(id: number, name = `Track ${id}`): TrackSnapshot {
  return {
    id,
    name,
    kind: id === 0 ? "Audio" : "Vocal",
    clips: [],
    params: defaultVocalChainParams(),
    order: [0, 1, 2, 3, 4],
    device_enabled: [true, true, true, true, true, true, true],
    gain: 1,
    reverb_send: 0,
    delay_send: 0,
    enabled: true,
    mute: false,
    solo: false,
  };
}

describe("chat actions to engine commands", () => {
  it("merges chain patches into one full params command", () => {
    const tracks = [track(0), track(1)];
    const { commands, rejected } = chatActionsToCommands(
      [
        { op: "set_track_name", track: 0, name: "Beat" },
        { op: "set_chain_params", track: 0, params: { hpf_hz: 95, comp_ratio: 3.5 } },
        { op: "set_eq_band", track: 0, band: 0, gain_db: 2.5 },
        { op: "set_track_gain_db", track: 0, gain_db: -1.5 },
        { op: "set_track_send", track: 1, bus: "Reverb", amount: 0.2 },
      ],
      tracks,
    );
    expect(rejected).toEqual([]);
    expect(commands[0]).toEqual({ SetTrackName: [0, "Beat"] });
    expect(commands[1]).toEqual({ SetTrackGainDb: [0, -1.5] });
    expect(commands[2]).toEqual({ SetTrackSend: [1, "Reverb", 0.2] });
    const paramsCommand = commands[3];
    if (typeof paramsCommand !== "object" || !("SetTrackParams" in paramsCommand)) {
      throw new Error("expected SetTrackParams command");
    }
    const [trackId, params] = paramsCommand.SetTrackParams;
    expect(trackId).toBe(0);
    expect(params.hpf_hz).toBe(95);
    expect(params.comp_ratio).toBe(3.5);
    expect(params.eq_bands[0].gain_db).toBe(2.5);
    expect(commands).toHaveLength(4);
  });

  it("allocates ids for added tracks and maps clip actions", () => {
    const tracks = [track(0), track(1)];
    const { commands, rejected } = chatActionsToCommands(
      [
        { op: "add_track", name: "Keys", kind: "Vocal" },
        { op: "set_bpm", bpm: 120 },
        { op: "split_clip", track: 0, clip: 4, at_sec: 2.5 },
        { op: "trim_clip", track: 0, start_sec: 1, end_sec: 8 },
        { op: "delete_clip_range", track: 1, start_sec: 2, end_sec: 3 },
        { op: "move_clip", clip: 4, target_track: 1, start_sec: 0 },
        { op: "set_order", track: 0, order: [2, 0, 1, 3, 4] },
        { op: "set_device_enabled", track: 0, device_enabled: [true, false, true, true, true, true, true] },
      ],
      tracks,
    );
    expect(rejected).toEqual([]);
    expect(commands).toEqual([
      { AddTrack: { id: 2, name: "Keys", kind: "Vocal" } },
      { SetTempo: 120 },
      { SplitClip: { track: 0, clip: 4, at_sec: 2.5 } },
      { SetClipTrim: [0, 1, 8] },
      { DeleteClipRange: [1, 2, 3] },
      { MoveClip: { clip: 4, target_track: 1, start_sec: 0 } },
      { SetTrackOrder: [0, [2, 0, 1, 3, 4]] },
      { SetTrackDeviceEnabled: [0, [true, false, true, true, true, true, true]] },
    ]);
  });

  it("rejects unknown tracks and malformed eq patches locally", () => {
    const { commands, rejected } = chatActionsToCommands(
      [
        { op: "set_track_gain_db", track: 9, gain_db: -3 },
        { op: "set_chain_params", track: 0, params: { eq_bands: [] } },
      ],
      [track(0)],
    );
    expect(commands).toEqual([]);
    expect(rejected.length).toBe(2);
  });

  it("produces readable action labels", () => {
    expect(chatActionLabel({ op: "set_bpm", bpm: 120 })).toBe("Tempo → 120 BPM");
    expect(chatActionLabel({ op: "set_track_gain_db", track: 0, gain_db: -1.5 })).toBe(
      "Track #0: Gain → -1.5 dB",
    );
  });
});
