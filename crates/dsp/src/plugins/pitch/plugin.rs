//! Native monophonic vocal pitch correction plugin (P01).
//!
//! Pipeline:
//! 1. Streaming YIN pitch detection (decimated internally, see [`PitchDetector`]).
//! 2. Key/scale target selection + retune speed, humanize, flex tune, strength,
//!    vibrato and natural/robotic modes.
//! 3. Stereo STFT phase-vocoder pitch shifter (N=1024, hop=256, Hann WOLA) with
//!    spectral-envelope formant preservation and independent formant shifting.
//!    Unvoiced frames/consonants are smoothly returned to the dry pitch.
//!
//! All buffers are fixed in `new`/`prepare`; `process_frame` is allocation-,
//! lock- and I/O-free. Latency is fixed at [`LATENCY_SAMPLES`] and reported to
//! the engine for plug-in delay compensation.

use std::f32::consts::PI;
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use shared::plugins::{descriptor, default_params, PLUGIN_KIND_PITCH_CORRECT};

use crate::plugins::{DspPlugin, DelayLine, PluginMeter};

const N: usize = 1024;
const HOP: usize = 256;
const BINS: usize = N / 2 + 1;
const WOLA_SUM: f32 = 1.5;
/// Output delay of the STFT engine: first synthesized sample is emitted when
/// input sample N-1 arrives, so the plugin is delayed by N-1 samples.
pub const LATENCY_SAMPLES: u32 = (N - 1) as u32;

const PARAM_COUNT: usize = 17;
const P_KEY_ROOT: usize = 0;
const P_SCALE: usize = 1;
const P_CUSTOM_MASK: usize = 2;
const P_RETUNE_SPEED: usize = 3;
const P_HUMANIZE: usize = 4;
const P_FLEX_TUNE: usize = 5;
const P_STRENGTH: usize = 6;
const P_FORMANT_PRESERVE: usize = 7;
const P_FORMANT_SHIFT: usize = 8;
const P_VIBRATO_DEPTH: usize = 9;
const P_VIBRATO_RATE: usize = 10;
const P_RANGE_LOW: usize = 11;
const P_RANGE_HIGH: usize = 12;
const P_MODE: usize = 13;
const P_CONSONANT_PRESERVE: usize = 14;
const _P_LATENCY_MODE: usize = 15;
const P_MIX: usize = 16;

struct StftChannel {
    fft_fwd: Arc<dyn RealToComplex<f32>>,
    fft_inv: Arc<dyn ComplexToReal<f32>>,
    scratch_fwd: Vec<Complex<f32>>,
    scratch_inv: Vec<Complex<f32>>,
    window: Vec<f32>,
    in_ring: Vec<f32>,
    in_write: usize,
    total: u64,
    fft_in: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    out_spec: Vec<Complex<f32>>,
    ifft_out: Vec<f32>,
    mags: Vec<f32>,
    env: Vec<f32>,
    angles: Vec<f32>,
    phases: Vec<f32>,
    prev_phase: Vec<f32>,
    syn_phase: Vec<f32>,
    first_frame: bool,
    ola: Vec<f32>,
    pending: Vec<f32>,
    p_read: usize,
    p_write: usize,
    p_len: usize,
}

impl StftChannel {
    fn new() -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft_fwd = planner.plan_fft_forward(N);
        let fft_inv = planner.plan_fft_inverse(N);
        let scratch_fwd = fft_fwd.make_scratch_vec();
        let scratch_inv = fft_inv.make_scratch_vec();
        let window: Vec<f32> = (0..N)
            .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / N as f32).cos())
            .collect();
        Self {
            fft_fwd,
            fft_inv,
            scratch_fwd,
            scratch_inv,
            window,
            in_ring: vec![0.0; N],
            in_write: 0,
            total: 0,
            fft_in: vec![0.0; N],
            spectrum: vec![Complex::new(0.0, 0.0); BINS],
            out_spec: vec![Complex::new(0.0, 0.0); BINS],
            ifft_out: vec![0.0; N],
            mags: vec![0.0; BINS],
            env: vec![0.0; BINS],
            angles: vec![0.0; BINS],
            phases: vec![0.0; BINS],
            prev_phase: vec![0.0; BINS],
            syn_phase: vec![0.0; BINS],
            first_frame: true,
            ola: vec![0.0; N],
            pending: vec![0.0; 4 * N],
            p_read: 0,
            p_write: 0,
            p_len: 0,
        }
    }

    fn reset(&mut self) {
        self.in_ring.fill(0.0);
        self.in_write = 0;
        self.total = 0;
        self.fft_in.fill(0.0);
        self.out_spec.fill(Complex::new(0.0, 0.0));
        self.ifft_out.fill(0.0);
        self.mags.fill(0.0);
        self.env.fill(0.0);
        self.angles.fill(0.0);
        self.phases.fill(0.0);
        self.prev_phase.fill(0.0);
        self.syn_phase.fill(0.0);
        self.first_frame = true;
        self.ola.fill(0.0);
        self.pending.fill(0.0);
        self.p_read = 0;
        self.p_write = 0;
        self.p_len = 0;
    }

    #[inline]
    fn push_pending(&mut self, value: f32) {
        let cap = self.pending.len();
        if self.p_len < cap {
            self.pending[self.p_write] = if value.is_finite() { value } else { 0.0 };
            self.p_write = if self.p_write + 1 == cap { 0 } else { self.p_write + 1 };
            self.p_len += 1;
        }
    }

    #[inline]
    fn pop_pending(&mut self) -> f32 {
        if self.p_len == 0 {
            return 0.0;
        }
        let cap = self.pending.len();
        let value = self.pending[self.p_read];
        self.p_read = if self.p_read + 1 == cap { 0 } else { self.p_read + 1 };
        self.p_len -= 1;
        value
    }

    #[inline]
    fn push_sample(
        &mut self,
        sample: f32,
        ratio: f32,
        preserve: f32,
        formant_scale: f32,
    ) -> f32 {
        let input = if sample.is_finite() { sample } else { 0.0 };
        self.in_ring[self.in_write] = input;
        self.in_write = if self.in_write + 1 == N { 0 } else { self.in_write + 1 };
        self.total += 1;
        if self.total >= N as u64 && (self.total - N as u64).is_multiple_of(HOP as u64) {
            self.process_frame(ratio, preserve, formant_scale);
        }
        self.pop_pending()
    }

    fn process_frame(&mut self, ratio: f32, preserve: f32, formant_scale: f32) {
        // Chronological windowed frame from the input ring.
        for i in 0..N {
            let pos = self.in_write + i;
            let pos = if pos >= N { pos - N } else { pos };
            self.fft_in[i] = self.in_ring[pos] * self.window[i];
        }
        if self
            .fft_fwd
            .process_with_scratch(&mut self.fft_in, &mut self.spectrum, &mut self.scratch_fwd)
            .is_err()
        {
            return;
        }

        // Magnitudes, phases and smoothed spectral envelope.
        for k in 0..BINS {
            let c = self.spectrum[k];
            self.mags[k] = c.norm();
            self.phases[k] = c.arg();
        }
        for k in 0..BINS {
            let rad = ((k as f32 * 0.12) as usize).max(2);
            let lo = k.saturating_sub(rad);
            let hi = (k + rad).min(BINS - 1);
            let mut sum = 0.0_f32;
            for &mag in &self.mags[lo..=hi] {
                sum += (mag + 1.0e-9).ln();
            }
            self.env[k] = (sum / (hi - lo + 1) as f32).exp();
        }

        // Instantaneous phase advance per analysis hop.
        for k in 0..BINS {
            let expected = 2.0 * PI * k as f32 * HOP as f32 / N as f32;
            let delta = wrap_phase(self.phases[k] - self.prev_phase[k] - expected);
            self.angles[k] = expected + delta;
            self.prev_phase[k] = self.phases[k];
        }

        self.out_spec.fill(Complex::new(0.0, 0.0));
        let r = ratio.clamp(0.5, 2.0);
        let fs_scale = formant_scale.clamp(0.5, 2.0);
        let max_src = (BINS - 2) as f32;
        for k_out in 1..BINS - 1 {
            let k_src_f = k_out as f32 / r;
            if k_src_f >= max_src {
                break;
            }
            let k0 = k_src_f.floor() as usize;
            let frac = k_src_f - k0 as f32;
            let k1 = (k0 + 1).min(BINS - 1);
            let mag_raw = self.mags[k0] * (1.0 - frac) + self.mags[k1] * frac;
            let angle_src = self.angles[k0] * (1.0 - frac) + self.angles[k1] * frac;
            let env_src = sample_linear(&self.env, k_src_f).max(1.0e-9);
            let env_target = sample_linear(&self.env, k_out as f32 / fs_scale).max(1.0e-9);
            let factor_raw = (env_target / env_src).clamp(0.02, 50.0);
            let factor = 1.0 + preserve * (factor_raw - 1.0);
            let mag_out = mag_raw * factor;

            if self.first_frame {
                let phase_src = self.phases[k0] * (1.0 - frac) + self.phases[k1] * frac;
                self.syn_phase[k_out] = wrap_phase(phase_src);
            } else {
                self.syn_phase[k_out] =
                    wrap_phase(self.syn_phase[k_out] + r * angle_src);
            }
            let phase = self.syn_phase[k_out];
            self.out_spec[k_out] = Complex::new(mag_out * phase.cos(), mag_out * phase.sin());
        }
        self.out_spec[0] = Complex::new(0.0, 0.0);
        self.out_spec[BINS - 1] = Complex::new(0.0, 0.0);
        if self.first_frame {
            self.first_frame = false;
        }

        if self
            .fft_inv
            .process_with_scratch(&mut self.out_spec, &mut self.ifft_out, &mut self.scratch_inv)
            .is_err()
        {
            return;
        }

        let scale = 1.0 / (N as f32 * WOLA_SUM);
        for i in 0..N {
            self.ola[i] += self.ifft_out[i] * scale * self.window[i];
        }
        for i in 0..HOP {
            let v = self.ola[i];
            self.push_pending(v);
        }
        self.ola.copy_within(HOP..N, 0);
        self.ola[N - HOP..].fill(0.0);
    }
}

#[inline]
fn wrap_phase(mut phase: f32) -> f32 {
    while phase > PI {
        phase -= 2.0 * PI;
    }
    while phase < -PI {
        phase += 2.0 * PI;
    }
    phase
}

#[inline]
fn sample_linear(values: &[f32], pos: f32) -> f32 {
    let max = (values.len() - 1) as f32;
    let clamped = pos.clamp(0.0, max);
    let i0 = clamped.floor() as usize;
    let frac = clamped - i0 as f32;
    let i1 = (i0 + 1).min(values.len() - 1);
    values[i0] * (1.0 - frac) + values[i1] * frac
}

pub struct PitchCorrectPlugin {
    sample_rate: f32,
    params: Vec<f32>,
    detector: super::PitchDetector,
    left: StftChannel,
    right: StftChannel,
    dry_l: DelayLine,
    dry_r: DelayLine,
    correction_semitone: f32,
    alpha_voiced: f32,
    alpha_unvoiced: f32,
    lfo_phase: f32,
    humanize_phase: f32,
    meter: PluginMeter,
}

impl PitchCorrectPlugin {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = normalize_rate(sample_rate);
        let params = default_params(PLUGIN_KIND_PITCH_CORRECT)
            .unwrap_or_else(|| vec![0.0; PARAM_COUNT]);
        let mut plugin = Self {
            sample_rate,
            params,
            detector: super::PitchDetector::new(sample_rate),
            left: StftChannel::new(),
            right: StftChannel::new(),
            dry_l: DelayLine::new(N + 2),
            dry_r: DelayLine::new(N + 2),
            correction_semitone: 0.0,
            alpha_voiced: 0.05,
            alpha_unvoiced: 0.5,
            lfo_phase: 0.0,
            humanize_phase: 0.0,
            meter: PluginMeter::default(),
        };
        plugin.dry_l.set_delay_samples(LATENCY_SAMPLES as f32);
        plugin.dry_r.set_delay_samples(LATENCY_SAMPLES as f32);
        plugin.update_derived();
        plugin
    }

    fn update_derived(&mut self) {
        let low = self.params[P_RANGE_LOW];
        let high = self.params[P_RANGE_HIGH];
        self.detector.set_range(low, high);
        let robotic = self.params[P_MODE] >= 0.5;
        let retune = self.params[P_RETUNE_SPEED].clamp(0.0, 1.0);
        let tau_ms = if robotic {
            0.5
        } else {
            2.0 + (1.0 - retune) * 180.0
        };
        self.alpha_voiced = one_pole_alpha(tau_ms, self.sample_rate);
        let consonant = self.params[P_CONSONANT_PRESERVE].clamp(0.0, 1.0);
        let tau_unvoiced_ms = 1.0 + consonant * 10.0;
        self.alpha_unvoiced = one_pole_alpha(tau_unvoiced_ms, self.sample_rate);
    }

    fn target_ratio(&mut self, detection: super::PitchDetection) -> (f32, bool) {
        let robotic = self.params[P_MODE] >= 0.5;
        let voiced = detection.voiced && detection.confidence >= 0.5;
        let base_shift = if voiced {
            let key_root = self.params[P_KEY_ROOT].round() as i32;
            let scale = self.params[P_SCALE].round() as i32;
            let mask = self.params[P_CUSTOM_MASK].round() as u32;
            let target = nearest_scale_note(detection.midi_note, key_root, scale, mask);
            let mut error = target - detection.midi_note;
            let flex = if robotic { 0.0 } else { self.params[P_FLEX_TUNE] };
            let deadzone = flex * 0.15;
            if deadzone > 0.0 {
                if error.abs() <= deadzone {
                    error = 0.0;
                } else {
                    error -= error.signum() * deadzone;
                }
            }
            let strength = self.params[P_STRENGTH].clamp(0.0, 1.0);
            let natural_drift = if robotic {
                0.0
            } else {
                self.params[P_HUMANIZE] * 0.08 * self.humanize_phase.sin()
            };
            error * strength + natural_drift
        } else {
            0.0
        };
        let vibrato = self.params[P_VIBRATO_DEPTH] * 0.5 * self.lfo_phase.sin();
        let shift = base_shift + vibrato;
        let ratio = 2.0_f32.powf(shift.clamp(-12.0, 12.0) / 12.0);
        (ratio, voiced)
    }
}

impl DspPlugin for PitchCorrectPlugin {
    fn prepare(&mut self, sample_rate: f32) {
        let sr = normalize_rate(sample_rate);
        if (sr - self.sample_rate).abs() > f32::EPSILON {
            self.sample_rate = sr;
            self.detector = super::PitchDetector::new(sr);
        }
        self.reset();
        self.update_derived();
    }

    fn reset(&mut self) {
        self.detector.reset();
        self.left.reset();
        self.right.reset();
        self.dry_l.reset();
        self.dry_r.reset();
        self.correction_semitone = 0.0;
        self.lfo_phase = 0.0;
        self.humanize_phase = 0.0;
        self.meter = PluginMeter::default();
    }

    fn set_params(&mut self, params: &[f32]) {
        if params.len() != PARAM_COUNT {
            return;
        }
        if let Some(desc) = descriptor(PLUGIN_KIND_PITCH_CORRECT) {
            for (i, &value) in params.iter().enumerate() {
                let d = &desc.params[i];
                let raw = if value.is_finite() { value } else { d.default };
                let clamped = raw.clamp(d.min, d.max);
                self.params[i] = if d.taper == "discrete" {
                    clamped.round().clamp(d.min, d.max)
                } else {
                    clamped
                };
            }
        }
        self.update_derived();
    }

    fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let detection = self.detector.process_frame(left, right);
        let (ratio_target, voiced) = self.target_ratio(detection);

        // Smooth the correction amount / ratio in log domain to avoid clicks.
        let target_log = ratio_target.max(1.0e-3).log2();
        let current_log = self.correction_semitone / 12.0;
        let alpha = if voiced { self.alpha_voiced } else { self.alpha_unvoiced };
        let next_log = current_log + (target_log - current_log) * alpha;
        self.correction_semitone = next_log * 12.0;
        let ratio = 2.0_f32.powf(self.correction_semitone / 12.0);

        let vibrato_rate = self.params[P_VIBRATO_RATE].clamp(0.5, 12.0);
        self.lfo_phase += 2.0 * PI * vibrato_rate / self.sample_rate;
        if self.lfo_phase > 2.0 * PI {
            self.lfo_phase -= 2.0 * PI;
        }
        self.humanize_phase += 2.0 * PI * 0.3 / self.sample_rate;
        if self.humanize_phase > 2.0 * PI {
            self.humanize_phase -= 2.0 * PI;
        }

        let preserve = self.params[P_FORMANT_PRESERVE].clamp(0.0, 1.0);
        let formant_scale = 2.0_f32.powf(self.params[P_FORMANT_SHIFT] / 12.0);
        let wet_l = self.left.push_sample(left, ratio, preserve, formant_scale);
        let wet_r = self.right.push_sample(right, ratio, preserve, formant_scale);
        let dry_l = self.dry_l.process(left);
        let dry_r = self.dry_r.process(right);
        let mix = self.params[P_MIX].clamp(0.0, 100.0) / 100.0;
        let out_l = dry_l * (1.0 - mix) + wet_l * mix;
        let out_r = dry_r * (1.0 - mix) + wet_r * mix;

        self.meter.active = true;
        self.meter.input_peak = self.meter.input_peak.max(left.abs()).max(right.abs());
        self.meter.output_peak = self.meter.output_peak.max(out_l.abs()).max(out_r.abs());
        self.meter.value_a = detection.frequency_hz;
        self.meter.value_b = detection.confidence;
        self.meter.value_c = detection.cents_off();
        self.meter.value_d = ratio;
        (if out_l.is_finite() { out_l } else { 0.0 }, if out_r.is_finite() { out_r } else { 0.0 })
    }

    fn latency_samples(&self) -> u32 {
        LATENCY_SAMPLES
    }

    fn meter(&self) -> PluginMeter {
        self.meter
    }
}

#[inline]
fn normalize_rate(sample_rate: f32) -> f32 {
    if sample_rate.is_finite() && sample_rate >= 8_000.0 {
        sample_rate
    } else {
        48_000.0
    }
}

#[inline]
fn one_pole_alpha(tau_ms: f32, sample_rate: f32) -> f32 {
    let tau = (tau_ms.max(0.1) / 1000.0 * sample_rate).max(1.0);
    1.0 - (-1.0 / tau).exp()
}

fn is_allowed_pitch_class(pc: i32, key_root: i32, scale: i32, mask: u32) -> bool {
    let rel = (pc - key_root).rem_euclid(12) as usize;
    match scale {
        0 => true,
        1 => matches!(rel, 0 | 2 | 4 | 5 | 7 | 9 | 11),
        2 => matches!(rel, 0 | 2 | 3 | 5 | 7 | 8 | 10),
        3 => ((mask >> rel) & 1) != 0,
        _ => true,
    }
}

fn nearest_scale_note(midi: f32, key_root: i32, scale: i32, mask: u32) -> f32 {
    if scale <= 0 {
        return midi.round();
    }
    let center = midi.round() as i32;
    for dist in 0..=12 {
        for sign in [1, -1] {
            let candidate = center + dist * sign;
            if is_allowed_pitch_class(candidate.rem_euclid(12), key_root, scale, mask) {
                return candidate as f32;
            }
            if dist == 0 {
                break;
            }
        }
    }
    midi.round()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alloc_probe;

    fn params_default() -> Vec<f32> {
        default_params(PLUGIN_KIND_PITCH_CORRECT).unwrap()
    }

    #[test]
    fn scale_note_selection_major_minor_chromatic_custom() {
        // A minor scale (root A=9): G# (midi 68) should snap to A (69) or G (67)?
        // 68 is equidistant to G (67, allowed) and A (69, allowed); nearest returns +1 side -> 69.
        let a_minor = nearest_scale_note(68.0, 9, 2, 0);
        assert!(a_minor == 67.0 || a_minor == 69.0);
        // Chromatic keeps nearest semitone.
        assert_eq!(nearest_scale_note(60.3, 0, 0, 0), 60.0);
        // Custom mask: only root (bit 0).
        assert_eq!(nearest_scale_note(62.0, 0, 3, 1), 60.0);
        // Slightly sharp C# in C major is closer to D (allowed, 62) than C (60).
        assert_eq!(nearest_scale_note(61.2, 0, 1, 0), 62.0);
    }

    #[test]
    fn identity_path_reconstructs_delayed_input() {
        let mut p = PitchCorrectPlugin::new(48_000.0);
        let mut params = params_default();
        params[P_STRENGTH] = 0.0; // no correction
        params[P_FORMANT_PRESERVE] = 1.0;
        params[P_FORMANT_SHIFT] = 0.0;
        params[P_MIX] = 100.0;
        params[P_VIBRATO_DEPTH] = 0.0;
        params[P_HUMANIZE] = 0.0;
        p.set_params(&params);

        let peak_in = 2 * N + 300;
        let mut out = vec![0.0_f32; peak_in + 2 * N];
        for (i, slot) in out.iter_mut().enumerate() {
            let input = if i == peak_in { 0.5 } else { 0.0 };
            let (l, _) = p.process_frame(input, input);
            *slot = l;
        }
        let (hit, peak) = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .map(|(i, v)| (i, *v))
            .unwrap();
        assert!(
            (peak - 0.5).abs() < 0.08,
            "identity STFT peak {peak} at {hit} (expected 0.5)"
        );
        assert_eq!(hit as isize - peak_in as isize, LATENCY_SAMPLES as isize);
    }

    #[test]
    fn corrects_detuned_sine_toward_target_and_preserves_finiteness() {
        let rate = 48_000.0;
        let mut p = PitchCorrectPlugin::new(rate);
        let mut params = params_default();
        params[P_KEY_ROOT] = 0.0; // C
        params[P_SCALE] = 1.0; // C major: 220 Hz is A3 (57), detuned +35 cents should snap to A3
        params[P_RETUNE_SPEED] = 1.0;
        params[P_HUMANIZE] = 0.0;
        params[P_FLEX_TUNE] = 0.0;
        params[P_STRENGTH] = 1.0;
        params[P_FORMANT_PRESERVE] = 1.0;
        params[P_VIBRATO_DEPTH] = 0.0;
        params[P_MIX] = 100.0;
        p.set_params(&params);

        let start_hz = 220.0 * 2.0_f32.powf(0.35 / 12.0);
        let mut out = Vec::new();
        for i in 0..(rate as usize) {
            let t = i as f32 / rate;
            let s = (2.0 * PI * start_hz * t).sin() * 0.3;
            let (l, _) = p.process_frame(s, s);
            assert!(l.is_finite());
            if i > (rate as usize * 3 / 4) {
                out.push(l);
            }
        }
        let detected = estimate_sine_hz(&out, rate, 180.0, 320.0);
        assert!(
            (detected - 220.0).abs() < 4.0,
            "expected corrected pitch near 220 Hz, got {detected}"
        );
    }

    #[test]
    fn unvoiced_and_silence_stay_finite_and_allocation_free() {
        let mut p = PitchCorrectPlugin::new(48_000.0);
        let mut acc = 0.0_f32;
        alloc_probe::arm();
        for i in 0..24_000 {
            let s = if i % 97 == 0 { 0.8 } else { 0.0 };
            let (l, r) = p.process_frame(s, -s * 0.5);
            acc += l + r;
            assert!(l.is_finite() && r.is_finite());
        }
        let count = alloc_probe::disarm();
        assert_eq!(count, 0, "PitchCorrect allocated on the audio path");
        assert!(acc.is_finite());
    }

    #[test]
    fn handles_extreme_and_nonfinite_params() {
        let mut p = PitchCorrectPlugin::new(48_000.0);
        let mut params = params_default();
        params[P_STRENGTH] = 99.0;
        params[P_FORMANT_SHIFT] = -99.0;
        params[P_KEY_ROOT] = f32::NAN;
        p.set_params(&params);
        for _ in 0..4096 {
            let (l, r) = p.process_frame(0.1, -0.1);
            assert!(l.is_finite() && r.is_finite());
        }
    }

    fn estimate_sine_hz(samples: &[f32], rate: f32, min_hz: f32, max_hz: f32) -> f32 {
        // Coarse correlation-free parabolic DFT peak search on the tail.
        let n = samples.len().min(8192);
        let tail = &samples[samples.len() - n..];
        let mut best = (0.0_f32, 0.0_f32);
        let mut f = min_hz;
        while f <= max_hz {
            let mut re = 0.0_f32;
            let mut im = 0.0_f32;
            for (i, &s) in tail.iter().enumerate() {
                let w = 2.0 * PI * f * i as f32 / rate;
                re += s * w.cos();
                im -= s * w.sin();
                let _ = w;
            }
            let mag = (re * re + im * im).sqrt();
            if mag > best.1 {
                best = (f, mag);
            }
            f += 0.5;
        }
        best.0
    }
}
