import type { PluginDescriptor, PluginParamDescriptor } from "./ipc";

export const PLUGIN_PRESETS_STORAGE_KEY = "0xide-plugin-presets-v1";

export interface PluginUserPreset {
  name: string;
  params: number[];
}

export const FALLBACK_PLUGIN_CATALOG: PluginDescriptor[] = [
  {
    kind: 100,
    name: "Pitch Correct",
    category: "Pitch",
    description: "Real-time monophonic vocal pitch correction with formant preservation.",
    use_cases: "Lead vocals, rap/trap tuning, subtle pitch tightening",
    params: [
      { key: "root_note", name: "Root Note", unit: "", min: 0, max: 11, default: 0, taper: "discrete", description: "Scale root note (C..B)" },
      { key: "scale", name: "Scale", unit: "", min: 0, max: 3, default: 0, taper: "discrete", description: "0=Chromatic, 1=Major, 2=Minor, 3=Custom" },
      { key: "retune_ms", name: "Retune Speed", unit: "ms", min: 0, max: 200, default: 25, taper: "log", description: "Correction speed (0 ms = robotic)" },
      { key: "humanize", name: "Humanize", unit: "%", min: 0, max: 100, default: 20, taper: "linear", description: "Preserve natural pitch drift on sustained notes" },
      { key: "strength", name: "Strength", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Overall pitch correction amount" },
      { key: "formant_shift", name: "Formant Shift", unit: "st", min: -12, max: 12, default: 0, taper: "linear", description: "Independent formant shift in semitones" },
      { key: "mix", name: "Mix", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 101,
    name: "Pressure5",
    category: "Dynamics",
    description: "Aggressive upfront character compressor (Airwindows MIT port).",
    use_cases: "Rap/trap vocals, punchy upfront lead",
    params: [
      { key: "pressure", name: "Pressure", unit: "%", min: 0, max: 100, default: 25, taper: "linear", description: "Compression amount" },
      { key: "speed", name: "Speed", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Attack/release speed" },
      { key: "mewiness", name: "Mewiness", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Nonlinear character curve" },
      { key: "paw_claw", name: "Paw/Claw", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Transient vs sustain emphasis" },
      { key: "output", name: "Output", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Output level" },
      { key: "mix", name: "Dry/Wet", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Parallel mix" },
    ],
  },
  {
    kind: 102,
    name: "VariMu",
    category: "Dynamics",
    description: "Smooth analog vari-mu leveling compressor (Airwindows MIT port).",
    use_cases: "Smooth vocal leveling, glue",
    params: [
      { key: "intensity", name: "Intensity", unit: "%", min: 0, max: 100, default: 20, taper: "linear", description: "Compression intensity" },
      { key: "speed", name: "Speed", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Recovery speed" },
      { key: "output", name: "Output", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Output gain" },
      { key: "mix", name: "Dry/Wet", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 103,
    name: "ButterComp2",
    category: "Dynamics",
    description: "Transparent smooth bipolar compressor (Airwindows MIT port).",
    use_cases: "Serial vocal compression, transparent control",
    params: [
      { key: "compress", name: "Compress", unit: "%", min: 0, max: 100, default: 20, taper: "linear", description: "Compression depth" },
      { key: "output", name: "Output", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Output makeup" },
      { key: "mix", name: "Dry/Wet", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 104,
    name: "DeBess",
    category: "Dynamics",
    description: "Specialized sibilance & harsh consonant de-esser (Airwindows MIT port).",
    use_cases: "Taming harsh S/T/SH sounds without dulling air",
    params: [
      { key: "intense", name: "Intense", unit: "%", min: 0, max: 100, default: 30, taper: "linear", description: "De-essing intensity" },
      { key: "sharp", name: "Sharp", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Sibilance detection sharpness" },
      { key: "depth", name: "Depth", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Maximum attenuation depth" },
      { key: "filter", name: "Filter", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Sibilance frequency focus" },
      { key: "sense", name: "Sense", unit: "", min: 0, max: 1, default: 0, taper: "discrete", description: "0=Normal, 1=Monitor sibilance" },
    ],
  },
  {
    kind: 105,
    name: "Compresaturator",
    category: "Dynamics",
    description: "Combined compressor and harmonic saturator (Airwindows MIT port).",
    use_cases: "Dense energetic vocals, parallel vocal grit",
    params: [
      { key: "drive", name: "Drive", unit: "%", min: 0, max: 100, default: 30, taper: "linear", description: "Input drive into saturation" },
      { key: "clamp", name: "Clamp", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Peak clamping threshold" },
      { key: "expand", name: "Expand", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Dynamic expansion/release" },
      { key: "output", name: "Output", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Output level" },
      { key: "mix", name: "Dry/Wet", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 106,
    name: "Multiband Comp",
    category: "Dynamics",
    description: "4-band Linkwitz-Riley dynamic frequency compressor.",
    use_cases: "Controlling vocal mud, harshness, and dynamic balance",
    params: [
      { key: "xover1_hz", name: "Xover 1", unit: "Hz", min: 60, max: 500, default: 180, taper: "log", description: "Low / Low-Mid crossover" },
      { key: "xover2_hz", name: "Xover 2", unit: "Hz", min: 400, max: 3000, default: 1200, taper: "log", description: "Low-Mid / High-Mid crossover" },
      { key: "xover3_hz", name: "Xover 3", unit: "Hz", min: 2500, max: 12000, default: 5500, taper: "log", description: "High-Mid / High crossover" },
      { key: "thresh_db", name: "Threshold", unit: "dB", min: -48, max: 0, default: -18, taper: "linear", description: "Global threshold" },
      { key: "ratio", name: "Ratio", unit: ":1", min: 1, max: 12, default: 3, taper: "linear", description: "Compression ratio" },
      { key: "mix", name: "Mix", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 107,
    name: "PurestDrive",
    category: "Saturation",
    description: "Subtle analog warmth saturation (Airwindows MIT port).",
    use_cases: "Gentle vocal warmth without harsh distortion",
    params: [
      { key: "drive", name: "Drive", unit: "%", min: 0, max: 100, default: 20, taper: "linear", description: "Warmth drive amount" },
    ],
  },
  {
    kind: 108,
    name: "Tube2",
    category: "Saturation",
    description: "Nonlinear vacuum tube warmth and harmonic character (Airwindows MIT port).",
    use_cases: "Rich vocal body, tube color",
    params: [
      { key: "input", name: "Input", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Input trim" },
      { key: "tube", name: "Tube", unit: "%", min: 0, max: 100, default: 30, taper: "linear", description: "Tube saturation depth" },
    ],
  },
  {
    kind: 109,
    name: "ToTape6",
    category: "Saturation",
    description: "Analog tape coloration, saturation, and transient softening (Airwindows MIT port).",
    use_cases: "Tape glue, softening digital harshness",
    params: [
      { key: "input", name: "Input", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Tape input drive" },
      { key: "soften", name: "Soften", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "High-frequency transient softening" },
      { key: "head_bump", name: "Head Bump", unit: "%", min: 0, max: 100, default: 30, taper: "linear", description: "Low-end tape head bump" },
      { key: "flutter", name: "Flutter", unit: "%", min: 0, max: 100, default: 20, taper: "linear", description: "Tape flutter modulation" },
      { key: "output", name: "Output", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Output trim" },
      { key: "mix", name: "Dry/Wet", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 110,
    name: "Density2",
    category: "Saturation",
    description: "Harmonic density and controlled vocal thickening (Airwindows MIT port).",
    use_cases: "Thickening thin vocals, punchy mids",
    params: [
      { key: "density", name: "Density", unit: "%", min: 0, max: 100, default: 25, taper: "linear", description: "Harmonic saturation density" },
      { key: "highpass", name: "Highpass", unit: "%", min: 0, max: 100, default: 0, taper: "linear", description: "Pre-saturation high-pass" },
      { key: "output", name: "Output", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Output level" },
      { key: "mix", name: "Dry/Wet", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 111,
    name: "Spiral2",
    category: "Saturation",
    description: "Smooth nonlinear spiral waveshaping soft clipper (Airwindows MIT port).",
    use_cases: "Musical soft clipping, harmonic sheen",
    params: [
      { key: "input", name: "Input", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Input drive" },
      { key: "highpass", name: "Highpass", unit: "%", min: 0, max: 100, default: 0, taper: "linear", description: "Low-cut before clipping" },
      { key: "presence", name: "Presence", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Presence harmonic contour" },
      { key: "output", name: "Output", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Output level" },
      { key: "mix", name: "Dry/Wet", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 112,
    name: "Air3",
    category: "Tone",
    description: "High-frequency air and openness enhancer (Airwindows MIT port).",
    use_cases: "Adding silky top-end air to vocals",
    params: [
      { key: "air", name: "Air", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Air band boost/cut" },
      { key: "gnd", name: "GND", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Grounding balance" },
    ],
  },
  {
    kind: 113,
    name: "Exciter",
    category: "Tone",
    description: "Harmonic high-frequency exciter for clarity and presence (Airwindows MIT port).",
    use_cases: "Vocal intelligibility, cutting through dense beats",
    params: [
      { key: "freq", name: "Freq", unit: "%", min: 0, max: 100, default: 60, taper: "linear", description: "Excitation frequency focus" },
      { key: "excite", name: "Excite", unit: "%", min: 0, max: 100, default: 25, taper: "linear", description: "Harmonic excitation amount" },
    ],
  },
  {
    kind: 114,
    name: "Baxandall",
    category: "Tone",
    description: "Broad-band musical Bass/Treble shelving EQ (Airwindows MIT port).",
    use_cases: "Broad tonal tilt, warmth and sheen",
    params: [
      { key: "treble", name: "Treble", unit: "dB", min: -15, max: 15, default: 0, taper: "linear", description: "Broad treble shelf" },
      { key: "bass", name: "Bass", unit: "dB", min: -15, max: 15, default: 0, taper: "linear", description: "Broad bass shelf" },
      { key: "output", name: "Output", unit: "dB", min: -12, max: 12, default: 0, taper: "linear", description: "Output trim" },
    ],
  },
  {
    kind: 115,
    name: "kPlate140",
    category: "Spatial",
    description: "Smooth dense vintage plate reverb (Airwindows MIT port).",
    use_cases: "Classic vocal plate space",
    params: [
      { key: "input_pad", name: "Input Pad", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Reverb input level" },
      { key: "damping", name: "Damping", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "High-frequency decay damping" },
      { key: "low_cut", name: "Low Cut", unit: "%", min: 0, max: 100, default: 20, taper: "linear", description: "Low-frequency cut" },
      { key: "predelay", name: "Pre-Delay", unit: "ms", min: 0, max: 200, default: 20, taper: "linear", description: "Pre-delay before reverb tail" },
      { key: "wet", name: "Wet", unit: "%", min: 0, max: 100, default: 25, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 116,
    name: "Verbity2",
    category: "Spatial",
    description: "Dense algorithmic atmospheric reverb (Airwindows MIT port).",
    use_cases: "Lush atmospheric vocals, ad-libs",
    params: [
      { key: "rm_size", name: "Size", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Room size" },
      { key: "swell", name: "Swell", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Decay feedback/swell" },
      { key: "darkness", name: "Darkness", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "High-frequency darkening" },
      { key: "wet", name: "Wet", unit: "%", min: 0, max: 100, default: 25, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 117,
    name: "TapeDelay2",
    category: "Spatial",
    description: "Analog-style tape delay with BPM sync (Airwindows MIT port).",
    use_cases: "Vocal throw delays, rhythmic slapback",
    params: [
      { key: "time", name: "Time", unit: "ms", min: 10, max: 1000, default: 250, taper: "log", description: "Delay time in ms" },
      { key: "regen", name: "Regen", unit: "%", min: 0, max: 95, default: 35, taper: "linear", description: "Feedback regeneration" },
      { key: "freq", name: "Tone", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Tape tone filter" },
      { key: "flutter", name: "Flutter", unit: "%", min: 0, max: 100, default: 25, taper: "linear", description: "Tape flutter" },
      { key: "bpm_sync", name: "BPM Sync", unit: "", min: 0, max: 1, default: 0, taper: "discrete", description: "0=Free ms, 1=Sync to project BPM" },
      { key: "wet", name: "Wet", unit: "%", min: 0, max: 100, default: 25, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 118,
    name: "ChorusEnsemble",
    category: "Spatial",
    description: "Modulated multi-voice chorus for stereo width (Airwindows MIT port).",
    use_cases: "Backing vocals, stereo vocal thickening",
    params: [
      { key: "speed", name: "Speed", unit: "%", min: 0, max: 100, default: 35, taper: "linear", description: "Modulation rate" },
      { key: "range", name: "Range", unit: "%", min: 0, max: 100, default: 40, taper: "linear", description: "Modulation depth" },
      { key: "mix", name: "Dry/Wet", unit: "%", min: 0, max: 100, default: 30, taper: "linear", description: "Wet/dry blend" },
    ],
  },
  {
    kind: 119,
    name: "ADT",
    category: "Spatial",
    description: "Artificial Double Tracking for wide vocal doubles (Airwindows MIT port).",
    use_cases: "Instant stereo vocal doubling without re-recording",
    params: [
      { key: "headroom", name: "Headroom", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Tape saturation headroom" },
      { key: "a_delay", name: "Delay A", unit: "%", min: 0, max: 100, default: 40, taper: "linear", description: "Left/A double delay time" },
      { key: "a_level", name: "Level A", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Left/A double level" },
      { key: "b_delay", name: "Delay B", unit: "%", min: 0, max: 100, default: 60, taper: "linear", description: "Right/B double delay time" },
      { key: "b_level", name: "Level B", unit: "%", min: 0, max: 100, default: 50, taper: "linear", description: "Right/B double level" },
      { key: "output", name: "Output", unit: "%", min: 0, max: 100, default: 100, taper: "linear", description: "Output level" },
    ],
  },
];

export function defaultParamsForDescriptor(desc: PluginDescriptor): number[] {
  return desc.params.map((p) => p.default);
}

export function clampParamValue(param: PluginParamDescriptor, val: number): number {
  if (!Number.isFinite(val)) return param.default;
  const clamped = Math.max(param.min, Math.min(param.max, val));
  return param.taper === "discrete" ? Math.round(clamped) : clamped;
}

export function paramToNormalized(param: PluginParamDescriptor, val: number): number {
  const v = clampParamValue(param, val);
  const span = param.max - param.min;
  if (span <= 0) return 0;
  if (param.taper === "log" && param.min > 0 && param.max > param.min) {
    return Math.log(v / param.min) / Math.log(param.max / param.min);
  }
  return (v - param.min) / span;
}

export function normalizedToParam(param: PluginParamDescriptor, norm: number): number {
  const n = Math.max(0, Math.min(1, Number.isFinite(norm) ? norm : 0));
  if (param.taper === "log" && param.min > 0 && param.max > param.min) {
    return param.min * Math.pow(param.max / param.min, n);
  }
  const raw = param.min + n * (param.max - param.min);
  return param.taper === "discrete" ? Math.round(raw) : raw;
}

export function formatParamValue(param: PluginParamDescriptor, val: number): string {
  const v = clampParamValue(param, val);
  if (param.taper === "discrete") {
    return param.unit ? `${Math.round(v)} ${param.unit}` : `${Math.round(v)}`;
  }
  const decimals = Math.abs(param.max - param.min) >= 100 ? 0 : Math.abs(param.max - param.min) >= 10 ? 1 : 2;
  const numStr = v.toFixed(decimals);
  return param.unit ? `${numStr} ${param.unit}` : numStr;
}

function readAllPresets(): Record<string, PluginUserPreset[]> {
  if (typeof window === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(PLUGIN_PRESETS_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, PluginUserPreset[]>;
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

export function loadUserPresets(kind: number): PluginUserPreset[] {
  const all = readAllPresets();
  const list = all[String(kind)];
  return Array.isArray(list) ? list : [];
}

export function saveUserPreset(kind: number, name: string, params: number[]): PluginUserPreset[] {
  const trimmed = name.trim();
  if (!trimmed) return loadUserPresets(kind);
  const all = readAllPresets();
  const key = String(kind);
  const existing = Array.isArray(all[key]) ? all[key] : [];
  const next = [
    ...existing.filter((p) => p.name !== trimmed),
    { name: trimmed, params: [...params] },
  ];
  all[key] = next;
  try {
    window.localStorage.setItem(PLUGIN_PRESETS_STORAGE_KEY, JSON.stringify(all));
  } catch {
    // ignore storage quota errors
  }
  return next;
}

export function deleteUserPreset(kind: number, name: string): PluginUserPreset[] {
  const all = readAllPresets();
  const key = String(kind);
  const existing = Array.isArray(all[key]) ? all[key] : [];
  const next = existing.filter((p) => p.name !== name);
  all[key] = next;
  try {
    window.localStorage.setItem(PLUGIN_PRESETS_STORAGE_KEY, JSON.stringify(all));
  } catch {
    // ignore storage quota errors
  }
  return next;
}
