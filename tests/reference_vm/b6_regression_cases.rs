//! Testing VM regression cases from the B6 finding record (VM-DISP-02, B6-RC).
//!
//! Written: RC-B6-02, RC-B6-03, RC-B6-04 (random interval shape, documented
//! half-open `RandomInteger` and inclusive `Random` ranges), RC-B6-07 (beat to time
//! across BPM segments, anchor at beat 0 assumed), RC-B6-09 and RC-B6-10 (stream
//! endpoints and neighbouring keys, documented).
//!
//! Not written, with the reason recorded in the finding record:
//! - RC-B6-01 (generator step on min == max): the official equality branch is not
//!   established. Expectation not fixed.
//! - RC-B6-05 (RandomInteger +Inf): blocked on an unresolved contested behaviour.
//! - RC-B6-06 and RC-B6-08 (before-first-change not-found values): supported by
//!   compatibility research only as E-claims pending re-verification.
//! - RC-B6-11 (host bridge step count): the host implementation is not in the repository.
//! - RC-B6-12 (negative-time scaled time): the time anchor at 0 is an unestablished assumption.
//!
//! Only RefVm is used. Production is not an expectation source.

use super::*;

const RANDOM_SAMPLES: usize = 1000;

/// Runs `func(a, b)` repeatedly on one RefVm, so the generator state advances.
fn sample_pair(func: &str, a: f64, b: f64, count: usize) -> Vec<f64> {
    let mut g = Graph::new();
    let av = g.val(a);
    let bv = g.val(b);
    let entry = g.call(func, &[av, bv]);
    let nodes = g.nodes;
    let mut vm = RefVm::new(&nodes);
    (0..count)
        .map(|_| vm.execute(entry).expect("RefVm must run"))
        .collect()
}

#[test]
fn rc_b6_02_random_integer_span_one_returns_lower_bound() {
    // RandomInteger(a, a + 1) is half-open [a, a + 1), so every sample is a.
    for x in sample_pair("RandomInteger", 3.0, 4.0, 64) {
        assert_eq!(x, 3.0);
    }
}

#[test]
fn rc_b6_03_random_integer_range_is_integral_and_half_open() {
    for x in sample_pair("RandomInteger", -2.0, 5.0, RANDOM_SAMPLES) {
        assert_eq!(x.fract(), 0.0, "integral sample {x}");
        assert!((-2.0..5.0).contains(&x), "sample {x} outside [-2, 5)");
    }
}

#[test]
fn rc_b6_04_random_range_is_inclusive() {
    for (lo, hi) in [(0.0, 1.0), (-10.5, -2.0)] {
        for x in sample_pair("Random", lo, hi, RANDOM_SAMPLES) {
            assert!(x.is_finite());
            assert!((lo..=hi).contains(&x), "Random({lo},{hi}) -> {x}");
        }
    }
}

/// Fixture: BPM 120 from beat 0, 60 from beat 4, 240 from beat 8 (documented rate per beat).
const BPM_FIXTURE: [(f64, f64); 3] = [(0.0, 120.0), (4.0, 60.0), (8.0, 240.0)];

#[test]
fn rc_b6_07_beat_to_time_integrates_bpm_segments() {
    // Anchor at beat 0 = time 0 is ASSUMED (first change), as in the time/beat module.
    // Beats 0..4 at 120 BPM take 2 s; beats 4..8 at 60 BPM take 4 s; beat 8 -> 6 s.
    let mut g = Graph::new();
    let b = g.val(8.0);
    let entry = g.call("BeatToTime", &[b]);
    let nodes = g.nodes;
    let mut vm = RefVm::new(&nodes);
    vm.bpm_changes = BPM_FIXTURE.to_vec();
    let t = vm.execute(entry).expect("RefVm must run");
    assert!((t - 6.0).abs() <= 1e-9, "beat 8 -> {t}");
}

/// Fixture stream: keys 1, 2, 4, 8 with values 10, 20, 0, -8 (stream id 7).
const STREAM: [(f64, f64); 4] = [(1.0, 10.0), (2.0, 20.0), (4.0, 0.0), (8.0, -8.0)];

fn stream_query(func: &str, stream_id: f64, key: f64, stream: &[(f64, f64)]) -> f64 {
    let mut g = Graph::new();
    let id = g.val(stream_id);
    let k = g.val(key);
    let entry = g.call(func, &[id, k]);
    let nodes = g.nodes;
    let mut vm = RefVm::new(&nodes);
    vm.host_streams.insert(7, stream.to_vec());
    vm.execute(entry).expect("RefVm must run")
}

#[test]
fn rc_b6_09_stream_value_endpoints_and_empty_stream() {
    // Below the first key: first value. Above the last key: last value.
    assert_eq!(stream_query("StreamGetValue", 7.0, 0.5, &STREAM), 10.0);
    assert_eq!(stream_query("StreamGetValue", 7.0, 9.0, &STREAM), -8.0);
    // Exact stored key: the stored value.
    assert_eq!(stream_query("StreamGetValue", 7.0, 2.0, &STREAM), 20.0);
    // Between keys 2 and 4: linear interpolation gives 10 at key 3.
    assert_eq!(stream_query("StreamGetValue", 7.0, 3.0, &STREAM), 10.0);
    // Absent or empty stream: 0.
    assert_eq!(stream_query("StreamGetValue", 9.0, 2.0, &STREAM), 0.0);
    assert_eq!(stream_query("StreamGetValue", 7.0, 2.0, &[]), 0.0);
}

#[test]
fn rc_b6_10_stream_neighbours_of_stored_key_are_strict() {
    // Previous is the strictly earlier stored key, next the strictly later one.
    assert_eq!(stream_query("StreamGetPreviousKey", 7.0, 2.0, &STREAM), 1.0);
    assert_eq!(stream_query("StreamGetNextKey", 7.0, 2.0, &STREAM), 4.0);
    assert_eq!(stream_query("StreamGetPreviousKey", 7.0, 4.0, &STREAM), 2.0);
    assert_eq!(stream_query("StreamGetNextKey", 7.0, 4.0, &STREAM), 8.0);
}
