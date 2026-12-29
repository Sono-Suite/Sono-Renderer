//! Testing VM: time and beat conversions (VM-1 plan package P3).
//!
//! Evidence used for the expected behaviour:
//! - Function contracts from the official Engine Specs pages pinned in
//!   `artifacts/conformance/watch-beat-time-conversions.json` and
//!   `artifacts/conformance/watch-time-scale-conversions.json`: each `BeatTo*` /
//!   `TimeTo*` function takes exactly one argument and returns the value of the
//!   BPM or time-scale change active at that beat or time.
//! - Engine Watch Data Archetype requirements: `#BPM_CHANGE` provides `#BEAT` and
//!   `#BPM`; `#TIMESCALE_CHANGE` provides `#BEAT` and `#TIMESCALE`.
//! - The meaning of BPM: one beat lasts `60 / BPM` seconds inside a segment of
//!   constant BPM. Scaled time integrates the time scale over time.
//!
//! ASSUMPTIONS (flagged, no repository evidence fixes them):
//! - time `0` is anchored at the first BPM change (the fixtures use beat 0);
//! - scaled time is anchored at `0` and the scale is `1` before the first
//!   time-scale change (the pinned pages do not define this);
//! - a query exactly at a change boundary belongs to the new segment.
//!
//! Evidence revision (2026-12-27), 1.1.5 compatibility research (maintained in the local TestingSuite workspace):
//! - BPM lookup: when no change is found the return path
//!   yields a zero-filled `BPMChange`, so `BeatToStartingBeat`
//!   returns `0.0` before the first change (previously an error here).
//! - OWNER DECISION (2026-12-28), not independent evidence: `BeatToBPM` before
//!   the first change returns the first change's BPM, and is an error with no
//!   BPM changes, matching the renderer. Whether 1.1.5 can receive such a
//!   change list is still open.
//! - Time-scale lookup: the not-found path returns
//!   `StartingTime = 0`, `TimeScale = 0x3F800000` (1.0f), `StartingScaledTime = 0`,
//!   so `TimeTo*` functions use scale 1 and anchor 0 before the first change.
//! - Time origin: segment times are accumulated in
//!   double precision with the constant 60.0, supporting
//!   `60 / BPM` seconds per beat. The initial accumulator is not decoded.
//! `BeatToTime` and `BeatToStartingTime` before the first change remain errors
//! (the zero-BPM division path is not established).
//!
//! Unspecified cases are errors on the reference side and are not compared:
//! a beat before the first BPM change for `BeatToTime`/`BeatToStartingTime`, and
//! non-finite arguments.

use super::*;

/// Index of the BPM change active at `beat`: the latest entry at or before it.
fn active_bpm_index(changes: &[(f64, f64)], beat: f64) -> Result<usize, String> {
    if !beat.is_finite() {
        return Err(format!("beat must be finite, got {beat}"));
    }
    changes
        .iter()
        .rposition(|&(start, _)| start <= beat)
        .ok_or_else(|| format!("beat {beat} precedes the first BPM change (unspecified)"))
}

/// `BeatToBPM` lookup: the active change, or the first one before it (owner
/// decision 2026-12-28; see the module header).
fn bpm_at(changes: &[(f64, f64)], beat: f64) -> Result<f64, String> {
    match active_bpm_index(changes, beat) {
        Ok(i) => Ok(changes[i].1),
        Err(e) => changes
            .first()
            .filter(|_| beat.is_finite())
            .map(|c| c.1)
            .ok_or(e),
    }
}

/// `BeatToStartingBeat` lookup. Before the first change the 1.1.5
/// not-found path returns a zero-filled `BPMChange`, so the result is `0.0`.
fn bpm_field_or_zero(
    changes: &[(f64, f64)],
    beat: f64,
    field: fn((f64, f64)) -> f64,
) -> Result<f64, String> {
    match active_bpm_index(changes, beat) {
        Ok(i) => Ok(field(changes[i])),
        Err(_) if beat.is_finite() => Ok(0.0),
        Err(e) => Err(e),
    }
}

/// Time of `beat`, integrating each constant-BPM segment at `60 / BPM` seconds
/// per beat. The first change is the time anchor (ASSUMPTION: time 0).
fn time_at_beat(changes: &[(f64, f64)], beat: f64) -> Result<f64, String> {
    if changes.is_empty() {
        return Err("no BPM changes".to_owned());
    }
    let _ = active_bpm_index(changes, beat)?;
    let mut time = 0.0;
    for (i, &(start, bpm)) in changes.iter().enumerate() {
        let seconds_per_beat = 60.0 / bpm;
        match changes.get(i + 1).map(|c| c.0) {
            Some(end) if beat > end => time += (end - start) * seconds_per_beat,
            _ => return Ok(time + (beat - start) * seconds_per_beat),
        }
    }
    Err("unreachable: BPM segment scan exhausted".to_owned())
}

/// Time-scale changes converted from beats to times through the BPM map.
fn timescale_changes_in_time(
    bpm: &[(f64, f64)],
    scales: &[(f64, f64)],
) -> Result<Vec<(f64, f64)>, String> {
    scales
        .iter()
        .map(|&(beat, scale)| Ok((time_at_beat(bpm, beat)?, scale)))
        .collect()
}

/// Latest time-scale change at or before `time`, if any.
fn active_scale(changes: &[(f64, f64)], time: f64) -> Option<(f64, f64)> {
    changes.iter().rev().find(|&&(t, _)| t <= time).copied()
}

/// Scaled time at `time` (anchored at 0, scale 1 before the first change; ASSUMPTION).
fn scaled_time_at(changes: &[(f64, f64)], time: f64) -> f64 {
    let scale_at = |t: f64| active_scale(changes, t).map_or(1.0, |(_, s)| s);
    let (lo, hi, sign) = if time >= 0.0 {
        (0.0, time, 1.0)
    } else {
        (time, 0.0, -1.0)
    };
    let mut points = vec![lo];
    points.extend(changes.iter().map(|c| c.0).filter(|&t| t > lo && t < hi));
    points.push(hi);
    let total: f64 = points
        .windows(2)
        .map(|w| scale_at(w[0]) * (w[1] - w[0]))
        .sum();
    sign * total
}

/// Dispatch for the eight time/beat conversions. Each takes exactly one operand.
pub(super) fn eval(vm: &mut RefVm<'_>, index: usize, func: &str) -> Result<f64, String> {
    let count = vm.nodes[index].args.len();
    require_arity(func, count, 1)?;
    let x = vm.eval_arg(index, 0)?;
    if !x.is_finite() {
        return Err(format!("{func} argument must be finite, got {x}"));
    }
    let bpm = vm.bpm_changes.clone();
    match func {
        "BeatToTime" => time_at_beat(&bpm, x),
        "BeatToStartingTime" => {
            let i = active_bpm_index(&bpm, x)?;
            time_at_beat(&bpm, bpm[i].0)
        }
        "BeatToBPM" => bpm_at(&bpm, x),
        "BeatToStartingBeat" => bpm_field_or_zero(&bpm, x, |c| c.0),
        "TimeToScaledTime" => {
            let times = timescale_changes_in_time(&bpm, &vm.timescale_changes)?;
            Ok(scaled_time_at(&times, x))
        }
        "TimeToTimeScale" => {
            let times = timescale_changes_in_time(&bpm, &vm.timescale_changes)?;
            // Not-found path of the time-scale lookup: scale 1.0 (1.1.5 compatibility research).
            Ok(active_scale(&times, x).map_or(1.0, |(_, s)| s))
        }
        "TimeToStartingTime" => {
            let times = timescale_changes_in_time(&bpm, &vm.timescale_changes)?;
            // Not-found path of the time-scale lookup: StartingTime 0 (1.1.5 compatibility research).
            Ok(active_scale(&times, x).map_or(0.0, |(t, _)| t))
        }
        "TimeToStartingScaledTime" => {
            let times = timescale_changes_in_time(&bpm, &vm.timescale_changes)?;
            let start = active_scale(&times, x).map_or(0.0, |(t, _)| t);
            Ok(scaled_time_at(&times, start))
        }
        other => Err(format!("time_beat dispatch received {other}")),
    }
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
        // Before the first change: BPM is the first change's (owner decision),
        // starting beat falls back to 0.0 (1.1.5 not-found path) and BeatToTime
        // stays unspecified and is rejected.
        assert_eq!(ref_unary("BeatToBPM", -1.0).unwrap(), 120.0);
        assert_eq!(ref_unary("BeatToStartingBeat", -1.0).unwrap(), 0.0);
        assert!(ref_unary("BeatToTime", -1.0).is_err());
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
    fn differential_bpm_before_the_first_change_matches_watchvm() {
        let r = ref_unary("BeatToBPM", -1.0).unwrap();
        let p = prod_unary("BeatToBPM", -1.0).unwrap();
        assert_f64_same_value(p, r, "BeatToBPM(-1)");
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
