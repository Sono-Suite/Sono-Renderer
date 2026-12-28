//! Shared registry of active pipeline phases, observed by one monitor thread.
//!
//! Phases enter and leave through [`PhaseScope`] guards, so early returns and
//! errors cannot leave a phase running. Work reports progress with `beat`, and
//! only after a unit of real work completes. The monitor reads the registry
//! about ten times a second. It records observations and cancels the export on
//! a stall; it never interrupts a healthy phase itself.

use super::clock::{Clock, SystemClock};
use super::estimate::Workload;
use super::phase::{Backend, Phase};
use super::phase_clock::{Evaluation, Observation, PhaseClock};
use super::stall::{millis, RecoveryAction, StallReason, WatchdogStall};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// How often the monitor thread evaluates the registry.
pub(crate) const MONITOR_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ObservationKind {
    /// Silent for a while, below the stall threshold.
    Silent,
    /// Past the expected duration, still within the absolute limit.
    Slow,
    /// Past the absolute limit while still beating.
    Overrun,
    /// A recovered failure that left a degraded result, such as a hardware
    /// decoder stall followed by a non-hardware fallback.
    Fallback,
}

/// A non-fatal diagnostic. Emitted as a `warning` event with code
/// `watchdog_observed`; the export continues.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct WatchdogObservation {
    pub job: String,
    pub phase: Phase,
    pub backend: Backend,
    pub kind: ObservationKind,
    pub elapsed_ms: u64,
    pub expected_ms: u64,
    pub action: String,
    pub detail: String,
}

impl WatchdogObservation {
    /// The `warning` event for the CLI JSON protocol (`protocol_version` 1).
    pub(crate) fn to_warning_event(&self) -> serde_json::Value {
        serde_json::json!({
            "protocol_version": 1,
            "event": "warning",
            "code": "watchdog_observed",
            "job": self.job,
            "phase": self.phase.as_str(),
            "backend": self.backend.as_str(),
            "kind": self.kind,
            "elapsed_ms": self.elapsed_ms,
            "expected_ms": self.expected_ms,
            "action": self.action,
            "message": format!("watchdog observed {} in {}: {}", self.job, self.phase.as_str(), self.detail),
        })
    }
}

/// What one monitor evaluation produced.
#[derive(Debug, Default)]
pub(crate) struct TickOutcome {
    /// The first stall in this export, if this evaluation found one.
    pub stall: Option<WatchdogStall>,
    /// Observations first seen during this evaluation.
    pub observed: Vec<WatchdogObservation>,
}

struct Entry<C: Clock> {
    phase: Phase,
    backend: Backend,
    clock: PhaseClock<C>,
    /// At least one beat has been recorded since entry.
    beaten: bool,
    /// When the first beat arrived. Setup before it does not count as slowness.
    first_beat: Option<std::time::Instant>,
    reported: Vec<ObservationKind>,
}

impl<C: Clock> Entry<C> {
    /// Only a progress phase that has beaten can be stalled, by silence. Every
    /// other phase is observed against its absolute limit and never stalled.
    fn verdict(&self) -> Evaluation {
        if self.beaten && self.phase.reports_progress() {
            self.clock.evaluate()
        } else {
            self.clock.evaluate_unbeaten()
        }
    }
}

struct State<C: Clock> {
    source: C,
    /// Nesting depth of quiet periods, such as a Sono-GCC compile. While any
    /// is open, nothing is stalled; observations are still recorded.
    quiet: usize,
    job: String,
    active: Vec<Entry<C>>,
    observations: Vec<WatchdogObservation>,
    stall: Option<WatchdogStall>,
}

/// The phase registry for one export. Clones of the owning `Arc` share it.
pub(crate) struct PhaseWatch<C: Clock = SystemClock> {
    state: Mutex<State<C>>,
}

impl<C: Clock + Clone + Default> Default for PhaseWatch<C> {
    fn default() -> Self {
        Self::new(C::default())
    }
}

/// Estimates are rough, so a job merely past its expected duration is not
/// reported. A slow observation needs twice the expectation, counted from the
/// first beat, so session setup does not count against the work.
fn worth_reporting(
    observation: &Observation,
    first_beat: Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    match *observation {
        Observation::Slow { expected, .. } => first_beat
            .is_some_and(|beat| now.saturating_duration_since(beat) >= expected.mul_f64(2.0)),
        _ => true,
    }
}

fn kind_of(observation: &Observation) -> ObservationKind {
    match observation {
        Observation::Silent { .. } => ObservationKind::Silent,
        Observation::Slow { .. } => ObservationKind::Slow,
        Observation::Overrun { .. } => ObservationKind::Overrun,
    }
}

fn observation_of(
    job: &str,
    entry: &Entry<impl Clock>,
    observation: &Observation,
) -> WatchdogObservation {
    let limits = entry.clock.limits();
    let (kind, elapsed, detail) = match *observation {
        Observation::Silent { silent } => (
            ObservationKind::Silent,
            silent,
            format!("no progress for {} ms", millis(silent)),
        ),
        Observation::Slow { elapsed, expected } => (
            ObservationKind::Slow,
            elapsed,
            format!(
                "{} ms elapsed, expected {} ms",
                millis(elapsed),
                millis(expected)
            ),
        ),
        Observation::Overrun { elapsed, absolute } => (
            ObservationKind::Overrun,
            elapsed,
            format!(
                "{} ms elapsed past the {} ms limit; still progressing",
                millis(elapsed),
                millis(absolute)
            ),
        ),
    };
    WatchdogObservation {
        job: job.to_owned(),
        phase: entry.phase,
        backend: entry.backend,
        kind,
        elapsed_ms: millis(elapsed),
        expected_ms: millis(limits.expected),
        action: "observed".to_owned(),
        detail,
    }
}

/// Device-lost reports from wgpu device callbacks. The callback has no handle
/// on an export, so reports go to this latch, which the export drains.
#[derive(Default)]
pub(crate) struct DeviceLossLatch(Mutex<Option<String>>);

/// The process-wide latch for the export devices.
pub(crate) static DEVICE_LOSS: DeviceLossLatch = DeviceLossLatch(Mutex::new(None));

impl DeviceLossLatch {
    /// Keeps the first report until it is taken.
    pub(crate) fn report(&self, detail: String) {
        let mut slot = self.0.lock().unwrap_or_else(|error| error.into_inner());
        slot.get_or_insert(detail);
    }

    pub(crate) fn take(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }
}

impl<C: Clock + Clone> PhaseWatch<C> {
    /// Stops the export as a device-loss stall, attributed to the first
    /// active phase. Only the first stall of an export is kept.
    pub(crate) fn device_lost(&self) -> Option<WatchdogStall> {
        let mut state = self.lock();
        if state.stall.is_some() {
            return None;
        }
        let entry = state.active.first()?;
        let mut stall = entry.clock.stall_now(StallReason::DeviceLost);
        stall.recovery = RecoveryAction::GracefulCancel;
        state.stall = Some(stall.clone());
        Some(stall)
    }

    pub(crate) fn new(source: C) -> Self {
        Self {
            state: Mutex::new(State {
                source,
                quiet: 0,
                job: String::new(),
                active: Vec::new(),
                observations: Vec::new(),
                stall: None,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<C>> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Names the job that later phases and observations belong to.
    pub(crate) fn set_job(&self, job: impl Into<String>) {
        self.lock().job = job.into();
    }

    /// Starts `phase`, replacing any earlier entry for it.
    pub(crate) fn enter(&self, phase: Phase, backend: Backend, workload: Workload) {
        let mut state = self.lock();
        let clock = PhaseClock::enter(
            state.source.clone(),
            state.job.clone(),
            phase,
            backend,
            workload,
        );
        state.active.retain(|entry| entry.phase != phase);
        state.active.push(Entry {
            phase,
            backend,
            clock,
            beaten: false,
            first_beat: None,
            reported: Vec::new(),
        });
    }

    /// Records completed work for `phase`. Ignored if the phase is not active.
    pub(crate) fn beat(&self, phase: Phase) {
        let mut state = self.lock();
        let now = state.source.now();
        if let Some(entry) = state.active.iter_mut().find(|entry| entry.phase == phase) {
            entry.clock.beat();
            entry.beaten = true;
            entry.first_beat.get_or_insert(now);
        }
    }

    pub(crate) fn leave(&self, phase: Phase) {
        self.lock().active.retain(|entry| entry.phase != phase);
    }

    /// Evaluates every active phase once. Does nothing once the export is
    /// cancelled, so a user cancellation is never reported as a stall.
    pub(crate) fn tick(&self, cancelled: bool) -> TickOutcome {
        let mut state = self.lock();
        if cancelled || state.stall.is_some() {
            return TickOutcome::default();
        }
        let job = state.job.clone();
        let quiet = state.quiet > 0;
        let now = state.source.now();
        let mut outcome = TickOutcome::default();
        let mut stall = None;
        for entry in &mut state.active {
            match entry.verdict() {
                Evaluation::Healthy => {}
                Evaluation::Observe(observation) => {
                    let kind = kind_of(&observation);
                    let report = worth_reporting(&observation, entry.first_beat, now);
                    if report && !entry.reported.contains(&kind) {
                        entry.reported.push(kind);
                        outcome
                            .observed
                            .push(observation_of(&job, entry, &observation));
                    }
                }
                Evaluation::Stalled(found) => {
                    if !quiet && stall.is_none() {
                        stall = Some(found);
                    }
                }
            }
        }
        state.observations.extend(outcome.observed.iter().cloned());
        if let Some(mut found) = stall {
            // The monitor only cancels, so that is the action it reports.
            found.recovery = RecoveryAction::GracefulCancel;
            state.stall = Some(found.clone());
            outcome.stall = Some(found);
        }
        outcome
    }

    /// Opens a quiet period. Pair every call with [`Self::end_quiet`].
    pub(crate) fn begin_quiet(&self) {
        self.lock().quiet += 1;
    }

    pub(crate) fn end_quiet(&self) {
        let mut state = self.lock();
        state.quiet = state.quiet.saturating_sub(1);
    }

    pub(crate) fn stall(&self) -> Option<WatchdogStall> {
        self.lock().stall.clone()
    }

    #[cfg(test)]
    pub(crate) fn set_stall_for_tests(&self, stall: WatchdogStall) {
        self.lock().stall = Some(stall);
    }

    pub(crate) fn observations(&self) -> Vec<WatchdogObservation> {
        self.lock().observations.clone()
    }

    /// Records a diagnostic for a failure that a fallback recovered from.
    pub(crate) fn record_fallback(
        &self,
        phase: Phase,
        backend: Backend,
        elapsed: Duration,
        detail: impl Into<String>,
    ) -> WatchdogObservation {
        let mut state = self.lock();
        let observation = WatchdogObservation {
            job: state.job.clone(),
            phase,
            backend,
            kind: ObservationKind::Fallback,
            elapsed_ms: millis(elapsed),
            expected_ms: 0,
            action: "degraded_result".to_owned(),
            detail: detail.into(),
        };
        state.observations.push(observation.clone());
        observation
    }
}

/// Keeps one phase active. Dropping it, on any path, ends the phase.
pub(crate) struct PhaseScope<C: Clock + Clone = SystemClock> {
    watch: Arc<PhaseWatch<C>>,
    phase: Phase,
}

impl<C: Clock + Clone> PhaseScope<C> {
    pub(crate) fn new(
        watch: Arc<PhaseWatch<C>>,
        phase: Phase,
        backend: Backend,
        workload: Workload,
    ) -> Self {
        watch.enter(phase, backend, workload);
        Self { watch, phase }
    }

    pub(crate) fn beat(&self) {
        self.watch.beat(self.phase);
    }
}

impl<C: Clock + Clone> Drop for PhaseScope<C> {
    fn drop(&mut self) {
        self.watch.leave(self.phase);
    }
}

/// Runs the monitor thread for one export. Dropping it stops and joins the
/// thread, so no evaluation outlives the export.
pub(crate) struct PhaseMonitor {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PhaseMonitor {
    /// `tick` runs every [`MONITOR_INTERVAL`] until the monitor is dropped.
    pub(crate) fn start(mut tick: impl FnMut() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    std::thread::sleep(MONITOR_INTERVAL);
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    tick();
                }
            })
        };
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for PhaseMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
#[path = "monitor_tests.rs"]
mod tests;
