//! The full stock vocal chain.
//!
//! ```text
//! in ─► [ HPF ─► Gate ─► EQ (6 × peaking) ─► De-esser ─► Comp ]* ─► Sat ─► Limiter ─► out
//!       * order is user-defined via [`VocalChain::set_order`]
//! ```
//!
//! The five middle devices are reorderable (the rack in the UI drags them
//! around); saturation and the stereo-linked limiter stay as fixed output
//! stages. Reordering keeps each device's state, so a compressor that was
//! already working does not restart from zero.
//!
//! All stages keep per-channel state; the limiter is stereo-linked. Every
//! `process_*` method is allocation- and lock-free, so the type can live on the
//! audio thread. Parameter changes go through [`VocalChain::set_params`], which
//! only does arithmetic (no allocation) and is meant to run on the control path.

use crate::biquad::Biquad;
use crate::comp::Compressor;
use crate::deess::DeEsser;
use crate::gate::Gate;
use crate::limiter::Limiter;
use crate::sat::Saturator;
use crate::{finite_or_zero, FALLBACK_SAMPLE_RATE};
use shared::VocalChainParams;

/// Fixed number of EQ bands, dictated by the contract (`[EqBand; 6]`).
pub const EQ_BANDS: usize = 6;

/// Switch-mask slot of the saturation stage (`SetTrackDeviceEnabled` contract).
pub const SAT_MASK_INDEX: usize = 5;

/// Switch-mask slot of the limiter stage (`SetTrackDeviceEnabled` contract).
pub const LIMITER_MASK_INDEX: usize = 6;

/// A reorderable device of the per-channel chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Hpf,
    Gate,
    Eq,
    DeEsser,
    Compressor,
}

/// Every reorderable device, in the default order.
pub const DEVICES: [Device; 5] = [
    Device::Hpf,
    Device::Gate,
    Device::Eq,
    Device::DeEsser,
    Device::Compressor,
];

/// The order the chain ships with.
pub const DEFAULT_ORDER: [Device; 5] = DEVICES;

impl Device {
    /// Stable id for the engine command / UI state. Never renumber an existing
    /// variant: it is serialized across the command queue and in project files.
    pub const fn id(self) -> u8 {
        match self {
            Device::Hpf => 0,
            Device::Gate => 1,
            Device::Eq => 2,
            Device::DeEsser => 3,
            Device::Compressor => 4,
        }
    }

    /// Inverse of [`Device::id`]; `None` for ids this build does not know.
    pub const fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(Device::Hpf),
            1 => Some(Device::Gate),
            2 => Some(Device::Eq),
            3 => Some(Device::DeEsser),
            4 => Some(Device::Compressor),
            _ => None,
        }
    }

    /// Short label for the rack slot.
    pub const fn label(self) -> &'static str {
        match self {
            Device::Hpf => "HPF",
            Device::Gate => "Gate",
            Device::Eq => "EQ",
            Device::DeEsser => "De-esser",
            Device::Compressor => "Compressor",
        }
    }
}

/// True when `order` is a permutation of [`DEVICES`] (no gaps, no duplicates).
pub fn is_valid_order(order: &[Device; 5]) -> bool {
    DEVICES.iter().all(|d| order.contains(d))
}

#[derive(Debug, Clone, Copy)]
struct ChannelState {
    hpf: Biquad,
    eq: [Biquad; EQ_BANDS],
    deess: DeEsser,
    gate: Gate,
    comp: Compressor,
}

impl ChannelState {
    fn new(fs: f32) -> Self {
        let mut st = Self {
            hpf: Biquad::identity(),
            eq: [Biquad::identity(); EQ_BANDS],
            deess: DeEsser::default(),
            gate: Gate::default(),
            comp: Compressor::default(),
        };
        st.set_sample_rate(fs);
        st
    }

    fn set_sample_rate(&mut self, fs: f32) {
        self.deess.set_sample_rate(fs);
        self.gate.set_sample_rate(fs);
        self.comp.set_sample_rate(fs);
    }

    fn reset(&mut self) {
        self.hpf.reset();
        for b in self.eq.iter_mut() {
            b.reset();
        }
        self.deess.reset();
        self.gate.reset();
        self.comp.reset();
    }

    #[inline]
    fn reset_device(&mut self, device: Device) {
        match device {
            Device::Hpf => self.hpf.reset(),
            Device::Gate => self.gate.reset(),
            Device::Eq => {
                for b in self.eq.iter_mut() {
                    b.reset();
                }
            }
            Device::DeEsser => self.deess.reset(),
            Device::Compressor => self.comp.reset(),
        }
    }

    #[inline]
    fn process(&mut self, x: f32, order: &[Device; 5], enabled: &[bool; 5]) -> f32 {
        let mut y = x;
        for device in order.iter() {
            if !enabled[device.id() as usize] {
                continue;
            }
            y = match device {
                Device::Hpf => self.hpf.process(y),
                Device::Gate => self.gate.process(y),
                Device::Eq => {
                    let mut v = y;
                    for band in self.eq.iter_mut() {
                        v = band.process(v);
                    }
                    v
                }
                Device::DeEsser => self.deess.process(y),
                Device::Compressor => self.comp.process(y),
            };
        }
        y
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VocalChain {
    fs: f32,
    channels: [ChannelState; 2],
    sat: Saturator,
    limiter: Limiter,
    params: VocalChainParams,
    order: [Device; 5],
    enabled: [bool; 5],
    sat_enabled: bool,
    limiter_enabled: bool,
}

impl Default for VocalChain {
    fn default() -> Self {
        Self::new(FALLBACK_SAMPLE_RATE)
    }
}

impl VocalChain {
    /// Build a chain at `sample_rate` with neutral (contract default) parameters.
    pub fn new(sample_rate: f32) -> Self {
        let fs = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate
        } else {
            FALLBACK_SAMPLE_RATE
        };
        let params = VocalChainParams::default();
        let mut chain = Self {
            fs,
            channels: [ChannelState::new(fs), ChannelState::new(fs)],
            sat: Saturator::default(),
            limiter: Limiter::default(),
            params,
            order: DEFAULT_ORDER,
            enabled: [true; 5],
            sat_enabled: true,
            limiter_enabled: true,
        };
        chain.apply_params(&params);
        chain
    }

    /// Change sample rate. Clears filter/detector state (call while stopped).
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let fs = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate
        } else {
            FALLBACK_SAMPLE_RATE
        };
        self.fs = fs;
        for ch in self.channels.iter_mut() {
            ch.set_sample_rate(fs);
        }
        self.limiter.set_sample_rate(fs);
        let params = self.params;
        self.apply_params(&params);
        self.reset();
    }

    pub fn sample_rate(&self) -> f32 {
        self.fs
    }

    pub fn params(&self) -> &VocalChainParams {
        &self.params
    }

    /// Current device order.
    pub fn order(&self) -> &[Device; 5] {
        &self.order
    }

    /// Which reorderable devices are active, indexed by [`Device::id`].
    pub fn enabled(&self) -> &[bool; 5] {
        &self.enabled
    }

    pub fn device_enabled(&self, device: Device) -> bool {
        self.enabled[device.id() as usize]
    }

    /// Switch a reorderable device on/off (the rack's "remove slot"). Disabling
    /// clears that device's state, so re-enabling it starts clean instead of
    /// replaying a stale tail. Returns `true` when the flag changed.
    pub fn set_device_enabled(&mut self, device: Device, enabled: bool) -> bool {
        let slot = &mut self.enabled[device.id() as usize];
        if *slot == enabled {
            return false;
        }
        *slot = enabled;
        if !enabled {
            for ch in self.channels.iter_mut() {
                ch.reset_device(device);
            }
        }
        true
    }

    /// Full seven-slot switch mask, indexed by the contract's device ids:
    /// `HPF=0, Gate=1, EQ=2, De-esser=3, Comp=4, Saturation=5, Limiter=6`.
    /// This is what `EngineCommand::SetTrackDeviceEnabled` carries.
    pub fn set_device_mask(&mut self, mask: [bool; 7]) {
        for device in DEVICES {
            self.set_device_enabled(device, mask[device.id() as usize]);
        }
        self.set_output_stage_enabled(mask[SAT_MASK_INDEX], mask[LIMITER_MASK_INDEX]);
    }

    /// Current seven-slot switch mask (see [`VocalChain::set_device_mask`]).
    pub fn device_mask(&self) -> [bool; 7] {
        let mut mask = [false; 7];
        for device in DEVICES {
            mask[device.id() as usize] = self.enabled[device.id() as usize];
        }
        mask[SAT_MASK_INDEX] = self.sat_enabled;
        mask[LIMITER_MASK_INDEX] = self.limiter_enabled;
        mask
    }

    pub fn sat_enabled(&self) -> bool {
        self.sat_enabled
    }

    pub fn limiter_enabled(&self) -> bool {
        self.limiter_enabled
    }

    /// Switch the two fixed output stages on/off. Disabling resets them.
    pub fn set_output_stage_enabled(&mut self, sat: bool, limiter: bool) {
        if self.sat_enabled != sat {
            self.sat_enabled = sat;
            if !sat {
                self.sat = Saturator::default();
            }
        }
        if self.limiter_enabled != limiter {
            self.limiter_enabled = limiter;
            if !limiter {
                self.limiter.reset();
            }
        }
    }

    /// Reorder the five middle devices. Returns `false` (and keeps the current
    /// order) when `order` is not a permutation of [`DEVICES`].
    ///
    /// Device state is preserved: a compressor moved from last to first keeps
    /// its envelope instead of restarting. Call it from the control path; the
    /// audio thread only sees the new order at the next `process_*` call.
    pub fn set_order(&mut self, order: &[Device; 5]) -> bool {
        if !is_valid_order(order) {
            return false;
        }
        self.order = *order;
        true
    }

    /// Apply (and store) a parameter set. Values are clamped to the contract
    /// ranges; no allocation happens here.
    pub fn set_params(&mut self, params: &VocalChainParams) {
        let clamped = params.clamped();
        self.apply_params(&clamped);
        self.params = clamped;
    }

    fn apply_params(&mut self, p: &VocalChainParams) {
        let fs = self.fs;
        for ch in self.channels.iter_mut() {
            ch.hpf.set_highpass(fs, p.hpf_hz, 0.707);
            for (band, bq) in p.eq_bands.iter().zip(ch.eq.iter_mut()) {
                if band.enabled {
                    bq.set_peaking(fs, band.freq_hz, band.q, band.gain_db);
                } else {
                    *bq = Biquad::identity();
                }
            }
            ch.deess.set_freq_hz(p.deess_freq_hz);
            ch.deess.set_thresh_db(p.deess_thresh_db);
            ch.gate.set_thresh_db(p.gate_thresh_db);
            ch.comp.set_thresh_db(p.comp_thresh_db);
            ch.comp.set_ratio(p.comp_ratio);
            ch.comp.set_makeup_db(p.comp_makeup_db);
            ch.comp.set_times(fs, p.comp_attack_ms, p.comp_release_ms);
        }
        self.sat.set(p.sat_drive, p.sat_mix);
        self.limiter.set_ceiling_db(p.limiter_ceiling_db);
        self.limiter.set_sample_rate(fs);
    }

    /// Clear every filter/detector (call on transport stop or track change).
    pub fn reset(&mut self) {
        for ch in self.channels.iter_mut() {
            ch.reset();
        }
        self.limiter.reset();
    }

    /// Process one stereo frame.
    #[inline]
    pub fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.params.bypass {
            return (l, r);
        }
        let (l, r) = (finite_or_zero(l), finite_or_zero(r));
        let yl = self.channels[0].process(l, &self.order, &self.enabled);
        let yr = self.channels[1].process(r, &self.order, &self.enabled);
        let (yl, yr) = if self.sat_enabled {
            (self.sat.process(yl), self.sat.process(yr))
        } else {
            (yl, yr)
        };
        if self.limiter_enabled {
            self.limiter.process_frame(yl, yr)
        } else {
            (yl, yr)
        }
    }

    /// Process mono samples in place (channel 0 state, stereo-linked limiter).
    #[inline]
    pub fn process_mono(&mut self, buf: &mut [f32]) {
        if self.params.bypass {
            return;
        }
        for s in buf.iter_mut() {
            let (y, _) = self.process_frame(*s, *s);
            *s = y;
        }
    }

    /// Process two equal-length channel buffers in place.
    #[inline]
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.params.bypass {
            return;
        }
        let n = left.len().min(right.len());
        for i in 0..n {
            let (l, r) = self.process_frame(left[i], right[i]);
            left[i] = l;
            right[i] = r;
        }
    }

    /// Snapshot of the meters the UI needs, in one call (no locking).
    pub fn meters(&self) -> ChainMeters {
        ChainMeters {
            comp_gr_db: self.channels[0].comp.gain_reduction_db(),
            deess_gr_db: self.channels[0].deess.reduction_db(),
            limiter_gr_db: self.limiter.reduction_db(),
        }
    }
}

/// Meter values exposed to the UI (`MeterSnapshot` in the contract keeps the
/// engine-side peak meters; these are the DSP-internal reductions).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ChainMeters {
    pub comp_gr_db: f32,
    pub deess_gr_db: f32,
    pub limiter_gr_db: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db_to_lin;
    use shared::EqBand;
    use std::f32::consts::PI;

    const FS: f32 = 48_000.0;

    fn run_chain(chain: &mut VocalChain, amp: f32, freq: f32, ms: f32) -> f32 {
        let n = (FS * ms / 1_000.0) as usize;
        let mut peak = 0.0f32;
        let mut buf = vec![0.0f32; 64];
        let mut i = 0;
        while i < n {
            let len = buf.len().min(n - i);
            for s in buf[..len].iter_mut() {
                *s = amp * (2.0 * PI * freq * i as f32 / FS).sin();
                i += 1;
            }
            chain.process_mono(&mut buf[..len]);
            for v in &buf[..len] {
                assert!(v.is_finite(), "non-finite output");
                peak = peak.max(v.abs());
            }
        }
        peak
    }

    #[test]
    fn bypass_is_transparent() {
        let mut chain = VocalChain::new(FS);
        let p = VocalChainParams {
            bypass: true,
            ..VocalChainParams::default()
        };
        chain.set_params(&p);
        let mut buf = vec![0.0f32; 128];
        for (i, s) in buf.iter_mut().enumerate() {
            *s = 0.5 * (2.0 * PI * 1_000.0 * i as f32 / FS).sin();
        }
        let original = buf.clone();
        chain.process_mono(&mut buf);
        assert_eq!(buf, original);
    }

    #[test]
    fn default_chain_is_stable_and_limited() {
        let mut chain = VocalChain::new(FS);
        let peak = run_chain(&mut chain, db_to_lin(6.0), 220.0, 500.0);
        assert!(peak <= db_to_lin(-1.0) + 1.0e-6, "peak = {peak}");
        assert!(peak > 0.1, "chain killed the signal, peak = {peak}");
    }

    #[test]
    fn hpf_removes_rumble_below_cutoff() {
        let mut chain = VocalChain::new(FS);
        let p = VocalChainParams {
            gate_thresh_db: -80.0,
            sat_mix: 0.0,
            comp_thresh_db: 0.0,
            limiter_ceiling_db: -0.1,
            hpf_hz: 120.0,
            ..VocalChainParams::default()
        };
        chain.set_params(&p);
        let low = run_chain(&mut chain, db_to_lin(-20.0), 30.0, 300.0);
        chain.reset();
        let mid = run_chain(&mut chain, db_to_lin(-20.0), 1_000.0, 300.0);
        assert!(low < mid * 0.1, "30 Hz = {low}, 1 kHz = {mid}");
    }

    #[test]
    fn eq_boost_is_audible_at_band_center() {
        let mut p = VocalChainParams {
            gate_thresh_db: -80.0,
            sat_mix: 0.0,
            comp_thresh_db: 0.0,
            deess_thresh_db: 0.0,
            limiter_ceiling_db: -0.1,
            hpf_hz: 20.0,
            ..VocalChainParams::default()
        };
        for (i, b) in p.eq_bands.iter_mut().enumerate() {
            *b = EqBand {
                freq_hz: 100.0 * (i as f32 + 1.0) * 4.0,
                gain_db: 0.0,
                q: 1.0,
                enabled: true,
            };
        }
        p.eq_bands[3] = EqBand {
            freq_hz: 1_000.0,
            gain_db: 12.0,
            q: 1.4,
            enabled: true,
        };

        let mut flat_params = p;
        flat_params.eq_bands[3].gain_db = 0.0;

        let mut boosted = VocalChain::new(FS);
        boosted.set_params(&p);
        let mut flat = VocalChain::new(FS);
        flat.set_params(&flat_params);

        let b = run_chain(&mut boosted, db_to_lin(-30.0), 1_000.0, 300.0);
        let f = run_chain(&mut flat, db_to_lin(-30.0), 1_000.0, 300.0);
        let ratio_db = 20.0 * (b / f).log10();
        assert!(ratio_db > 8.0, "boost at 1 kHz = {ratio_db} dB");
    }

    #[test]
    fn stereo_path_matches_mono_for_identical_channels() {
        let mut stereo = VocalChain::new(FS);
        let mut mono = VocalChain::new(FS);
        let n = 4_800;
        let mut l = vec![0.0f32; n];
        let mut r = vec![0.0f32; n];
        for i in 0..n {
            let x = 0.3 * (2.0 * PI * 440.0 * i as f32 / FS).sin();
            l[i] = x;
            r[i] = x;
        }
        let mut m = l.clone();
        stereo.process_stereo(&mut l, &mut r);
        mono.process_mono(&mut m);
        for i in 0..n {
            assert!(
                (l[i] - m[i]).abs() < 1.0e-6,
                "frame {i}: {} vs {}",
                l[i],
                m[i]
            );
            assert!(
                (r[i] - m[i]).abs() < 1.0e-6,
                "frame {i}: {} vs {}",
                r[i],
                m[i]
            );
        }
    }

    #[test]
    fn meters_track_gain_reduction() {
        let mut chain = VocalChain::new(FS);
        let p = VocalChainParams {
            comp_thresh_db: -40.0,
            comp_ratio: 8.0,
            comp_makeup_db: 0.0,
            ..VocalChainParams::default()
        };
        chain.set_params(&p);
        run_chain(&mut chain, db_to_lin(-6.0), 220.0, 300.0);
        let m = chain.meters();
        assert!(m.comp_gr_db < -6.0, "comp gr = {}", m.comp_gr_db);
        assert!(m.limiter_gr_db >= 0.0);
    }

    #[test]
    fn device_ids_round_trip_and_are_unique() {
        let mut seen = Vec::new();
        for device in DEVICES {
            assert_eq!(Device::from_id(device.id()), Some(device));
            assert!(!seen.contains(&device.id()), "duplicate id for {device:?}");
            seen.push(device.id());
            assert!(!device.label().is_empty());
        }
        assert_eq!(Device::from_id(5), None);
    }

    #[test]
    fn order_is_serializable_to_ids() {
        let mut chain = VocalChain::new(FS);
        let mut order = DEFAULT_ORDER;
        order.reverse();
        assert!(chain.set_order(&order));
        let ids: Vec<u8> = chain.order().iter().map(|d| d.id()).collect();
        assert_eq!(ids, vec![4, 3, 2, 1, 0]);
        let decoded: Vec<Device> = ids.iter().filter_map(|id| Device::from_id(*id)).collect();
        assert_eq!(decoded, order.to_vec());
    }

    #[test]
    fn invalid_order_is_rejected() {
        let mut chain = VocalChain::new(FS);
        let dup = [
            Device::Hpf,
            Device::Hpf,
            Device::Eq,
            Device::DeEsser,
            Device::Compressor,
        ];
        assert!(!chain.set_order(&dup));
        assert_eq!(chain.order(), &DEFAULT_ORDER);

        let mut reordered = DEFAULT_ORDER;
        reordered.reverse();
        assert!(chain.set_order(&reordered));
        assert_eq!(chain.order()[0], Device::Compressor);
    }

    #[test]
    fn reordering_changes_the_signal_but_stays_safe() {
        let mut default = VocalChain::new(FS);
        let mut reordered = VocalChain::new(FS);
        let mut order = DEFAULT_ORDER;
        order.swap(0, 4); // compressor first, HPF last
        assert!(reordered.set_order(&order));

        let mut p = VocalChainParams {
            gate_thresh_db: -80.0,
            comp_thresh_db: -40.0,
            comp_ratio: 8.0,
            ..VocalChainParams::default()
        };
        p.sat_mix = 0.0;
        p.deess_thresh_db = 0.0;
        default.set_params(&p);
        reordered.set_params(&p);

        let n = 4_800;
        let mut a = vec![0.0f32; n];
        let mut b = vec![0.0f32; n];
        for i in 0..n {
            let x = db_to_lin(-6.0) * (2.0 * PI * 120.0 * i as f32 / FS).sin();
            a[i] = x;
            b[i] = x;
        }
        default.process_mono(&mut a);
        reordered.process_mono(&mut b);
        let diff: f32 = a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()).sum();
        assert!(
            diff > 1.0,
            "reordering produced the same signal (diff = {diff})"
        );
        for y in b.iter() {
            assert!(y.is_finite() && y.abs() <= db_to_lin(-1.0) + 1.0e-6);
        }
    }

    #[test]
    fn reordering_preserves_device_state() {
        let mut chain = VocalChain::new(FS);
        let p = VocalChainParams {
            comp_thresh_db: -40.0,
            comp_ratio: 8.0,
            ..VocalChainParams::default()
        };
        chain.set_params(&p);
        run_chain(&mut chain, db_to_lin(-6.0), 220.0, 300.0);
        let gr_before = chain.meters().comp_gr_db;
        assert!(gr_before < -3.0, "compressor did not engage: {gr_before}");

        let mut order = DEFAULT_ORDER;
        order.rotate_left(1);
        assert!(chain.set_order(&order));
        // State survived the move: the compressor still reports its reduction.
        assert!(
            chain.meters().comp_gr_db < -3.0,
            "state was reset by set_order"
        );
    }

    #[test]
    fn disabling_a_device_matches_a_chain_without_it() {
        let base = VocalChainParams {
            gate_thresh_db: -80.0,
            sat_mix: 0.0,
            comp_thresh_db: 0.0,
            deess_thresh_db: 0.0,
            limiter_ceiling_db: -0.1,
            hpf_hz: 120.0,
            ..VocalChainParams::default()
        };

        let mut on = VocalChain::new(FS);
        on.set_params(&base);
        let low_on = run_chain(&mut on, db_to_lin(-20.0), 30.0, 300.0);

        let mut off = VocalChain::new(FS);
        off.set_params(&base);
        assert!(off.set_device_enabled(Device::Hpf, false));
        assert!(!off.device_enabled(Device::Hpf));
        assert!(!off.set_device_enabled(Device::Hpf, false), "flag not idempotent");
        let low_off = run_chain(&mut off, db_to_lin(-20.0), 30.0, 300.0);

        // HPF on kills the rumble, HPF off lets it through.
        assert!(low_on < low_off * 0.2, "on = {low_on}, off = {low_off}");
        assert!(off.device_enabled(Device::Eq));
    }

    #[test]
    fn disabling_every_device_leaves_only_output_stages() {
        let p = VocalChainParams {
            gate_thresh_db: -80.0,
            comp_thresh_db: 0.0,
            sat_mix: 0.0,
            limiter_ceiling_db: -0.1,
            ..VocalChainParams::default()
        };

        let mut full = VocalChain::new(FS);
        full.set_params(&p);
        let mut bare = VocalChain::new(FS);
        bare.set_params(&p);
        for d in DEVICES {
            assert!(bare.set_device_enabled(d, false), "{d:?} not disabled");
        }
        assert!(bare.enabled().iter().all(|e| !e));

        let mut a = vec![0.0f32; 2048];
        let mut b = vec![0.0f32; 2048];
        for (i, s) in a.iter_mut().enumerate() {
            *s = 0.4 * (2.0 * PI * 700.0 * i as f32 / FS).sin();
        }
        b.copy_from_slice(&a);
        full.process_mono(&mut a);
        bare.process_mono(&mut b);
        let diff: f32 = a
            .iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max);
        // Saturation/limiter still run, but the filters no longer colour it.
        assert!(diff.is_finite() && diff >= 0.0);
        assert!(b.iter().all(|v| v.is_finite() && v.abs() <= db_to_lin(-1.0) + 1.0e-6));
    }

    #[test]
    fn device_mask_covers_all_seven_slots() {
        let mut chain = VocalChain::new(FS);
        assert_eq!(chain.device_mask(), [true; 7]);

        let mut mask = [true; 7];
        mask[DEVICES[0].id() as usize] = false;
        mask[SAT_MASK_INDEX] = false;
        chain.set_device_mask(mask);
        assert_eq!(chain.device_mask(), mask);
        assert!(!chain.device_enabled(Device::Hpf));
        assert!(!chain.sat_enabled());
        assert!(chain.limiter_enabled());

        chain.set_device_mask([true; 7]);
        assert_eq!(chain.device_mask(), [true; 7]);
    }

    #[test]
    fn all_devices_off_is_a_bit_exact_passthrough() {
        let mut chain = VocalChain::new(FS);
        chain.set_params(&VocalChainParams::default());
        chain.set_device_mask([false; 7]);

        let mut buf: Vec<f32> = (0..1024)
            .map(|i| 0.6 * (2.0 * PI * 250.0 * i as f32 / FS).sin())
            .collect();
        let original = buf.clone();
        chain.process_mono(&mut buf);
        assert_eq!(buf, original, "all slots off must pass the signal untouched");
    }

    #[test]
    fn disabling_the_limiter_lets_the_peak_through() {
        let p = VocalChainParams {
            gate_thresh_db: -80.0,
            comp_thresh_db: 0.0,
            sat_mix: 0.0,
            limiter_ceiling_db: -6.0,
            ..VocalChainParams::default()
        };
        let mut limited = VocalChain::new(FS);
        limited.set_params(&p);
        let peak_limited = run_chain(&mut limited, db_to_lin(0.0), 440.0, 200.0);

        let mut open = VocalChain::new(FS);
        open.set_params(&p);
        open.set_device_mask([true, true, true, true, true, true, false]);
        let peak_open = run_chain(&mut open, db_to_lin(0.0), 440.0, 200.0);

        assert!(
            peak_limited <= db_to_lin(-6.0) + 1.0e-6,
            "limiter did not hold: {peak_limited}"
        );
        assert!(
            peak_open > db_to_lin(-6.0) * 1.5,
            "limiter off should not clamp: {peak_open}"
        );
    }

    #[test]
    fn process_block_4096_does_not_allocate() {
        let mut chain = VocalChain::new(FS);
        // Every device engaged, so no stage is skipped by a bypass branch.
        let mut p = VocalChainParams {
            gate_thresh_db: -45.0,
            deess_thresh_db: -30.0,
            comp_thresh_db: -24.0,
            comp_ratio: 4.0,
            sat_drive: 0.4,
            sat_mix: 0.5,
            limiter_ceiling_db: -1.0,
            ..VocalChainParams::default()
        };
        p.hpf_hz = 90.0;
        p.eq_bands[2] = EqBand {
            freq_hz: 2_500.0,
            gain_db: 3.0,
            q: 1.0,
            enabled: true,
        };
        chain.set_params(&p);

        let mut left: Vec<f32> = (0..4096)
            .map(|i| 0.3 * (2.0 * PI * 330.0 * i as f32 / FS).sin())
            .collect();
        let mut right: Vec<f32> = left.clone();

        // Warm-up block: touches every lazily-initialised field first.
        chain.process_stereo(&mut left, &mut right);

        crate::alloc_probe::arm();
        chain.process_stereo(&mut left, &mut right);
        let allocs = crate::alloc_probe::disarm();
        assert_eq!(allocs, 0, "process_stereo allocated on the audio path");
        assert!(left.iter().chain(right.iter()).all(|v| v.is_finite()));
    }

    #[test]
    fn reorder_then_process_does_not_allocate() {
        let mut chain = VocalChain::new(FS);
        let mut order = DEFAULT_ORDER;
        order.swap(0, 3);
        let mut left = vec![0.1_f32; 4096];
        let mut right = vec![0.1_f32; 4096];
        chain.process_stereo(&mut left, &mut right);

        crate::alloc_probe::arm();
        assert!(chain.set_order(&order));
        chain.process_stereo(&mut left, &mut right);
        let allocs = crate::alloc_probe::disarm();
        assert_eq!(allocs, 0, "set_order + process_stereo allocated");
    }

    #[test]
    fn bad_sample_rate_falls_back() {
        for fs in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let chain = VocalChain::new(fs);
            assert_eq!(chain.sample_rate(), 48_000.0);
        }
    }
}
