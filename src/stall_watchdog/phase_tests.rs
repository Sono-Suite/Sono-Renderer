//! Phase watchdog tests. Every test drives a [`FakeClock`]; none sleeps.

use super::clock::{Clock, FakeClock};
use super::estimate::{
    limits as limits_for, Workload, DEFAULT_EXPECTED, MAX_ABSOLUTE, MAX_NO_PROGRESS, MIN_ABSOLUTE,
    MIN_NO_PROGRESS,
};
use super::phase::{Backend, Phase};
use super::phase_clock::{Evaluation, Observation, PhaseClock};
use super::stall::{RecoveryAction, StallReason};
use crate::export_control::Cancelled;
use std::time::Duration;

fn secs(value: u64) -> Duration {
    Duration::from_secs(value)
}

/// 10 s at 60 fps, 1280x720, a few effects.
fn short_chart() -> Workload {
    Workload {
        chart_seconds: Some(10.0),
        frame_count: None,
        width: Some(1280),
        height: Some(720),
        fps: Some(60.0),
        effects: 2,
    }
}

/// 2 h at 60 fps, 3840x2160.
fn very_long_chart() -> Workload {
    Workload {
        chart_seconds: Some(7200.0),
        frame_count: None,
        width: Some(3840),
        height: Some(2160),
        fps: Some(60.0),
        effects: 0,
    }
}

/// 1 h at 60 fps, 1920x1080 on the CPU: expected is hours, so the no-progress
/// rule is capped and the absolute rule sits at its maximum.
fn hour_chart_cpu() -> Workload {
    Workload {
        chart_seconds: Some(3600.0),
        frame_count: None,
        width: Some(1920),
        height: Some(1080),
        fps: Some(60.0),
        effects: 0,
    }
}

fn clock_for(
    phase: Phase,
    backend: Backend,
    workload: Workload,
) -> (FakeClock, PhaseClock<FakeClock>) {
    let clock = FakeClock::new();
    let watch = PhaseClock::enter(clock.clone(), "job-1", phase, backend, workload);
    (clock, watch)
}

#[test]
fn short_chart_thresholds_use_the_thirty_second_floor() {
    let limits = limits_for(Phase::Rasterization, Backend::Cpu, &short_chart());
    assert!(limits.expected < secs(30), "{:?}", limits.expected);
    assert_eq!(
        limits.no_progress,
        MIN_NO_PROGRESS + limits.expected.mul_f64(0.25)
    );
    assert!(limits.no_progress >= secs(30));
    assert!(limits.no_progress < secs(40));
    assert_eq!(limits.absolute, MIN_ABSOLUTE);
    assert_eq!(limits.observe_silence, limits.no_progress / 2);
}

#[test]
fn very_long_chart_hits_both_maxima() {
    let limits = limits_for(Phase::Rasterization, Backend::Cpu, &very_long_chart());
    assert!(limits.expected > secs(3600), "{:?}", limits.expected);
    assert_eq!(limits.no_progress, MAX_NO_PROGRESS);
    assert_eq!(limits.absolute, MAX_ABSOLUTE);
}

#[test]
fn backends_scale_expectations_differently() {
    let cpu = limits_for(Phase::Rasterization, Backend::Cpu, &hour_chart_cpu()).expected;
    let gpu = limits_for(Phase::Rasterization, Backend::Gpu, &hour_chart_cpu()).expected;
    let wasm = limits_for(Phase::Rasterization, Backend::Wasm, &hour_chart_cpu()).expected;
    assert!(gpu < cpu, "gpu {gpu:?} cpu {cpu:?}");
    assert!(wasm > cpu, "wasm {wasm:?} cpu {cpu:?}");
}

#[test]
fn thresholds_stay_within_bounds_across_a_sweep() {
    let mut workloads = vec![Workload::default(), short_chart(), very_long_chart()];
    for chart in [0.0, 1.0, 60.0, 900.0, 36_000.0] {
        for fps in [1.0, 30.0, 240.0] {
            for (width, height) in [(1, 1), (640, 480), (3840, 2160), (7680, 4320)] {
                workloads.push(Workload {
                    chart_seconds: Some(chart),
                    frame_count: None,
                    width: Some(width),
                    height: Some(height),
                    fps: Some(fps),
                    effects: 40,
                });
            }
        }
    }
    for workload in &workloads {
        for phase in Phase::ALL {
            for backend in [Backend::Cpu, Backend::Gpu, Backend::Wasm, Backend::Hardware] {
                let limits = limits_for(phase, backend, workload);
                assert!(limits.no_progress >= MIN_NO_PROGRESS);
                assert!(limits.no_progress <= MAX_NO_PROGRESS);
                assert!(limits.absolute >= MIN_ABSOLUTE);
                assert!(limits.absolute <= MAX_ABSOLUTE);
                assert!(limits.expected >= secs(1));
                assert!(limits.observe_silence <= limits.no_progress);
            }
        }
    }
}

#[test]
fn no_estimate_falls_back_to_conservative_defaults() {
    // Muxing with no chart length has nothing to estimate from.
    let limits = limits_for(Phase::Muxing, Backend::Cpu, &Workload::default());
    assert_eq!(limits.expected, DEFAULT_EXPECTED);
    assert_eq!(limits.no_progress, secs(180));
    assert_eq!(limits.absolute, secs(2520));

    // Rasterization without resolution is also unestimable.
    let no_resolution = Workload {
        width: None,
        ..short_chart()
    };
    assert_eq!(
        limits_for(Phase::Rasterization, Backend::Cpu, &no_resolution).expected,
        DEFAULT_EXPECTED
    );

    // Zero or non-finite frame rates give no frame count.
    let bad_fps = Workload {
        fps: Some(0.0),
        frame_count: None,
        ..short_chart()
    };
    assert_eq!(
        limits_for(Phase::Encoding, Backend::Cpu, &bad_fps).expected,
        DEFAULT_EXPECTED
    );
    let nan_chart = Workload {
        chart_seconds: Some(f64::NAN),
        ..Workload::default()
    };
    assert_eq!(
        limits_for(Phase::Initialization, Backend::Cpu, &nan_chart).expected,
        DEFAULT_EXPECTED
    );
}

#[test]
fn explicit_frame_count_overrides_chart_length() {
    // The chart says 10 s at 60 fps (600 frames); the explicit count matches it.
    // Both estimates must agree exactly.
    let by_frames = Workload {
        frame_count: Some(600),
        ..short_chart()
    };
    let by_chart = short_chart();
    let a = limits_for(Phase::Rasterization, Backend::Cpu, &by_frames).expected;
    let b = limits_for(Phase::Rasterization, Backend::Cpu, &by_chart).expected;
    assert_eq!(a, b);
}

#[test]
fn healthy_job_stays_healthy_inside_its_expectation() {
    let (clock, watch) = clock_for(Phase::Rasterization, Backend::Cpu, short_chart());
    clock.advance(secs(1));
    assert_eq!(watch.evaluate(), Evaluation::Healthy);
}

#[test]
fn silent_stall_is_observed_then_stalled_without_a_beat() {
    let (clock, watch) = clock_for(Phase::Rasterization, Backend::Cpu, short_chart());
    let limits = watch.limits();

    clock.advance(limits.observe_silence);
    assert!(matches!(
        watch.evaluate(),
        Evaluation::Observe(Observation::Silent { .. })
    ));

    clock.advance(limits.no_progress - limits.observe_silence);
    match watch.evaluate() {
        Evaluation::Stalled(stall) => {
            assert_eq!(stall.reason, StallReason::NoProgress);
            assert_eq!(stall.job, "job-1");
            assert_eq!(stall.phase, Phase::Rasterization);
            assert_eq!(stall.backend, Backend::Cpu);
            assert_eq!(stall.last_progress_ms, 0);
            assert_eq!(stall.expected_ms, limits.expected.as_millis() as u64);
            assert_eq!(stall.recovery, RecoveryAction::GracefulCancel);
        }
        other => panic!("expected a stall, got {other:?}"),
    }
}

#[test]
fn a_beat_resets_the_silence_clock() {
    let (clock, mut watch) = clock_for(Phase::Rasterization, Backend::Cpu, short_chart());
    let no_progress = watch.limits().no_progress;
    clock.advance(no_progress - secs(1));
    watch.beat();
    clock.advance(no_progress - secs(1));
    watch.beat();
    clock.advance(no_progress - secs(1));
    assert!(!matches!(watch.evaluate(), Evaluation::Stalled(_)));
}

#[test]
fn slow_but_progressing_job_is_never_stalled_by_silence() {
    // Expected is about 3 h; a beat every 5 min for 5 h 50 min never hits the
    // no-progress rule (600 s cap) and stays under the 6 h absolute cap.
    let (clock, mut watch) = clock_for(Phase::Rasterization, Backend::Cpu, hour_chart_cpu());
    let expected = watch.limits().expected;
    let mut saw_slow = false;
    for _ in 0..70 {
        clock.advance(secs(300));
        watch.beat();
        match watch.evaluate() {
            Evaluation::Stalled(stall) => panic!("false positive: {stall}"),
            Evaluation::Observe(Observation::Slow { expected: e, .. }) => {
                assert_eq!(e, expected);
                saw_slow = true;
            }
            _ => {}
        }
    }
    assert!(saw_slow, "a job past its expectation should be observed");
}

#[test]
fn slow_job_is_observed_not_stalled_when_beats_stay_frequent() {
    // Short chart, expected about 13 s, beats every 20 s for 4 min: slower
    // than expected, yet under the 300 s absolute limit and under the silence
    // threshold, so it must never be Stalled.
    let (clock, mut watch) = clock_for(Phase::Rasterization, Backend::Cpu, short_chart());
    for _ in 0..12 {
        clock.advance(secs(20));
        watch.beat();
        let verdict = watch.evaluate();
        assert!(
            !matches!(verdict, Evaluation::Stalled(_)),
            "false positive at {:?}: {verdict:?}",
            clock.now()
        );
    }
    clock.advance(secs(20));
    watch.beat();
    assert!(matches!(
        watch.evaluate(),
        Evaluation::Observe(Observation::Slow { .. })
    ));
}

#[test]
fn progressing_job_far_past_its_estimate_is_never_stalled() {
    // Short chart: expected about 13 s, absolute 300 s. Beats every 20 s for
    // 30 min is more than 4x the estimate and far past the absolute limit,
    // but the job keeps making progress, so it may only be observed.
    let (clock, mut watch) = clock_for(Phase::Rasterization, Backend::Cpu, short_chart());
    let absolute = watch.limits().absolute;
    let expected = watch.limits().expected;
    let mut saw_overrun = false;
    for _ in 0..90 {
        clock.advance(secs(20));
        watch.beat();
        match watch.evaluate() {
            Evaluation::Stalled(stall) => panic!("false positive: {stall}"),
            Evaluation::Observe(Observation::Overrun { absolute: a, .. }) => {
                assert_eq!(a, absolute);
                saw_overrun = true;
            }
            _ => {}
        }
    }
    assert!(saw_overrun, "past the absolute limit should be observed");
    assert!(watch.limits().expected * 4 < secs(1800));
    assert!(expected * 4 < secs(1800));
}

#[test]
fn absolute_overrun_while_silent_is_stalled() {
    let (clock, watch) = clock_for(Phase::Rasterization, Backend::Cpu, short_chart());
    let limits = watch.limits();
    clock.advance(limits.absolute);
    match watch.evaluate() {
        Evaluation::Stalled(stall) => {
            assert_eq!(stall.reason, StallReason::AbsoluteOverrun);
            assert_eq!(stall.elapsed_ms, limits.absolute.as_millis() as u64);
            assert_eq!(stall.last_progress_ms, 0);
        }
        other => panic!("expected an absolute overrun stall, got {other:?}"),
    }
}

#[test]
fn absolute_overrun_with_a_recent_beat_is_only_observed() {
    // Beat 10 s before the absolute limit: silence is below observe_silence,
    // so the job is past its limit but still progressing.
    let (clock, mut watch) = clock_for(Phase::Rasterization, Backend::Cpu, short_chart());
    let absolute = watch.limits().absolute;
    clock.advance(absolute - secs(10));
    watch.beat();
    clock.advance(secs(10));
    assert_eq!(
        watch.evaluate(),
        Evaluation::Observe(Observation::Overrun {
            elapsed: absolute,
            absolute,
        })
    );
}

#[test]
fn transition_restarts_the_phase_clock_and_its_thresholds() {
    let (clock, mut watch) = clock_for(Phase::Rasterization, Backend::Cpu, hour_chart_cpu());
    clock.advance(secs(1000));
    watch.transition(Phase::Muxing, Backend::Cpu, Workload::default());
    assert_eq!(watch.phase(), Phase::Muxing);
    assert_eq!(watch.limits().expected, DEFAULT_EXPECTED);
    assert_eq!(watch.evaluate(), Evaluation::Healthy);
}

#[test]
fn stall_carries_phase_timings_and_recovery() {
    let (clock, mut watch) = clock_for(Phase::Decoding, Backend::Hardware, short_chart());
    watch.beat();
    clock.advance(secs(5));
    watch.beat();
    let no_progress = watch.limits().no_progress;
    clock.advance(no_progress);
    let Evaluation::Stalled(stall) = watch.evaluate() else {
        panic!("expected a stall");
    };
    assert_eq!(stall.recovery, RecoveryAction::FallbackToSoftware);
    assert_eq!(stall.last_progress_ms, 5_000);
    assert_eq!(stall.elapsed_ms, 5_000 + no_progress.as_millis() as u64);
}

#[test]
fn watchdog_stall_is_distinct_from_cancellation() {
    let (clock, watch) = clock_for(Phase::Encoding, Backend::Gpu, short_chart());
    clock.advance(watch.limits().no_progress);
    let Evaluation::Stalled(stall) = watch.evaluate() else {
        panic!("expected a stall");
    };
    let error = anyhow::Error::from(stall.clone());
    assert!(!error.is::<Cancelled>());
    assert!(error.is::<super::stall::WatchdogStall>());
    assert!(stall.to_string().contains("encoding"));
}

#[test]
fn event_json_is_tagged_and_machine_readable() {
    let (clock, watch) = clock_for(Phase::Rasterization, Backend::Gpu, short_chart());
    clock.advance(watch.limits().no_progress);
    let Evaluation::Stalled(stall) = watch.evaluate() else {
        panic!("expected a stall");
    };
    let json = stall.to_event_json();
    assert_eq!(json["event"], "watchdog_stall");
    assert_eq!(json["job"], "job-1");
    assert_eq!(json["phase"], "rasterization");
    assert_eq!(json["backend"], "gpu");
    assert_eq!(json["reason"], "no_progress");
    assert_eq!(json["recovery"], "fallback_to_software");
    assert!(json["elapsed_ms"].as_u64().is_some());
    assert!(json["last_progress_ms"].as_u64().is_some());
    assert!(json["expected_ms"].as_u64().is_some());
}

#[test]
fn recovery_policy_only_falls_back_where_software_exists() {
    use super::stall::recovery_for;
    assert_eq!(
        recovery_for(Phase::Encoding, Backend::Hardware),
        RecoveryAction::FallbackToSoftware
    );
    assert_eq!(
        recovery_for(Phase::Muxing, Backend::Hardware),
        RecoveryAction::GracefulCancel
    );
    assert_eq!(
        recovery_for(Phase::Rasterization, Backend::Cpu),
        RecoveryAction::GracefulCancel
    );
}

#[test]
fn fresh_phase_with_no_workload_is_healthy() {
    let (_clock, watch) = clock_for(Phase::ChartLoading, Backend::Cpu, Workload::default());
    assert_eq!(watch.evaluate(), Evaluation::Healthy);
    assert_eq!(watch.workload(), Workload::default());
}
