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
}

/// What the pipeline should do about the stall. Recommended here, enacted by
/// the pipeline in a later slice.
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
    /// JSON object for the CLI event protocol, tagged with `"event"`.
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
}

pub(crate) fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl std::fmt::Display for WatchdogStall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} stalled in {} on {} ({:?}) after {} ms; last progress at {} ms; expected {} ms; recovery {:?}",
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
