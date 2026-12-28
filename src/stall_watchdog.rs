//! Time limits for external decoder and encoder processes.
//!
//! A hardware decoder or encoder can stop making progress without ever
//! returning an error, which the error-only fallbacks cannot see. Every wait on
//! such a process goes through here: the process is killed after a period
//! without progress, and the caller gets a [`HardwareStall`] it can retry from.

use crate::export_control::ExportControl;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

// Phase watchdog: the registry is wired into the native export pipeline.
mod clock;
mod estimate;
mod monitor;
mod phase;
mod phase_clock;
#[cfg(test)]
mod phase_tests;
mod stall;

pub(crate) use estimate::Workload;
pub(crate) use monitor::{PhaseMonitor, PhaseScope, PhaseWatch, WatchdogObservation, DEVICE_LOSS};
pub(crate) use phase::{Backend, Phase};
pub(crate) use stall::{RecoveryAction, StallReason, WatchdogStall};

const DEFAULT_STALL_SECONDS: u64 = 30;
const POLL: Duration = Duration::from_millis(50);

/// Longest wait for one frame, in either direction. Override in seconds with
/// `SONO_RENDERER_STALL_TIMEOUT_SECS`.
pub(crate) fn stall_timeout() -> Duration {
    parse_stall_timeout(
        std::env::var("SONO_RENDERER_STALL_TIMEOUT_SECS")
            .ok()
            .as_deref(),
    )
}

fn parse_stall_timeout(value: Option<&str>) -> Duration {
    Duration::from_secs(
        value
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|seconds| *seconds > 0)
            .unwrap_or(DEFAULT_STALL_SECONDS),
    )
}

/// Which side of the export stopped making progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StallStage {
    VideoDecoder,
    VideoEncoder,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HardwareStall {
    pub stage: StallStage,
    pub waited: Duration,
}

impl HardwareStall {
    /// The stall as a watchdog diagnostic. The I/O watchdog knows neither the
    /// last beat nor an expected duration, so `last_progress_ms` is 0 and the
    /// threshold stands in for the expected duration.
    pub(crate) fn to_watchdog_stall(self, job: &str) -> WatchdogStall {
        let threshold = stall::millis(self.waited);
        WatchdogStall {
            job: job.to_owned(),
            phase: match self.stage {
                StallStage::VideoDecoder => Phase::Decoding,
                StallStage::VideoEncoder => Phase::Encoding,
            },
            backend: Backend::Hardware,
            reason: StallReason::NoProgress,
            elapsed_ms: threshold,
            last_progress_ms: 0,
            expected_ms: threshold,
            recovery: RecoveryAction::GracefulCancel,
        }
    }
}

impl std::fmt::Display for HardwareStall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.stage {
            StallStage::VideoDecoder => "Video decoder",
            StallStage::VideoEncoder => "Video encoder",
        };
        write!(
            f,
            "watchdog stall: {what} made no progress for {:.0} seconds and was stopped",
            self.waited.as_secs_f64()
        )
    }
}

impl std::error::Error for HardwareStall {}

/// The stalled stage behind `error`, including one carried inside an I/O error
/// from a watched pipe.
pub(crate) fn stall_stage(error: &anyhow::Error) -> Option<StallStage> {
    error.chain().find_map(|cause| {
        cause
            .downcast_ref::<HardwareStall>()
            .or_else(|| {
                cause
                    .downcast_ref::<io::Error>()?
                    .get_ref()?
                    .downcast_ref::<HardwareStall>()
            })
            .map(|stall| stall.stage)
    })
}

/// The watchdog stall behind `error`, from the phase monitor or from an I/O
/// watchdog, with `job` set. `None` for ordinary errors and for cancellation.
pub(crate) fn watchdog_stall_of(error: &anyhow::Error, job: &str) -> Option<WatchdogStall> {
    error.chain().find_map(|cause| {
        if let Some(stall) = cause.downcast_ref::<WatchdogStall>() {
            return Some(WatchdogStall {
                job: job.to_owned(),
                ..stall.clone()
            });
        }
        if let Some(stall) = cause.downcast_ref::<HardwareStall>() {
            return Some(stall.to_watchdog_stall(job));
        }
        let stall = cause
            .downcast_ref::<io::Error>()?
            .get_ref()?
            .downcast_ref::<HardwareStall>()?;
        Some(stall.to_watchdog_stall(job))
    })
}

/// The CLI `error` event for a watchdog stall in `error`, if it is one.
pub fn watchdog_error_event(error: &anyhow::Error, job: &str) -> Option<serde_json::Value> {
    watchdog_stall_of(error, job).map(|stall| stall.to_error_event())
}

/// Outcome of a bounded channel wait.
#[derive(Debug)]
pub(crate) enum Received<T> {
    Item(T),
    Disconnected,
    TimedOut,
    Cancelled,
}

pub(crate) fn recv_within<T>(
    receiver: &Receiver<T>,
    timeout: Duration,
    control: Option<&ExportControl>,
) -> Received<T> {
    let started = Instant::now();
    loop {
        match receiver.recv_timeout(POLL.min(timeout)) {
            Ok(item) => return Received::Item(item),
            Err(RecvTimeoutError::Disconnected) => return Received::Disconnected,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if control.is_some_and(ExportControl::is_cancelled) {
            return Received::Cancelled;
        }
        if started.elapsed() >= timeout {
            return Received::TimedOut;
        }
    }
}

/// Runs `command` to completion, killing it after `timeout` or when the export
/// is cancelled. `None` means it was killed. Output streams must already be
/// redirected by the caller.
pub(crate) fn status_within(
    command: &mut Command,
    timeout: Duration,
    control: &ExportControl,
) -> io::Result<Option<ExitStatus>> {
    let mut child = command.spawn()?;
    wait_while(&mut child, timeout, Some(control))
}

pub(crate) fn wait_within(child: &mut Child, timeout: Duration) -> io::Result<Option<ExitStatus>> {
    wait_while(child, timeout, None)
}

fn wait_while(
    child: &mut Child,
    timeout: Duration,
    control: Option<&ExportControl>,
) -> io::Result<Option<ExitStatus>> {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if started.elapsed() >= timeout || control.is_some_and(ExportControl::is_cancelled) {
            reap(child);
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Kills `child` and collects it. Returns `false` if it is still running after
/// a few seconds (a process stuck inside a driver can ignore the kill), in
/// which case the caller must not block on it or on threads reading its pipes.
pub(crate) fn reap(child: &mut Child) -> bool {
    let _ = child.kill();
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(None) if started.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            result => return matches!(result, Ok(Some(_))),
        }
    }
}

/// [`Command::output`] with a time limit. Output goes through files so a full
/// pipe cannot look like a stall.
pub(crate) fn output_within(
    command: &mut Command,
    timeout: Duration,
    control: &ExportControl,
) -> io::Result<Output> {
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout.try_clone()?))
        .stderr(Stdio::from(stderr.try_clone()?));
    let status = status_within(command, timeout, control)?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::TimedOut,
            if control.is_cancelled() {
                "export cancelled".to_owned()
            } else {
                format!("process exceeded {} seconds", timeout.as_secs())
            },
        )
    })?;
    let read = |file: &mut std::fs::File| -> io::Result<Vec<u8>> {
        file.seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    Ok(Output {
        status,
        stdout: read(&mut stdout)?,
        stderr: read(&mut stderr)?,
    })
}

#[derive(Default)]
struct DogState {
    busy_since: Option<Instant>,
    stalled: bool,
    stop: bool,
}

struct DogShared {
    state: Mutex<DogState>,
    wake: Condvar,
}

/// Kills a child process when one blocking pipe operation on it lasts longer
/// than the limit, or when the export is cancelled during one. Time spent
/// outside those operations (rendering, for example) does not count.
pub(crate) struct ChildWatchdog {
    shared: Arc<DogShared>,
    timeout: Duration,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ChildWatchdog {
    pub fn new(child: Arc<Mutex<Child>>, timeout: Duration, control: ExportControl) -> Self {
        let shared = Arc::new(DogShared {
            state: Mutex::new(DogState::default()),
            wake: Condvar::new(),
        });
        let thread = {
            let child = child.clone();
            let shared = shared.clone();
            std::thread::spawn(move || {
                let mut state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                while !state.stop {
                    if let Some(since) = state.busy_since {
                        let stalled = since.elapsed() >= timeout;
                        if stalled || control.is_cancelled() {
                            state.stalled |= stalled;
                            state.busy_since = None;
                            let _ = child.lock().unwrap_or_else(|e| e.into_inner()).kill();
                        }
                    }
                    state = shared
                        .wake
                        .wait_timeout(state, POLL)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
            })
        };
        Self {
            shared,
            timeout,
            thread: Some(thread),
        }
    }

    fn set_busy(&self, since: Option<Instant>) {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .busy_since = since;
    }

    fn stalled(&self) -> bool {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stalled
    }

    /// Runs one blocking operation under the limit. A failure caused by the
    /// limit is reported as a [`HardwareStall`] inside the I/O error.
    pub fn watch<T>(
        &self,
        stage: StallStage,
        operation: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        self.set_busy(Some(Instant::now()));
        let result = operation();
        self.set_busy(None);
        if self.stalled() {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                HardwareStall {
                    stage,
                    waited: self.timeout,
                },
            ));
        }
        result
    }
}

impl Drop for ChildWatchdog {
    fn drop(&mut self) {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stop = true;
        self.shared.wake.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// An encoder input pipe whose every write is time limited.
pub(crate) struct WatchedWriter<W> {
    pub inner: W,
    pub watchdog: ChildWatchdog,
}

impl<W: Write> Write for WatchedWriter<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let inner = &mut self.inner;
        self.watchdog
            .watch(StallStage::VideoEncoder, || inner.write(buffer))
    }

    fn flush(&mut self) -> io::Result<()> {
        let inner = &mut self.inner;
        self.watchdog
            .watch(StallStage::VideoEncoder, || inner.flush())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A process that neither reads its input nor exits on its own.
    fn stuck_process() -> Command {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("ping");
            command.args(["-n", "60", "127.0.0.1"]);
            command
        } else {
            let mut command = Command::new("sleep");
            command.arg("60");
            command
        };
        crate::export_control::hide_child_window(&mut command);
        command.stdout(Stdio::null()).stderr(Stdio::null());
        command
    }

    fn blocked_write(control: ExportControl, timeout: Duration) -> (io::Error, Duration) {
        let mut child = stuck_process().stdin(Stdio::piped()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let child = Arc::new(Mutex::new(child));
        let mut writer = WatchedWriter {
            inner: stdin,
            watchdog: ChildWatchdog::new(child.clone(), timeout, control),
        };
        let started = Instant::now();
        let error = writer
            .write_all(&vec![0; 32 * 1024 * 1024])
            .expect_err("nothing reads the pipe");
        let elapsed = started.elapsed();
        child.lock().unwrap().wait().unwrap();
        (error, elapsed)
    }

    #[test]
    fn blocked_encoder_write_is_stopped_and_reported_as_a_stall() {
        let (error, elapsed) = blocked_write(ExportControl::default(), Duration::from_secs(1));
        let error = anyhow::Error::from(error).context("writing raw RGB frame 0 to FFmpeg");
        assert_eq!(stall_stage(&error), Some(StallStage::VideoEncoder));
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    }

    #[test]
    fn cancel_unblocks_a_stuck_write_without_calling_it_a_stall() {
        let control = ExportControl::default();
        let canceller = control.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            canceller.cancel();
        });
        let (error, elapsed) = blocked_write(control, Duration::from_secs(40));
        thread.join().unwrap();
        assert_eq!(stall_stage(&anyhow::Error::from(error)), None);
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    }

    #[test]
    fn channel_wait_ends_on_silence_cancel_and_disconnect() {
        let (sender, receiver) = std::sync::mpsc::channel::<u8>();
        assert!(matches!(
            recv_within(&receiver, Duration::from_millis(120), None),
            Received::TimedOut
        ));
        let control = ExportControl::default();
        control.cancel();
        assert!(matches!(
            recv_within(&receiver, Duration::from_secs(30), Some(&control)),
            Received::Cancelled
        ));
        sender.send(7).unwrap();
        assert!(matches!(
            recv_within(&receiver, Duration::from_secs(1), None),
            Received::Item(7)
        ));
        drop(sender);
        assert!(matches!(
            recv_within(&receiver, Duration::from_secs(1), None),
            Received::Disconnected
        ));
    }

    #[test]
    fn hung_probe_is_killed() {
        let started = Instant::now();
        let control = ExportControl::default();
        let status =
            status_within(&mut stuck_process(), Duration::from_millis(300), &control).unwrap();
        assert!(status.is_none());
        control.cancel();
        let status =
            status_within(&mut stuck_process(), Duration::from_secs(40), &control).unwrap();
        assert!(status.is_none());
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn stall_timeout_override_accepts_only_positive_seconds() {
        assert_eq!(parse_stall_timeout(None), Duration::from_secs(30));
        assert_eq!(parse_stall_timeout(Some("5")), Duration::from_secs(5));
        assert_eq!(parse_stall_timeout(Some("0")), Duration::from_secs(30));
        assert_eq!(parse_stall_timeout(Some("soon")), Duration::from_secs(30));
    }
}
