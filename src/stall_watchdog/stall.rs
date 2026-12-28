//! Typed watchdog failure. It is deliberately not [`crate::export_control::Cancelled`]:
//! a user cancellation and a watchdog stall must never look alike.

use super::phase::{Backend, Phase};
use serde::Serialize;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StallReason {
    /// No progress beat for longer than the no-progress threshold.
    NoProgress,
    /// The phase ran past its absolute limit, even if it was still beating.
    AbsoluteOverrun,
    /// The GPU device was lost (reported by a wgpu device-lost callback).
    DeviceLost,
}

/// What the pipeline does about the stall. The phase monitor always enacts
/// [`RecoveryAction::GracefulCancel`]; the hardware fallbacks run inside the
/// I/O watchdog (see `stall_watchdog::HardwareStall`), which reports its own
/// action. `recovery_for` is the recommendation, kept for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RecoveryAction {
    GracefulCancel,
    FallbackToSoftware,
}

pub(crate) fn recovery_for(phase: Phase, backend: Backend) -> RecoveryAction {
    match (phase, backend) {
        (Phase::Decoding | Phase::Encoding, Backend::Hardware)
        | (Phase::Rasterization, Backend::Gpu) => RecoveryAction::FallbackToSoftware,
        _ => RecoveryAction::GracefulCancel,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct WatchdogStall {
    pub job: String,
    pub phase: Phase,
    pub backend: Backend,
    pub reason: StallReason,
    pub elapsed_ms: u64,
    /// Time from phase entry to the last progress beat.
    pub last_progress_ms: u64,
    pub expected_ms: u64,
    pub recovery: RecoveryAction,
}

impl WatchdogStall {
    /// JSON object tagged with `"event": "watchdog_stall"`: the record shape
    /// used by the phase watchdog's own tests.
    #[cfg(test)]
    pub(crate) fn to_event_json(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(self).unwrap_or(serde_json::Value::Null);
        if let serde_json::Value::Object(map) = &mut value {
            map.insert(
                "event".to_owned(),
                serde_json::Value::String("watchdog_stall".to_owned()),
            );
        }
        value
    }

    /// The `error` event for the CLI JSON protocol (`protocol_version` 1).
    pub(crate) fn to_error_event(&self) -> serde_json::Value {
        serde_json::json!({
            "protocol_version": 1,
            "event": "error",
            "code": "watchdog_stall",
            "job": self.job,
            "phase": self.phase.as_str(),
            "backend": self.backend.as_str(),
            "reason": self.reason,
            "elapsed_ms": self.elapsed_ms,
            "last_progress_ms": self.last_progress_ms,
            "expected_ms": self.expected_ms,
            "action": self.recovery,
            "message": self.to_string(),
        })
    }
}

pub(crate) fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl std::fmt::Display for WatchdogStall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "watchdog stall: {} stalled in {} on {} ({:?}) after {} ms; last progress at {} ms; expected {} ms; action {:?}",
            self.job,
            self.phase.as_str(),
            self.backend.as_str(),
            self.reason,
            self.elapsed_ms,
            self.last_progress_ms,
            self.expected_ms,
            self.recovery,
        )
    }
}

impl std::error::Error for WatchdogStall {}
