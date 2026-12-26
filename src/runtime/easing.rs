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
                let c2 = C1 * 1.525;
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
                    let c5 = 2.0 * pi / 4.5;
                    if x < 0.5 {
                        -((2.0_f64).powf(20.0 * x - 10.0) * ((20.0 * x - 11.125) * c5).sin()) / 2.0
                    } else {
                        ((2.0_f64).powf(-20.0 * x + 10.0) * ((20.0 * x - 11.125) * c5).sin()) / 2.0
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
            let expected = f64::from(reference(family, direction, input) as f32);
            let actual = vm.execute(node).unwrap();
            assert!(
                actual == expected,
                "Ease{direction}{family}({input}) produced {actual}, binary32 reference gives {expected}"
            );
        }
    }

    #[test]
    fn every_easing_rejects_wrong_arity_before_evaluating_arguments() {
        for family in FAMILIES {
            for direction in DIRECTIONS {
                let name = format!("Ease{direction}{family}");
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0},
                    {"func": "DebugLog", "args": [0]},
                    {"value": 0.5},
                    {"func": name, "args": [1, 2]}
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
                    "{name} evaluated an operand before rejecting arity"
                );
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
                assert_eq!(result, expected, "{name} result");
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
