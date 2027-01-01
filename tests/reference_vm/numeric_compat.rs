//! Testing VM: Sonolus 1.1.5 numeric edge behaviour (compatibility research). Every
//! expected value is a literal.

use super::*;

/// Evaluates `name` on `values`; non-finite values are computed by the graph.
fn eval(name: &str, values: &[f64]) -> f64 {
    let mut g = Graph::new();
    let args: Vec<usize> = values
        .iter()
        .map(|value| {
            if value.is_finite() {
                return g.val(*value);
            }
            let sign = g.val(if value.is_nan() { 0.0 } else { value.signum() });
            let zero = g.val(0.0);
            g.call("Divide", &[sign, zero])
        })
        .collect();
    let entry = g.call(name, &args);
    RefVm::new(&g.nodes).execute(entry).expect(name)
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
        ("Power", &[-0.0, 3.0], 0.0),
        ("Power", &[NAN, 0.0], NAN),
        ("Power", &[1.0, NAN], NAN),
        ("Power", &[-1.0, INF], NAN),
        ("Power", &[-1.0, -INF], NAN),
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
        ("Min", &[-0.0, 0.0], 0.0),
        ("Max", &[0.0, -0.0], -0.0),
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
        ("Round", &[-0.0], 0.0),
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
    vm.host_streams
        .insert(1, vec![(0.0, 0.0), (2.0, 10.0), (2.0, 20.0), (3.0, 0.0)]);
    assert_eq!(vm.execute(value_nan), Ok(0.0));
    assert_eq!(vm.execute(next_nan), Ok(0.0));
    assert_eq!(vm.execute(duplicate), Ok(20.0));
    assert_eq!(vm.execute(between), Ok(5.0));
    vm.host_streams.insert(1, vec![(0.0, 0.0), (3.0, 1.0)]);
    assert_eq!(vm.execute(between), Ok(f64::from(1.0_f32 / 3.0)));
    vm.bpm_changes = vec![(0.0, 90.0)];
    let mut g = Graph::new();
    let one = g.val(1.0);
    let time = g.call("BeatToTime", &[one]);
    let mut timed = RefVm::new(&g.nodes);
    timed.bpm_changes = vm.bpm_changes.clone();
    assert_eq!(timed.execute(time), Ok(f64::from(2.0_f32 / 3.0)));
}
