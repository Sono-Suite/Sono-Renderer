//! Workload-adjusted expectations and stall thresholds.
//!
//! Formula (all times in seconds):
//!
//! ```text
//! expected  = clamp(base(phase) + 0.01 * chart_s
//!                   + frames * unit(phase, backend) * scale
//!                   * (1 + 0.1 * min(effects, 20)),  1 s, 24 h)
//!           where scale = megapixels for pixel phases, else 1;
//!           no estimate (missing frames, resolution or chart length) -> 600 s
//! no_progress = clamp(30 + 0.25 * expected, 30 s, 600 s)
//! absolute    = clamp(4 * expected + 120, 300 s, 6 h)
//! observe_silence = no_progress / 2
//! ```

use super::phase::{Backend, Phase};
use std::time::Duration;

/// The stall margin used before phase watchdogs existed. No threshold drops
/// below it.
pub(crate) const MIN_NO_PROGRESS: Duration = Duration::from_secs(30);
pub(crate) const MAX_NO_PROGRESS: Duration = Duration::from_secs(600);
pub(crate) const MIN_ABSOLUTE: Duration = Duration::from_secs(300);
pub(crate) const MAX_ABSOLUTE: Duration = Duration::from_secs(6 * 3600);
/// Used when the workload cannot be estimated. Deliberately generous so a
/// healthy job of unknown size is not interrupted.
pub(crate) const DEFAULT_EXPECTED: Duration = Duration::from_secs(600);
const MIN_EXPECTED: Duration = Duration::from_secs(1);
const MAX_EXPECTED: Duration = Duration::from_secs(24 * 3600);

/// Workload facts known when a phase starts. Every field may be unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Workload {
    pub chart_seconds: Option<f64>,
    pub frame_count: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub effects: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Limits {
    pub expected: Duration,
    pub no_progress: Duration,
    pub absolute: Duration,
    pub observe_silence: Duration,
}

impl Workload {
    fn valid_chart_seconds(&self) -> Option<f64> {
        self.chart_seconds.filter(|s| s.is_finite() && *s >= 0.0)
    }

    fn frames(&self) -> Option<f64> {
        if let Some(frames) = self.frame_count {
            return Some(frames as f64);
        }
        match (self.valid_chart_seconds(), self.fps) {
            (Some(seconds), Some(fps)) if fps.is_finite() && fps > 0.0 => {
                Some((seconds * fps).ceil())
            }
            _ => None,
        }
    }

    fn megapixels(&self) -> Option<f64> {
        match (self.width, self.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => Some(f64::from(w) * f64::from(h) / 1e6),
            _ => None,
        }
    }
}

/// Expected duration of `phase` on `backend`, or `None` without an estimate.
pub(crate) fn estimate(phase: Phase, backend: Backend, workload: &Workload) -> Option<Duration> {
    let base = phase.base_cost().as_secs_f64();
    let chart = workload.valid_chart_seconds().map_or(0.0, |s| s * 0.01);
    let seconds = match phase.unit_cost(backend) {
        // Fixed-overhead phases are estimated from the chart length alone.
        None => base + workload.valid_chart_seconds()? * 0.01,
        Some((unit, per_megapixel)) => {
            let frames = workload.frames()?;
            let scale = if per_megapixel {
                workload.megapixels()?
            } else {
                1.0
            };
            let effects = 1.0 + 0.1 * f64::from(workload.effects.min(20));
            base + chart + frames * unit * scale * effects
        }
    };
    if !seconds.is_finite() {
        return None;
    }
    Some(Duration::from_secs_f64(seconds).clamp(MIN_EXPECTED, MAX_EXPECTED))
}

pub(crate) fn limits(phase: Phase, backend: Backend, workload: &Workload) -> Limits {
    let expected = estimate(phase, backend, workload).unwrap_or(DEFAULT_EXPECTED);
    let no_progress =
        (MIN_NO_PROGRESS + expected.mul_f64(0.25)).clamp(MIN_NO_PROGRESS, MAX_NO_PROGRESS);
    let absolute =
        (expected.mul_f64(4.0) + Duration::from_secs(120)).clamp(MIN_ABSOLUTE, MAX_ABSOLUTE);
    Limits {
        expected,
        no_progress,
        absolute,
        observe_silence: no_progress / 2,
    }
}
