//! Plugin factory: maps stable `shared` plugin kinds to DSP implementations.
//!
//! Until each ported plugin lands in P01..P20, unknown-to-this-build kinds are
//! represented by a transparent placeholder so engine, persistence, UI and AI
//! integration can be developed and tested independently.

use shared::plugins::{
    clamp_params, default_params, descriptor, PLUGIN_KIND_ADT, PLUGIN_KIND_AIR3,
    PLUGIN_KIND_BAXANDALL, PLUGIN_KIND_BUTTERCOMP2, PLUGIN_KIND_CHORUSENSEMBLE,
    PLUGIN_KIND_COMPRESATURATOR, PLUGIN_KIND_DEBESS, PLUGIN_KIND_DENSITY2, PLUGIN_KIND_EXCITER,
    PLUGIN_KIND_KPLATE140, PLUGIN_KIND_PITCH_CORRECT, PLUGIN_KIND_PRESSURE5, PLUGIN_KIND_PURESTDRIVE,
    PLUGIN_KIND_SPIRAL2, PLUGIN_KIND_TAPEDELAY2, PLUGIN_KIND_TOTAPE6, PLUGIN_KIND_TUBE2,
    PLUGIN_KIND_VARIMU, PLUGIN_KIND_VERBITY2,
};

use super::dynamics::{
    ButterComp2Plugin, CompresaturatorPlugin, DeBessPlugin, Pressure5Plugin, VariMuPlugin,
};
use super::tonal::BaxandallPlugin;
use super::spatial::{
    AdtPlugin, ChorusEnsemblePlugin, KPlate140Plugin, TapeDelay2Plugin, Verbity2Plugin,
};
use super::tone::{Air3Plugin, ExciterPlugin};

use super::pitch::PitchCorrectPlugin;
use super::saturation::{
    Density2Plugin, PurestDrivePlugin, Spiral2Plugin, ToTape6Plugin, Tube2Plugin,
};
use super::{DspPlugin, PluginMeter};

struct PlaceholderPlugin {
    params: Vec<f32>,
}

impl PlaceholderPlugin {
    fn new(params: Vec<f32>) -> Self {
        Self { params }
    }
}

impl DspPlugin for PlaceholderPlugin {
    fn prepare(&mut self, _sample_rate: f32) {}

    fn reset(&mut self) {}

    fn set_params(&mut self, params: &[f32]) {
        if params.len() == self.params.len() {
            self.params.clear();
            self.params.extend_from_slice(params);
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        (left, right)
    }

    fn latency_samples(&self) -> u32 {
        0
    }

    fn meter(&self) -> PluginMeter {
        PluginMeter {
            active: true,
            ..PluginMeter::default()
        }
    }
}

/// Construct a hosted plugin instance for `kind`, validating/clamping its
/// parameter block against the shared descriptor catalog. Returns `None` for
/// an unknown kind or a parameter block with the wrong length.
pub fn create_plugin(kind: u16, params: &[f32]) -> Result<Box<dyn DspPlugin>, String> {
    let d = descriptor(kind).ok_or_else(|| format!("unknown plugin kind {kind}"))?;
    let source = if params.is_empty() {
        default_params(kind).unwrap_or_default()
    } else {
        params.to_vec()
    };
    let clamped = clamp_params(kind, &source).ok_or_else(|| {
        format!(
            "{} expects {} params, got {}",
            d.name,
            d.params.len(),
            source.len()
        )
    })?;

    // Real DSP implementations are added per plugin task (P01..P20). The
    // fallback keeps the engine/UI/AI integration runnable with every catalog
    // kind while those ports are in progress.
    let mut plugin: Box<dyn DspPlugin> = match kind {
        PLUGIN_KIND_PITCH_CORRECT => Box::new(PitchCorrectPlugin::new(48_000.0)),
        PLUGIN_KIND_PRESSURE5 => Box::new(Pressure5Plugin::new(48_000.0)),
        PLUGIN_KIND_VARIMU => Box::new(VariMuPlugin::new(48_000.0)),
        PLUGIN_KIND_BAXANDALL => Box::new(BaxandallPlugin::new(48_000.0)),
        PLUGIN_KIND_BUTTERCOMP2 => Box::new(ButterComp2Plugin::new(48_000.0)),
        PLUGIN_KIND_AIR3 => Box::new(Air3Plugin::new(48_000.0)),
        PLUGIN_KIND_EXCITER => Box::new(ExciterPlugin::new(48_000.0)),
        PLUGIN_KIND_KPLATE140 => Box::new(KPlate140Plugin::new(48_000.0)),
        PLUGIN_KIND_VERBITY2 => Box::new(Verbity2Plugin::new(48_000.0)),
        PLUGIN_KIND_TAPEDELAY2 => Box::new(TapeDelay2Plugin::new(48_000.0)),
        PLUGIN_KIND_CHORUSENSEMBLE => Box::new(ChorusEnsemblePlugin::new(48_000.0)),
        PLUGIN_KIND_ADT => Box::new(AdtPlugin::new(48_000.0)),
        PLUGIN_KIND_PURESTDRIVE => Box::new(PurestDrivePlugin::new()),
        PLUGIN_KIND_DEBESS => Box::new(DeBessPlugin::new()),
        PLUGIN_KIND_COMPRESATURATOR => Box::new(CompresaturatorPlugin::new()),
        PLUGIN_KIND_TUBE2 => Box::new(Tube2Plugin::new()),
        PLUGIN_KIND_DENSITY2 => Box::new(Density2Plugin::new()),
        PLUGIN_KIND_SPIRAL2 => Box::new(Spiral2Plugin::new()),
        PLUGIN_KIND_TOTAPE6 => Box::new(ToTape6Plugin::new()),
        _ => Box::new(PlaceholderPlugin::new(clamped.clone())),
    };
    plugin.set_params(&clamped);
    Ok(plugin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::PluginRack;

    #[test]
    fn factory_rejects_unknown_kind_and_wrong_param_count() {
        assert!(create_plugin(999, &[]).is_err());
        assert!(create_plugin(shared::plugins::PLUGIN_KIND_PRESSURE5, &[1.0]).is_err());
        assert!(create_plugin(shared::plugins::PLUGIN_KIND_VARIMU, &[1.0]).is_err());
    }

    #[test]
    fn factory_builds_valid_catalog_plugin_into_rack() {
        let params = default_params(shared::plugins::PLUGIN_KIND_MULTIBAND_COMP).unwrap();
        let plugin = create_plugin(shared::plugins::PLUGIN_KIND_MULTIBAND_COMP, &params).unwrap();
        let mut rack = PluginRack::new(48_000.0);
        rack.add(1, plugin).unwrap();
        assert_eq!(rack.len(), 1);
        assert_eq!(rack.process_frame(0.25, -0.5), (0.25, -0.5));

        let pitch_params = default_params(shared::plugins::PLUGIN_KIND_PITCH_CORRECT).unwrap();
        let mut pitch_rack = PluginRack::new(48_000.0);
        pitch_rack
            .add(
                2,
                create_plugin(shared::plugins::PLUGIN_KIND_PITCH_CORRECT, &pitch_params).unwrap(),
            )
            .unwrap();
        assert_eq!(pitch_rack.latency_samples(), 1023);

        let p5_params = default_params(shared::plugins::PLUGIN_KIND_PRESSURE5).unwrap();
        let mut p5_rack = PluginRack::new(48_000.0);
        p5_rack
            .add(
                3,
                create_plugin(shared::plugins::PLUGIN_KIND_PRESSURE5, &p5_params).unwrap(),
            )
            .unwrap();
        assert_eq!(p5_rack.latency_samples(), 1);
        let (l, r) = p5_rack.process_frame(0.25, -0.5);
        assert!(l.is_finite() && r.is_finite());
    }
}
