use crate::watch_numeric::{clamp_unit, cosine as cosine_of, power, sine as sine_of};

/// Evaluate the documented Sonolus easing families. The easings.net reference
/// distinguishes its InOutBack and InOutElastic curves from simple half-curve
/// composition. OutIn is composed from the listed Out and In curves; extrapolation
/// outside [0, 1] follows these formulas without clamping.
pub(crate) fn ease_curve(family: &str, direction: &str, value: f64) -> f64 {
    fn ease_in(family: &str, x: f64) -> f64 {
        match family {
            "Sine" => 1.0 - (x * std::f64::consts::FRAC_PI_2).cos(),
            "Quad" => x * x,
            "Cubic" => x * x * x,
            "Quart" => x * x * x * x,
            "Quint" => x * x * x * x * x,
            "Expo" => {
                if x == 0.0 {
                    0.0
                } else {
                    (10.0 * x - 10.0).exp2()
                }
            }
            "Circ" => 1.0 - (1.0 - x * x).sqrt(),
            "Back" => {
                const C1: f64 = 1.70158;
                const C3: f64 = C1 + 1.0;
                C3 * x * x * x - C1 * x * x
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    -(10.0 * x - 10.0).exp2()
                        * ((x * 10.0 - 10.75) * (2.0 * std::f64::consts::PI / 3.0)).sin()
                }
            }
            _ => unreachable!("family validated by caller"),
        }
    }

    fn ease_out(family: &str, x: f64) -> f64 {
        match family {
            "Sine" => (x * std::f64::consts::FRAC_PI_2).sin(),
            "Quad" => 1.0 - (1.0 - x) * (1.0 - x),
            "Cubic" => {
                let t = 1.0 - x;
                1.0 - t * t * t
            }
            "Quart" => {
                let t = 1.0 - x;
                1.0 - t * t * t * t
            }
            "Quint" => {
                let t = 1.0 - x;
                1.0 - t * t * t * t * t
            }
            "Expo" => {
                if x == 1.0 {
                    1.0
                } else {
                    -((-10.0 * x) * std::f64::consts::LN_2).exp_m1()
                }
            }
            "Circ" => (1.0 - (x - 1.0) * (x - 1.0)).sqrt(),
            "Back" => {
                const C1: f64 = 1.70158;
                const C3: f64 = C1 + 1.0;
                let t = x - 1.0;
                1.0 + C3 * t * t * t + C1 * t * t
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    (-10.0 * x).exp2()
                        * ((x * 10.0 - 0.75) * (2.0 * std::f64::consts::PI / 3.0)).sin()
                        + 1.0
                }
            }
            _ => unreachable!("family validated by caller"),
        }
    }

    match direction {
        "In" => ease_in(family, value),
        "Out" => ease_out(family, value),
        "InOut" => match family {
            "Back" => {
                const C1: f64 = 1.70158;
                let c2 = C1 * 1.525;
                if value < 0.5 {
                    let doubled = 2.0 * value;
                    doubled * doubled * ((c2 + 1.0) * doubled - c2) / 2.0
                } else {
                    let shifted = 2.0 * value - 2.0;
                    (shifted * shifted * ((c2 + 1.0) * shifted + c2) + 2.0) / 2.0
                }
            }
            "Elastic" => {
                if value == 0.0 {
                    0.0
                } else if value == 1.0 {
                    1.0
                } else {
                    let c5 = 2.0 * std::f64::consts::PI / 4.5;
                    if value < 0.5 {
                        -((20.0 * value - 10.0).exp2() * ((20.0 * value - 11.125) * c5).sin()) / 2.0
                    } else {
                        (((-20.0 * value + 10.0).exp2()) * ((20.0 * value - 11.125) * c5).sin())
                            / 2.0
                            + 1.0
                    }
                }
            }
            _ if value < 0.5 => ease_in(family, value * 2.0) / 2.0,
            _ => ease_out(family, value * 2.0 - 1.0) / 2.0 + 0.5,
        },
        "OutIn" => {
            if value < 0.5 {
                ease_out(family, value * 2.0) / 2.0
            } else {
                ease_in(family, value * 2.0 - 1.0) / 2.0 + 0.5
            }
        }
        _ => unreachable!("direction validated by caller"),
    }
}

/// The easing instructions of Sonolus 1.1.5: the input is clamped to [0, 1]
/// (NaN is 1) and the curve is evaluated in binary32; only the transcendental
/// functions and their argument use binary64. Particle properties use
/// `ease_curve` instead.
pub(crate) fn ease_instruction(family: &str, direction: &str, value: f64) -> f64 {
    let x = clamp_unit(value) as f32;
    f64::from(match family {
        "Sine" => sine(direction, x),
        "Quad" => powers(direction, 2, x),
        "Cubic" => powers(direction, 3, x),
        "Quart" => powers(direction, 4, x),
        "Quint" => powers(direction, 5, x),
        "Expo" => expo(direction, x),
        "Circ" => circ(direction, x),
        "Back" => back(direction, x),
        "Elastic" => elastic(direction, x),
        _ => unreachable!("family validated by caller"),
    })
}

fn sin32(x: f32) -> f32 {
    sine_of(f64::from(x)) as f32
}

fn cos32(x: f32) -> f32 {
    cosine_of(f64::from(x)) as f32
}

fn pow2(x: f32) -> f32 {
    power(2.0, f64::from(x)) as f32
}

fn sine(direction: &str, x: f32) -> f32 {
    let pi = std::f32::consts::PI;
    match direction {
        "In" => 1.0 - cos32(x * pi * 0.5),
        "Out" => sin32(x * pi * 0.5),
        "InOut" => (cos32(x * pi) - 1.0) * -0.5,
        _ if x < 0.5 => sin32(x * pi) * 0.5,
        _ => cos32((x - 0.5) * pi) * -0.5 + 1.0,
    }
}

/// Quad, Cubic, Quart and Quint, multiplying one factor at a time.
fn powers(direction: &str, degree: u32, x: f32) -> f32 {
    let times = |start: f32, factor: f32| (1..degree).fold(start, |acc, _| acc * factor);
    match direction {
        "In" => times(x, x),
        "Out" => 1.0 - times(1.0 - x, 1.0 - x),
        "InOut" if x < 0.5 => times((1u32 << (degree - 1)) as f32 * x, x),
        "InOut" => {
            let u = 2.0 - (x + x);
            times(u, u) * -0.5 + 1.0
        }
        _ if x < 0.5 => {
            let u = 1.0 - (x + x);
            0.5 - times(u * 0.5, u)
        }
        _ => {
            let u = (x + x) - 1.0;
            times(u * 0.5, u) + 0.5
        }
    }
}

fn expo(direction: &str, x: f32) -> f32 {
    match direction {
        "In" if x == 0.0 => 0.0,
        "In" => pow2(x * 10.0 - 10.0),
        "Out" if x == 1.0 => 1.0,
        "Out" => 1.0 - pow2(x * -10.0),
        _ if x == 0.0 => 0.0,
        _ if x == 1.0 => 1.0,
        "InOut" if x < 0.5 => pow2(x * 20.0 - 10.0) * 0.5,
        "InOut" => pow2(10.0 - x * 20.0) * -0.5 + 1.0,
        _ if x < 0.5 => 0.5 - pow2(x * -20.0) * 0.5,
        _ => pow2(x * 20.0 - 20.0) * 0.5 + 0.5,
    }
}

fn circ(direction: &str, x: f32) -> f32 {
    match direction {
        "In" => 1.0 - (1.0 - x * x).sqrt(),
        "Out" => (1.0 - (x - 1.0) * (x - 1.0)).sqrt(),
        "InOut" if x < 0.5 => 0.5 - (x * -4.0 * x + 1.0).sqrt() * 0.5,
        "InOut" => {
            let u = 2.0 - (x + x);
            (1.0 - u * u).sqrt() * 0.5 + 0.5
        }
        _ => {
            let u = (x + x) - 1.0;
            let root = (1.0 - u * u).sqrt();
            if x < 0.5 {
                root * 0.5
            } else {
                root * -0.5 + 1.0
            }
        }
    }
}

/// InOut and OutIn use no additional 1.525 overshoot factor.
fn back(direction: &str, x: f32) -> f32 {
    const C1: f32 = 1.701_58;
    const C3: f32 = 2.701_58;
    const HIGH: f32 = 1.350_79;
    const LOW: f32 = 0.850_79;
    match direction {
        "In" => C3 * x * x * x - C1 * x * x,
        "Out" => {
            let t = x - 1.0;
            t * (t * (t * C3)) + 1.0 + t * (t * C1)
        }
        "InOut" if x < 0.5 => 10.806_32 * x * x * x - 3.403_16 * x * x,
        "InOut" => {
            let t = (x + x) - 2.0;
            t * (t * (t * HIGH)) + 1.0 + t * (t * LOW)
        }
        _ => {
            let t = (x + x) - 1.0;
            let square = t * (t * LOW);
            let signed = if x < 0.5 { square } else { -square };
            t * (t * (t * HIGH)) + 0.5 + signed
        }
    }
}

fn elastic(direction: &str, x: f32) -> f32 {
    if x == 0.0 {
        return 0.0;
    }
    if x == 1.0 {
        return 1.0;
    }
    // The sine of `(shifted * 2 * pi) / 3`, where `shifted` includes the phase.
    let wave = |shifted: f32| sin32((shifted + shifted) * std::f32::consts::PI / 3.0);
    match direction {
        "In" => {
            let s = x * 10.0;
            -(pow2(s - 10.0) * wave(s - 10.75))
        }
        "Out" => wave(x * 10.0 - 0.75) * pow2(x * -10.0) + 1.0,
        "InOut" => {
            let s = x * 20.0;
            if x < 0.5 {
                wave(s - 10.75) * pow2(s - 10.0) * -0.5
            } else {
                wave(s - 10.75) * pow2(10.0 - s) * 0.5 + 1.0
            }
        }
        _ if x < 0.5 => pow2(x * -20.0) * 0.5 * wave(x * 20.0 - 0.75) + 0.5,
        _ => {
            let s = ((x + x) - 1.0) * 10.0;
            0.5 - pow2(s - 10.0) * 0.5 * wave(s - 10.75)
        }
    }
}

#[cfg(test)]
mod easing_tests {
    use super::super::{is_supported_easing, DebugEvent, WatchVm};
    use super::ease_curve;
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    const FAMILIES: [&str; 9] = [
        "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
    ];
    const DIRECTIONS: [&str; 4] = ["In", "Out", "InOut", "OutIn"];

    fn reference_in(family: &str, x: f64) -> f64 {
        let pi = std::f64::consts::PI;
        match family {
            "Sine" => 1.0 - (x * pi / 2.0).cos(),
            "Quad" => x * x,
            "Cubic" => x * x * x,
            "Quart" => x.powi(4),
            "Quint" => x.powi(5),
            "Expo" => {
                if x == 0.0 {
                    0.0
                } else {
                    (2.0_f64).powf(10.0 * x - 10.0)
                }
            }
            "Circ" => 1.0 - (1.0 - x * x).sqrt(),
            "Back" => {
                const C1: f64 = 1.70158;
                (C1 + 1.0) * x * x * x - C1 * x * x
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    -((2.0_f64).powf(10.0 * x - 10.0)
                        * ((10.0 * x - 10.75) * (2.0 * pi / 3.0)).sin())
                }
            }
            _ => unreachable!(),
        }
    }

    fn reference_out(family: &str, x: f64) -> f64 {
        let pi = std::f64::consts::PI;
        match family {
            "Sine" => (x * pi / 2.0).sin(),
            "Quad" => 1.0 - (1.0 - x) * (1.0 - x),
            "Cubic" => 1.0 - (1.0 - x).powi(3),
            "Quart" => 1.0 - (1.0 - x).powi(4),
            "Quint" => 1.0 - (1.0 - x).powi(5),
            "Expo" => {
                if x == 1.0 {
                    1.0
                } else {
                    1.0 - (2.0_f64).powf(-10.0 * x)
                }
            }
            "Circ" => (1.0 - (x - 1.0) * (x - 1.0)).sqrt(),
            "Back" => {
                const C1: f64 = 1.70158;
                1.0 + (C1 + 1.0) * (x - 1.0).powi(3) + C1 * (x - 1.0).powi(2)
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    (2.0_f64).powf(-10.0 * x) * ((10.0 * x - 0.75) * (2.0 * pi / 3.0)).sin() + 1.0
                }
            }
            _ => unreachable!(),
        }
    }

    fn reference_in_out(family: &str, x: f64) -> f64 {
        let pi = std::f64::consts::PI;
        match family {
            "Sine" => -((pi * x).cos() - 1.0) / 2.0,
            "Quad" => {
                if x < 0.5 {
                    2.0 * x * x
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(2) / 2.0
                }
            }
            "Cubic" => {
                if x < 0.5 {
                    4.0 * x.powi(3)
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
                }
            }
            "Quart" => {
                if x < 0.5 {
                    8.0 * x.powi(4)
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(4) / 2.0
                }
            }
            "Quint" => {
                if x < 0.5 {
                    16.0 * x.powi(5)
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(5) / 2.0
                }
            }
            "Expo" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else if x < 0.5 {
                    (2.0_f64).powf(20.0 * x - 10.0) / 2.0
                } else {
                    (2.0 - (2.0_f64).powf(-20.0 * x + 10.0)) / 2.0
                }
            }
            "Circ" => {
                if x < 0.5 {
                    (1.0 - (1.0 - (2.0 * x).powi(2)).sqrt()) / 2.0
                } else {
                    ((1.0 - (-2.0 * x + 2.0).powi(2)).sqrt() + 1.0) / 2.0
                }
            }
            "Back" => {
                const C1: f64 = 1.70158;
                // 1.1.5 InOutBack uses the In/Out overshoot, without a 1.525 factor.
                let c2 = C1;
                if x < 0.5 {
                    (2.0 * x).powi(2) * ((c2 + 1.0) * 2.0 * x - c2) / 2.0
                } else {
                    ((2.0 * x - 2.0).powi(2) * ((c2 + 1.0) * (2.0 * x - 2.0) + c2) + 2.0) / 2.0
                }
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    // 1.1.5 InOutElastic has period 3 and phase 10.75.
                    let c5 = 2.0 * pi / 3.0;
                    if x < 0.5 {
                        -((2.0_f64).powf(20.0 * x - 10.0) * ((20.0 * x - 10.75) * c5).sin()) / 2.0
                    } else {
                        ((2.0_f64).powf(-20.0 * x + 10.0) * ((20.0 * x - 10.75) * c5).sin()) / 2.0
                            + 1.0
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    fn reference_out_in(family: &str, x: f64) -> f64 {
        if x < 0.5 {
            reference_out(family, x * 2.0) / 2.0
        } else {
            reference_in(family, x * 2.0 - 1.0) / 2.0 + 0.5
        }
    }

    fn reference(family: &str, direction: &str, x: f64) -> f64 {
        match direction {
            "In" => reference_in(family, x),
            "Out" => reference_out(family, x),
            "InOut" => reference_in_out(family, x),
            // Sonolus lists OutIn but links its easing guide to a reference
            // that does not define that variant; derive it as Out then In.
            "OutIn" => reference_out_in(family, x),
            _ => unreachable!(),
        }
    }

    #[test]
    fn documented_easings_preserve_nan_instead_of_clamping() {
        for family in FAMILIES {
            for direction in DIRECTIONS {
                assert!(
                    ease_curve(family, direction, f64::NAN).is_nan(),
                    "{direction}{family}"
                );
            }
        }
    }

    #[test]
    fn all_36_documented_names_match_independent_easing_reference_vectors() {
        let samples = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0];
        let mut encoded_nodes = Vec::<Value>::new();
        let mut cases = Vec::new();
        for family in FAMILIES {
            for direction in DIRECTIONS {
                let name = format!("Ease{direction}{family}");
                assert!(
                    is_supported_easing(&name),
                    "catalog entry {name} is not dispatched"
                );
                for value in samples {
                    let input_node = encoded_nodes.len();
                    encoded_nodes.push(json!({"value": value}));
                    let function_node = encoded_nodes.len();
                    encoded_nodes.push(json!({"func": name, "args": [input_node]}));
                    cases.push((function_node, family, direction, value));
                }
            }
        }
        assert_eq!(cases.len(), 36 * samples.len());

        let nodes: Vec<EngineNode> = serde_json::from_value(Value::Array(encoded_nodes)).unwrap();
        let mut vm = WatchVm::new(&nodes);
        for (node, family, direction, input) in cases {
            // The instructions evaluate in binary32; exact equality with the
            // Testing VM is covered by its conformance sweep.
            // 1.1.5 OutInExpo takes the upper curve from 0.5, which starts at
            // 2^-10 / 2 above the midpoint.
            // 1.1.5 OutInElastic likewise starts its upper curve 2^-10 / 4 below it.
            let expected = if (family, direction, input) == ("Elastic", "OutIn", 0.5) {
                0.499_755_859_375
            } else if (family, direction, input) == ("Expo", "OutIn", 0.5) {
                0.500_488_281_25
            } else {
                reference(family, direction, input)
            };
            let actual = vm.execute(node).unwrap();
            assert!(
                (actual - expected).abs() <= 1e-6,
                "Ease{direction}{family}({input}) produced {actual}, binary32 reference gives {expected}"
            );
        }
    }

    #[test]
    fn every_easing_rejects_missing_argument_and_ignores_surplus_arguments() {
        for family in FAMILIES {
            for direction in DIRECTIONS {
                let name = format!("Ease{direction}{family}");
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0},
                    {"func": "DebugLog", "args": [0]},
                    {"value": 0.5},
                    {"func": name, "args": []}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let error = vm.execute(3).unwrap_err();
                assert!(
                    format!("{error:#}").contains(&format!("{name} requires exactly one argument")),
                    "{name} returned unexpected arity error: {error:#}"
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{name} evaluated an operand before rejecting a missing argument"
                );

                // The surplus DebugLog (node 2) never runs, so the result and the log
                // match the exact one-argument call.
                let run = |args: &[usize]| {
                    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                        {"value": 0.375},
                        {"func": "DebugLog", "args": [0]},
                        {"func": "DebugLog", "args": [0]},
                        {"func": name, "args": args}
                    ]))
                    .unwrap();
                    let mut vm = WatchVm::new(&nodes);
                    let result = vm.execute(3).unwrap();
                    (result, vm.debug_events.len())
                };
                assert_eq!(run(&[1, 2]), run(&[1]), "{name} surplus argument");
                assert_eq!(run(&[1, 2]).1, 1, "{name} must not run a surplus argument");
            }
        }
    }

    #[test]
    fn every_easing_evaluates_its_single_argument_once() {
        for family in FAMILIES {
            for direction in DIRECTIONS {
                let name = format!("Ease{direction}{family}");
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 0.375},
                    {"func": "DebugLog", "args": [0]},
                    {"func": name, "args": [1]}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(2).unwrap();
                let expected = reference(family, direction, 0.0);
                assert!((result - expected).abs() <= 1e-6, "{name} result");
                assert!(
                    matches!(
                        vm.debug_events.as_slice(),
                        [DebugEvent::Log { value, .. }] if *value == 0.375
                    ),
                    "{name} did not evaluate its only argument exactly once"
                );
            }
        }
    }
}
