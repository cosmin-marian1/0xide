use serde::{Deserialize, Serialize};

pub const MAX_PLUGIN_INSTANCES: usize = 16;
pub const MAX_PLUGIN_PARAMS: usize = 32;
pub type PluginInstanceId = u32;

/// ID-uri stabile, niciodată renumărate. 0..=6 rămân legacy-ului.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PluginKind(pub u16);
pub const PLUGIN_KIND_PITCH_CORRECT: u16 = 100;
// 101 Pressure5, 102 VariMu, 103 ButterComp2, 104 DeBess, 105 Compresaturator,
// 106 MultibandComp, 107 PurestDrive, 108 Tube2, 109 ToTape6, 110 Density2,
// 111 Spiral2, 112 Air3, 113 Exciter, 114 Baxandall, 115 kPlate140,
// 116 Verbity2, 117 TapeDelay2, 118 ChorusEnsemble, 119 ADT

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginInstanceSettings {
    pub id: PluginInstanceId,
    pub kind: u16,
    pub enabled: bool,
    /// Valori fizice clampate la descriptor (dB, Hz, ms, %, etc.).
    pub params: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PluginDescriptor {
    pub kind: u16,
    pub name: &'static str,
    pub category: &'static str, // "Pitch", "Dynamics", "Saturation", "Tone", "Spatial"
    pub params: &'static [PluginParamDescriptor],
    pub description: &'static str,
    pub use_cases: &'static str,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PluginParamDescriptor {
    pub key: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub taper: &'static str, // "linear" | "log" | "discrete"
    pub description: &'static str,
}

pub mod plugin_catalog;
pub use plugin_catalog::{
    clamp_params, default_params, descriptor, params_in_range, recommended_start_params,
    PLUGIN_CATALOG,
    PLUGIN_KIND_ADT, PLUGIN_KIND_AIR3, PLUGIN_KIND_BAXANDALL, PLUGIN_KIND_BUTTERCOMP2,
    PLUGIN_KIND_CHORUSENSEMBLE, PLUGIN_KIND_COMPRESATURATOR, PLUGIN_KIND_DEBESS,
    PLUGIN_KIND_DENSITY2, PLUGIN_KIND_EXCITER, PLUGIN_KIND_KPLATE140, PLUGIN_KIND_MULTIBAND_COMP,
    PLUGIN_KIND_PRESSURE5, PLUGIN_KIND_PURESTDRIVE, PLUGIN_KIND_SPIRAL2, PLUGIN_KIND_TAPEDELAY2,
    PLUGIN_KIND_TOTAPE6, PLUGIN_KIND_TUBE2, PLUGIN_KIND_VARIMU, PLUGIN_KIND_VERBITY2,
};
