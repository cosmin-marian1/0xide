//! Per-track dynamic plugin rack: ordered, bypassable instances of [`DspPlugin`].

use shared::plugins::{PluginInstanceId, MAX_PLUGIN_INSTANCES, MAX_PLUGIN_PARAMS};

use super::common::SmoothedParam;

/// Compact metrics published by a plugin for UI meters/visualizations.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PluginMeter {
    pub active: bool,
    pub gain_reduction_db: f32,
    pub input_peak: f32,
    pub output_peak: f32,
    /// Plugin-specific values (e.g. pitch note/cents/confidence; band energies).
    pub value_a: f32,
    pub value_b: f32,
    pub value_c: f32,
    pub value_d: f32,
}

/// Real-time-safe processor contract implemented by every ported plugin.
///
/// `prepare` and `set_params` are control-path operations and may allocate
/// only in `prepare` (buffers sized at construction / sample-rate change).
/// `process_frame` must never allocate, lock, block or touch the filesystem.
pub trait DspPlugin: Send {
    /// Prepare/resize internal buffers for the active sample rate.
    fn prepare(&mut self, sample_rate: f32);
    /// Clear delay lines / detector state (fresh plugin instance).
    fn reset(&mut self);
    /// Copy clamped parameters into internal smoothing targets.
    fn set_params(&mut self, params: &[f32]);
    /// Process one stereo frame; allocation-free and panic-free.
    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32);
    /// Latency introduced by this plugin, in samples at the active rate.
    fn latency_samples(&self) -> u32;
    /// Optional tempo-sync hook (plugins such as TapeDelay2 override this).
    #[allow(unused_variables)]
    fn set_tempo_bpm(&mut self, bpm: f32) {}
    /// Latest meter values.
    fn meter(&self) -> PluginMeter;
}

struct Slot {
    id: PluginInstanceId,
    plugin: Box<dyn DspPlugin>,
    enabled: bool,
}

/// Ordered plugin chain on a track. The rack itself is just a small `Vec` of
/// fixed capacity; all structural changes happen on the control thread, not
/// inside `process_frame`.
pub struct PluginRack {
    sample_rate: f32,
    slots: Vec<Slot>,
}

impl PluginRack {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: normalize_rate(sample_rate),
            slots: Vec::with_capacity(MAX_PLUGIN_INSTANCES),
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn ids(&self) -> impl Iterator<Item = PluginInstanceId> + '_ {
        self.slots.iter().map(|slot| slot.id)
    }

    /// Add a prepared plugin at the end of the chain.
    pub fn add(
        &mut self,
        id: PluginInstanceId,
        mut plugin: Box<dyn DspPlugin>,
    ) -> Result<(), String> {
        if self.slots.len() >= MAX_PLUGIN_INSTANCES {
            return Err(format!("plugin rack limited to {MAX_PLUGIN_INSTANCES} instances"));
        }
        if self.slots.iter().any(|slot| slot.id == id) {
            return Err(format!("plugin instance {id} already exists"));
        }
        plugin.prepare(self.sample_rate);
        self.slots.push(Slot {
            id,
            plugin,
            enabled: true,
        });
        Ok(())
    }

    pub fn remove(&mut self, id: PluginInstanceId) -> Result<(), String> {
        let index = self
            .slots
            .iter()
            .position(|slot| slot.id == id)
            .ok_or_else(|| format!("unknown plugin instance {id}"))?;
        self.slots.remove(index);
        Ok(())
    }

    pub fn set_enabled(&mut self, id: PluginInstanceId, enabled: bool) -> Result<(), String> {
        let slot = self.slot_mut(id)?;
        if slot.enabled != enabled {
            slot.enabled = enabled;
            slot.plugin.reset();
        }
        Ok(())
    }

    pub fn reset(&mut self, id: PluginInstanceId) -> Result<(), String> {
        self.slot_mut(id)?.plugin.reset();
        Ok(())
    }

    /// Replace a plugin's parameter block. Rejects wrong size and non-finite
    /// values so a bad AI/UI update cannot poison the chain.
    pub fn set_params(
        &mut self,
        id: PluginInstanceId,
        params: &[f32],
    ) -> Result<(), String> {
        if params.len() > MAX_PLUGIN_PARAMS {
            return Err(format!("at most {MAX_PLUGIN_PARAMS} parameters per plugin"));
        }
        if params.iter().any(|value| !value.is_finite()) {
            return Err("plugin parameters must be finite".into());
        }
        self.slot_mut(id)?.plugin.set_params(params);
        Ok(())
    }

    /// Reorder existing instances. `order` must be a permutation of all ids.
    pub fn reorder(&mut self, order: &[PluginInstanceId]) -> Result<(), String> {
        if order.len() != self.slots.len() {
            return Err("plugin order must list every instance exactly once".into());
        }
        let mut reordered = Vec::with_capacity(self.slots.len());
        for &id in order {
            if reordered.iter().any(|s: &Slot| s.id == id) {
                return Err("duplicate plugin instance in order".into());
            }
            let index = self
                .slots
                .iter()
                .position(|slot| slot.id == id)
                .ok_or_else(|| format!("unknown plugin instance {id}"))?;
            reordered.push(self.slots.remove(index));
        }
        if !self.slots.is_empty() {
            return Err("plugin order does not match rack".into());
        }
        self.slots = reordered;
        Ok(())
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = normalize_rate(sample_rate);
        if (sr - self.sample_rate).abs() > f32::EPSILON {
            self.sample_rate = sr;
            for slot in &mut self.slots {
                slot.plugin.prepare(sr);
                slot.plugin.reset();
            }
        }
    }

    /// Propagate project tempo to tempo-synced plugins.
    pub fn set_tempo_bpm(&mut self, bpm: f32) {
        if bpm.is_finite() {
            for slot in &mut self.slots {
                slot.plugin.set_tempo_bpm(bpm);
            }
        }
    }

    /// Total chain latency of enabled instances, in samples.
    pub fn latency_samples(&self) -> u32 {
        self.slots
            .iter()
            .filter(|slot| slot.enabled)
            .map(|slot| slot.plugin.latency_samples())
            .fold(0u32, u32::saturating_add)
    }

    pub fn meter(&self, id: PluginInstanceId) -> Option<PluginMeter> {
        self.slots
            .iter()
            .find(|slot| slot.id == id)
            .map(|slot| slot.plugin.meter())
    }

    /// Process one stereo frame through the enabled plugins in chain order.
    #[inline]
    pub fn process_frame(&mut self, mut left: f32, mut right: f32) -> (f32, f32) {
        for slot in &mut self.slots {
            if slot.enabled {
                let (l, r) = slot.plugin.process_frame(left, right);
                left = if l.is_finite() { l } else { 0.0 };
                right = if r.is_finite() { r } else { 0.0 };
            }
        }
        (left, right)
    }

    fn slot_mut(&mut self, id: PluginInstanceId) -> Result<&mut Slot, String> {
        self.slots
            .iter_mut()
            .find(|slot| slot.id == id)
            .ok_or_else(|| format!("unknown plugin instance {id}"))
    }
}

fn normalize_rate(sample_rate: f32) -> f32 {
    if sample_rate.is_finite() && sample_rate >= 8_000.0 {
        sample_rate
    } else {
        48_000.0
    }
}

/// Deterministic test plugin: gain + optional latency report.
pub struct MockGainPlugin {
    gain: SmoothedParam,
    latency: u32,
    input_peak: f32,
    output_peak: f32,
    sample_rate: f32,
}

impl MockGainPlugin {
    pub fn new(gain: f32, latency: u32) -> Self {
        let gain = if gain.is_finite() { gain.clamp(-4.0, 4.0) } else { 1.0 };
        Self {
            gain: SmoothedParam::new(gain),
            latency,
            input_peak: 0.0,
            output_peak: 0.0,
            sample_rate: 48_000.0,
        }
    }
}

impl DspPlugin for MockGainPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
    }

    fn reset(&mut self) {
        self.input_peak = 0.0;
        self.output_peak = 0.0;
    }

    fn set_params(&mut self, params: &[f32]) {
        if let Some(&gain) = params.first() {
            if gain.is_finite() {
                self.gain.set_target(gain.clamp(-4.0, 4.0), self.sample_rate, 0.0);
            }
        }
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let g = self.gain.advance();
        let out = (left * g, right * g);
        self.input_peak = self.input_peak.max(left.abs()).max(right.abs());
        self.output_peak = self.output_peak.max(out.0.abs()).max(out.1.abs());
        out
    }

    fn latency_samples(&self) -> u32 {
        self.latency
    }

    fn meter(&self) -> PluginMeter {
        PluginMeter {
            active: true,
            input_peak: self.input_peak,
            output_peak: self.output_peak,
            ..PluginMeter::default()
        }
    }
}
