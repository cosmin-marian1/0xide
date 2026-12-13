//! Noise gate with hysteresis and smoothed gain (click-free open/close).

use crate::envelope::Envelope;
use crate::lin_to_db;

/// Hysteresis below the threshold before the gate closes again.
const HYSTERESIS_DB: f32 = 6.0;
/// Gain ramp times.
const OPEN_MS: f32 = 5.0;
const CLOSE_MS: f32 = 120.0;

#[derive(Debug, Clone, Copy)]
pub struct Gate {
    env: Envelope,
    gain: f32,
    open: bool,
    thresh_db: f32,
    fs: f32,
}

impl Default for Gate {
    fn default() -> Self {
        let mut g = Self {
            env: Envelope::new(),
            gain: 0.0,
            open: false,
            thresh_db: -60.0,
            fs: 48_000.0,
        };
        g.set_sample_rate(48_000.0);
        g.set_thresh_db(-60.0);
        g
    }
}

impl Gate {
    pub fn set_sample_rate(&mut self, fs: f32) {
        self.fs = fs;
        // Detector: fast to open, slow to close (we smooth the gain separately).
        self.env.set_times(fs, 1.0, 60.0);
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
        let ms = if target > self.gain {
            OPEN_MS
        } else {
            CLOSE_MS
        };
        let coeff = (-1.0 / (self.fs * ms / 1_000.0)).exp();
        self.gain = coeff * self.gain + (1.0 - coeff) * target;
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
}
