//! Testing VM: time and beat conversions, following Sonolus 1.1.5 (compatibility research).
//!
//! - The active change is the last one whose start is at or before the query. With none
//!   (also for a NaN query) the BPM fields are zero, so `BeatToTime` divides by zero, and
//!   the time-scale fields are start 0, scale 1, scaled start 0.
//! - Segment starts are accumulated in binary64 from 0 at the first BPM change; beat
//!   differences are taken in binary32. Scaled time starts at the first change's time.
//! - Results are binary32.
//!
//! - Both change lists are ordered by beat before use; of two changes on one beat the one
//!   given later takes effect.
//!
//! Not established: a host-side factor applied to every BPM (1 assumed), and the order of
//! changes sharing a beat in long lists (only short ones were checked).

use super::*;

/// Changes ordered by beat; equal beats keep the order given.
fn by_beat(changes: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut sorted = changes.to_vec();
    sorted.sort_by(|a, b| (a.0 as f32).total_cmp(&(b.0 as f32)));
    sorted
}

/// (start beat, BPM, start time) of the change active at `beat`, or zeros.
fn bpm_change_at(changes: &[(f64, f64)], beat: f64) -> (f64, f64, f64) {
    let mut found = (0.0, 0.0, 0.0);
    let mut previous: Option<(f64, f64, f64)> = None;
    for (start, bpm) in by_beat(changes) {
        let (start, bpm) = (f32_boundary(start), f32_boundary(bpm));
        let time = previous.map_or(0.0, |(b, per_minute, t)| {
            t + f32_boundary(start - b) * (60.0 / per_minute)
        });
        previous = Some((start, bpm, time));
        if start <= beat {
            found = (start, bpm, time);
        }
    }
    found
}

/// Unrounded time of `beat`.
fn time_at_beat(changes: &[(f64, f64)], beat: f64) -> f64 {
    let (start, bpm, time) = bpm_change_at(changes, beat);
    f32_boundary(beat - start) * 60.0 / bpm + time
}

/// (start time, scale, scaled start time) of the time-scale change active at `time`.
fn scale_change_at(bpm: &[(f64, f64)], scales: &[(f64, f64)], time: f64) -> (f64, f64, f64) {
    let mut found = (0.0, 1.0, 0.0);
    let mut previous: Option<(f64, f64, f64)> = None;
    for (beat, scale) in by_beat(scales) {
        let start = time_at_beat(bpm, f32_boundary(beat));
        let scaled = previous.map_or(start, |(t, s, st)| st + s * (start - t));
        previous = Some((start, f32_boundary(scale), scaled));
        if start <= time {
            found = (start, f32_boundary(scale), scaled);
        }
    }
    found
}

/// Dispatch for the eight time/beat conversions. Each takes exactly one operand.
pub(super) fn eval(vm: &mut RefVm<'_>, index: usize, func: &str) -> Result<f64, String> {
    let count = vm.nodes[index].args.len();
    require_arity(func, count, 1)?;
    let x = vm.eval_arg(index, 0)?;
    let bpm = &vm.bpm_changes;
    let scale = || scale_change_at(bpm, &vm.timescale_changes, x);
    let value = match func {
        "BeatToTime" => time_at_beat(bpm, x),
        "BeatToStartingTime" => bpm_change_at(bpm, x).2,
        "BeatToBPM" => bpm_change_at(bpm, x).1,
        "BeatToStartingBeat" => bpm_change_at(bpm, x).0,
        "TimeToScaledTime" => {
            let (start, factor, scaled) = scale();
            scaled + (x - start) * factor
        }
        "TimeToTimeScale" => scale().1,
        "TimeToStartingTime" => scale().0,
        "TimeToStartingScaledTime" => scale().2,
        other => return Err(format!("time_beat dispatch received {other}")),
    };
    Ok(f32_boundary(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixture: BPM 120 from beat 0, 60 from beat 4, 240 from beat 8.
    /// Times: beat 4 -> 2 s, beat 8 -> 6 s.
    const BPM: [(f64, f64); 3] = [(0.0, 120.0), (4.0, 60.0), (8.0, 240.0)];
    /// Time-scale changes in beats: x1 at beat 0, x0.5 at beat 2, x2 at beat 6.
    /// Times: beat 2 -> 1 s, beat 6 -> 4 s.
    const SCALES_BEAT: [(f64, f64); 3] = [(0.0, 1.0), (2.0, 0.5), (6.0, 2.0)];

    fn configure(vm: &mut RefVm<'_>) {
        vm.bpm_changes = BPM.to_vec();
        vm.timescale_changes = SCALES_BEAT.to_vec();
    }

    /// RefVm value of `func(x)` under the fixture maps.
    fn ref_unary(func: &str, x: f64) -> Result<f64, String> {
        let mut g = Graph::new();
        let a = g.val(x);
        let entry = g.call(func, &[a]);
        let nodes = g.nodes;
        let mut vm = RefVm::new(&nodes);
        configure(&mut vm);
        vm.execute(entry)
    }

    /// Production consistency value (not an expected value) of `func(x)` under the
    /// equivalent host maps. The
    /// time-scale changes are converted to times (0, 1, 4 s). The host keeps one
    /// scaled-time anchor per change, integrated by hand: S(0)=0, S(1)=1, S(4)=2.5.
    fn prod_unary(func: &str, x: f64) -> Result<f64, String> {
        let mut g = Graph::new();
        let a = g.val(x);
        let entry = g.call(func, &[a]);
        let nodes = g.nodes;
        let mut vm = WatchVm::new(&nodes);
        vm.context.bpm_map = BPM.to_vec();
        vm.context.timescale_map = vec![(0.0, 1.0), (1.0, 0.5), (4.0, 2.0)];
        vm.context.time_map = vec![(0.0, 0.0), (1.0, 1.0), (4.0, 2.5)];
        vm.execute(entry).map_err(|e| e.to_string())
    }

    fn assert_close(actual: f64, expected: f64, context: &str) {
        assert!(
            (actual - expected).abs() <= 1e-9,
            "{context}: expected {expected}, got {actual}"
        );
    }

    #[test]
    fn ref_beat_to_time_piecewise_bpm_integration() {
        // Within segment 1 (120 BPM, 0.5 s/beat).
        assert_close(ref_unary("BeatToTime", 0.0).unwrap(), 0.0, "beat 0");
        assert_close(ref_unary("BeatToTime", 3.0).unwrap(), 1.5, "beat 3");
        // Boundary and segment 2 (60 BPM, 1 s/beat).
        assert_close(ref_unary("BeatToTime", 4.0).unwrap(), 2.0, "beat 4");
        assert_close(ref_unary("BeatToTime", 5.5).unwrap(), 3.5, "beat 5.5");
        // Segment 3 (240 BPM, 0.25 s/beat).
        assert_close(ref_unary("BeatToTime", 10.0).unwrap(), 6.5, "beat 10");
    }

    #[test]
    fn unsorted_changes_are_ordered_by_beat() {
        // Values returned by the application for these lists.
        let value = |func: &str, x: f64| {
            let mut g = Graph::new();
            let a = g.val(x);
            let entry = g.call(func, &[a]);
            let mut vm = RefVm::new(&g.nodes);
            vm.bpm_changes = vec![(0.0, 120.0), (8.0, 60.0), (4.0, 240.0), (4.0, 30.0)];
            vm.timescale_changes = vec![(0.0, 1.0), (8.0, 2.0), (4.0, 3.0)];
            vm.execute(entry).unwrap()
        };
        assert_eq!(value("BeatToBPM", 5.0), 30.0);
        assert_eq!(value("BeatToBPM", 10.0), 60.0);
        assert_eq!(value("BeatToTime", 8.0), 10.0);
        assert_eq!(value("BeatToStartingTime", 20.0), 10.0);
        assert_eq!(value("TimeToTimeScale", 3.0), 3.0);
        assert_eq!(value("TimeToScaledTime", 10.0), 26.0);
        assert_eq!(value("TimeToStartingScaledTime", 5.0), 2.0);
    }

    #[test]
    fn ref_beat_to_bpm_and_starting_anchors() {
        assert_eq!(ref_unary("BeatToBPM", 1.0).unwrap(), 120.0);
        assert_eq!(ref_unary("BeatToStartingBeat", 5.0).unwrap(), 4.0);
        assert_close(
            ref_unary("BeatToStartingTime", 5.0).unwrap(),
            2.0,
            "start of segment 2",
        );
        assert_close(
            ref_unary("BeatToStartingTime", 9.0).unwrap(),
            6.0,
            "start of segment 3",
        );
        // ASSUMPTION (boundary convention): beat 4 belongs to the 60 BPM segment.
        assert_eq!(ref_unary("BeatToBPM", 4.0).unwrap(), 60.0);
        // Before the first change: BPM and starting beat fall back to 0.0 (1.1.5
        // not-found path), so BeatToTime divides by that zero BPM.
        assert_eq!(ref_unary("BeatToBPM", -1.0).unwrap(), 0.0);
        assert_eq!(ref_unary("BeatToStartingBeat", -1.0).unwrap(), 0.0);
        assert_eq!(ref_unary("BeatToTime", -1.0).unwrap(), f64::NEG_INFINITY);
        assert_eq!(ref_unary("BeatToStartingTime", -1.0).unwrap(), 0.0);
    }

    #[test]
    fn ref_time_to_scaled_time_integrates_piecewise_scale() {
        // Scale 1 on [0,1), 0.5 on [1,4), 2 on [4,...).
        assert_close(ref_unary("TimeToScaledTime", 0.0).unwrap(), 0.0, "t=0");
        assert_close(ref_unary("TimeToScaledTime", 1.0).unwrap(), 1.0, "t=1");
        assert_close(ref_unary("TimeToScaledTime", 2.0).unwrap(), 1.5, "t=2");
        assert_close(ref_unary("TimeToScaledTime", 5.0).unwrap(), 4.5, "t=5");
        // Negative time integrates backward with the scale 1 default (ASSUMPTION).
        assert_close(ref_unary("TimeToScaledTime", -2.0).unwrap(), -2.0, "t=-2");
    }

    #[test]
    fn ref_time_to_time_scale_and_starting_values() {
        assert_eq!(ref_unary("TimeToTimeScale", 0.5).unwrap(), 1.0);
        assert_eq!(ref_unary("TimeToTimeScale", 1.0).unwrap(), 0.5);
        assert_eq!(ref_unary("TimeToTimeScale", 3.9).unwrap(), 0.5);
        assert_eq!(ref_unary("TimeToTimeScale", 4.0).unwrap(), 2.0);
        assert_close(
            ref_unary("TimeToStartingTime", 3.0).unwrap(),
            1.0,
            "start of x0.5",
        );
        // Scaled time at the start of the x2 change (t=4) is 2.5.
        assert_close(
            ref_unary("TimeToStartingScaledTime", 5.0).unwrap(),
            2.5,
            "scaled start of x2",
        );
        // No time-scale change active before time 0: 1.1.5 not-found default.
        assert_eq!(ref_unary("TimeToTimeScale", -1.0).unwrap(), 1.0);
        assert_eq!(ref_unary("TimeToStartingTime", -1.0).unwrap(), 0.0);
        assert_eq!(ref_unary("TimeToStartingScaledTime", -1.0).unwrap(), 0.0);
    }

    #[test]
    fn ref_time_beat_functions_reject_wrong_arity_before_operands() {
        for func in [
            "BeatToTime",
            "BeatToStartingTime",
            "BeatToBPM",
            "BeatToStartingBeat",
            "TimeToScaledTime",
            "TimeToTimeScale",
            "TimeToStartingTime",
            "TimeToStartingScaledTime",
        ] {
            let mut g = Graph::new();
            let a = g.val(1.0);
            let b = g.val(2.0);
            let entry = g.call(func, &[a, b]);
            let nodes = g.nodes;
            let mut vm = RefVm::new(&nodes);
            configure(&mut vm);
            assert!(
                vm.execute(entry).is_err(),
                "{func} must reject two arguments"
            );
            assert!(vm.effects.is_empty());
        }
    }

    #[test]
    fn differential_beat_conversions_match_watchvm() {
        for beat in [0.0, 1.25, 3.0, 4.0, 5.5, 8.0, 10.0] {
            for func in [
                "BeatToTime",
                "BeatToBPM",
                "BeatToStartingBeat",
                "BeatToStartingTime",
            ] {
                let r = ref_unary(func, beat).unwrap();
                let p = prod_unary(func, beat).unwrap();
                assert_f64_same_value(p, r, &format!("{func}({beat})"));
            }
        }
    }

    #[test]
    fn differential_bpm_and_starting_beat_before_the_first_change_match_watchvm() {
        for func in ["BeatToBPM", "BeatToStartingBeat"] {
            let r = ref_unary(func, -1.0).unwrap();
            let p = prod_unary(func, -1.0).unwrap();
            assert_f64_same_value(p, r, &format!("{func}(-1)"));
        }
    }

    #[test]
    fn differential_time_scale_conversions_match_watchvm() {
        for t in [0.0, 0.5, 1.0, 2.0, 3.9, 4.0, 5.0] {
            for func in ["TimeToScaledTime", "TimeToTimeScale", "TimeToStartingTime"] {
                let r = ref_unary(func, t).unwrap();
                let p = prod_unary(func, t).unwrap();
                assert_f64_same_value(p, r, &format!("{func}({t})"));
            }
        }
    }
}
