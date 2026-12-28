//! Pipeline phases and execution backends observed by the phase watchdog.

use serde::Serialize;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    ChartLoading,
    Initialization,
    WatchEvaluation,
    Rasterization,
    Encoding,
    Decoding,
    Muxing,
    Finalization,
}

impl Phase {
    pub(crate) const ALL: [Phase; 8] = [
        Phase::ChartLoading,
        Phase::Initialization,
        Phase::WatchEvaluation,
        Phase::Rasterization,
        Phase::Encoding,
        Phase::Decoding,
        Phase::Muxing,
        Phase::Finalization,
    ];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Phase::ChartLoading => "chart_loading",
            Phase::Initialization => "initialization",
            Phase::WatchEvaluation => "watch_evaluation",
            Phase::Rasterization => "rasterization",
            Phase::Encoding => "encoding",
            Phase::Decoding => "decoding",
            Phase::Muxing => "muxing",
            Phase::Finalization => "finalization",
        }
    }

    /// Fixed overhead a phase is expected to pay regardless of workload.
    pub(crate) fn base_cost(self) -> Duration {
        match self {
            Phase::ChartLoading | Phase::Initialization | Phase::Muxing | Phase::Finalization => {
                Duration::from_secs(5)
            }
            _ => Duration::from_secs(2),
        }
    }

    /// Seconds per unit of work for this phase on `backend`, and whether the
    /// unit is a megapixel-frame (`true`) or a plain frame (`false`). `None`
    /// means the phase does not scale with frames.
    pub(crate) fn unit_cost(self, backend: Backend) -> Option<(f64, bool)> {
        let (cost, per_megapixel) = match self {
            Phase::WatchEvaluation => (
                match backend {
                    Backend::Cpu | Backend::Gpu | Backend::Hardware => 0.002,
                    Backend::Wasm => 0.004,
                },
                false,
            ),
            Phase::Rasterization => (
                match backend {
                    Backend::Cpu => 0.02,
                    Backend::Wasm => 0.05,
                    Backend::Gpu | Backend::Hardware => 0.002,
                },
                true,
            ),
            Phase::Encoding => (
                match backend {
                    Backend::Cpu => 0.01,
                    Backend::Wasm => 0.03,
                    Backend::Gpu | Backend::Hardware => 0.003,
                },
                true,
            ),
            Phase::Decoding => (
                match backend {
                    Backend::Cpu => 0.005,
                    Backend::Wasm => 0.02,
                    Backend::Gpu | Backend::Hardware => 0.002,
                },
                true,
            ),
            Phase::ChartLoading | Phase::Initialization | Phase::Muxing | Phase::Finalization => {
                return None
            }
        };
        Some((cost, per_megapixel))
    }
}

/// Where a phase's work runs. Expected durations differ by backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Backend {
    Cpu,
    Gpu,
    Wasm,
    Hardware,
}

impl Backend {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Backend::Cpu => "cpu",
            Backend::Gpu => "gpu",
            Backend::Wasm => "wasm",
            Backend::Hardware => "hardware",
        }
    }
}
