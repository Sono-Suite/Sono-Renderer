//! Registry behaviour under a fake clock. No test sleeps.

use super::super::clock::FakeClock;
use super::super::estimate::{limits, Workload};
use super::super::phase::{Backend, Phase};
use super::super::stall::millis;
use super::super::stall::{RecoveryAction, StallReason};
use super::*;

fn chart(frames_per_second: f64, seconds: f64, width: u32, height: u32) -> Workload {
    Workload {
        chart_seconds: Some(seconds),
        frame_count: None,
        width: Some(width),
        height: Some(height),
        fps: Some(frames_per_second),
        effects: 1,
    }
}

fn watch(clock: &FakeClock) -> PhaseWatch<FakeClock> {
    let watch = PhaseWatch::new(clock.clone());
    watch.set_job("job-a");
    watch
}

/// Advances in steps of `step`, ticking after each, for `total`.
/// Returns the first stall seen.
fn run_for(
    clock: &FakeClock,
    watch: &PhaseWatch<FakeClock>,
    total: Duration,
    step: Duration,
    mut beat: impl FnMut(Duration) -> Option<Phase>,
) -> Option<WatchdogStall> {
    let mut elapsed = Duration::ZERO;
    while elapsed < total {
        clock.advance(step);
        elapsed += step;
        if let Some(phase) = beat(elapsed) {
            watch.beat(phase);
        }
        if let Some(stall) = watch.tick(false).stall {
            return Some(stall);
        }
    }
    None
}

#[test]
fn silent_encoder_is_observed_then_stalled_without_beats() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(Phase::Encoding, Backend::Cpu, chart(30.0, 33.3, 1920, 1080));
    watch.beat(Phase::Encoding);
    let stall = run_for(
        &clock,
        &watch,
        Duration::from_secs(120),
        Duration::from_secs(1),
        |_| None,
    )
    .expect("silence past the no-progress threshold must stall");
    assert_eq!(stall.phase, Phase::Encoding);
    assert_eq!(stall.backend, Backend::Cpu);
    assert_eq!(stall.reason, super::super::stall::StallReason::NoProgress);
    assert_eq!(stall.job, "job-a");
    assert_eq!(stall.recovery, RecoveryAction::GracefulCancel);
    // Silence is judged against the no-progress threshold, which may sit below
    // the expected duration.
    let threshold = limits(
        Phase::Encoding,
        Backend::Cpu,
        &chart(30.0, 33.3, 1920, 1080),
    )
    .no_progress;
    assert!(stall.elapsed_ms >= millis(threshold), "{stall:?}");
    // The observation came first, and was reported once.
    let observed = watch.observations();
    assert_eq!(
        observed
            .iter()
            .filter(|o| o.kind == ObservationKind::Silent)
            .count(),
        1
    );
    assert!(watch.stall().is_some());
}

#[test]
fn slow_but_steadily_beating_job_is_never_stalled() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(Phase::Encoding, Backend::Cpu, chart(30.0, 33.3, 1920, 1080));
    // Two hours at one beat every 5 s, well past the absolute limit.
    let stall = run_for(
        &clock,
        &watch,
        Duration::from_secs(7200),
        Duration::from_secs(5),
        |_| Some(Phase::Encoding),
    );
    assert!(stall.is_none(), "{stall:?}");
    let observed = watch.observations();
    assert!(observed.iter().any(|o| o.kind == ObservationKind::Slow));
    assert!(observed.iter().any(|o| o.kind == ObservationKind::Overrun));
    assert!(observed.iter().all(|o| o.kind != ObservationKind::Silent));
}

#[test]
fn beats_that_stop_after_a_while_are_a_stall() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(
        Phase::Decoding,
        Backend::Hardware,
        chart(30.0, 33.3, 1280, 720),
    );
    let stall = run_for(
        &clock,
        &watch,
        Duration::from_secs(3600),
        Duration::from_secs(1),
        |elapsed| (elapsed < Duration::from_secs(10)).then_some(Phase::Decoding),
    )
    .expect("a decoder that stops beating must stall");
    assert_eq!(stall.phase, Phase::Decoding);
    assert_eq!(stall.backend, Backend::Hardware);
}

#[test]
fn unbeaten_phase_is_observed_past_its_limit_but_never_stalled() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(Phase::Encoding, Backend::Cpu, chart(30.0, 33.3, 1920, 1080));
    // Far past both the no-progress threshold and the absolute limit, with no beat.
    let mut overrun = false;
    let stall = run_for(
        &clock,
        &watch,
        Duration::from_secs(900),
        Duration::from_secs(1),
        |_| None,
    );
    assert!(stall.is_none(), "{stall:?}");
    for observation in watch.observations() {
        overrun |= observation.kind == ObservationKind::Overrun;
    }
    assert!(overrun, "the overrun is reported as an observation");
}

#[test]
fn phases_without_progress_beats_are_observed_never_stalled() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(
        Phase::Finalization,
        Backend::Cpu,
        chart(30.0, 33.3, 1920, 1080),
    );
    watch.enter(Phase::Muxing, Backend::Cpu, chart(30.0, 33.3, 1920, 1080));
    watch.enter(Phase::ChartLoading, Backend::Cpu, Workload::default());
    let stall = run_for(
        &clock,
        &watch,
        Duration::from_secs(7200),
        Duration::from_secs(10),
        |_| None,
    );
    assert!(stall.is_none(), "{stall:?}");
    assert!(watch
        .observations()
        .iter()
        .any(|o| o.phase == Phase::Muxing));
}

#[test]
fn quiet_period_such_as_a_sono_gcc_compile_is_never_stalled() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(Phase::Encoding, Backend::Cpu, chart(30.0, 33.3, 1920, 1080));
    watch.beat(Phase::Encoding);
    watch.begin_quiet();
    // A compile far longer than the absolute limit, with no beats at all.
    let during = run_for(
        &clock,
        &watch,
        Duration::from_secs(1200),
        Duration::from_secs(1),
        |_| None,
    );
    assert!(during.is_none(), "{during:?}");
    watch.end_quiet();
    // Once the compile has ended, the same silence is a stall again.
    let after = run_for(
        &clock,
        &watch,
        Duration::from_secs(120),
        Duration::from_secs(1),
        |_| None,
    )
    .expect("silence after the quiet period stalls");
    assert_eq!(after.phase, Phase::Encoding);
}

#[test]
fn short_and_long_charts_get_different_thresholds() {
    let short = limits(Phase::Encoding, Backend::Cpu, &chart(30.0, 10.0, 640, 360));
    let long = limits(
        Phase::Encoding,
        Backend::Cpu,
        &chart(60.0, 3600.0, 1920, 1080),
    );
    // 30 s floor plus a quarter of a short expectation.
    assert!(short.no_progress >= Duration::from_secs(30));
    assert!(short.no_progress < Duration::from_secs(32), "{short:?}");
    assert_eq!(short.absolute, Duration::from_secs(300));
    assert!(long.no_progress > short.no_progress);
    assert!(long.absolute > short.absolute);
    assert!(long.no_progress <= Duration::from_secs(600));
}

#[test]
fn cancelled_export_is_not_reported_as_a_stall() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(Phase::Encoding, Backend::Cpu, chart(30.0, 33.3, 1920, 1080));
    watch.beat(Phase::Encoding);
    clock.advance(Duration::from_secs(3600));
    let outcome = watch.tick(true);
    assert!(outcome.stall.is_none());
    assert!(outcome.observed.is_empty());
    assert!(watch.stall().is_none());
}

#[test]
fn ended_scope_stops_being_watched() {
    let clock = FakeClock::new();
    let watch = Arc::new(watch(&clock));
    {
        let _scope = PhaseScope::new(
            watch.clone(),
            Phase::Encoding,
            Backend::Cpu,
            chart(30.0, 33.3, 1920, 1080),
        );
    }
    clock.advance(Duration::from_secs(3600));
    assert!(watch.tick(false).stall.is_none());
}

#[test]
fn fallback_is_recorded_as_a_warning_not_a_stall() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    let observation = watch.record_fallback(
        Phase::Decoding,
        Backend::Cpu,
        Duration::from_secs(31),
        "ending decoder stalled; static results screen used",
    );
    assert_eq!(observation.kind, ObservationKind::Fallback);
    assert!(watch.stall().is_none());
    let event = observation.to_warning_event();
    assert_eq!(event["event"], "warning");
    assert_eq!(event["code"], "watchdog_observed");
    assert_eq!(event["protocol_version"], 1);
    assert_eq!(event["job"], "job-a");
}

#[test]
fn stall_error_event_is_distinct_from_cancellation() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(
        Phase::Encoding,
        Backend::Hardware,
        chart(30.0, 33.3, 1920, 1080),
    );
    watch.beat(Phase::Encoding);
    let stall = run_for(
        &clock,
        &watch,
        Duration::from_secs(120),
        Duration::from_secs(1),
        |_| None,
    )
    .expect("stall");
    let event = stall.to_error_event();
    assert_eq!(event["event"], "error");
    assert_eq!(event["code"], "watchdog_stall");
    assert_eq!(event["phase"], "encoding");
    assert_eq!(event["backend"], "hardware");
    assert_eq!(event["action"], "graceful_cancel");
    assert_eq!(event["protocol_version"], 1);
}

#[test]
fn monitor_thread_ticks_and_stops_on_drop() {
    let ticks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = ticks.clone();
    let monitor = PhaseMonitor::start(move || {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    std::thread::sleep(MONITOR_INTERVAL * 4);
    drop(monitor);
    let after_drop = ticks.load(Ordering::Relaxed);
    assert!(after_drop >= 1, "monitor never ticked");
    std::thread::sleep(MONITOR_INTERVAL * 3);
    assert_eq!(
        ticks.load(Ordering::Relaxed),
        after_drop,
        "ticked after drop"
    );
}

#[test]
fn io_stalls_and_phase_stalls_map_to_events_and_cancellation_does_not() {
    use super::super::{watchdog_error_event, watchdog_stall_of, HardwareStall, StallStage};
    let decoder = anyhow::Error::from(std::io::Error::new(
        std::io::ErrorKind::BrokenPipe,
        HardwareStall {
            stage: StallStage::VideoDecoder,
            waited: Duration::from_secs(30),
        },
    ))
    .context("decoding the ending animation");
    let stall = watchdog_stall_of(&decoder, "out.mp4").expect("decoder stall");
    assert_eq!(stall.phase, Phase::Decoding);
    assert_eq!(stall.backend, Backend::Hardware);
    assert_eq!(stall.job, "out.mp4");
    let event = watchdog_error_event(&decoder, "out.mp4").expect("error event");
    assert_eq!(event["code"], "watchdog_stall");
    assert_eq!(event["job"], "out.mp4");

    let finalize = anyhow::Error::new(HardwareStall {
        stage: StallStage::VideoEncoder,
        waited: Duration::from_secs(300),
    });
    assert_eq!(
        watchdog_stall_of(&finalize, "x").unwrap().phase,
        Phase::Encoding
    );

    let cancelled = anyhow::Error::new(crate::export_control::Cancelled);
    assert!(watchdog_stall_of(&cancelled, "x").is_none());
    assert!(watchdog_error_event(&cancelled, "x").is_none());
    assert!(watchdog_stall_of(&anyhow::anyhow!("disk full"), "x").is_none());
}

#[test]
fn hung_decoder_pipe_is_stopped_as_a_decoder_stall() {
    use super::super::{stall_stage, ChildWatchdog, StallStage};
    let mut command = if cfg!(windows) {
        let mut command = std::process::Command::new("ping");
        command.args(["-n", "60", "127.0.0.1"]);
        command
    } else {
        let mut command = std::process::Command::new("sleep");
        command.arg("60");
        command
    };
    crate::export_control::hide_child_window(&mut command);
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawning the hung decoder stand-in");
    let mut stdout = child.stdout.take().expect("piped stdout");
    let shared = std::sync::Arc::new(std::sync::Mutex::new(child));
    let watchdog = ChildWatchdog::new(
        shared.clone(),
        Duration::from_millis(400),
        crate::export_control::ExportControl::default(),
    );
    // Larger than anything the stand-in prints, so the read blocks until killed.
    let mut buffer = vec![0u8; 1 << 20];
    let started = std::time::Instant::now();
    let error = watchdog
        .watch(StallStage::VideoDecoder, || {
            std::io::Read::read_exact(&mut stdout, &mut buffer)
        })
        .expect_err("a decoder that never writes must stall");
    let error = anyhow::Error::from(error);
    assert_eq!(stall_stage(&error), Some(StallStage::VideoDecoder));
    assert!(started.elapsed() < Duration::from_secs(20));
    drop(watchdog);
    let _ = shared.lock().unwrap().wait();
}

#[test]
fn injected_device_loss_is_a_gpu_stall_distinct_from_cancellation() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(
        Phase::Rasterization,
        Backend::Gpu,
        chart(30.0, 33.3, 1920, 1080),
    );
    // The wgpu callback reports into the latch; the monitor drains it.
    let latch = DeviceLossLatch::default();
    latch.report("Destroyed: injected test loss".to_owned());
    latch.report("second report is ignored".to_owned());
    assert_eq!(
        latch.take().as_deref(),
        Some("Destroyed: injected test loss")
    );
    assert!(latch.take().is_none());

    let stall = watch.device_lost().expect("device loss stops the export");
    assert_eq!(stall.reason, StallReason::DeviceLost);
    assert_eq!(stall.phase, Phase::Rasterization);
    assert_eq!(stall.backend, Backend::Gpu);
    assert_eq!(stall.recovery, RecoveryAction::GracefulCancel);
    assert!(
        watch.device_lost().is_none(),
        "only the first stall is kept"
    );
    assert!(watch.stall().is_some());
}

#[test]
fn device_loss_without_an_active_phase_is_not_a_stall() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    assert!(watch.device_lost().is_none());
    assert!(watch.stall().is_none());
}

#[test]
fn a_job_only_somewhat_over_its_estimate_is_not_reported() {
    let clock = FakeClock::new();
    let watch = watch(&clock);
    watch.enter(
        Phase::Encoding,
        Backend::Hardware,
        chart(30.0, 33.3, 1920, 1080),
    );
    let expected = limits(
        Phase::Encoding,
        Backend::Hardware,
        &chart(30.0, 33.3, 1920, 1080),
    )
    .expected;
    // Beats every 0.5 s, and it runs 1.2 times its expected duration.
    let total = expected.mul_f64(1.2);
    let stall = run_for(&clock, &watch, total, Duration::from_millis(500), |_| {
        Some(Phase::Encoding)
    });
    assert!(stall.is_none());
    assert!(
        watch.observations().is_empty(),
        "{:?}",
        watch.observations()
    );
}
