//! Observes one pipeline phase. Pure bookkeeping: it reads the clock and
//! returns a verdict, and never interrupts or alters the work it watches.

use super::clock::Clock;
use super::estimate::{limits, Limits, Workload};
use super::phase::{Backend, Phase};
use super::stall::{millis, recovery_for, StallReason, WatchdogStall};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Observation {
    /// No progress for a while, below the stall threshold. Warning only.
    Silent { silent: Duration },
    /// Still within the absolute limit but past the expected duration.
    Slow {
        elapsed: Duration,
        expected: Duration,
    },
    /// Past the absolute limit but still beating. Overrun warning only: a
    /// progressing job is never stalled.
    Overrun {
        elapsed: Duration,
        absolute: Duration,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Evaluation {
    Healthy,
    Observe(Observation),
    Stalled(WatchdogStall),
}

pub(crate) struct PhaseClock<C: Clock> {
    clock: C,
    job: String,
    phase: Phase,
    backend: Backend,
    #[allow(dead_code)] // Read by the workload-aware diagnostics slice and tests.
    workload: Workload,
    entered: Instant,
    last_progress: Instant,
    limits: Limits,
}

impl<C: Clock> PhaseClock<C> {
    pub(crate) fn enter(
        clock: C,
        job: impl Into<String>,
        phase: Phase,
        backend: Backend,
        workload: Workload,
    ) -> Self {
        let now = clock.now();
        Self {
            clock,
            job: job.into(),
            phase,
            backend,
            limits: limits(phase, backend, &workload),
            workload,
            entered: now,
            last_progress: now,
        }
    }

    /// Ends the current phase and starts `phase` with its own workload.
    #[allow(dead_code)]
    pub(crate) fn transition(&mut self, phase: Phase, backend: Backend, workload: Workload) {
        let now = self.clock.now();
        self.phase = phase;
        self.backend = backend;
        self.limits = limits(phase, backend, &workload);
        self.workload = workload;
        self.entered = now;
        self.last_progress = now;
    }

    /// Records one unit of real progress, such as a completed frame or chunk.
    /// Call it only when work completes, never from a timer or a poll loop:
    /// a timer-driven beat would hide a real stall.
    pub(crate) fn beat(&mut self) {
        self.last_progress = self.clock.now();
    }

    pub(crate) fn limits(&self) -> Limits {
        self.limits
    }

    #[allow(dead_code)]
    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }

    #[allow(dead_code)]
    pub(crate) fn workload(&self) -> Workload {
        self.workload
    }

    /// Rules, applied in order:
    ///
    /// 1. elapsed >= absolute and silent >= observe_silence: Stalled(AbsoluteOverrun)
    /// 2. silent >= no_progress: Stalled(NoProgress)
    /// 3. elapsed >= absolute: Observe(Overrun) (still beating)
    /// 4. silent >= observe_silence: Observe(Silent)
    /// 5. elapsed >= expected: Observe(Slow)
    /// 6. otherwise: Healthy
    ///
    /// A job that keeps beating is never Stalled: rules 1 and 2 both require
    /// silence at least `observe_silence`, and a beat resets that clock.
    pub(crate) fn evaluate(&self) -> Evaluation {
        let now = self.clock.now();
        let elapsed = now.saturating_duration_since(self.entered);
        let silent = now.saturating_duration_since(self.last_progress);
        let limits = self.limits;
        if elapsed >= limits.absolute && silent >= limits.observe_silence {
            return Evaluation::Stalled(self.stall(StallReason::AbsoluteOverrun, elapsed));
        }
        if silent >= limits.no_progress {
            return Evaluation::Stalled(self.stall(StallReason::NoProgress, elapsed));
        }
        if elapsed >= limits.absolute {
            return Evaluation::Observe(Observation::Overrun {
                elapsed,
                absolute: limits.absolute,
            });
        }
        if silent >= limits.observe_silence {
            return Evaluation::Observe(Observation::Silent { silent });
        }
        if elapsed >= limits.expected {
            return Evaluation::Observe(Observation::Slow {
                elapsed,
                expected: limits.expected,
            });
        }
        Evaluation::Healthy
    }

    /// Verdict for a phase with no evidence of progress: a phase that has not
    /// beaten yet, or one whose work emits no beats (chart loading, Sono-GCC
    /// compilation, muxing, finalization). Past the absolute limit it is only
    /// observed. Silence proves nothing for such work, and a hung child process
    /// is stopped by its own I/O watchdog instead.
    pub(crate) fn evaluate_unbeaten(&self) -> Evaluation {
        let now = self.clock.now();
        let elapsed = now.saturating_duration_since(self.entered);
        if elapsed >= self.limits.absolute {
            return Evaluation::Observe(Observation::Overrun {
                elapsed,
                absolute: self.limits.absolute,
            });
        }
        Evaluation::Healthy
    }

    /// A stall found outside the clock rules, such as a lost device.
    pub(crate) fn stall_now(&self, reason: StallReason) -> WatchdogStall {
        let elapsed = self.clock.now().saturating_duration_since(self.entered);
        self.stall(reason, elapsed)
    }

    fn stall(&self, reason: StallReason, elapsed: Duration) -> WatchdogStall {
        WatchdogStall {
            job: self.job.clone(),
            phase: self.phase,
            backend: self.backend,
            reason,
            elapsed_ms: millis(elapsed),
            last_progress_ms: millis(self.last_progress.saturating_duration_since(self.entered)),
            expected_ms: millis(self.limits.expected),
            recovery: recovery_for(self.phase, self.backend),
        }
    }
}
