//! Noise gate with hysteresis and smoothed gain (click-free open/close).

use crate::envelope::Envelope;
use crate::lin_to_db;

/// Hysteresis below the threshold before the gate closes again.
const HYSTERESIS_DB: f32 = 6.0;
/// Gain ramp times.
const OPEN_MS: f32 = 5.0;
const CLOSE_MS: f32 = 120.0;
/// Below this, snap the gain to zero to keep denormals out of the chain.
const FLUSH_THRESHOLD: f32 = 1.0e-30;

#[derive(Debug, Clone, Copy)]
pub struct Gate {
    env: Envelope,
    gain: f32,
    open: bool,
    thresh_db: f32,
    open_coeff: f32,
    close_coeff: f32,
}

impl Default for Gate {
    fn default() -> Self {
        let mut g = Self {
            env: Envelope::new(),
            gain: 0.0,
            open: false,
            thresh_db: -60.0,
            open_coeff: 0.0,
            close_coeff: 0.0,
        };
        g.set_sample_rate(48_000.0);
        g.set_thresh_db(-60.0);
        g
    }
}

impl Gate {
    pub fn set_sample_rate(&mut self, fs: f32) {
        // Detector: fast to open, slow to close (we smooth the gain separately).
        self.env.set_times(fs, 1.0, 60.0);
        self.open_coeff = (-1.0 / (fs * OPEN_MS / 1_000.0)).exp();
        self.close_coeff = (-1.0 / (fs * CLOSE_MS / 1_000.0)).exp();
    }

    pub fn set_thresh_db(&mut self, db: f32) {
        self.thresh_db = db.clamp(-80.0, -10.0);
    }

    pub fn reset(&mut self) {
        self.env.reset();
        self.gain = 0.0;
        self.open = false;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let env_db = lin_to_db(self.env.process(x));
        let open_thresh = self.thresh_db;
        let close_thresh = self.thresh_db - HYSTERESIS_DB;

        if self.open {
            if env_db < close_thresh {
                self.open = false;
            }
        } else if env_db > open_thresh {
            self.open = true;
        }

        let target = if self.open { 1.0 } else { 0.0 };
        let coeff = if target > self.gain {
            self.open_coeff
        } else {
            self.close_coeff
        };
        self.gain = coeff * self.gain + (1.0 - coeff) * target;
        if self.gain < FLUSH_THRESHOLD {
            self.gain = 0.0;
        }
        x * self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db_to_lin;
    use std::f32::consts::PI;

    const FS: f32 = 48_000.0;

    fn run(gate: &mut Gate, amp: f32, freq: f32, ms: f32) -> f32 {
        let n = (FS * ms / 1_000.0) as usize;
        let mut peak = 0.0f32;
        for i in 0..n {
            let x = amp * (2.0 * PI * freq * i as f32 / FS).sin();
            peak = peak.max(gate.process(x).abs());
        }
        peak
    }

    #[test]
    fn loud_signal_passes_through() {
        let mut g = Gate::default();
        // -20 dBFS sine, well above the -60 dB threshold.
        let peak = run(&mut g, db_to_lin(-20.0), 220.0, 100.0);
        assert!(peak > db_to_lin(-21.0), "peak = {peak}");
    }

    #[test]
    fn quiet_signal_is_muted() {
        let mut g = Gate::default();
        // -75 dBFS sine, below threshold - 6 dB hysteresis.
        let peak = run(&mut g, db_to_lin(-75.0), 220.0, 300.0);
        assert!(peak < db_to_lin(-70.0), "peak = {peak}");
    }

    #[test]
    fn closes_only_below_hysteresis() {
        let mut g = Gate::default();
        run(&mut g, db_to_lin(-20.0), 220.0, 50.0);
        // -63 dBFS is above thresh-6 (-66) but below thresh: gate must stay open.
        let peak = run(&mut g, db_to_lin(-63.0), 220.0, 100.0);
        assert!(
            peak > db_to_lin(-64.0),
            "gate closed too early, peak = {peak}"
        );
    }

    #[test]
    fn gain_ramps_are_click_free_on_open_and_close() {
        let mut g = Gate::default();
        g.set_thresh_db(-20.0);

        // Open: constant 0.25 input, gate gain ramps with a 5 ms time constant.
        let mut prev = 0.0_f32;
        let mut max_open_delta = 0.0_f32;
        for _ in 0..2_400 {
            let y = g.process(0.25);
            max_open_delta = max_open_delta.max((y - prev).abs());
            prev = y;
        }
        // An instant open would jump by 0.25; the ramp moves ~1e-3 per sample.
        assert!(
            max_open_delta < 0.002,
            "opening click: max delta = {max_open_delta}"
        );
        assert!(
            prev > 0.24,
            "gate did not open after 50 ms: output = {prev}"
        );

        // Close: ease the input down to -28 dBFS (below threshold - 6 dB
        // hysteresis), then let the 120 ms close ramp take over.
        let ramp_len = 960;
        for i in 0..ramp_len {
            let t = (i + 1) as f32 / ramp_len as f32;
            let amp = 0.25 + (0.04 - 0.25) * t;
            let _ = g.process(amp);
        }
        let mut max_close_delta = 0.0_f32;
        let mut last = g.process(0.04);
        for _ in 0..(FS * 1.5) as usize {
            let y = g.process(0.04);
            max_close_delta = max_close_delta.max((y - last).abs());
            last = y;
        }
        assert!(
            max_close_delta < 1.0e-4,
            "closing click: max delta = {max_close_delta}"
        );
        assert!(
            last.abs() < 1.0e-4,
            "gate did not close: output = {last}"
        );
    }
}
