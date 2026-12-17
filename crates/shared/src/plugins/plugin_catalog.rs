//! Single source of truth for the 20 ported plugin descriptors.
//!
//! Every plugin instance stores its parameters as `Vec<f32>` in the exact order
//! of its descriptor below. Values are physical units (dB, Hz, ms, %, cents,
//! semitones or discrete enum indices) and are clamped to `[min, max]`.

use crate::plugins::{
    PluginDescriptor, PluginParamDescriptor, MAX_PLUGIN_PARAMS, PLUGIN_KIND_PITCH_CORRECT,
};

pub const PLUGIN_KIND_PRESSURE5: u16 = 101;
pub const PLUGIN_KIND_VARIMU: u16 = 102;
pub const PLUGIN_KIND_BUTTERCOMP2: u16 = 103;
pub const PLUGIN_KIND_DEBESS: u16 = 104;
pub const PLUGIN_KIND_COMPRESATURATOR: u16 = 105;
pub const PLUGIN_KIND_MULTIBAND_COMP: u16 = 106;
pub const PLUGIN_KIND_PURESTDRIVE: u16 = 107;
pub const PLUGIN_KIND_TUBE2: u16 = 108;
pub const PLUGIN_KIND_TOTAPE6: u16 = 109;
pub const PLUGIN_KIND_DENSITY2: u16 = 110;
pub const PLUGIN_KIND_SPIRAL2: u16 = 111;
pub const PLUGIN_KIND_AIR3: u16 = 112;
pub const PLUGIN_KIND_EXCITER: u16 = 113;
pub const PLUGIN_KIND_BAXANDALL: u16 = 114;
pub const PLUGIN_KIND_KPLATE140: u16 = 115;
pub const PLUGIN_KIND_VERBITY2: u16 = 116;
pub const PLUGIN_KIND_TAPEDELAY2: u16 = 117;
pub const PLUGIN_KIND_CHORUSENSEMBLE: u16 = 118;
pub const PLUGIN_KIND_ADT: u16 = 119;

const PITCH_CORRECT_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "key_root",
        name: "Key Root",
        unit: "",
        min: 0.0,
        max: 11.0,
        default: 0.0,
        taper: "discrete",
        description: "Musical key root: 0=C, 1=C#, 2=D, 3=D#, 4=E, 5=F, 6=F#, 7=G, 8=G#, 9=A, 10=A#, 11=B.",
    },
    PluginParamDescriptor {
        key: "scale",
        name: "Scale",
        unit: "",
        min: 0.0,
        max: 3.0,
        default: 1.0,
        taper: "discrete",
        description: "Target scale: 0=Chromatic, 1=Major, 2=Minor, 3=Custom (uses custom_mask).",
    },
    PluginParamDescriptor {
        key: "custom_mask",
        name: "Custom Scale Mask",
        unit: "",
        min: 0.0,
        max: 4095.0,
        default: 0.0,
        taper: "discrete",
        description: "12-bit pitch-class mask used when scale=3 (bit 0 = key root).",
    },
    PluginParamDescriptor {
        key: "retune_speed",
        name: "Retune Speed",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.45,
        taper: "linear",
        description: "How quickly pitch moves to the target note (0 slow and natural, 1 instant).",
    },
    PluginParamDescriptor {
        key: "humanize",
        name: "Humanize",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.15,
        taper: "linear",
        description: "Keeps natural pitch drift and transitions instead of locking rigidly to grid notes.",
    },
    PluginParamDescriptor {
        key: "flex_tune",
        name: "Flex Tune",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.25,
        taper: "linear",
        description: "Allows expressive bends/portamento around the target note before correction.",
    },
    PluginParamDescriptor {
        key: "strength",
        name: "Correction Strength",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        taper: "linear",
        description: "Blends between detected pitch (0) and fully corrected pitch (1).",
    },
    PluginParamDescriptor {
        key: "formant_preserve",
        name: "Formant Preserve",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        taper: "linear",
        description: "Keeps the singer's vocal timbre/formants while shifting pitch (1 = fully preserved).",
    },
    PluginParamDescriptor {
        key: "formant_shift",
        name: "Formant Shift",
        unit: "semitone",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        taper: "linear",
        description: "Independent formant shift in semitones for creative vocal coloration.",
    },
    PluginParamDescriptor {
        key: "vibrato_depth",
        name: "Vibrato Depth",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: "linear",
        description: "Amount of pitch modulation applied by the vibrato generator.",
    },
    PluginParamDescriptor {
        key: "vibrato_rate_hz",
        name: "Vibrato Rate",
        unit: "Hz",
        min: 0.5,
        max: 12.0,
        default: 5.5,
        taper: "log",
        description: "Vibrato oscillator rate in Hz.",
    },
    PluginParamDescriptor {
        key: "range_low_hz",
        name: "Vocal Range Low",
        unit: "Hz",
        min: 60.0,
        max: 1000.0,
        default: 80.0,
        taper: "log",
        description: "Lowest fundamental pitch accepted by the detector.",
    },
    PluginParamDescriptor {
        key: "range_high_hz",
        name: "Vocal Range High",
        unit: "Hz",
        min: 200.0,
        max: 2000.0,
        default: 1000.0,
        taper: "log",
        description: "Highest fundamental pitch accepted by the detector.",
    },
    PluginParamDescriptor {
        key: "mode",
        name: "Mode",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: "discrete",
        description: "0=Natural correction, 1=Robotic hard-tune effect.",
    },
    PluginParamDescriptor {
        key: "consonant_preserve",
        name: "Consonant Preserve",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.75,
        taper: "linear",
        description: "Protects unvoiced consonants and sibilance from pitch shifting artifacts.",
    },
    PluginParamDescriptor {
        key: "latency_mode",
        name: "Latency Mode",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        taper: "discrete",
        description: "0=Best quality (more lookahead), 1=Low latency for live monitoring.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet balance of the pitch-corrected signal.",
    },
];

const PRESSURE5_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "pressure",
        name: "Pressure",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 0.0,
        taper: "linear",
        description: "Compression pressure (original A). 0 = threshold near full scale, 100 = heavy aggressive compression.",
    },
    PluginParamDescriptor {
        key: "speed",
        name: "Speed",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 25.0,
        taper: "linear",
        description: "Release/attack speed set (original B). Lower = slower release, higher = faster clamping.",
    },
    PluginParamDescriptor {
        key: "mewines",
        name: "Mewines",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Character / variable-mu shaping of the compression curve (original C).",
    },
    PluginParamDescriptor {
        key: "paw_claw",
        name: "PawClaw",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Slew-sensitive character amount that makes loud transients react differently (original D).",
    },
    PluginParamDescriptor {
        key: "output",
        name: "Output",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Output gain (original E). 50 = unity gain, 100 = +12 dB drive (squared mapping).",
    },
    PluginParamDescriptor {
        key: "dry_wet",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix before the ClipOnly2 safety clipper (original F).",
    },
];

const VARIMU_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "intensity",
        name: "Intensity",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 0.0,
        taper: "linear",
        description: "Compression depth (original A). Raises the internal threshold scaling: 0 = light, 100 = heavy.",
    },
    PluginParamDescriptor {
        key: "speed",
        name: "Speed",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Release/attack speed set (original B). Higher = faster recovery, lower = longer musical leveling.",
    },
    PluginParamDescriptor {
        key: "output",
        name: "Output",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Output trim (original C). Scales down when the internal end-stage gain would be below unity.",
    },
    PluginParamDescriptor {
        key: "dry_wet",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix (original D).",
    },
];

const BUTTERCOMP2_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "compress",
        name: "Compress",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 0.0,
        taper: "linear",
        description: "Compression amount (original A): input gain up to +14 dB and butter-smooth envelope recovery.",
    },
    PluginParamDescriptor {
        key: "output",
        name: "Output",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Output level (original B). 50 = unity, 100 = +6 dB.",
    },
    PluginParamDescriptor {
        key: "dry_wet",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix (original C).",
    },
];

const DEBESS_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "intense",
        name: "Intense",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 0.0,
        taper: "linear",
        description: "Sibilance detector intensity.",
    },
    PluginParamDescriptor {
        key: "sharp",
        name: "Sharp",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Length of the transient detection window.",
    },
    PluginParamDescriptor {
        key: "depth",
        name: "Depth",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Caps the reduction ratio. Lower values permit more reduction.",
    },
    PluginParamDescriptor {
        key: "filter",
        name: "Filter",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Smoothing for the low-frequency signal that is preserved.",
    },
    PluginParamDescriptor {
        key: "sense",
        name: "Sense",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: "discrete",
        description: "Audition only the signal removed by de-essing.",
    },
];

const COMPRESATURATOR_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "drive_db",
        name: "Drive",
        unit: "dB",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        taper: "linear",
        description: "Input drive before compression and saturation.",
    },
    PluginParamDescriptor {
        key: "clamp",
        name: "Clamp",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Compression strength driven by the saturation overspill.",
    },
    PluginParamDescriptor {
        key: "expand",
        name: "Expand",
        unit: "samples",
        min: 50.0,
        max: 5000.0,
        default: 1250.0,
        taper: "linear",
        description: "Maximum width of the adaptive compression window.",
    },
    PluginParamDescriptor {
        key: "output",
        name: "Output",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Wet output level.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Blend of processed and original signal.",
    },
];

const MULTIBAND_COMP_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "low_crossover_hz",
        name: "Low Crossover",
        unit: "Hz",
        min: 40.0,
        max: 800.0,
        default: 150.0,
        taper: "log",
        description: "Crossover between low and mid bands.",
    },
    PluginParamDescriptor {
        key: "high_crossover_hz",
        name: "High Crossover",
        unit: "Hz",
        min: 800.0,
        max: 16000.0,
        default: 4000.0,
        taper: "log",
        description: "Crossover between mid and high bands.",
    },
    PluginParamDescriptor {
        key: "low_threshold_db",
        name: "Low Threshold",
        unit: "dB",
        min: -48.0,
        max: 0.0,
        default: -24.0,
        taper: "linear",
        description: "Low-band compression threshold.",
    },
    PluginParamDescriptor {
        key: "low_ratio",
        name: "Low Ratio",
        unit: ":1",
        min: 1.0,
        max: 12.0,
        default: 3.0,
        taper: "linear",
        description: "Low-band compression ratio.",
    },
    PluginParamDescriptor {
        key: "low_attack_ms",
        name: "Low Attack",
        unit: "ms",
        min: 0.1,
        max: 200.0,
        default: 15.0,
        taper: "log",
        description: "Low-band detector attack.",
    },
    PluginParamDescriptor {
        key: "low_release_ms",
        name: "Low Release",
        unit: "ms",
        min: 20.0,
        max: 1500.0,
        default: 180.0,
        taper: "log",
        description: "Low-band detector release.",
    },
    PluginParamDescriptor {
        key: "low_makeup_db",
        name: "Low Makeup",
        unit: "dB",
        min: -12.0,
        max: 18.0,
        default: 0.0,
        taper: "linear",
        description: "Low-band make-up gain.",
    },
    PluginParamDescriptor {
        key: "mid_threshold_db",
        name: "Mid Threshold",
        unit: "dB",
        min: -48.0,
        max: 0.0,
        default: -22.0,
        taper: "linear",
        description: "Mid-band compression threshold.",
    },
    PluginParamDescriptor {
        key: "mid_ratio",
        name: "Mid Ratio",
        unit: ":1",
        min: 1.0,
        max: 12.0,
        default: 2.5,
        taper: "linear",
        description: "Mid-band compression ratio.",
    },
    PluginParamDescriptor {
        key: "mid_attack_ms",
        name: "Mid Attack",
        unit: "ms",
        min: 0.1,
        max: 200.0,
        default: 10.0,
        taper: "log",
        description: "Mid-band detector attack.",
    },
    PluginParamDescriptor {
        key: "mid_release_ms",
        name: "Mid Release",
        unit: "ms",
        min: 20.0,
        max: 1500.0,
        default: 140.0,
        taper: "log",
        description: "Mid-band detector release.",
    },
    PluginParamDescriptor {
        key: "mid_makeup_db",
        name: "Mid Makeup",
        unit: "dB",
        min: -12.0,
        max: 18.0,
        default: 0.0,
        taper: "linear",
        description: "Mid-band make-up gain.",
    },
    PluginParamDescriptor {
        key: "high_threshold_db",
        name: "High Threshold",
        unit: "dB",
        min: -48.0,
        max: 0.0,
        default: -20.0,
        taper: "linear",
        description: "High-band compression threshold.",
    },
    PluginParamDescriptor {
        key: "high_ratio",
        name: "High Ratio",
        unit: ":1",
        min: 1.0,
        max: 12.0,
        default: 3.0,
        taper: "linear",
        description: "High-band compression ratio.",
    },
    PluginParamDescriptor {
        key: "high_attack_ms",
        name: "High Attack",
        unit: "ms",
        min: 0.1,
        max: 200.0,
        default: 4.0,
        taper: "log",
        description: "High-band detector attack.",
    },
    PluginParamDescriptor {
        key: "high_release_ms",
        name: "High Release",
        unit: "ms",
        min: 20.0,
        max: 1500.0,
        default: 100.0,
        taper: "log",
        description: "High-band detector release.",
    },
    PluginParamDescriptor {
        key: "high_makeup_db",
        name: "High Makeup",
        unit: "dB",
        min: -12.0,
        max: 18.0,
        default: 0.0,
        taper: "linear",
        description: "High-band make-up gain.",
    },
    PluginParamDescriptor {
        key: "low_enabled",
        name: "Low Band Enabled",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        taper: "discrete",
        description: "0=bypass low band, 1=process low band.",
    },
    PluginParamDescriptor {
        key: "mid_enabled",
        name: "Mid Band Enabled",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        taper: "discrete",
        description: "0=bypass mid band, 1=process mid band.",
    },
    PluginParamDescriptor {
        key: "high_enabled",
        name: "High Band Enabled",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        taper: "discrete",
        description: "0=bypass high band, 1=process high band.",
    },
    PluginParamDescriptor {
        key: "low_solo",
        name: "Low Solo",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: "discrete",
        description: "Audition only the low band.",
    },
    PluginParamDescriptor {
        key: "mid_solo",
        name: "Mid Solo",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: "discrete",
        description: "Audition only the mid band.",
    },
    PluginParamDescriptor {
        key: "high_solo",
        name: "High Solo",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: "discrete",
        description: "Audition only the high band.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix of the multiband compressor.",
    },
];

const PURESTDRIVE_PARAMS: &[PluginParamDescriptor] = &[PluginParamDescriptor {
    key: "drive",
    name: "Drive",
    unit: "%",
    min: 0.0,
    max: 100.0,
    default: 0.0,
    taper: "linear",
    description: "Original Airwindows intensity. Higher values blend in more sine saturation.",
}];

const TUBE2_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "input",
        name: "Input",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Input pad before the non-linear tube stages.",
    },
    PluginParamDescriptor {
        key: "tube",
        name: "Tube",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Sets how strongly the signal enters tube saturation.",
    },
];

const TOTAPE6_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "input_db",
        name: "Input",
        unit: "dB",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        taper: "linear",
        description: "Input gain around the tape stages.",
    },
    PluginParamDescriptor {
        key: "soften",
        name: "Soften",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Softens high-frequency transients.",
    },
    PluginParamDescriptor {
        key: "head_bump",
        name: "Head Bump",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Level of the resonant low-frequency head bump.",
    },
    PluginParamDescriptor {
        key: "flutter",
        name: "Flutter",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Amount of randomised tape speed fluctuation.",
    },
    PluginParamDescriptor {
        key: "output_db",
        name: "Output",
        unit: "dB",
        min: -12.0,
        max: 12.0,
        default: 0.0,
        taper: "linear",
        description: "Wet gain before the soft clipper.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Blend of processed and original signal.",
    },
];

const DENSITY2_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "density",
        name: "Density",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 20.0,
        taper: "linear",
        description: "Sets the density between thinning, neutral and progressive saturation.",
    },
    PluginParamDescriptor {
        key: "highpass",
        name: "Highpass",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 0.0,
        taper: "linear",
        description: "Removes low-frequency content before waveshaping.",
    },
    PluginParamDescriptor {
        key: "output",
        name: "Output",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Wet signal output level.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Blend of processed and original signal.",
    },
];

const SPIRAL2_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "input",
        name: "Input",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Pre-shaper input gain with unity at 50%.",
    },
    PluginParamDescriptor {
        key: "highpass",
        name: "Highpass",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 0.0,
        taper: "linear",
        description: "Removes low-frequency content before waveshaping.",
    },
    PluginParamDescriptor {
        key: "presence",
        name: "Presence",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Blends in shaping scaled by the previous sample.",
    },
    PluginParamDescriptor {
        key: "output",
        name: "Output",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Wet signal output level.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Dry/Wet",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Blend of processed and original signal.",
    },
];

const AIR3_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "air",
        name: "Air",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "High-frequency air amount (original A). Above 50% the gain rises steeply with sample rate scaling.",
    },
    PluginParamDescriptor {
        key: "gnd",
        name: "Gnd",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 50.0,
        taper: "linear",
        description: "Ground / body level of the non-air signal (original B). 50 = unity.",
    },
];

const EXCITER_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "freq",
        name: "Freq",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 60.0,
        taper: "linear",
        description: "Frequency of the excited band (original A): maps from 8 kHz to 15 kHz.",
    },
    PluginParamDescriptor {
        key: "excite",
        name: "Excite",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 0.0,
        taper: "linear",
        description: "Excitation intensity and resonance (original B). Higher values clip more and boost harmonics.",
    },
];

const BAXANDALL_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "bass_db",
        name: "Bass",
        unit: "dB",
        min: -18.0,
        max: 18.0,
        default: 0.0,
        taper: "linear",
        description: "Broad low-frequency boost/cut.",
    },
    PluginParamDescriptor {
        key: "treble_db",
        name: "Treble",
        unit: "dB",
        min: -18.0,
        max: 18.0,
        default: 0.0,
        taper: "linear",
        description: "Broad high-frequency boost/cut.",
    },
    PluginParamDescriptor {
        key: "bass_frequency_hz",
        name: "Bass Frequency",
        unit: "Hz",
        min: 40.0,
        max: 500.0,
        default: 120.0,
        taper: "log",
        description: "Bass turnover frequency.",
    },
    PluginParamDescriptor {
        key: "treble_frequency_hz",
        name: "Treble Frequency",
        unit: "Hz",
        min: 2000.0,
        max: 16000.0,
        default: 8000.0,
        taper: "log",
        description: "Treble turnover frequency.",
    },
    PluginParamDescriptor {
        key: "output_db",
        name: "Output",
        unit: "dB",
        min: -18.0,
        max: 18.0,
        default: 0.0,
        taper: "linear",
        description: "Output level trim.",
    },
];

const KPLATE140_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "decay",
        name: "Decay",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 55.0,
        taper: "linear",
        description: "Plate reverb decay time.",
    },
    PluginParamDescriptor {
        key: "pre_delay_ms",
        name: "Pre-Delay",
        unit: "ms",
        min: 0.0,
        max: 150.0,
        default: 10.0,
        taper: "linear",
        description: "Delay before the reverb tail starts.",
    },
    PluginParamDescriptor {
        key: "damping",
        name: "Damping",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 45.0,
        taper: "linear",
        description: "High-frequency absorption in the plate tail.",
    },
    PluginParamDescriptor {
        key: "low_cut_hz",
        name: "Low Cut",
        unit: "Hz",
        min: 20.0,
        max: 500.0,
        default: 80.0,
        taper: "log",
        description: "High-pass filter on the reverb tail.",
    },
    PluginParamDescriptor {
        key: "high_cut_hz",
        name: "High Cut",
        unit: "Hz",
        min: 2000.0,
        max: 20000.0,
        default: 12000.0,
        taper: "log",
        description: "Low-pass filter on the reverb tail.",
    },
    PluginParamDescriptor {
        key: "drive",
        name: "Drive",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 10.0,
        taper: "linear",
        description: "Input drive into the plate.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix.",
    },
];

const VERBITY2_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "room_size",
        name: "Room Size",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 55.0,
        taper: "linear",
        description: "Size of the algorithmic reverb space.",
    },
    PluginParamDescriptor {
        key: "decay",
        name: "Decay",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 60.0,
        taper: "linear",
        description: "Reverb decay length.",
    },
    PluginParamDescriptor {
        key: "damping",
        name: "Damping",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 45.0,
        taper: "linear",
        description: "High-frequency damping in the tail.",
    },
    PluginParamDescriptor {
        key: "pre_delay_ms",
        name: "Pre-Delay",
        unit: "ms",
        min: 0.0,
        max: 100.0,
        default: 15.0,
        taper: "linear",
        description: "Pre-delay before the reverb.",
    },
    PluginParamDescriptor {
        key: "low_cut_hz",
        name: "Low Cut",
        unit: "Hz",
        min: 20.0,
        max: 500.0,
        default: 100.0,
        taper: "log",
        description: "High-pass filter in the reverb path.",
    },
    PluginParamDescriptor {
        key: "high_cut_hz",
        name: "High Cut",
        unit: "Hz",
        min: 2000.0,
        max: 20000.0,
        default: 10000.0,
        taper: "log",
        description: "Low-pass filter in the reverb path.",
    },
    PluginParamDescriptor {
        key: "width",
        name: "Stereo Width",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Stereo width of the reverb.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix.",
    },
];

const TAPEDELAY2_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "time_ms",
        name: "Delay Time",
        unit: "ms",
        min: 1.0,
        max: 2000.0,
        default: 250.0,
        taper: "log",
        description: "Delay time when sync is off.",
    },
    PluginParamDescriptor {
        key: "sync",
        name: "Tempo Sync",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        taper: "discrete",
        description: "0=free time_ms, 1=synced to project tempo using subdivision.",
    },
    PluginParamDescriptor {
        key: "subdivision",
        name: "Subdivision",
        unit: "",
        min: 0.0,
        max: 7.0,
        default: 3.0,
        taper: "discrete",
        description: "0=1/16, 1=1/8, 2=1/8 dotted, 3=1/4, 4=1/4 dotted, 5=1/8 triplet, 6=1/2, 7=1/1.",
    },
    PluginParamDescriptor {
        key: "feedback",
        name: "Feedback",
        unit: "%",
        min: 0.0,
        max: 95.0,
        default: 30.0,
        taper: "linear",
        description: "Delay feedback amount.",
    },
    PluginParamDescriptor {
        key: "drive",
        name: "Tape Drive",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 25.0,
        taper: "linear",
        description: "Tape saturation in the delay path.",
    },
    PluginParamDescriptor {
        key: "wow_flutter",
        name: "Wow / Flutter",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 20.0,
        taper: "linear",
        description: "Tape speed modulation amount.",
    },
    PluginParamDescriptor {
        key: "low_cut_hz",
        name: "Low Cut",
        unit: "Hz",
        min: 20.0,
        max: 1000.0,
        default: 80.0,
        taper: "log",
        description: "High-pass filter on the delayed signal.",
    },
    PluginParamDescriptor {
        key: "high_cut_hz",
        name: "High Cut",
        unit: "Hz",
        min: 1000.0,
        max: 20000.0,
        default: 8000.0,
        taper: "log",
        description: "Low-pass filter on the delayed signal.",
    },
    PluginParamDescriptor {
        key: "stereo_mode",
        name: "Stereo Mode",
        unit: "",
        min: 0.0,
        max: 2.0,
        default: 0.0,
        taper: "discrete",
        description: "0=Stereo, 1=Ping-pong, 2=Mono.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix.",
    },
];

const CHORUSENSEMBLE_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "rate_hz",
        name: "Rate",
        unit: "Hz",
        min: 0.05,
        max: 10.0,
        default: 0.8,
        taper: "log",
        description: "LFO modulation rate.",
    },
    PluginParamDescriptor {
        key: "depth_ms",
        name: "Depth",
        unit: "ms",
        min: 0.0,
        max: 20.0,
        default: 4.0,
        taper: "linear",
        description: "Modulation depth in milliseconds.",
    },
    PluginParamDescriptor {
        key: "delay_ms",
        name: "Base Delay",
        unit: "ms",
        min: 5.0,
        max: 40.0,
        default: 14.0,
        taper: "linear",
        description: "Base delay time of the chorus voices.",
    },
    PluginParamDescriptor {
        key: "voices",
        name: "Voices",
        unit: "",
        min: 1.0,
        max: 4.0,
        default: 3.0,
        taper: "discrete",
        description: "Number of modulated delay voices (integer 1..4).",
    },
    PluginParamDescriptor {
        key: "stereo_width",
        name: "Stereo Width",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 75.0,
        taper: "linear",
        description: "Stereo spread of the ensemble.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix.",
    },
];

const ADT_PARAMS: &[PluginParamDescriptor] = &[
    PluginParamDescriptor {
        key: "delay_ms",
        name: "Delay",
        unit: "ms",
        min: 10.0,
        max: 120.0,
        default: 32.0,
        taper: "linear",
        description: "Base delay of the artificial double.",
    },
    PluginParamDescriptor {
        key: "detune_cents",
        name: "Detune",
        unit: "cents",
        min: 0.0,
        max: 50.0,
        default: 12.0,
        taper: "linear",
        description: "Pitch offset of the doubled voice.",
    },
    PluginParamDescriptor {
        key: "wow",
        name: "Wow",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 25.0,
        taper: "linear",
        description: "Slow tape-style speed drift.",
    },
    PluginParamDescriptor {
        key: "flutter",
        name: "Flutter",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 15.0,
        taper: "linear",
        description: "Fast speed modulation.",
    },
    PluginParamDescriptor {
        key: "stereo_width",
        name: "Stereo Width",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 70.0,
        taper: "linear",
        description: "Stereo separation between original and double.",
    },
    PluginParamDescriptor {
        key: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: "linear",
        description: "Dry/wet mix.",
    },
];

pub const PITCH_CORRECT: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_PITCH_CORRECT,
    name: "Pitch Correct",
    category: "Pitch",
    params: PITCH_CORRECT_PARAMS,
    description: "Monophonic vocal pitch correction with key/scale targeting, formant preservation, vibrato and natural/robotic modes.",
    use_cases: "Lead vocals that need tuning to the song key; subtle natural correction or hard-tune melodic rap/trap vocals; formant-shifted creative vocals.",
};

pub const PRESSURE5: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_PRESSURE5,
    name: "Pressure5",
    category: "Dynamics",
    params: PRESSURE5_PARAMS,
    description: "Airwindows Pressure5 port: character compressor for aggressive, upfront and dense vocals.",
    use_cases: "Rap/trap lead vocals that must cut through the beat; parallel drum/beat bus density.",
};

pub const VARIMU: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_VARIMU,
    name: "VariMu",
    category: "Dynamics",
    params: VARIMU_PARAMS,
    description: "Airwindows VariMu port: musical variable-mu compressor for smooth vocal leveling.",
    use_cases: "Smooth dynamic leveling on verses; glue for backing vocals; gentle bus compression.",
};

pub const BUTTERCOMP2: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_BUTTERCOMP2,
    name: "ButterComp2",
    category: "Dynamics",
    params: BUTTERCOMP2_PARAMS,
    description: "Airwindows ButterComp2 port: smooth, transparent compressor for serial vocal leveling.",
    use_cases: "First serial compression stage before a character compressor; transparent leveling on spoken word/podcast.",
};

pub const DEBESS: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_DEBESS,
    name: "DeBess",
    category: "Dynamics",
    params: DEBESS_PARAMS,
    description: "Specialized de-esser controlling harsh consonants and sibilance while preserving clarity (Airwindows DeBess port).",
    use_cases: "Harsh 's'/'sh' on bright condenser vocal recordings; lead vocal before compression or after EQ boost.",
};

pub const COMPRESATURATOR: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_COMPRESATURATOR,
    name: "Compresaturator",
    category: "Dynamics",
    params: COMPRESATURATOR_PARAMS,
    description: "Combined compression and saturation for dense, energetic and harmonically rich vocals (Airwindows Compresaturator port).",
    use_cases: "Modern dense rap vocals; aggressive ad-libs; parallel vocal crush bus.",
};

pub const MULTIBAND_COMP: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_MULTIBAND_COMP,
    name: "Multiband Comp",
    category: "Dynamics",
    params: MULTIBAND_COMP_PARAMS,
    description: "Three-band frequency-dependent dynamics processor with adjustable crossovers, per-band controls, solo and bypass.",
    use_cases: "Tame boomy low-mids independently from sibilant highs; control harsh 2-5 kHz while keeping warm lows solid.",
};

pub const PURESTDRIVE: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_PURESTDRIVE,
    name: "PurestDrive",
    category: "Saturation",
    params: PURESTDRIVE_PARAMS,
    description: "Subtle analog-style saturation adding harmonic richness and warmth without over-distorting (Airwindows PurestDrive port).",
    use_cases: "Light warmth on clean vocals; gentle harmonic glue before compression.",
};

pub const TUBE2: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_TUBE2,
    name: "Tube2",
    category: "Saturation",
    params: TUBE2_PARAMS,
    description: "Tube-style nonlinear processing for warmth, harmonic coloration and vocal character (Airwindows Tube2 port).",
    use_cases: "Add tube character to thin digital vocals; warm presence on hooks; parallel saturation.",
};

pub const TOTAPE6: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_TOTAPE6,
    name: "ToTape6",
    category: "Saturation",
    params: TOTAPE6_PARAMS,
    description: "Analog tape coloration, saturation, transient softening and tape-style frequency response (Airwindows ToTape6 port).",
    use_cases: "Tape glue and transient smoothing on lead/backing vocals; lo-fi warm vocal bus.",
};

pub const DENSITY2: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_DENSITY2,
    name: "Density2",
    category: "Saturation",
    params: DENSITY2_PARAMS,
    description: "Adds harmonic density, controlled distortion and perceived vocal thickness (Airwindows Density2 port).",
    use_cases: "Thicken thin vocals; add mid-range presence and perceived loudness without raising peaks.",
};

pub const SPIRAL2: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_SPIRAL2,
    name: "Spiral2",
    category: "Saturation",
    params: SPIRAL2_PARAMS,
    description: "Smooth nonlinear waveshaping for musical saturation and soft clipping (Airwindows Spiral2 port).",
    use_cases: "Soft clipping peaks on aggressive vocals; creative harmonic color with adjustable character.",
};

pub const AIR3: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_AIR3,
    name: "Air3",
    category: "Tone",
    params: AIR3_PARAMS,
    description: "Airwindows Air3 port: high-frequency vocal enhancement adding brightness, openness and detail.",
    use_cases: "Dull or dark vocal recordings that need expensive-sounding air; lift 10-16 kHz presence.",
};

pub const EXCITER: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_EXCITER,
    name: "Exciter",
    category: "Tone",
    params: EXCITER_PARAMS,
    description: "Airwindows Exciter port: harmonic excitation improving perceived clarity, presence and intelligibility.",
    use_cases: "Vocals buried in a busy mix; speech/podcast presence boosts; add intelligibility without harsh EQ.",
};

pub const BAXANDALL: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_BAXANDALL,
    name: "Baxandall",
    category: "Tone",
    params: BAXANDALL_PARAMS,
    description: "Musical broad-band bass/treble tonal shaping for warmth and brightness (Airwindows Baxandall port).",
    use_cases: "Fast tone shaping: add warmth on the verse, brightness on hooks; gentle master/track EQ.",
};

pub const KPLATE140: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_KPLATE140,
    name: "kPlate140",
    category: "Spatial",
    params: KPLATE140_PARAMS,
    description: "Smooth, dense plate reverb for professional vocal mixing (Airwindows kPlate140 port) with pre-delay, damping and filters.",
    use_cases: "Lush plate vocal reverb for ballads/pop; short plate slap for rap verses; parallel reverb on backing vocals.",
};

pub const VERBITY2: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_VERBITY2,
    name: "Verbity2",
    category: "Spatial",
    params: VERBITY2_PARAMS,
    description: "Dense algorithmic reverb for atmospheric, melodic and spacious vocals (Airwindows Verbity2 port).",
    use_cases: "Large ambient vocal spaces; dreamy atmospheric hooks; stereo room/plate hybrid textures.",
};

pub const TAPEDELAY2: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_TAPEDELAY2,
    name: "TapeDelay2",
    category: "Spatial",
    params: TAPEDELAY2_PARAMS,
    description: "Analog-style tape delay with BPM sync, musical subdivisions, stereo modes and tape modulation (Airwindows TapeDelay2 port + extensions).",
    use_cases: "Slapback echoes on vocals; tempo-synced 1/4 or 1/8 dotted throws; dub/tape feedback effects.",
};

pub const CHORUSENSEMBLE: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_CHORUSENSEMBLE,
    name: "ChorusEnsemble",
    category: "Spatial",
    params: CHORUSENSEMBLE_PARAMS,
    description: "Modulated delay ensemble for vocal thickness, stereo width and melodic effects (Airwindows ChorusEnsemble port).",
    use_cases: "Widen thin lead vocals; backing-vocal thickness; subtle 80s chorus hooks.",
};

pub const ADT: PluginDescriptor = PluginDescriptor {
    kind: PLUGIN_KIND_ADT,
    name: "ADT",
    category: "Spatial",
    params: ADT_PARAMS,
    description: "Artificial Double Tracking creating thicker and wider vocals without recording multiple takes (Airwindows ADT port).",
    use_cases: "Double a lead vocal in mono or stereo; widen chorus hooks; subtle tape-style doubling with detune and wow/flutter.",
};

pub const PLUGIN_CATALOG: &[PluginDescriptor] = &[
    PITCH_CORRECT,
    PRESSURE5,
    VARIMU,
    BUTTERCOMP2,
    DEBESS,
    COMPRESATURATOR,
    MULTIBAND_COMP,
    PURESTDRIVE,
    TUBE2,
    TOTAPE6,
    DENSITY2,
    SPIRAL2,
    AIR3,
    EXCITER,
    BAXANDALL,
    KPLATE140,
    VERBITY2,
    TAPEDELAY2,
    CHORUSENSEMBLE,
    ADT,
];

/// Look up a descriptor by stable plugin kind id.
pub fn descriptor(kind: u16) -> Option<&'static PluginDescriptor> {
    PLUGIN_CATALOG.iter().find(|d| d.kind == kind)
}

/// Default physical parameter block for a plugin kind.
pub fn default_params(kind: u16) -> Option<Vec<f32>> {
    descriptor(kind).map(|d| d.params.iter().map(|p| p.default).collect())
}

/// Clamp a full parameter block against the descriptor. Non-finite values fall
/// back to the descriptor default; discrete parameters are rounded to integers.
/// Returns `None` for unknown kinds or wrong parameter count.
pub fn clamp_params(kind: u16, params: &[f32]) -> Option<Vec<f32>> {
    let d = descriptor(kind)?;
    if params.len() != d.params.len() || params.len() > MAX_PLUGIN_PARAMS {
        return None;
    }
    Some(
        d.params
            .iter()
            .zip(params)
            .map(|(desc, &value)| {
                let raw = if value.is_finite() { value } else { desc.default };
                let clamped = raw.clamp(desc.min, desc.max);
                if desc.taper == "discrete" {
                    clamped.round().clamp(desc.min, desc.max)
                } else {
                    clamped
                }
            })
            .collect(),
    )
}

/// True when `params` has the right length and every value is already within
/// the descriptor range (and finite).
pub fn params_in_range(kind: u16, params: &[f32]) -> bool {
    let Some(d) = descriptor(kind) else {
        return false;
    };
    params.len() == d.params.len()
        && d.params.iter().zip(params).all(|(desc, &v)| {
            v.is_finite()
                && v >= desc.min
                && v <= desc.max
                && (desc.taper != "discrete" || (v - v.round()).abs() < 1.0e-4)
        })
}

/// Musically useful starting point for a freshly added instance. Airwindows
/// plugins default to neutral/inactive values in the original code; these
/// studio starters make an AI-added plugin immediately audible while still
/// clamping every value to the descriptor ranges.
pub fn recommended_start_params(kind: u16) -> Option<Vec<f32>> {
    let d = descriptor(kind)?;
    let mut params = default_params(kind)?;
    let overrides: &[(&str, f32)] = match kind {
        PLUGIN_KIND_PITCH_CORRECT => &[("retune_speed", 0.5)],
        PLUGIN_KIND_PRESSURE5 => &[
            ("pressure", 45.0),
            ("speed", 35.0),
            ("mewines", 65.0),
            ("paw_claw", 50.0),
            ("output", 45.0),
            ("dry_wet", 100.0),
        ],
        PLUGIN_KIND_VARIMU => &[
            ("intensity", 45.0),
            ("speed", 40.0),
            ("output", 90.0),
            ("dry_wet", 100.0),
        ],
        PLUGIN_KIND_BUTTERCOMP2 => &[
            ("compress", 45.0),
            ("output", 48.0),
            ("dry_wet", 100.0),
        ],
        PLUGIN_KIND_DEBESS => &[
            ("intense", 70.0),
            ("sharp", 45.0),
            ("depth", 35.0),
            ("filter", 60.0),
            ("sense", 0.0),
        ],
        PLUGIN_KIND_COMPRESATURATOR => &[
            ("drive_db", 6.0),
            ("clamp", 60.0),
            ("expand", 1250.0),
            ("output", 90.0),
            ("mix", 100.0),
        ],
        PLUGIN_KIND_MULTIBAND_COMP => &[
            ("low_threshold_db", -30.0),
            ("mid_threshold_db", -26.0),
            ("high_threshold_db", -24.0),
            ("low_makeup_db", 1.0),
            ("mid_makeup_db", 1.0),
            ("high_makeup_db", 0.5),
        ],
        PLUGIN_KIND_PURESTDRIVE => &[("drive", 35.0)],
        PLUGIN_KIND_TUBE2 => &[("input", 60.0), ("tube", 45.0)],
        PLUGIN_KIND_TOTAPE6 => &[
            ("input_db", 3.0),
            ("soften", 45.0),
            ("head_bump", 60.0),
            ("flutter", 25.0),
            ("output_db", -1.0),
            ("mix", 100.0),
        ],
        PLUGIN_KIND_DENSITY2 => &[
            ("density", 45.0),
            ("highpass", 20.0),
            ("output", 95.0),
            ("mix", 90.0),
        ],
        PLUGIN_KIND_SPIRAL2 => &[
            ("input", 65.0),
            ("highpass", 15.0),
            ("presence", 55.0),
            ("output", 90.0),
            ("mix", 90.0),
        ],
        PLUGIN_KIND_AIR3 => &[("air", 55.0), ("gnd", 50.0)],
        PLUGIN_KIND_EXCITER => &[("freq", 60.0), ("excite", 30.0)],
        PLUGIN_KIND_BAXANDALL => &[("bass_db", 1.5), ("treble_db", 1.0), ("output_db", 0.0)],
        PLUGIN_KIND_KPLATE140 => &[
            ("decay", 50.0),
            ("pre_delay_ms", 12.0),
            ("damping", 50.0),
            ("low_cut_hz", 150.0),
            ("high_cut_hz", 9000.0),
            ("drive", 5.0),
            ("mix", 100.0),
        ],
        PLUGIN_KIND_VERBITY2 => &[
            ("room_size", 50.0),
            ("decay", 55.0),
            ("damping", 50.0),
            ("pre_delay_ms", 15.0),
            ("low_cut_hz", 150.0),
            ("high_cut_hz", 9000.0),
            ("width", 100.0),
            ("mix", 100.0),
        ],
        PLUGIN_KIND_TAPEDELAY2 => &[
            ("time_ms", 250.0),
            ("sync", 1.0),
            ("subdivision", 3.0),
            ("feedback", 28.0),
            ("drive", 25.0),
            ("wow_flutter", 18.0),
            ("low_cut_hz", 120.0),
            ("high_cut_hz", 7000.0),
            ("stereo_mode", 0.0),
            ("mix", 100.0),
        ],
        PLUGIN_KIND_CHORUSENSEMBLE => &[
            ("rate_hz", 0.8),
            ("depth_ms", 4.0),
            ("delay_ms", 14.0),
            ("voices", 3.0),
            ("stereo_width", 75.0),
            ("mix", 100.0),
        ],
        PLUGIN_KIND_ADT => &[
            ("delay_ms", 30.0),
            ("detune_cents", 10.0),
            ("wow", 20.0),
            ("flutter", 12.0),
            ("stereo_width", 70.0),
            ("mix", 100.0),
        ],
        _ => &[],
    };
    for (key, value) in overrides {
        if let Some(index) = d.params.iter().position(|p| p.key == *key) {
            params[index] = *value;
        }
    }
    clamp_params(kind, &params)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_exactly_twenty_unique_plugins() {
        assert_eq!(PLUGIN_CATALOG.len(), 20);
        for (index, d) in PLUGIN_CATALOG.iter().enumerate() {
            assert_eq!(d.kind, 100 + index as u16, "unexpected kind id for {}", d.name);
            assert!(descriptor(d.kind).is_some());
            assert!(!d.description.is_empty() && !d.use_cases.is_empty());
            assert!(!d.params.is_empty() && d.params.len() <= MAX_PLUGIN_PARAMS);
            let mut keys: Vec<&str> = d.params.iter().map(|p| p.key).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), d.params.len(), "duplicate param key in {}", d.name);
            for p in d.params {
                assert!(p.min <= p.default && p.default <= p.max, "{}.{} default out of range", d.name, p.key);
                assert!(p.min < p.max);
                assert!(matches!(p.taper, "linear" | "log" | "discrete"));
                assert!(!p.description.is_empty());
            }
        }
    }

    #[test]
    fn recommended_starters_are_valid_and_non_neutral() {
        for d in PLUGIN_CATALOG {
            let starter = recommended_start_params(d.kind).unwrap();
            assert!(params_in_range(d.kind, &starter), "bad starter for {}", d.name);
        }
        let p5 = recommended_start_params(PLUGIN_KIND_PRESSURE5).unwrap();
        assert_eq!(p5[0], 45.0);
        let db = recommended_start_params(PLUGIN_KIND_DEBESS).unwrap();
        assert!(db[0] > 0.0);
        assert!(recommended_start_params(999).is_none());
    }

    #[test]
    fn default_params_are_valid_and_clamped() {
        for d in PLUGIN_CATALOG {
            let defaults = default_params(d.kind).unwrap();
            assert!(params_in_range(d.kind, &defaults));
            assert_eq!(clamp_params(d.kind, &defaults).unwrap(), defaults);
        }
        assert!(default_params(999).is_none());
    }

    #[test]
    fn clamp_params_clamps_nonfinite_and_discrete() {
        let mut p = default_params(PLUGIN_KIND_PRESSURE5).unwrap();
        p[0] = -999.0; // threshold below min
        p[1] = 999.0; // ratio above max
        p[2] = f32::NAN;
        let clamped = clamp_params(PLUGIN_KIND_PRESSURE5, &p).unwrap();
        let d = descriptor(PLUGIN_KIND_PRESSURE5).unwrap();
        assert_eq!(clamped[0], d.params[0].min);
        assert_eq!(clamped[1], d.params[1].max);
        assert_eq!(clamped[2], d.params[2].default);
        assert!(clamp_params(PLUGIN_KIND_PRESSURE5, &p[..2]).is_none());
        assert!(clamp_params(999, &[0.0]).is_none());

        let mut pitch = default_params(PLUGIN_KIND_PITCH_CORRECT).unwrap();
        pitch[0] = 3.7; // key_root discrete -> 4
        assert!(!params_in_range(PLUGIN_KIND_PITCH_CORRECT, &pitch));
        let clamped = clamp_params(PLUGIN_KIND_PITCH_CORRECT, &pitch).unwrap();
        assert_eq!(clamped[0], 4.0);
        assert!(params_in_range(PLUGIN_KIND_PITCH_CORRECT, &clamped));
    }
}
