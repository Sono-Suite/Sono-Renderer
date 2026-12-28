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
    #[allow(dead_code)] // Iterated by the phase-coverage tests.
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

    /// Whether the phase has per-unit progress beats (completed frames or
    /// chunks). Phases without them are judged by their absolute limit only,
    /// so a slow chart load or mux is never mistaken for a silent stall.
    pub(crate) fn reports_progress(self) -> bool {
        matches!(
            self,
            Phase::WatchEvaluation | Phase::Rasterization | Phase::Encoding | Phase::Decoding
        )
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
            // The CPU backend rasterizes inside the frame loop that encodes, so
            // its encoding cost also covers the CPU rasterization work.
            Phase::Encoding => (
                match backend {
                    Backend::Cpu => 0.06,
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
    #[allow(dead_code)] // Constructed by the browser build's watchdog, not the native pipeline.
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
