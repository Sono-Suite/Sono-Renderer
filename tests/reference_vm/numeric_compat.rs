//! Testing VM: Sonolus 1.1.5 numeric edge behaviour (compatibility research). Every
//! expected value is a literal.

use super::*;

/// Evaluates `name` on `values`, read from memory so that they are not constants.
fn eval(name: &str, values: &[f64]) -> f64 {
    let mut g = Graph::new();
    let block = g.val(2000.0);
    let args: Vec<usize> = (0..values.len())
        .map(|slot| {
            let slot = g.val(slot as f64);
            g.call("Get", &[block, slot])
        })
        .collect();
    let entry = g.call(name, &args);
    let mut vm = RefVm::new(&g.nodes);
    for (slot, value) in values.iter().enumerate() {
        vm.memory.insert((2000, slot), *value);
    }
    vm.execute(entry).expect(name)
}

fn check(cases: &[(&str, &[f64], f64)]) {
    for &(name, args, expected) in cases {
        assert_f64_same_value(eval(name, args), expected, &format!("{name}{args:?}"));
    }
}

const NAN: f64 = f64::NAN;
const INF: f64 = f64::INFINITY;

#[test]
fn power_special_cases() {
    check(&[
        ("Power", &[-0.0, 3.0], -0.0),
        ("Power", &[NAN, 0.0], 1.0),
        ("Power", &[1.0, NAN], 1.0),
        ("Power", &[-1.0, INF], 1.0),
        ("Power", &[-1.0, -INF], 1.0),
        ("Power", &[1.0, INF], 1.0),
        ("Power", &[-8.0, 0.5], NAN),
        ("Power", &[0.0, -1.0], INF),
        ("Power", &[-INF, 3.0], -INF),
    ]);
}

#[test]
fn min_max_and_clamps() {
    check(&[
        ("Min", &[0.0, -0.0], -0.0),
        ("Min", &[-0.0, 0.0], -0.0),
        ("Max", &[0.0, -0.0], 0.0),
        ("Max", &[-0.0, 0.0], 0.0),
        ("Min", &[NAN, 3.0], 3.0),
        ("Max", &[3.0, NAN], 3.0),
        ("Clamp", &[NAN, 0.0, 1.0], 1.0),
        ("Clamp", &[10.0, 5.0, 3.0], 5.0),
        ("Clamp", &[0.5, NAN, 1.0], 0.5),
        ("Clamp", &[0.5, 0.0, NAN], 0.5),
        ("LerpClamped", &[0.0, 10.0, NAN], 10.0),
        ("UnlerpClamped", &[5.0, 5.0, 5.0], 1.0),
        ("RemapClamped", &[0.0, 0.0, 0.0, 10.0, 0.0], 10.0),
        ("RemapClamped", &[0.0, 1.0, 10.0, 0.0, 2.0], 0.0),
    ]);
}

#[test]
fn round_halves_to_even() {
    check(&[
        ("Round", &[0.5], 0.0),
        ("Round", &[1.5], 2.0),
        ("Round", &[2.5], 2.0),
        ("Round", &[-2.5], -2.0),
        ("Round", &[-0.5], -0.0),
        ("Round", &[-0.0], -0.0),
        ("Round", &[INF], INF),
    ]);
}

#[test]
fn angle_conversions_use_binary32_constants() {
    check(&[
        ("Radian", &[211.019_696_990_966_8], 3.682_988_405_227_661),
        ("Degree", &[33.129_978_179_931_64], 1898.208_007_812_5),
    ]);
}

#[test]
fn easing_inputs_are_clamped() {
    check(&[
        ("EaseInQuad", &[2.0], 1.0),
        ("EaseInQuad", &[-1.0], 0.0),
        ("EaseOutQuad", &[NAN], 1.0),
        ("EaseInElastic", &[INF], 1.0),
        ("EaseInBack", &[-INF], 0.0),
    ]);
}

#[test]
fn back_and_elastic_constants() {
    check(&[
        ("EaseInOutBack", &[0.25], -0.043_848_752_975_463_87),
        ("EaseInOutBack", &[0.75], 1.043_848_752_975_463_9),
        ("EaseInOutElastic", &[0.25], -0.007_812_506_519_258_022),
        ("EaseInOutElastic", &[0.75], 1.007_812_5),
        ("EaseOutExpo", &[0.000_001], 6.914_138_793_945_312_5e-6),
    ]);
}

#[test]
fn stream_queries_with_nan_duplicate_keys_and_single_precision() {
    let mut g = Graph::new();
    let id = g.val(1.0);
    let zero = g.val(0.0);
    let nan = g.call("Divide", &[zero, zero]);
    let one = g.val(1.0);
    let two = g.val(2.0);
    let value_nan = g.call("StreamGetValue", &[id, nan]);
    let next_nan = g.call("StreamGetNextKey", &[id, nan]);
    let duplicate = g.call("StreamGetValue", &[id, two]);
    let between = g.call("StreamGetValue", &[id, one]);
    let mut vm = RefVm::new(&g.nodes);
    vm.add_stream(1.0, vec![(0.0, 0.0), (2.0, 10.0), (2.0, 20.0), (3.0, 99.0)]);
    assert_eq!(vm.execute(value_nan), Ok(0.0));
    assert_eq!(vm.execute(next_nan), Ok(0.0));
    assert_eq!(vm.execute(duplicate), Ok(20.0));
    assert_eq!(vm.execute(between), Ok(5.0));
    vm.add_stream(1.0, vec![(0.0, 0.0), (3.0, 1.0)]);
    assert_eq!(vm.execute(between), Ok(f64::from(1.0_f32 / 3.0)));
    vm.bpm_changes = vec![(0.0, 90.0)];
    let mut g = Graph::new();
    let one = g.val(1.0);
    let time = g.call("BeatToTime", &[one]);
    let mut timed = RefVm::new(&g.nodes);
    timed.bpm_changes = vm.bpm_changes.clone();
    assert_eq!(timed.execute(time), Ok(f64::from(2.0_f32 / 3.0)));
}

/// A graph whose node `entry` is `func` applied to literal operands; NaN and the infinities
/// are computed in the graph, since a literal cannot hold them.
fn single(func: &str, operands: &[f64]) -> (Vec<EngineNode>, usize) {
    let mut g = Graph::new();
    let ids: Vec<usize> = operands
        .iter()
        .map(|&value| {
            if value.is_finite() {
                return g.val(value);
            }
            let num = g.val(if value.is_nan() { 0.0 } else { value.signum() });
            let den = g.val(0.0);
            g.call("Divide", &[num, den])
        })
        .collect();
    let entry = g.call(func, &ids);
    (g.nodes, entry)
}

#[test]
fn nan_time_and_beat_queries_find_no_change() {
    for (func, expected) in [
        ("BeatToBPM", 0.0),
        ("BeatToStartingBeat", 0.0),
        ("BeatToStartingTime", 0.0),
        ("TimeToTimeScale", 1.0),
        ("TimeToStartingTime", 0.0),
        ("TimeToStartingScaledTime", 0.0),
    ] {
        let (nodes, entry) = single(func, &[NAN]);
        let mut vm = RefVm::new(&nodes);
        vm.bpm_changes = vec![(0.0, 120.0), (4.0, 60.0)];
        vm.timescale_changes = vec![(0.0, 1.0), (2.0, 0.5)];
        assert_eq!(vm.execute(entry), Ok(expected), "{func}");
    }
}

#[test]
fn resource_and_stream_ids_match_by_exact_value() {
    for (id, expected) in [(3.0, 1.0), (3.5, 0.0), (-3.0, 0.0), (NAN, 0.0), (INF, 0.0)] {
        let (nodes, entry) = single("HasEffectClip", &[id]);
        let mut vm = RefVm::new(&nodes);
        vm.effect_clips.insert(3);
        assert_eq!(vm.execute(entry), Ok(expected), "id {id}");
    }
    let (nodes, entry) = single("HasSkinSprite", &[-0.0]);
    let mut vm = RefVm::new(&nodes);
    vm.skin_sprites.insert(0);
    assert_eq!(vm.execute(entry), Ok(1.0));
    // A fractional clip plays nothing and draws no random number.
    let (nodes, entry) = single("PlayLoopedScheduled", &[3.5, 1.0]);
    let mut vm = RefVm::new(&nodes);
    vm.effect_clips.insert(3);
    assert_eq!(vm.execute(entry), Ok(0.0));
    assert_eq!(vm.random_state, random::TEST_FIXTURE_STATE);
    for id in [1.5, NAN, INF] {
        let (nodes, entry) = single("StreamGetValue", &[id, 0.0]);
        let mut vm = RefVm::new(&nodes);
        vm.add_stream(1.0, vec![(0.0, 5.0)]);
        assert_eq!(vm.execute(entry), Ok(0.0), "id {id}");
    }
}

#[test]
fn random_takes_reversed_and_non_finite_bounds() {
    // State 0x8000_0000 gives the unit sample 0.5.
    for (lo, hi, expected) in [(5.0, 2.0, 3.5), (0.0, INF, INF)] {
        let (nodes, entry) = single("Random", &[lo, hi]);
        let mut vm = RefVm::new(&nodes);
        vm.random_state = 0x8000_0000;
        assert_eq!(vm.execute(entry), Ok(expected), "Random({lo}, {hi})");
        assert_eq!(vm.random_state, 0x8008_4000);
    }
}

#[test]
fn constant_zeros_are_positive() {
    let mut g = Graph::new();
    let minus_zero = g.val(-0.0);
    let half = g.val(-0.5);
    let leaf = RefVm::new(&g.nodes).execute(minus_zero).unwrap();
    assert_f64_same_value(leaf, 0.0, "literal -0.0");
    let folded = g.call("Ceil", &[half]);
    let folded = g.call("Multiply", &[folded, half]);
    let value = RefVm::new(&g.nodes).execute(folded).unwrap();
    assert_f64_same_value(value, 0.0, "folded -0.0 * -0.5");
}

#[test]
fn surplus_operands_do_not_stop_a_result_being_constant() {
    let mut g = Graph::new();
    let zero = g.val(0.0);
    let slot = g.val(10000.0);
    let surplus = g.call("Get", &[slot, zero]);
    let negated = g.call("Negate", &[zero, surplus]);
    let value = RefVm::new(&g.nodes).execute(negated).unwrap();
    assert_f64_same_value(value, 0.0, "Negate of constant zero with a surplus operand");
}
