// Expected values are written out as numbers on purpose.
#![allow(clippy::approx_constant)]

use super::super::*;

#[cfg(test)]
mod watch_comparison_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    const COMPARISONS: [(&str, f64, f64, f64); 6] = [
        ("Equal", 2.0, 2.0, 1.0),
        ("NotEqual", 2.0, 2.0, 0.0),
        ("Greater", 3.0, 2.0, 1.0),
        ("GreaterOr", 3.0, 2.0, 1.0),
        ("Less", 2.0, 3.0, 1.0),
        ("LessOr", 2.0, 3.0, 1.0),
    ];

    fn execute_comparison(name: &str, lhs: f64, rhs: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": lhs},
            {"value": rhs},
            {"func": name, "args": [0, 1]}
        ]))
        .unwrap();
        WatchVm::new(&nodes).execute(2).unwrap()
    }

    #[test]
    fn comparisons_return_zero_or_one_for_ordered_finite_inputs() {
        for (name, lhs, rhs, expected) in COMPARISONS {
            assert_eq!(execute_comparison(name, lhs, rhs), expected, "{name}");
        }

        for (name, lhs, rhs, expected) in [
            ("Equal", 1.0, 2.0, 0.0),
            ("NotEqual", 1.0, 2.0, 1.0),
            ("Greater", 1.0, 2.0, 0.0),
            ("GreaterOr", 2.0, 2.0, 1.0),
            ("GreaterOr", 1.0, 2.0, 0.0),
            ("Less", 2.0, 1.0, 0.0),
            ("LessOr", 2.0, 2.0, 1.0),
            ("LessOr", 2.0, 1.0, 0.0),
        ] {
            assert_eq!(execute_comparison(name, lhs, rhs), expected, "{name}");
        }
    }

    #[test]
    fn comparisons_evaluate_each_argument_once_from_left_to_right() {
        for (name, _, _, expected) in [
            ("Equal", 0.0, 0.0, 1.0),
            ("NotEqual", 0.0, 0.0, 0.0),
            ("Greater", 0.0, 0.0, 0.0),
            ("GreaterOr", 0.0, 0.0, 1.0),
            ("Less", 0.0, 0.0, 0.0),
            ("LessOr", 0.0, 0.0, 1.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": -3.0},
                {"func": "DebugLog", "args": [0]},
                {"value": 4.0},
                {"func": "DebugLog", "args": [2]},
                {"func": name, "args": [1, 3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(4).unwrap(), expected, "{name}");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: lhs, .. },
                        DebugEvent::Log { value: rhs, .. }
                    ] if *lhs == -3.0 && *rhs == 4.0
                ),
                "{name} must evaluate lhs and rhs once in order"
            );
        }
    }

    #[test]
    fn comparisons_reject_too_few_operands_and_ignore_surplus_operands() {
        for name in [
            "Equal",
            "NotEqual",
            "Greater",
            "GreaterOr",
            "Less",
            "LessOr",
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0},
                {"value": 2.0},
                {"value": 3.0},
                {"func": name, "args": [0]}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(3).unwrap_err();
            assert!(
                format!("{error:#}").contains(&format!("{name} requires exactly two arguments")),
                "{name} must reject one operand"
            );

            // The surplus DebugLog (node 2) never runs, so the result and the log
            // match the exact two-operand call.
            let run = |args: &[usize]| {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0},
                    {"value": 2.0},
                    {"func": "DebugLog", "args": [0]},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(3).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(&[0, 1, 2]), run(&[0, 1]), "{name} surplus operand");
            assert_eq!(
                run(&[0, 1, 2]).1,
                0,
                "{name} must not run a surplus operand"
            );
        }
    }

    #[test]
    fn comparison_results_for_signed_zero_infinities_and_nan_are_current_observations() {
        fn execute_with_memory(name: &str, lhs: f64, rhs: f64) -> f64 {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
                {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
                {"func": name, "args": [2, 5]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.memory.set(10000, 0, lhs);
            vm.memory.set(10000, 1, rhs);
            vm.execute(6).unwrap()
        }

        for (name, expected) in [
            ("Equal", 1.0),
            ("NotEqual", 0.0),
            ("Greater", 0.0),
            ("GreaterOr", 1.0),
            ("Less", 0.0),
            ("LessOr", 1.0),
        ] {
            assert_eq!(
                execute_with_memory(name, -0.0, 0.0),
                expected,
                "{name} zeros"
            );
        }

        assert_eq!(execute_with_memory("Greater", f64::INFINITY, 1.0), 1.0);
        assert_eq!(execute_with_memory("GreaterOr", f64::INFINITY, 1.0), 1.0);
        assert_eq!(execute_with_memory("Less", f64::NEG_INFINITY, 1.0), 1.0);
        assert_eq!(execute_with_memory("LessOr", f64::NEG_INFINITY, 1.0), 1.0);
        assert_eq!(execute_with_memory("Equal", f64::NAN, f64::NAN), 0.0);
        assert_eq!(execute_with_memory("NotEqual", f64::NAN, f64::NAN), 1.0);
        for name in ["Greater", "GreaterOr", "Less", "LessOr"] {
            assert_eq!(execute_with_memory(name, f64::NAN, 1.0), 0.0, "{name} NaN");
        }
    }
}

#[cfg(test)]
mod watch_min_max_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(name: &str, lhs: f64, rhs: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
            {"func": name, "args": [2, 5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, lhs);
        vm.memory.set(10000, 1, rhs);
        vm.execute(6).unwrap()
    }

    #[test]
    fn min_and_max_return_the_binary_extrema_for_finite_inputs() {
        assert_eq!(execute("Min", 3.0, -2.0), -2.0);
        assert_eq!(execute("Min", -2.0, 3.0), -2.0);
        assert_eq!(execute("Max", 3.0, -2.0), 3.0);
        assert_eq!(execute("Max", -2.0, 3.0), 3.0);
        assert_eq!(execute("Min", 2.0, 2.0), 2.0);
        assert_eq!(execute("Max", 2.0, 2.0), 2.0);
    }

    #[test]
    fn min_and_max_evaluate_both_operands_once_from_left_to_right() {
        for name in ["Min", "Max"] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": -3.0}, {"func": "DebugLog", "args": [0]},
                {"value": 4.0}, {"func": "DebugLog", "args": [2]},
                {"func": name, "args": [1, 3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(4).unwrap(), 0.0, "{name}");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: lhs, .. },
                        DebugEvent::Log { value: rhs, .. }
                    ] if *lhs == -3.0 && *rhs == 4.0
                ),
                "{name} must evaluate x and y once in order"
            );
        }
    }

    #[test]
    fn min_and_max_reject_too_few_operands_and_ignore_surplus_operands() {
        for name in ["Min", "Max"] {
            for args in [&[][..], &[0][..]] {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let error = WatchVm::new(&nodes).execute(3).unwrap_err();
                assert!(
                    format!("{error:#}")
                        .contains(&format!("{name} requires exactly two arguments")),
                    "{name} must reject {} operands",
                    args.len()
                );
            }

            // The surplus DebugLog (node 2) never runs, so the result and the log
            // match the exact two-operand call.
            let run = |args: &[usize]| {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0}, {"value": 2.0},
                    {"func": "DebugLog", "args": [0]},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(3).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(&[0, 1, 2]), run(&[0, 1]), "{name} surplus operand");
            assert_eq!(
                run(&[0, 1, 2]).1,
                0,
                "{name} must not run a surplus operand"
            );
        }
    }

    #[test]
    fn min_and_max_record_current_zero_infinity_and_nan_behavior() {
        // IEEE minNum and maxNum: -0.0 orders below +0.0, in either position.
        for (x, y) in [(-0.0, 0.0), (0.0, -0.0)] {
            assert_eq!(execute("Min", x, y).to_bits(), (-0.0_f64).to_bits());
            assert_eq!(execute("Max", x, y).to_bits(), 0.0_f64.to_bits());
        }
        assert_eq!(execute("Min", f64::INFINITY, 1.0), 1.0);
        assert_eq!(execute("Max", f64::NEG_INFINITY, -1.0), -1.0);
        assert_eq!(execute("Min", f64::NAN, 3.0), 3.0);
        assert_eq!(execute("Max", f64::NAN, 3.0), 3.0);
        assert!(execute("Min", f64::NAN, f64::NAN).is_nan());
        assert!(execute("Max", f64::NAN, f64::NAN).is_nan());
    }
}

#[cfg(test)]
mod watch_angle_conversion_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    fn execute(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": input}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        WatchVm::new(&nodes).execute(1).unwrap()
    }

    #[test]
    fn degree_and_radian_convert_finite_values_in_both_directions() {
        for (name, input, _expected) in [
            ("Radian", 0.0, 0.0),
            ("Radian", 90.0, std::f64::consts::FRAC_PI_2),
            ("Radian", -180.0, -std::f64::consts::PI),
            ("Degree", 0.0, 0.0),
            ("Degree", std::f64::consts::FRAC_PI_2, 90.0),
            ("Degree", -std::f64::consts::PI, -180.0),
        ] {
            let single_input = f64::from(input as f32);
            let expected = if name == "Radian" {
                single_input.to_radians()
            } else {
                single_input.to_degrees()
            };
            assert_close(execute(name, input), expected, &format!("{name}({input})"));
        }
    }

    #[test]
    fn degree_and_radian_evaluate_their_operand_once() {
        for (name, input, _expected) in [
            ("Radian", 90.0, std::f64::consts::FRAC_PI_2),
            ("Degree", std::f64::consts::PI, 180.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": input}, {"func": "DebugLog", "args": [0]},
                {"value": input}, {"func": "Execute", "args": [1, 2]},
                {"func": name, "args": [3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            let single_input = f64::from(input as f32);
            let expected = if name == "Radian" {
                single_input.to_radians()
            } else {
                single_input.to_degrees()
            };
            assert_close(vm.execute(4).unwrap(), expected, name);
            assert!(matches!(
                vm.debug_events.as_slice(),
                [DebugEvent::Log { value, .. }] if *value == f64::from(input as f32)
            ));
        }
    }

    #[test]
    fn degree_and_radian_record_current_zero_and_non_finite_observations() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Degree", "args": [2]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [4, 5]},
            {"func": "Radian", "args": [6]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [8, 9]},
            {"func": "Degree", "args": [10]},
            {"value": 10000.0}, {"value": 3.0}, {"func": "Get", "args": [12, 13]},
            {"func": "Radian", "args": [14]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, -0.0);
        vm.memory.set(10000, 1, f64::INFINITY);
        vm.memory.set(10000, 2, f64::NAN);
        vm.memory.set(10000, 3, f64::NEG_INFINITY);

        // Exceptional-value behavior is observed here, not stated by the
        // official function pages.
        assert_eq!(vm.execute(3).unwrap().to_bits(), (-0.0_f64).to_bits());
        assert_eq!(vm.execute(7).unwrap(), f64::INFINITY);
        assert!(vm.execute(11).unwrap().is_nan());
        assert_eq!(vm.execute(15).unwrap(), f64::NEG_INFINITY);
    }
}

#[cfg(test)]
mod watch_frac_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn frac_returns_fractional_parts_for_positive_and_negative_finite_values() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 3.75}, {"func": "Frac", "args": [0]},
            {"value": 4.0}, {"func": "Frac", "args": [2]},
            {"value": -3.75}, {"func": "Frac", "args": [4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(1).unwrap(), 0.75);
        assert_eq!(vm.execute(3).unwrap(), 0.0);
        // Sonolus 1.1.5 Frac is x - floor(x), so negative inputs keep a non-negative fractional part.
        assert_eq!(vm.execute(5).unwrap(), 0.25);
    }

    #[test]
    fn frac_evaluates_its_operand_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -3.75}, {"func": "DebugLog", "args": [0]},
            {"value": -3.75}, {"func": "Execute", "args": [1, 2]},
            {"func": "Frac", "args": [3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(4).unwrap(), 0.25);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -3.75
        ));
    }

    #[test]
    fn frac_records_current_zero_and_non_finite_observations() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Frac", "args": [2]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [4, 5]},
            {"func": "Frac", "args": [6]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [8, 9]},
            {"func": "Frac", "args": [10]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, -0.0);
        vm.memory.set(10000, 1, f64::INFINITY);
        vm.memory.set(10000, 2, f64::NAN);

        // -0 - floor(-0) = +0; infinities and NaN propagate as inf - inf = NaN.
        assert_eq!(vm.execute(3).unwrap().to_bits(), 0.0_f64.to_bits());
        assert!(vm.execute(7).unwrap().is_nan());
        assert!(vm.execute(11).unwrap().is_nan());
    }
}

#[cfg(test)]
mod watch_trigonometric_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    fn execute(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": input}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        WatchVm::new(&nodes).execute(1).unwrap()
    }

    fn execute_memory(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": name, "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, input);
        vm.execute(3).unwrap()
    }

    #[test]
    fn trigonometric_functions_match_current_radian_reference_vectors() {
        for (name, input, expected) in [
            ("Sin", 0.0, 0.0),
            ("Sin", std::f64::consts::FRAC_PI_6, 0.5),
            ("Sin", -std::f64::consts::FRAC_PI_2, -1.0),
            ("Cos", 0.0, 1.0),
            ("Cos", std::f64::consts::FRAC_PI_3, 0.49999997),
            ("Cos", std::f64::consts::PI, -1.0),
            ("Tan", 0.0, 0.0),
            ("Tan", std::f64::consts::FRAC_PI_4, 1.0000001),
            ("Tan", -std::f64::consts::FRAC_PI_4, -1.0000001),
            ("Arctan", -3.0_f64.sqrt(), -1.0471976),
            ("Arctan", -1.0, -0.7853981),
            ("Arctan", 1.0, 0.7853981),
            ("Arctan", 3.0_f64.sqrt(), 1.0471976),
        ] {
            assert_close(
                execute(name, input),
                expected,
                &format!("{name}({input}; mathematical={expected})"),
            );
        }
    }

    #[test]
    fn trigonometric_functions_evaluate_their_operand_once() {
        for (name, input, expected) in [
            ("Sin", std::f64::consts::FRAC_PI_6, 0.5),
            ("Cos", std::f64::consts::FRAC_PI_3, 0.49999997),
            ("Tan", std::f64::consts::FRAC_PI_4, 1.0000001),
            ("Arctan", 1.0, 0.7853981),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": input}, {"func": "DebugLog", "args": [0]},
                {"value": input}, {"func": "Execute", "args": [1, 2]},
                {"func": name, "args": [3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_close(vm.execute(4).unwrap(), expected, name);
            assert!(matches!(
                vm.debug_events.as_slice(),
                [DebugEvent::Log { value, .. }] if *value == f64::from(input as f32)
            ));
        }
    }

    #[test]
    fn trigonometric_functions_record_current_zero_and_non_finite_observations() {
        assert_eq!(execute_memory("Sin", -0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute("Cos", -0.0), 1.0);
        assert_eq!(execute_memory("Tan", -0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(
            execute_memory("Arctan", -0.0).to_bits(),
            (-0.0_f64).to_bits()
        );

        for name in ["Sin", "Cos", "Tan"] {
            assert!(
                execute_memory(name, f64::INFINITY).is_nan(),
                "{name}(infinity)"
            );
            assert!(execute_memory(name, f64::NAN).is_nan(), "{name}(NaN)");
        }
        assert_close(
            execute_memory("Arctan", f64::INFINITY),
            std::f64::consts::FRAC_PI_2,
            "atan(infinity)",
        );
        assert_close(
            execute_memory("Arctan", f64::NEG_INFINITY),
            -std::f64::consts::FRAC_PI_2,
            "atan(-infinity)",
        );
        assert!(execute_memory("Arctan", f64::NAN).is_nan());
    }
}

#[cfg(test)]
mod watch_arctan2_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(y: f64, x: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
            {"func": "Arctan2", "args": [2, 5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, y);
        vm.memory.set(10000, 1, x);
        vm.execute(6).unwrap()
    }

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn arctan2_uses_y_then_x_and_covers_quadrants_axes_and_zero_signs() {
        for (y, x, expected) in [
            (1.0, 1.0, 0.7853981),
            (1.0, -1.0, 2.3561945),
            (-1.0, -1.0, -2.3561945),
            (-1.0, 1.0, -0.7853981),
            (1.0, 0.0, std::f64::consts::FRAC_PI_2),
            (-1.0, 0.0, -std::f64::consts::FRAC_PI_2),
            (0.0, 1.0, 0.0),
            (0.0, -1.0, std::f64::consts::PI),
            (0.0, 0.0, 0.0),
        ] {
            assert_close(execute(y, x), expected, &format!("atan2({y}, {x})"));
        }

        assert_eq!(execute(-0.0, 1.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute(-0.0, 0.0).to_bits(), (-0.0_f64).to_bits());
        assert_close(execute(0.0, -0.0), std::f64::consts::PI, "atan2(+0, -0)");
        assert_close(execute(-0.0, -0.0), -std::f64::consts::PI, "atan2(-0, -0)");
    }

    #[test]
    fn arctan2_matches_infinity_and_nan_reference_cases() {
        for (y, x, expected) in [
            (f64::INFINITY, f64::INFINITY, std::f64::consts::FRAC_PI_4),
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                3.0 * std::f64::consts::FRAC_PI_4,
            ),
            (
                f64::NEG_INFINITY,
                f64::INFINITY,
                -std::f64::consts::FRAC_PI_4,
            ),
            (
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
                -3.0 * std::f64::consts::FRAC_PI_4,
            ),
            (f64::INFINITY, 1.0, std::f64::consts::FRAC_PI_2),
            (f64::NEG_INFINITY, 1.0, -std::f64::consts::FRAC_PI_2),
            (1.0, f64::INFINITY, 0.0),
            (-1.0, f64::INFINITY, -0.0),
            (1.0, f64::NEG_INFINITY, std::f64::consts::PI),
            (-1.0, f64::NEG_INFINITY, -std::f64::consts::PI),
        ] {
            let actual = execute(y, x);
            if expected == 0.0 {
                assert_eq!(actual.to_bits(), expected.to_bits(), "atan2({y}, {x})");
            } else {
                assert_close(actual, expected, &format!("atan2({y}, {x})"));
            }
        }
        assert!(execute(f64::NAN, 1.0).is_nan());
        assert!(execute(1.0, f64::NAN).is_nan());
    }

    #[test]
    fn arctan2_evaluates_each_operand_once_from_y_to_x() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"func": "DebugLog", "args": [0]},
            {"value": -1.0}, {"func": "DebugLog", "args": [2]},
            {"func": "Arctan2", "args": [1, 3]},
            {"func": "DebugLog", "args": [4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(5).unwrap(), 0.0);
        let logged: Vec<f64> = vm
            .debug_events
            .iter()
            .filter_map(|event| match event {
                DebugEvent::Log { value, .. } => Some(*value),
                DebugEvent::Pause { .. } => None,
            })
            .collect();
        assert_eq!(logged, [1.0, -1.0, 0.0]);
    }

    #[test]
    fn arctan2_rejects_too_few_arguments_and_ignores_surplus_arguments() {
        for args in [&[][..], &[0][..]] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                {"func": "Arctan2", "args": args}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(3).unwrap_err();
            assert!(
                format!("{error:#}").contains("Arctan2 requires exactly two arguments"),
                "Arctan2 must reject {} arguments",
                args.len()
            );
        }

        // The surplus DebugLog (node 3) never runs, so the result and the log
        // match the exact two-argument call.
        let run = |args: &[usize]| {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                {"func": "DebugLog", "args": [2]},
                {"func": "Arctan2", "args": args}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            let result = vm.execute(4).unwrap();
            (result, vm.debug_events.len())
        };
        assert_eq!(run(&[0, 1, 3]), run(&[0, 1]));
        assert_eq!(run(&[0, 1, 3]).1, 0);
    }
}

#[cfg(test)]
mod watch_beat_time_conversion_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    const BPM_MAP: [(f64, f64); 3] = [(0.0, 120.0), (4.0, 60.0), (8.0, 180.0)];

    fn execute(name: &str, beat: f64) -> anyhow::Result<f64> {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": beat}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.bpm_map = BPM_MAP.to_vec();
        vm.execute(1)
    }

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn beat_to_time_integrates_piecewise_constant_bpm_across_boundaries() {
        for (beat, expected) in [
            // Before the first change the BPM is 0.
            (-2.0, f64::NEG_INFINITY),
            (0.0, 0.0),
            (2.0, 1.0),
            (4.0, 2.0),
            (6.0, 4.0),
            (8.0, 6.0),
            (9.0, 6.0 + 1.0 / 3.0),
        ] {
            assert_close(
                execute("BeatToTime", beat).unwrap(),
                expected,
                &format!("BeatToTime({beat})"),
            );
        }
    }

    #[test]
    fn beat_queries_select_the_active_bpm_segment_and_its_anchor() {
        for (beat, expected) in [
            (-2.0, 0.0),
            (0.0, 120.0),
            (3.999, 120.0),
            (4.0, 60.0),
            (7.999, 60.0),
            (8.0, 180.0),
            (9.0, 180.0),
        ] {
            assert_eq!(
                execute("BeatToBPM", beat).unwrap(),
                expected,
                "BeatToBPM({beat})"
            );
        }

        for (beat, expected_beat, expected_time) in [
            (-2.0, 0.0, 0.0),
            (3.999, 0.0, 0.0),
            (4.0, 4.0, 2.0),
            (6.0, 4.0, 2.0),
            (8.0, 8.0, 6.0),
            (9.0, 8.0, 6.0),
        ] {
            assert_eq!(
                execute("BeatToStartingBeat", beat).unwrap(),
                expected_beat,
                "BeatToStartingBeat({beat})"
            );
            assert_eq!(
                execute("BeatToStartingTime", beat).unwrap(),
                expected_time,
                "BeatToStartingTime({beat})"
            );
        }
    }

    #[test]
    fn beat_conversion_functions_evaluate_their_argument_once() {
        for (name, expected) in [
            ("BeatToTime", 0.0),
            ("BeatToStartingTime", 0.0),
            ("BeatToStartingBeat", 0.0),
            ("BeatToBPM", 120.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 2.0}, {"func": "DebugLog", "args": [0]},
                {"func": name, "args": [1]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.context.bpm_map = BPM_MAP.to_vec();

            assert_eq!(vm.execute(2).unwrap(), expected, "{name}");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [DebugEvent::Log { value, .. }] if *value == 2.0
                ),
                "{name} must evaluate its beat argument once"
            );
        }
    }

    #[test]
    fn beat_conversion_functions_reject_missing_arguments_and_ignore_surplus_arguments() {
        for name in [
            "BeatToTime",
            "BeatToStartingTime",
            "BeatToStartingBeat",
            "BeatToBPM",
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"value": 2.0},
                {"func": name, "args": []}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(2).unwrap_err();
            assert!(
                format!("{error:#}").contains(&format!("{name} requires exactly one argument")),
                "{name} must reject missing arguments"
            );

            // The surplus DebugLog (node 2) never runs, so the result and the log
            // match the exact one-argument call.
            let run = |args: &[usize]| {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0}, {"value": 2.0},
                    {"func": "DebugLog", "args": [1]},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(3).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(&[0, 2]), run(&[0]), "{name} surplus operand");
            assert_eq!(run(&[0, 2]).1, 0, "{name} must not run a surplus operand");
        }
    }

    #[test]
    fn bpm_and_starting_beat_are_zero_before_the_first_change_or_without_one() {
        for map in [vec![], vec![(4.0, 90.0)]] {
            for name in ["BeatToBPM", "BeatToStartingBeat"] {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 2.0}, {"func": name, "args": [0]}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                vm.context.bpm_map = map.clone();
                assert_eq!(vm.execute(1).unwrap(), 0.0, "{name} with {map:?}");
            }
        }
    }

    #[test]
    fn beat_conversions_without_a_bpm_map_use_zero_bpm() {
        for (name, expected) in [("BeatToTime", f64::INFINITY), ("BeatToStartingTime", 0.0)] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"func": name, "args": [0]}
            ]))
            .unwrap();
            assert_eq!(WatchVm::new(&nodes).execute(1).unwrap(), expected, "{name}");
        }
    }
}

#[cfg(test)]
mod watch_time_scale_conversion_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    const TIMESCALE_MAP: [(f64, f64); 3] = [(-4.0, 2.0), (2.0, 0.5), (6.0, 3.0)];
    // Integral of TIMESCALE_MAP; the first change keeps its own time.
    const SCALED_TIME_MAP: [(f64, f64); 3] = [(-4.0, -4.0), (2.0, 8.0), (6.0, 10.0)];
    const FUNCTIONS: [&str; 4] = [
        "TimeToScaledTime",
        "TimeToStartingScaledTime",
        "TimeToStartingTime",
        "TimeToTimeScale",
    ];

    fn execute(name: &str, time: f64) -> anyhow::Result<f64> {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": time}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.timescale_map = TIMESCALE_MAP.to_vec();
        vm.context.time_map = SCALED_TIME_MAP.to_vec();
        vm.execute(1)
    }

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn time_scale_queries_select_active_changes_at_boundaries() {
        for (time, expected) in [
            (-5.0, 1.0),
            (-4.0, 2.0),
            (0.0, 2.0),
            (1.999, 2.0),
            (2.0, 0.5),
            (5.999, 0.5),
            (6.0, 3.0),
            (7.0, 3.0),
        ] {
            assert_eq!(
                execute("TimeToTimeScale", time).unwrap(),
                expected,
                "TimeToTimeScale({time})"
            );
        }

        for (time, expected) in [
            (-5.0, 0.0),
            (-4.0, -4.0),
            (0.0, -4.0),
            (1.999, -4.0),
            (2.0, 2.0),
            (5.999, 2.0),
            (6.0, 6.0),
            (7.0, 6.0),
        ] {
            assert_eq!(
                execute("TimeToStartingTime", time).unwrap(),
                expected,
                "TimeToStartingTime({time})"
            );
        }
    }

    #[test]
    fn scaled_time_integrates_each_active_timescale_across_positive_and_negative_ranges() {
        for (time, expected) in [
            (-5.0, -5.0),
            (-4.0, -4.0),
            (-1.0, 2.0),
            (0.0, 4.0),
            (1.0, 6.0),
            (2.0, 8.0),
            (4.0, 9.0),
            (6.0, 10.0),
            (7.0, 13.0),
        ] {
            assert_close(
                execute("TimeToScaledTime", time).unwrap(),
                expected,
                &format!("TimeToScaledTime({time})"),
            );
        }

        for (time, expected) in [
            (-5.0, 0.0),
            (-4.0, -4.0),
            (0.0, -4.0),
            (1.999, -4.0),
            (2.0, 8.0),
            (5.999, 8.0),
            (6.0, 10.0),
            (7.0, 10.0),
        ] {
            assert_close(
                execute("TimeToStartingScaledTime", time).unwrap(),
                expected,
                &format!("TimeToStartingScaledTime({time})"),
            );
        }
    }

    #[test]
    fn time_scale_conversion_functions_evaluate_their_argument_once() {
        for (name, expected) in [
            ("TimeToScaledTime", 4.0),
            ("TimeToStartingScaledTime", -4.0),
            ("TimeToStartingTime", -4.0),
            ("TimeToTimeScale", 2.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 2.0}, {"func": "DebugLog", "args": [0]},
                {"func": name, "args": [1]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.context.timescale_map = TIMESCALE_MAP.to_vec();
            vm.context.time_map = SCALED_TIME_MAP.to_vec();

            assert_eq!(vm.execute(2).unwrap(), expected, "{name}");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [DebugEvent::Log { value, .. }] if *value == 2.0
                ),
                "{name} must evaluate its time argument once"
            );
        }
    }

    #[test]
    fn time_scale_conversion_functions_reject_missing_arguments_and_ignore_surplus_arguments() {
        for name in FUNCTIONS {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 2.0}, {"func": "DebugLog", "args": [0]},
                {"func": name, "args": []}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.context.timescale_map = TIMESCALE_MAP.to_vec();
            vm.context.time_map = SCALED_TIME_MAP.to_vec();

            let error = vm.execute(2).unwrap_err();
            assert!(
                format!("{error:#}").contains(&format!("{name} requires exactly one argument")),
                "{name} must reject missing arguments"
            );
            assert!(
                vm.debug_events.is_empty(),
                "{name} must reject missing arguments before evaluating argument nodes"
            );

            // The surplus operand is the same DebugLog node: it must not run, so the
            // log holds one entry, as for the exact one-argument call.
            let run = |args: &[usize]| {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 2.0}, {"func": "DebugLog", "args": [0]},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                vm.context.timescale_map = TIMESCALE_MAP.to_vec();
                vm.context.time_map = SCALED_TIME_MAP.to_vec();
                let result = vm.execute(2).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(&[1, 1]), run(&[1]), "{name} surplus operand");
            assert_eq!(run(&[1, 1]).1, 1, "{name} must not run a surplus operand");
        }
    }
}

#[cfg(test)]
mod watch_arccos_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn arccos_matches_principal_value_reference_vectors() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -1.0}, {"func": "Arccos", "args": [0]},
            {"value": 0.0}, {"func": "Arccos", "args": [2]},
            {"value": 1.0}, {"func": "Arccos", "args": [4]},
            {"value": std::f64::consts::FRAC_1_SQRT_2}, {"func": "Arccos", "args": [6]},
            {"value": -0.0}, {"func": "Arccos", "args": [8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        for (node, expected, context) in [
            (1, std::f64::consts::PI, "acos(-1)"),
            (3, std::f64::consts::FRAC_PI_2, "acos(0)"),
            (5, 0.0, "acos(1)"),
            (7, 0.7853981, "acos(sqrt(1/2))"),
            (9, std::f64::consts::FRAC_PI_2, "acos(-0)"),
        ] {
            assert_close(vm.execute(node).unwrap(), expected, context);
        }
    }

    #[test]
    fn arccos_evaluates_its_operand_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 0.5}, {"func": "DebugLog", "args": [0]},
            {"value": 0.5}, {"func": "Execute", "args": [1, 2]},
            {"func": "Arccos", "args": [3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_close(
            vm.execute(4).unwrap(),
            std::f64::consts::FRAC_PI_3,
            "acos(0.5)",
        );
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 0.5
        ));
    }

    #[test]
    fn arccos_records_current_out_of_domain_and_non_finite_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Arccos", "args": [2]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [4, 5]},
            {"func": "Arccos", "args": [6]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [8, 9]},
            {"func": "Arccos", "args": [10]},
            {"value": 10000.0}, {"value": 3.0}, {"func": "Get", "args": [12, 13]},
            {"func": "Arccos", "args": [14]},
            {"value": 10000.0}, {"value": 4.0}, {"func": "Get", "args": [16, 17]},
            {"func": "Arccos", "args": [18]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 1.000_001);
        vm.memory.set(10000, 1, -1.000_001);
        vm.memory.set(10000, 2, f64::INFINITY);
        vm.memory.set(10000, 3, f64::NEG_INFINITY);
        vm.memory.set(10000, 4, f64::NAN);

        for node in [3, 7, 11, 15, 19] {
            assert!(vm.execute(node).unwrap().is_nan(), "Arccos node {node}");
        }
    }
}

#[cfg(test)]
mod watch_arcsin_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn arcsin_matches_principal_value_reference_vectors() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -1.0}, {"func": "Arcsin", "args": [0]},
            {"value": -std::f64::consts::FRAC_1_SQRT_2}, {"func": "Arcsin", "args": [2]},
            {"value": -0.0}, {"func": "Arcsin", "args": [4]},
            {"value": 0.0}, {"func": "Arcsin", "args": [6]},
            {"value": 0.5}, {"func": "Arcsin", "args": [8]},
            {"value": 1.0}, {"func": "Arcsin", "args": [10]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        for (node, expected, context) in [
            (1, -std::f64::consts::FRAC_PI_2, "asin(-1)"),
            (3, -0.78539824, "asin(-sqrt(1/2))"),
            (7, 0.0, "asin(0)"),
            (9, std::f64::consts::FRAC_PI_6, "asin(0.5)"),
            (11, std::f64::consts::FRAC_PI_2, "asin(1)"),
        ] {
            assert_close(vm.execute(node).unwrap(), expected, context);
        }
        assert_eq!(
            vm.execute(5).unwrap().to_bits(),
            0.0_f64.to_bits(),
            "asin of a constant -0 is +0: constant zeros are positive"
        );
    }

    #[test]
    fn arcsin_evaluates_its_operand_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 0.5}, {"func": "DebugLog", "args": [0]},
            {"value": 0.5}, {"func": "Execute", "args": [1, 2]},
            {"func": "Arcsin", "args": [3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_close(
            vm.execute(4).unwrap(),
            std::f64::consts::FRAC_PI_6,
            "asin(0.5)",
        );
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 0.5
        ));
    }

    #[test]
    fn arcsin_records_current_out_of_domain_and_non_finite_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Arcsin", "args": [2]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [4, 5]},
            {"func": "Arcsin", "args": [6]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [8, 9]},
            {"func": "Arcsin", "args": [10]},
            {"value": 10000.0}, {"value": 3.0}, {"func": "Get", "args": [12, 13]},
            {"func": "Arcsin", "args": [14]},
            {"value": 10000.0}, {"value": 4.0}, {"func": "Get", "args": [16, 17]},
            {"func": "Arcsin", "args": [18]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 1.000_001);
        vm.memory.set(10000, 1, -1.000_001);
        vm.memory.set(10000, 2, f64::INFINITY);
        vm.memory.set(10000, 3, f64::NEG_INFINITY);
        vm.memory.set(10000, 4, f64::NAN);

        for node in [3, 7, 11, 15, 19] {
            assert!(vm.execute(node).unwrap().is_nan(), "Arcsin node {node}");
        }
    }
}

#[cfg(test)]
mod watch_hyperbolic_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    fn execute(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": input}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        WatchVm::new(&nodes).execute(1).unwrap()
    }

    fn execute_memory(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": name, "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, input);
        vm.execute(3).unwrap()
    }

    #[test]
    fn hyperbolic_functions_match_current_finite_reference_vectors() {
        for (name, input, expected) in [
            ("Cosh", 0.0, 1.0),
            ("Cosh", 1.0, 1.5430806),
            ("Cosh", -1.0, 1.5430806),
            ("Sinh", 0.0, 0.0),
            ("Sinh", 1.0, 1.1752012),
            ("Sinh", -1.0, -1.1752012),
            ("Tanh", 0.0, 0.0),
            ("Tanh", 1.0, 0.7615942),
            ("Tanh", -1.0, -0.7615942),
        ] {
            assert_close(execute(name, input), expected, &format!("{name}({input})"));
        }
    }

    #[test]
    fn hyperbolic_functions_evaluate_their_operand_once() {
        for (name, input, expected) in [
            ("Cosh", 1.0, 1.5430806),
            ("Sinh", 1.0, 1.1752012),
            ("Tanh", 1.0, 0.7615942),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": input}, {"func": "DebugLog", "args": [0]},
                {"value": input}, {"func": "Execute", "args": [1, 2]},
                {"func": name, "args": [3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_close(vm.execute(4).unwrap(), expected, name);
            assert!(matches!(
                vm.debug_events.as_slice(),
                [DebugEvent::Log { value, .. }] if *value == input
            ));
        }
    }

    #[test]
    fn hyperbolic_functions_record_current_zero_and_non_finite_observations() {
        assert_eq!(execute("Cosh", -0.0), 1.0);
        assert_eq!(execute_memory("Sinh", -0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute_memory("Tanh", -0.0).to_bits(), (-0.0_f64).to_bits());

        assert_eq!(execute_memory("Cosh", f64::INFINITY), f64::INFINITY);
        assert_eq!(execute_memory("Cosh", f64::NEG_INFINITY), f64::INFINITY);
        assert_eq!(execute_memory("Sinh", f64::INFINITY), f64::INFINITY);
        assert_eq!(execute_memory("Sinh", f64::NEG_INFINITY), f64::NEG_INFINITY);
        assert_eq!(execute_memory("Tanh", f64::INFINITY), 1.0);
        assert_eq!(execute_memory("Tanh", f64::NEG_INFINITY), -1.0);

        for name in ["Cosh", "Sinh", "Tanh"] {
            assert!(execute_memory(name, f64::NAN).is_nan(), "{name}(NaN)");
        }
    }
}

#[cfg(test)]
mod watch_abs_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn abs_returns_the_absolute_value_for_finite_inputs() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -3.5},
            {"func": "Abs", "args": [0]},
            {"value": 4.25},
            {"func": "Abs", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(1).unwrap(), 3.5);
        assert_eq!(vm.execute(3).unwrap(), 4.25);
    }

    #[test]
    fn abs_preserves_observed_ieee_classes_for_edge_inputs() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000}, {"value": 0}, {"func": "Get", "args": [0, 1]},
            {"func": "Abs", "args": [2]},
            {"value": 1}, {"func": "Get", "args": [0, 4]},
            {"func": "Abs", "args": [5]},
            {"value": 2}, {"func": "Get", "args": [0, 7]},
            {"func": "Abs", "args": [8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, -0.0);
        vm.memory.set(10000, 1, f64::NEG_INFINITY);
        vm.memory.set(10000, 2, f64::NAN);

        assert_eq!(vm.execute(3).unwrap().to_bits(), 0.0_f64.to_bits());
        assert_eq!(vm.execute(6).unwrap(), f64::INFINITY);
        assert!(vm.execute(9).unwrap().is_nan());
    }

    #[test]
    fn abs_evaluates_its_argument_side_effect_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Abs", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), 0.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_sign_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn sign_returns_expected_sign_for_finite_nonzero_values() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -3.5}, {"func": "Sign", "args": [0]},
            {"value": 4.25}, {"func": "Sign", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(1).unwrap(), -1.0);
        assert_eq!(vm.execute(3).unwrap(), 1.0);
    }

    #[test]
    fn sign_zero_and_nan_yield_zero_per_sonolus_1_1_5() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000}, {"value": 0}, {"func": "Get", "args": [0, 1]},
            {"func": "Sign", "args": [2]},
            {"value": 1}, {"func": "Get", "args": [0, 4]},
            {"func": "Sign", "args": [5]},
            {"value": 2}, {"func": "Get", "args": [0, 7]},
            {"func": "Sign", "args": [8]},
            {"value": 3}, {"func": "Get", "args": [0, 10]},
            {"func": "Sign", "args": [11]},
            {"value": 4}, {"func": "Get", "args": [0, 13]},
            {"func": "Sign", "args": [14]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, -0.0);
        vm.memory.set(10000, 1, f64::INFINITY);
        vm.memory.set(10000, 2, f64::NEG_INFINITY);
        vm.memory.set(10000, 3, f64::NAN);
        vm.memory.set(10000, 4, 0.0);

        // Sonolus 1.1.5 Sign is (x > 0) - (x < 0):
        // -0, +0 and NaN all compare false against zero and yield 0.
        assert_eq!(vm.execute(3).unwrap(), 0.0);
        assert_eq!(vm.execute(6).unwrap(), 1.0);
        assert_eq!(vm.execute(9).unwrap(), -1.0);
        assert_eq!(vm.execute(12).unwrap(), 0.0);
        assert_eq!(vm.execute(15).unwrap(), 0.0);
    }

    #[test]
    fn sign_evaluates_its_argument_side_effect_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Sign", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        // DebugLog yields 0.0 after recording -7, and Sign(0) = 0 per Sonolus 1.1.5.
        assert_eq!(vm.execute(2).unwrap(), 0.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_negate_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute_with_memory(value: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"func": "Get", "args": [0, 1]},
            {"func": "Negate", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, value);
        vm.execute(3).unwrap()
    }

    #[test]
    fn negate_returns_the_negated_value_for_finite_inputs() {
        assert_eq!(execute_with_memory(-3.5), 3.5);
        assert_eq!(execute_with_memory(4.25), -4.25);
        let smallest_single = f64::from(f32::from_bits(1));
        assert_eq!(execute_with_memory(smallest_single), -smallest_single);
    }

    #[test]
    fn negate_flips_zero_and_infinity_signs() {
        assert_eq!(execute_with_memory(0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(execute_with_memory(-0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(execute_with_memory(f64::INFINITY), f64::NEG_INFINITY);
        assert_eq!(execute_with_memory(f64::NEG_INFINITY), f64::INFINITY);
        assert!(execute_with_memory(f64::NAN).is_nan());
    }

    #[test]
    fn negate_evaluates_its_operand_side_effect_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Negate", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap().to_bits(), (-0.0f64).to_bits());
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_log_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(value: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"func": "Get", "args": [0, 1]},
            {"func": "Log", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, value);
        vm.execute(3).unwrap()
    }

    fn assert_close(actual: f64, expected: f64) {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "expected {expected:?}"
        );
    }

    #[test]
    fn log_returns_the_natural_log_for_positive_finite_inputs() {
        assert_eq!(execute(1.0), 0.0);
        for (input, expected) in [
            (std::f64::consts::E, 1.0),
            (0.5, -0.6931472_f32),
            (f64::from(f32::from_bits(1)), -103.27893),
        ] {
            assert_close(execute(input), f64::from(expected));
        }
    }

    #[test]
    fn log_records_current_zero_negative_and_non_finite_behavior() {
        assert_eq!(execute(0.0), f64::NEG_INFINITY);
        assert_eq!(execute(-0.0), f64::NEG_INFINITY);
        assert!(execute(-1.0).is_nan());
        assert_eq!(execute(f64::INFINITY), f64::INFINITY);
        assert!(execute(f64::NAN).is_nan());
    }

    #[test]
    fn log_evaluates_its_operand_side_effect_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Log", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), f64::NEG_INFINITY);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_not_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute_with_memory(value: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Not", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, value);
        vm.execute(3).unwrap()
    }

    #[test]
    fn not_returns_one_only_for_positive_or_negative_zero() {
        assert_eq!(execute_with_memory(0.0), 1.0);
        assert_eq!(execute_with_memory(-0.0), 1.0);
        assert_eq!(execute_with_memory(1.0), 0.0);
        assert_eq!(execute_with_memory(-1.0), 0.0);

        // The official rule says only that zero returns 1 and all other values
        // return 0; these exceptional inputs confirm that implementation path.
        assert_eq!(execute_with_memory(f64::INFINITY), 0.0);
        assert_eq!(execute_with_memory(f64::NEG_INFINITY), 0.0);
        assert_eq!(execute_with_memory(f64::NAN), 0.0);
    }

    #[test]
    fn not_evaluates_its_operand_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Not", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), 1.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_unary_arity_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    const FIXED_UNARY_FUNCTIONS: [&str; 28] = [
        "Abs",
        "Arctan",
        "Ceil",
        "Cos",
        "Floor",
        "Log",
        "Negate",
        "Not",
        "Round",
        "Sin",
        "Trunc",
        "Frac",
        "Sign",
        "Radian",
        "Degree",
        "Arcsin",
        "Arccos",
        "Tan",
        "Cosh",
        "Sinh",
        "Tanh",
        "BeatToBPM",
        "BeatToStartingBeat",
        "BeatToStartingTime",
        "BeatToTime",
        "HasEffectClip",
        "HasParticleEffect",
        "HasSkinSprite",
    ];

    #[test]
    fn fixed_unary_functions_reject_missing_and_ignore_surplus_arguments() {
        for name in FIXED_UNARY_FUNCTIONS {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0},
                {"value": 2.0},
                {"func": name, "args": []}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(2).unwrap_err();
            assert!(
                format!("{error:#}").contains(&format!("{name} requires exactly one argument")),
                "{name} must reject missing arguments"
            );

            // The surplus DebugLog (node 1) never runs, so the result and the log
            // match the exact one-argument call.
            let run = |args: &[usize]| {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0},
                    {"func": "DebugLog", "args": [0]},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(2).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(&[0, 1]), run(&[0]), "{name} surplus operand");
            assert_eq!(run(&[0, 1]).1, 0, "{name} must not run a surplus operand");
        }
    }

    #[test]
    fn other_unary_dispatches_reject_too_few_arguments() {
        for (name, args, expected_error) in [
            ("If", &[][..], "If requires exactly three arguments"),
            ("If", &[0, 1][..], "If requires exactly three arguments"),
            ("Block", &[][..], "Block requires exactly one argument"),
            (
                "EaseInSine",
                &[][..],
                "EaseInSine requires exactly one argument",
            ),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0},
                {"value": 2.0},
                {"value": 3.0},
                {"value": 4.0},
                {"func": name, "args": args}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(4).unwrap_err();
            assert!(
                format!("{error:#}").contains(expected_error),
                "{name} with {} arguments should fail with `{expected_error}`",
                args.len()
            );
        }
    }

    #[test]
    fn other_unary_dispatches_ignore_surplus_arguments() {
        // Each surplus operand is the DebugLog at node 4, which must never run.
        // The result and the log match the exact-count call.
        for (name, exact, surplus) in [
            ("If", &[0, 1, 2][..], &[0, 1, 2, 4][..]),
            ("Block", &[0][..], &[0, 4][..]),
            ("EaseInSine", &[0][..], &[0, 4][..]),
        ] {
            let run = |args: &[usize]| {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0},
                    {"value": 2.0},
                    {"value": 3.0},
                    {"value": 4.0},
                    {"func": "DebugLog", "args": [3]},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(5).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(surplus), run(exact), "{name} surplus operand");
            assert_eq!(run(surplus).1, 0, "{name} must not run a surplus operand");
        }
    }

    #[test]
    fn if_preserves_three_argument_short_circuit_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"value": 17.0},
            {"value": -7.0},
            {"func": "DebugLog", "args": [2]},
            {"func": "If", "args": [0, 1, 3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(4).unwrap(), 17.0);
        assert!(
            vm.debug_events.is_empty(),
            "If must not evaluate the unselected branch"
        );
    }

    #[test]
    fn block_preserves_its_single_argument_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 9.0},
            {"func": "Block", "args": [0]}
        ]))
        .unwrap();

        assert_eq!(WatchVm::new(&nodes).execute(1).unwrap(), 9.0);
    }
}

#[cfg(test)]
mod watch_single_precision_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn numeric_watch_constants_are_represented_as_binary32_values() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 16_777_217.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Execute", "args": [1, 0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), 16_777_216.0);
        assert!(matches!(
            &vm.debug_events[..],
            [DebugEvent::Log { value, .. }] if *value == 16_777_216.0
        ));
    }

    #[test]
    fn each_watch_addition_rounds_its_result_to_binary32() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 16_777_216.0},
            {"value": 1.0},
            {"value": -16_777_216.0},
            {"func": "Add", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(3).unwrap(), 0.0);
    }

    #[test]
    fn watch_memory_stores_binary32_values() {
        let mut memory = super::Memory::new();
        memory.set(10000, 0, 1.000_000_059_604_644_8);

        assert_eq!(memory.get(10000, 0), f64::from(1.0f32));
    }
}

#[cfg(test)]
mod watch_rounding_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn floor_ceil_round_and_trunc_follow_documented_cases() {
        for (name, input, expected) in [
            ("Floor", -1.25, -2.0),
            ("Floor", 1.25, 1.0),
            ("Ceil", -1.25, -1.0),
            ("Ceil", 1.25, 2.0),
            ("Round", -2.6, -3.0),
            ("Round", -2.4, -2.0),
            ("Round", 2.4, 2.0),
            ("Round", 2.6, 3.0),
            ("Trunc", -1.75, -1.0),
            ("Trunc", 1.75, 1.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": input},
                {"func": name, "args": [0]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            assert_eq!(vm.execute(1).unwrap(), expected, "{name}({input})");
        }
    }

    #[test]
    fn round_evaluates_its_single_argument_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.4}, {"func": "DebugLog", "args": [0]},
            {"func": "Execute", "args": [1, 0]}, {"func": "Round", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(3).unwrap(), 2.0);
        let logged_values = vm
            .debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                other => panic!("unexpected debug event: {other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(logged_values, [f64::from(2.4f32)]);
    }
}

#[cfg(test)]
mod watch_clamp_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(x: f64, minimum: f64, maximum: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [6, 7]},
            {"func": "Clamp", "args": [2, 5, 8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, x);
        vm.memory.set(10000, 1, minimum);
        vm.memory.set(10000, 2, maximum);
        vm.execute(9).unwrap()
    }

    #[test]
    fn clamp_matches_documented_value_minimum_maximum_order() {
        for (x, expected) in [
            (-1.0, 0.0),
            (0.0, 0.0),
            (5.0, 5.0),
            (10.0, 10.0),
            (11.0, 10.0),
        ] {
            assert_eq!(execute(x, 0.0, 10.0), expected, "Clamp({x}, 0, 10)");
        }
    }

    #[test]
    fn clamp_evaluates_each_argument_once_in_order() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.5}, {"func": "DebugLog", "args": [0]},
            {"value": 2.5}, {"func": "Execute", "args": [1, 2]},
            {"value": -1.0}, {"func": "DebugLog", "args": [4]},
            {"value": -1.0}, {"func": "Execute", "args": [5, 6]},
            {"value": 4.0}, {"func": "DebugLog", "args": [8]},
            {"value": 4.0}, {"func": "Execute", "args": [9, 10]},
            {"func": "Clamp", "args": [3, 7, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(12).unwrap(), 2.5);
        let values = vm
            .debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                other => panic!("unexpected debug event: {other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(values, [2.5, -1.0, 4.0]);
    }

    #[test]
    fn clamp_rejects_too_few_arguments_and_ignores_surplus_arguments() {
        for args in [&[][..], &[0, 1][..]] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"func": "DebugLog", "args": [0]},
                {"value": 2.0}, {"func": "DebugLog", "args": [2]},
                {"value": 3.0}, {"func": "DebugLog", "args": [4]},
                {"value": 4.0}, {"func": "DebugLog", "args": [6]},
                {"func": "Clamp", "args": args.iter().map(|index| match index {
                    0 => 1,
                    1 => 3,
                    2 => 5,
                    _ => 7,
                }).collect::<Vec<_>>()}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            let error = vm.execute(8).unwrap_err();
            assert!(
                format!("{error:#}").contains("Clamp requires exactly three arguments"),
                "Clamp must reject {} arguments",
                args.len()
            );
            assert!(
                vm.debug_events.is_empty(),
                "Clamp must reject {} arguments before evaluating side-effecting operands",
                args.len()
            );
        }

        // The surplus DebugLog (node 7) never runs, so the result and the log
        // match the exact three-argument call.
        let run = |args: &[usize]| {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"func": "DebugLog", "args": [0]},
                {"value": 2.0}, {"func": "DebugLog", "args": [2]},
                {"value": 3.0}, {"func": "DebugLog", "args": [4]},
                {"value": 4.0}, {"func": "DebugLog", "args": [6]},
                {"func": "Clamp", "args": args}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            let result = vm.execute(8).unwrap();
            (result, vm.debug_events.len())
        };
        assert_eq!(run(&[1, 3, 5, 7]), run(&[1, 3, 5]));
        assert_eq!(run(&[1, 3, 5, 7]).1, 3);
    }

    #[test]
    fn clamp_uses_documented_branch_order_for_reversed_and_non_finite_values() {
        assert_eq!(execute(f64::NEG_INFINITY, 0.0, 10.0), 0.0);
        assert_eq!(execute(f64::INFINITY, 0.0, 10.0), 10.0);
        // The upper bound applies first, so a NaN value takes it.
        assert_eq!(execute(f64::NAN, 0.0, 10.0), 10.0);

        for (x, minimum, maximum, expected) in [
            (5.0, 10.0, 0.0, 10.0),
            (15.0, 10.0, 0.0, 10.0),
            (5.0, f64::NAN, 10.0, 5.0),
            (15.0, f64::NAN, 10.0, 10.0),
            (5.0, 0.0, f64::NAN, 5.0),
        ] {
            assert_eq!(
                execute(x, minimum, maximum),
                expected,
                "Clamp({x:?}, {minimum:?}, {maximum:?})"
            );
        }
    }
}

#[cfg(test)]
mod watch_variadic_arithmetic_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn add_keeps_a_computed_negative_zero() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Add", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        vm.memory.set(10000, 0, -0.0);

        assert_eq!(vm.execute(3).unwrap().to_bits(), (-0.0_f64).to_bits());
    }

    #[test]
    fn add_and_multiply_fold_arguments_from_first_to_last() {
        let add_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0e16},
            {"value": -1.0e16},
            {"value": 1.0},
            {"func": "Add", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut add_vm = WatchVm::new(&add_nodes);
        assert_eq!(add_vm.execute(3).unwrap(), 1.0);

        let multiply_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0e308},
            {"value": 1.0e308},
            {"value": 0.0},
            {"func": "Multiply", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut multiply_vm = WatchVm::new(&multiply_nodes);
        assert!(multiply_vm.execute(3).unwrap().is_nan());
    }

    #[test]
    fn divide_folds_arguments_from_first_to_last_and_accepts_a_single_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 120.0},
            {"value": 4.0},
            {"value": 3.0},
            {"func": "Divide", "args": [0, 1, 2]},
            {"func": "Divide", "args": [0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        // The documented first-to-last fold is (120 / 4) / 3 = 10.
        assert_eq!(vm.execute(3).unwrap(), 10.0);
        assert_eq!(vm.execute(4).unwrap(), 120.0);
    }
}

#[cfg(test)]
mod watch_power_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn memory_power_nodes() -> Vec<EngineNode> {
        serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [6, 7]},
            {"func": "Power", "args": [2, 5, 8]},
            {"func": "Power", "args": [2, 5]},
            {"func": "Power", "args": [2]},
            {"func": "Power", "args": []}
        ]))
        .unwrap()
    }

    #[test]
    fn power_folds_values_from_first_to_last_and_accepts_one_value() {
        let nodes = memory_power_nodes();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 2.0);
        vm.memory.set(10000, 1, 3.0);
        vm.memory.set(10000, 2, 2.0);

        // The official fold rule gives (2 ^ 3) ^ 2 = 64, not 2 ^ (3 ^ 2).
        assert_eq!(vm.execute(9).unwrap(), 64.0);
        assert_eq!(vm.execute(10).unwrap(), 8.0);
        assert_eq!(vm.execute(11).unwrap(), 2.0);

        vm.memory.set(10000, 0, -0.0);
        assert_eq!(vm.execute(11).unwrap().to_bits(), (-0.0_f64).to_bits());
        assert!(format!("{:#}", vm.execute(12).unwrap_err())
            .contains("variadic function requires an argument"));
    }

    #[test]
    fn power_evaluates_each_operand_once_from_left_to_right() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0}, {"func": "DebugLog", "args": [0]},
            {"value": 2.0}, {"func": "Execute", "args": [1, 2]},
            {"value": 3.0}, {"func": "DebugLog", "args": [4]},
            {"value": 3.0}, {"func": "Execute", "args": [5, 6]},
            {"value": 2.0}, {"func": "DebugLog", "args": [8]},
            {"value": 2.0}, {"func": "Execute", "args": [9, 10]},
            {"func": "Power", "args": [3, 7, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(12).unwrap(), 64.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [
                DebugEvent::Log { value: first, .. },
                DebugEvent::Log { value: second, .. },
                DebugEvent::Log { value: third, .. }
            ] if *first == 2.0 && *second == 3.0 && *third == 2.0
        ));
    }

    #[test]
    fn power_records_current_ieee_observations() {
        let nodes = memory_power_nodes();
        let mut vm = WatchVm::new(&nodes);

        vm.memory.set(10000, 0, 0.0);
        vm.memory.set(10000, 1, 0.0);
        assert_eq!(vm.execute(10).unwrap(), 1.0);

        vm.memory.set(10000, 0, -2.0);
        vm.memory.set(10000, 1, 0.5);
        assert!(vm.execute(10).unwrap().is_nan());

        vm.memory.set(10000, 0, 2.0);
        vm.memory.set(10000, 1, 1024.0);
        assert_eq!(vm.execute(10).unwrap(), f64::INFINITY);

        vm.memory.set(10000, 0, 0.0);
        vm.memory.set(10000, 1, -1.0);
        assert_eq!(vm.execute(10).unwrap(), f64::INFINITY);
    }
}

#[cfg(test)]
mod watch_subtract_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn subtract_folds_values_from_first_to_last_and_accepts_one_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 20.0},
            {"value": 3.0},
            {"value": 2.0},
            {"func": "Subtract", "args": [0, 1, 2]},
            {"value": 20.0},
            {"func": "Subtract", "args": [4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        // Official Return text specifies subtracting each following value
        // from the first to the last: (20 - 3) - 2 = 15.
        assert_eq!(vm.execute(3).unwrap(), 15.0);
        assert_eq!(vm.execute(5).unwrap(), 20.0);
    }

    #[test]
    fn subtract_evaluates_each_operand_once_from_left_to_right() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10.0}, {"func": "DebugLog", "args": [0]},
            {"value": 10.0}, {"func": "Execute", "args": [1, 2]},
            {"value": 3.0}, {"func": "DebugLog", "args": [4]},
            {"value": 3.0}, {"func": "Execute", "args": [5, 6]},
            {"value": 2.0}, {"func": "DebugLog", "args": [8]},
            {"value": 2.0}, {"func": "Execute", "args": [9, 10]},
            {"func": "Subtract", "args": [3, 7, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(12).unwrap(), 5.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [
                DebugEvent::Log { value: first, .. },
                DebugEvent::Log { value: second, .. },
                DebugEvent::Log { value: third, .. }
            ] if *first == 10.0 && *second == 3.0 && *third == 2.0
        ));
    }

    #[test]
    fn subtract_records_current_signed_zero_and_infinity_observations() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -0.0}, {"value": 0.0}, {"func": "Subtract", "args": [0, 1]},
            {"value": 0.0}, {"value": -0.0}, {"func": "Subtract", "args": [3, 4]},
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [6, 7]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [9, 10]},
            {"func": "Subtract", "args": [8, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, f64::INFINITY);
        vm.memory.set(10000, 1, f64::INFINITY);

        // The official page does not specify exceptional-value behavior.
        // Constant operands: -0.0 is read as +0.0.
        assert_eq!(vm.execute(2).unwrap().to_bits(), 0.0_f64.to_bits());
        assert_eq!(vm.execute(5).unwrap().to_bits(), 0.0_f64.to_bits());
        assert!(vm.execute(12).unwrap().is_nan());
    }
}

#[cfg(test)]
mod watch_interpolation_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    #[test]
    fn lerp_family_matches_linear_interpolation_and_clamped_weight() {
        for (name, weight, expected) in [
            ("Lerp", -0.5, 5.0),
            ("Lerp", 0.0, 10.0),
            ("Lerp", 0.25, 12.5),
            ("Lerp", 1.0, 20.0),
            ("Lerp", 1.5, 25.0),
            ("LerpClamped", -0.5, 10.0),
            ("LerpClamped", 0.0, 10.0),
            ("LerpClamped", 0.25, 12.5),
            ("LerpClamped", 1.0, 20.0),
            ("LerpClamped", 1.5, 20.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10.0}, {"value": 20.0}, {"value": weight},
                {"func": name, "args": [0, 1, 2]}
            ]))
            .unwrap();

            assert_eq!(
                WatchVm::new(&nodes).execute(3).unwrap(),
                expected,
                "{name}({weight})"
            );
        }
    }

    #[test]
    fn lerp_family_evaluates_arguments_once_from_left_to_right() {
        for name in ["Lerp", "LerpClamped"] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10.0}, {"func": "DebugLog", "args": [0]},
                {"value": 10.0}, {"func": "Execute", "args": [1, 2]},
                {"value": 20.0}, {"func": "DebugLog", "args": [4]},
                {"value": 20.0}, {"func": "Execute", "args": [5, 6]},
                {"value": 0.75}, {"func": "DebugLog", "args": [8]},
                {"value": 0.75}, {"func": "Execute", "args": [9, 10]},
                {"func": name, "args": [3, 7, 11]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(12).unwrap(), 17.5, "{name} result");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: x, .. },
                        DebugEvent::Log { value: y, .. },
                        DebugEvent::Log { value: s, .. }
                    ] if *x == 10.0 && *y == 20.0 && *s == 0.75
                ),
                "{name} must evaluate x, y, and s once in order"
            );
        }
    }

    #[test]
    fn lerp_family_rejects_too_few_operands_and_ignores_surplus_operands() {
        for name in ["Lerp", "LerpClamped"] {
            let build = |count: usize| -> (Vec<EngineNode>, usize) {
                let mut node_json = Vec::<Value>::new();
                let mut args = Vec::new();
                for operand in 0..count {
                    let value = 10.0 + operand as f64;
                    let constant = node_json.len();
                    node_json.push(json!({"value": value}));
                    let logged = node_json.len();
                    node_json.push(json!({"func": "DebugLog", "args": [constant]}));
                    let result = node_json.len();
                    node_json.push(json!({"value": value}));
                    let execute = node_json.len();
                    node_json.push(json!({"func": "Execute", "args": [logged, result]}));
                    args.push(execute);
                }
                let entry = node_json.len();
                node_json.push(json!({"func": name, "args": args}));
                let nodes: Vec<EngineNode> =
                    serde_json::from_value(Value::Array(node_json)).unwrap();
                (nodes, entry)
            };

            let (nodes, entry) = build(2);
            let mut vm = WatchVm::new(&nodes);
            let error = vm.execute(entry).unwrap_err();
            assert!(
                format!("{error:#}")
                    .contains(&format!("{name} requires exactly 3 arguments, got 2")),
                "{name} should reject 2 operands"
            );
            assert!(
                vm.debug_events.is_empty(),
                "{name} should validate arity before evaluating operands"
            );

            // The fourth operand (a logging Execute) never runs: the result and the
            // three logs match the exact three-operand call.
            let run = |count: usize| {
                let (nodes, entry) = build(count);
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(entry).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(4), run(3), "{name} surplus operand");
            assert_eq!(run(4).1, 3, "{name} must not run a surplus operand");
        }
    }
}

#[cfg(test)]
mod watch_unlerp_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    #[test]
    fn unlerp_family_returns_normalized_progress_and_clamps_it() {
        for (name, minimum, maximum, value, expected) in [
            ("Unlerp", 10.0, 20.0, 10.0, 0.0),
            ("Unlerp", 10.0, 20.0, 15.0, 0.5),
            ("Unlerp", 10.0, 20.0, 20.0, 1.0),
            ("Unlerp", 10.0, 20.0, 5.0, -0.5),
            ("Unlerp", 10.0, 20.0, 25.0, 1.5),
            ("UnlerpClamped", 10.0, 20.0, 5.0, 0.0),
            ("UnlerpClamped", 10.0, 20.0, 25.0, 1.0),
            ("Unlerp", 20.0, 10.0, 15.0, 0.5),
            ("UnlerpClamped", 20.0, 10.0, 25.0, 0.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": minimum}, {"value": maximum}, {"value": value},
                {"func": name, "args": [0, 1, 2]}
            ]))
            .unwrap();

            assert_eq!(
                WatchVm::new(&nodes).execute(3).unwrap(),
                expected,
                "{name}({minimum}, {maximum}, {value})"
            );
        }
    }

    #[test]
    fn unlerp_family_evaluates_each_argument_once_from_left_to_right() {
        for name in ["Unlerp", "UnlerpClamped"] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10.0}, {"func": "DebugLog", "args": [0]},
                {"value": 10.0}, {"func": "Execute", "args": [1, 2]},
                {"value": 20.0}, {"func": "DebugLog", "args": [4]},
                {"value": 20.0}, {"func": "Execute", "args": [5, 6]},
                {"value": 15.0}, {"func": "DebugLog", "args": [8]},
                {"value": 15.0}, {"func": "Execute", "args": [9, 10]},
                {"func": name, "args": [3, 7, 11]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(12).unwrap(), 0.5, "{name} result");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: a, .. },
                        DebugEvent::Log { value: b, .. },
                        DebugEvent::Log { value: x, .. }
                    ] if *a == 10.0 && *b == 20.0 && *x == 15.0
                ),
                "{name} must evaluate a, b, and x once in order"
            );
        }
    }

    #[test]
    fn unlerp_family_rejects_too_few_operands_and_ignores_surplus_operands() {
        for name in ["Unlerp", "UnlerpClamped"] {
            let build = |count: usize| -> (Vec<EngineNode>, usize) {
                let mut node_json = Vec::<Value>::new();
                let mut args = Vec::new();
                for operand in 0..count {
                    let value = 10.0 + operand as f64;
                    let constant = node_json.len();
                    node_json.push(json!({"value": value}));
                    let logged = node_json.len();
                    node_json.push(json!({"func": "DebugLog", "args": [constant]}));
                    let result = node_json.len();
                    node_json.push(json!({"value": value}));
                    let execute = node_json.len();
                    node_json.push(json!({"func": "Execute", "args": [logged, result]}));
                    args.push(execute);
                }
                let entry = node_json.len();
                node_json.push(json!({"func": name, "args": args}));
                let nodes: Vec<EngineNode> =
                    serde_json::from_value(Value::Array(node_json)).unwrap();
                (nodes, entry)
            };

            let (nodes, entry) = build(2);
            let mut vm = WatchVm::new(&nodes);
            let error = vm.execute(entry).unwrap_err();
            assert!(
                format!("{error:#}")
                    .contains(&format!("{name} requires exactly 3 arguments, got 2")),
                "{name} should reject 2 operands"
            );
            assert!(
                vm.debug_events.is_empty(),
                "{name} must validate arity before evaluating operands"
            );

            // The fourth operand (a logging Execute) never runs: the result and the
            // three logs match the exact three-operand call.
            let run = |count: usize| {
                let (nodes, entry) = build(count);
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(entry).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(4), run(3), "{name} surplus operand");
            assert_eq!(run(4).1, 3, "{name} must not run a surplus operand");
        }
    }
}

#[cfg(test)]
mod watch_remap_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    #[test]
    fn remap_family_maps_values_and_clamps_normalized_progress() {
        for (name, from_min, from_max, to_min, to_max, value, expected) in [
            ("Remap", 0.0, 10.0, 100.0, 200.0, 5.0, 150.0),
            ("Remap", 0.0, 10.0, 100.0, 200.0, -5.0, 50.0),
            ("Remap", 0.0, 10.0, 100.0, 200.0, 15.0, 250.0),
            ("RemapClamped", 0.0, 10.0, 100.0, 200.0, -5.0, 100.0),
            ("RemapClamped", 0.0, 10.0, 100.0, 200.0, 15.0, 200.0),
            ("Remap", 10.0, 0.0, 0.0, 100.0, 5.0, 50.0),
            ("RemapClamped", 10.0, 0.0, 0.0, 100.0, 15.0, 0.0),
            ("RemapClamped", 10.0, 0.0, 0.0, 100.0, -5.0, 100.0),
            ("Remap", 0.0, 10.0, 200.0, 100.0, 5.0, 150.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": from_min}, {"value": from_max}, {"value": to_min},
                {"value": to_max}, {"value": value},
                {"func": name, "args": [0, 1, 2, 3, 4]}
            ]))
            .unwrap();

            assert_eq!(
                WatchVm::new(&nodes).execute(5).unwrap(),
                expected,
                "{name}({from_min}, {from_max}, {to_min}, {to_max}, {value})"
            );
        }
    }

    #[test]
    fn remap_family_evaluates_each_argument_once_from_left_to_right() {
        for name in ["Remap", "RemapClamped"] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 0.0}, {"func": "DebugLog", "args": [0]},
                {"value": 0.0}, {"func": "Execute", "args": [1, 2]},
                {"value": 10.0}, {"func": "DebugLog", "args": [4]},
                {"value": 10.0}, {"func": "Execute", "args": [5, 6]},
                {"value": 100.0}, {"func": "DebugLog", "args": [8]},
                {"value": 100.0}, {"func": "Execute", "args": [9, 10]},
                {"value": 200.0}, {"func": "DebugLog", "args": [12]},
                {"value": 200.0}, {"func": "Execute", "args": [13, 14]},
                {"value": 5.0}, {"func": "DebugLog", "args": [16]},
                {"value": 5.0}, {"func": "Execute", "args": [17, 18]},
                {"func": name, "args": [3, 7, 11, 15, 19]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(20).unwrap(), 150.0, "{name} result");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: a, .. },
                        DebugEvent::Log { value: b, .. },
                        DebugEvent::Log { value: c, .. },
                        DebugEvent::Log { value: d, .. },
                        DebugEvent::Log { value: x, .. }
                    ] if *a == 0.0 && *b == 10.0 && *c == 100.0 && *d == 200.0 && *x == 5.0
                ),
                "{name} must evaluate a, b, c, d, and x once in order"
            );
        }
    }

    #[test]
    fn remap_family_rejects_too_few_operands_and_ignores_surplus_operands() {
        for name in ["Remap", "RemapClamped"] {
            let build = |count: usize| -> (Vec<EngineNode>, usize) {
                let mut node_json = Vec::<Value>::new();
                let mut args = Vec::new();
                for operand in 0..count {
                    let value = 10.0 + operand as f64;
                    let constant = node_json.len();
                    node_json.push(json!({"value": value}));
                    let logged = node_json.len();
                    node_json.push(json!({"func": "DebugLog", "args": [constant]}));
                    let result = node_json.len();
                    node_json.push(json!({"value": value}));
                    let execute = node_json.len();
                    node_json.push(json!({"func": "Execute", "args": [logged, result]}));
                    args.push(execute);
                }
                let entry = node_json.len();
                node_json.push(json!({"func": name, "args": args}));
                let nodes: Vec<EngineNode> =
                    serde_json::from_value(Value::Array(node_json)).unwrap();
                (nodes, entry)
            };

            let (nodes, entry) = build(4);
            let mut vm = WatchVm::new(&nodes);
            let error = vm.execute(entry).unwrap_err();
            assert!(
                format!("{error:#}")
                    .contains(&format!("{name} requires exactly 5 arguments, got 4")),
                "{name} should reject 4 operands"
            );
            assert!(
                vm.debug_events.is_empty(),
                "{name} must validate arity before evaluating operands"
            );

            // The sixth operand (a logging Execute) never runs: the result and the
            // five logs match the exact five-operand call.
            let run = |count: usize| {
                let (nodes, entry) = build(count);
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(entry).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(6), run(5), "{name} surplus operand");
            assert_eq!(run(6).1, 5, "{name} must not run a surplus operand");
        }
    }
}

#[cfg(test)]
mod watch_judge_single_precision_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    // Sonolus 1.1.5 Judge/JudgeSimple.Execute subtract Single operands in single
    // precision. 1 + 2^-23 - 2^-24 = 1 + 2^-24 rounds (ties-to-even) to 1.0, so the
    // difference is within max1 = 1.0 and the result is Perfect (1), not Great (2).
    #[test]
    fn judge_simple_rounds_operands_and_difference_to_single() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0000001192092896}, {"value": 5.9604644775390625e-8},
            {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
            {"func": "JudgeSimple", "args": [0, 1, 2, 3, 4]}
        ]))
        .unwrap();
        assert_eq!(WatchVm::new(&nodes).execute(5).unwrap(), 1.0);
    }

    #[test]
    fn judge_rounds_operands_and_difference_to_single() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0000001192092896}, {"value": 5.9604644775390625e-8},
            {"value": -1.0}, {"value": 1.0}, {"value": -2.0}, {"value": 2.0},
            {"value": -3.0}, {"value": 3.0},
            {"func": "Judge", "args": [0, 1, 2, 3, 4, 5, 6, 7]}
        ]))
        .unwrap();
        assert_eq!(WatchVm::new(&nodes).execute(8).unwrap(), 1.0);
    }
}

#[cfg(test)]
mod literal_expectation_tests {
    use super::WatchVm;
    use crate::runtime::CompiledWatchGraph;
    use crate::watch::EngineNode;
    use serde_json::json;
    use std::sync::Arc;

    type LiteralCase = (&'static str, &'static [f64], f64);
    type Outcome = Result<f64, String>;

    /// Visible skip record: prints `SKIPPED` (with `--nocapture`) and appends to
    /// `<target>/test-skips.log`, which CI prints after the test step. Mirrors
    /// `tests/support/skip_report.rs`, kept local because `src/` cannot include
    /// files from `tests/`.
    fn report_skip(test: &str, reason: &str) {
        use std::io::Write;
        eprintln!("SKIPPED {test}: {reason}");
        let path = match std::env::var_os("CARGO_TARGET_DIR") {
            Some(dir) => std::path::PathBuf::from(dir).join("test-skips.log"),
            None => std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join("test-skips.log"),
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "SKIPPED {test}: {reason}");
        }
    }

    const RAW_BLOCK: i64 = 10000;

    // Hand-written expectations. Each value is derived from the Sonolus 1.1.5
    // semantics recorded in docs/VM_CONFORMANCE_AUDIT.md sections 15-16 (single
    // precision per operation, left-to-right variadic fold, zero/NaN/infinity
    // rules of the underlying IEEE operation), not from any VM's output.
    // Expected NaN means "any NaN". Subnormal inputs and zero-argument calls are
    // deliberately excluded: their behaviour is not established.
    // These graphs are all constants, and constant zeros are +0.0.
    const F32_MAX: f64 = f32::MAX as f64;
    const TWO_POW_MINUS_24: f64 = 5.9604644775390625e-8;
    const TWO_POW_MINUS_23: f64 = 1.1920928955078125e-7;
    const TWO_POW_24: f64 = 16777216.0;

    const ADD_CASES: &[LiteralCase] = &[
        ("Add", &[1.0, 2.0], 3.0),
        ("Add", &[-1.5, 0.25], -1.25),
        ("Add", &[-0.0, -0.0], 0.0),
        ("Add", &[-0.0, 0.0], 0.0),
        ("Add", &[0.0, -0.0], 0.0),
        ("Add", &[-0.0], 0.0),
        ("Add", &[0.0], 0.0),
        ("Add", &[TWO_POW_24, 1.0], TWO_POW_24),
        ("Add", &[16777218.0, 1.0], 16777220.0),
        ("Add", &[1.0, TWO_POW_MINUS_24], 1.0),
        ("Add", &[1.0, TWO_POW_MINUS_23], 1.00000011920928955078125),
        ("Add", &[F32_MAX, F32_MAX], f64::INFINITY),
        ("Add", &[-F32_MAX, -F32_MAX], f64::NEG_INFINITY),
        ("Add", &[f64::INFINITY, 1.0], f64::INFINITY),
        ("Add", &[f64::INFINITY, f64::NEG_INFINITY], f64::NAN),
        ("Add", &[f64::NAN, 1.0], f64::NAN),
        ("Add", &[1.0, 1.0, TWO_POW_24], 16777218.0),
        ("Add", &[TWO_POW_24, 1.0, 1.0], TWO_POW_24),
        ("Add", &[1.0, 2.0, 3.0, 4.0], 10.0),
        ("Add", &[-0.0, 0.0, -0.0], 0.0),
    ];

    const SUBTRACT_CASES: &[LiteralCase] = &[
        ("Subtract", &[5.0, 3.0], 2.0),
        ("Subtract", &[3.0, 5.0], -2.0),
        ("Subtract", &[0.0, 0.0], 0.0),
        ("Subtract", &[-0.0, 0.0], 0.0),
        ("Subtract", &[-0.0, -0.0], 0.0),
        ("Subtract", &[0.0, -0.0], 0.0),
        ("Subtract", &[16777218.0, 1.0], TWO_POW_24),
        ("Subtract", &[f64::INFINITY, 1.0], f64::INFINITY),
        ("Subtract", &[1.0, f64::INFINITY], f64::NEG_INFINITY),
        ("Subtract", &[f64::INFINITY, f64::INFINITY], f64::NAN),
        ("Subtract", &[F32_MAX, -F32_MAX], f64::INFINITY),
        ("Subtract", &[f64::NAN, 1.0], f64::NAN),
    ];

    const MULTIPLY_CASES: &[LiteralCase] = &[
        ("Multiply", &[2.0, 3.0], 6.0),
        ("Multiply", &[-2.0, 3.0], -6.0),
        ("Multiply", &[-0.0, 5.0], 0.0),
        ("Multiply", &[-0.0, -5.0], 0.0),
        ("Multiply", &[0.0, -5.0], 0.0),
        ("Multiply", &[f64::INFINITY, 0.0], f64::NAN),
        ("Multiply", &[f64::INFINITY, -2.0], f64::NEG_INFINITY),
        ("Multiply", &[F32_MAX, 2.0], f64::INFINITY),
        ("Multiply", &[f64::NAN, 0.0], f64::NAN),
        (
            "Multiply",
            &[1.00000011920928955078125, 1.00000011920928955078125],
            1.0000002384185791015625,
        ),
        ("Multiply", &[2.0, 3.0, 4.0], 24.0),
    ];

    const NEGATE_CASES: &[LiteralCase] = &[
        ("Negate", &[2.5], -2.5),
        ("Negate", &[-2.5], 2.5),
        ("Negate", &[0.0], 0.0),
        ("Negate", &[-0.0], 0.0),
        ("Negate", &[f64::INFINITY], f64::NEG_INFINITY),
        ("Negate", &[f64::NEG_INFINITY], f64::INFINITY),
        ("Negate", &[F32_MAX], -F32_MAX),
        ("Negate", &[f64::NAN], f64::NAN),
    ];

    const ABS_CASES: &[LiteralCase] = &[
        ("Abs", &[-3.5], 3.5),
        ("Abs", &[3.5], 3.5),
        ("Abs", &[-0.0], 0.0),
        ("Abs", &[0.0], 0.0),
        ("Abs", &[f64::NEG_INFINITY], f64::INFINITY),
        ("Abs", &[f64::INFINITY], f64::INFINITY),
        ("Abs", &[-F32_MAX], F32_MAX),
        ("Abs", &[f64::NAN], f64::NAN),
    ];

    const NOT_CASES: &[LiteralCase] = &[
        ("Not", &[0.0], 1.0),
        ("Not", &[-0.0], 1.0),
        ("Not", &[1.0], 0.0),
        ("Not", &[-3.0], 0.0),
        ("Not", &[1.0e-30], 0.0),
        ("Not", &[F32_MAX], 0.0),
        ("Not", &[f64::INFINITY], 0.0),
        ("Not", &[f64::NEG_INFINITY], 0.0),
        ("Not", &[f64::NAN], 0.0),
    ];

    const FLOOR_CASES: &[LiteralCase] = &[
        ("Floor", &[3.75], 3.0),
        ("Floor", &[-3.75], -4.0),
        ("Floor", &[-2.5], -3.0),
        ("Floor", &[-0.5], -1.0),
        ("Floor", &[0.5], 0.0),
        ("Floor", &[-0.0], 0.0),
        ("Floor", &[TWO_POW_24], TWO_POW_24),
        ("Floor", &[F32_MAX], F32_MAX),
        ("Floor", &[f64::INFINITY], f64::INFINITY),
        ("Floor", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
        ("Floor", &[f64::NAN], f64::NAN),
    ];

    const CEIL_CASES: &[LiteralCase] = &[
        ("Ceil", &[3.25], 4.0),
        ("Ceil", &[-3.25], -3.0),
        ("Ceil", &[2.5], 3.0),
        ("Ceil", &[0.5], 1.0),
        ("Ceil", &[-0.5], 0.0),
        ("Ceil", &[-0.0], 0.0),
        ("Ceil", &[0.0], 0.0),
        ("Ceil", &[-F32_MAX], -F32_MAX),
        ("Ceil", &[f64::INFINITY], f64::INFINITY),
        ("Ceil", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
        ("Ceil", &[f64::NAN], f64::NAN),
    ];

    const TRUNC_CASES: &[LiteralCase] = &[
        ("Trunc", &[3.75], 3.0),
        ("Trunc", &[-3.75], -3.0),
        ("Trunc", &[2.5], 2.0),
        ("Trunc", &[-2.5], -2.0),
        ("Trunc", &[0.5], 0.0),
        ("Trunc", &[-0.5], 0.0),
        ("Trunc", &[-0.0], 0.0),
        ("Trunc", &[TWO_POW_24], TWO_POW_24),
        ("Trunc", &[F32_MAX], F32_MAX),
        ("Trunc", &[f64::INFINITY], f64::INFINITY),
        ("Trunc", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
        ("Trunc", &[f64::NAN], f64::NAN),
    ];

    const FRAC_CASES: &[LiteralCase] = &[
        ("Frac", &[3.75], 0.75),
        ("Frac", &[-3.75], 0.25),
        ("Frac", &[4.0], 0.0),
        ("Frac", &[0.5], 0.5),
        ("Frac", &[-0.5], 0.5),
        ("Frac", &[-0.0], 0.0),
        ("Frac", &[-TWO_POW_MINUS_24], 0.999999940395355224609375),
        ("Frac", &[F32_MAX], 0.0),
        ("Frac", &[f64::INFINITY], f64::NAN),
        ("Frac", &[f64::NEG_INFINITY], f64::NAN),
        ("Frac", &[f64::NAN], f64::NAN),
    ];

    const SIGN_CASES: &[LiteralCase] = &[
        ("Sign", &[2.0], 1.0),
        ("Sign", &[-2.0], -1.0),
        ("Sign", &[1.0e-30], 1.0),
        ("Sign", &[-1.0e-30], -1.0),
        ("Sign", &[0.0], 0.0),
        ("Sign", &[-0.0], 0.0),
        ("Sign", &[F32_MAX], 1.0),
        ("Sign", &[-F32_MAX], -1.0),
        ("Sign", &[f64::INFINITY], 1.0),
        ("Sign", &[f64::NEG_INFINITY], -1.0),
        ("Sign", &[f64::NAN], 0.0),
    ];

    #[derive(Default)]
    struct Batch {
        nodes: Vec<serde_json::Value>,
        raw: Vec<(usize, f64)>,
        roots: Vec<usize>,
    }

    impl Batch {
        /// Non-finite operands cannot be written as JSON numbers, so they are
        /// preset in temporary memory and read back with `Get`.
        fn push_value(&mut self, value: f64) -> usize {
            if value.is_finite() {
                self.nodes.push(json!({"value": value}));
            } else {
                let slot = self.raw.len();
                self.raw.push((slot, value));
                self.nodes.push(json!({"value": RAW_BLOCK as f64}));
                let block = self.nodes.len() - 1;
                self.nodes.push(json!({"value": slot as f64}));
                let index = self.nodes.len() - 1;
                self.nodes
                    .push(json!({"func": "Get", "args": [block, index]}));
            }
            self.nodes.len() - 1
        }

        fn push_case(&mut self, case: &LiteralCase) {
            let args: Vec<usize> = case.1.iter().map(|&v| self.push_value(v)).collect();
            self.nodes.push(json!({"func": case.0, "args": args}));
            self.roots.push(self.nodes.len() - 1);
        }

        fn engine_nodes(&self) -> Vec<EngineNode> {
            serde_json::from_value(serde_json::Value::Array(self.nodes.clone())).unwrap()
        }

        fn prepare(&self, vm: &mut WatchVm) {
            for &(slot, value) in &self.raw {
                vm.memory.set(RAW_BLOCK, slot, value);
            }
        }
    }

    fn interpreter_outcomes(batch: &Batch, nodes: &[EngineNode]) -> Vec<Outcome> {
        batch
            .roots
            .iter()
            .map(|&root| {
                let mut vm = WatchVm::new(nodes);
                vm.compiled_graph = None;
                batch.prepare(&mut vm);
                vm.execute(root).map_err(|e| format!("{e:#}"))
            })
            .collect()
    }

    fn compiled_outcomes(batch: &Batch, nodes: &[EngineNode]) -> Vec<Outcome> {
        let compiled = CompiledWatchGraph::compile(nodes);
        batch
            .roots
            .iter()
            .map(|&root| {
                let mut vm = WatchVm::new(nodes);
                vm.compiled_graph = Some(&compiled);
                batch.prepare(&mut vm);
                vm.execute(root).map_err(|e| format!("{e:#}"))
            })
            .collect()
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    fn sono_gcc_outcomes(batch: &Batch, nodes: &[EngineNode]) -> Option<Vec<Outcome>> {
        let program = Arc::new(
            crate::sono_gcc::SonoGccProgram::compile_roots(nodes, &batch.roots)
                .expect("Sono-GCC needs no toolchain, so compiling must succeed"),
        );
        let graph = crate::runtime::CompiledWatchGraph::compile(nodes);
        Some(
            batch
                .roots
                .iter()
                .map(|&root| {
                    let mut vm = WatchVm::new(nodes);
                    vm.compiled_graph = Some(&graph);
                    vm.set_sono_gcc_program(Some(Arc::clone(&program)));
                    batch.prepare(&mut vm);
                    vm.execute(root).map_err(|e| format!("{e:#}"))
                })
                .collect(),
        )
    }

    #[cfg(any(target_arch = "wasm32", feature = "browser-core"))]
    fn sono_gcc_outcomes(_batch: &Batch, _nodes: &[EngineNode]) -> Option<Vec<Outcome>> {
        report_skip(
            "literal expectations: sono_gcc_outcomes",
            "sono_gcc is not available on wasm32 or browser-core builds",
        );
        None
    }

    fn matches_literal(actual: &Outcome, expected: f64) -> bool {
        match actual {
            Ok(value) if expected.is_nan() => value.is_nan(),
            Ok(value) => value.to_bits() == expected.to_bits(),
            Err(_) => false,
        }
    }

    fn check_literal_cases(op: &str, cases: &[LiteralCase]) {
        let mut batch = Batch::default();
        for case in cases {
            assert_eq!(case.0, op, "table entry under the wrong operation");
            batch.push_case(case);
        }
        let nodes = batch.engine_nodes();

        let mut backends: Vec<(&str, Vec<Outcome>)> = vec![
            ("interpreter", interpreter_outcomes(&batch, &nodes)),
            ("compiled graph", compiled_outcomes(&batch, &nodes)),
        ];
        if let Some(outcomes) = sono_gcc_outcomes(&batch, &nodes) {
            backends.push(("sono_gcc", outcomes));
        }

        let mut failures = Vec::new();
        for (backend, outcomes) in &backends {
            assert_eq!(outcomes.len(), cases.len(), "{backend}: outcome count");
            for (case, outcome) in cases.iter().zip(outcomes) {
                if !matches_literal(outcome, case.2) {
                    failures.push(format!(
                        "{backend}: {op}{:?} expected {:?}, got {outcome:?}",
                        case.1, case.2
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "literal expectation mismatches:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn add_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Add", ADD_CASES);
    }

    #[test]
    fn subtract_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Subtract", SUBTRACT_CASES);
    }

    #[test]
    fn multiply_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Multiply", MULTIPLY_CASES);
    }

    #[test]
    fn negate_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Negate", NEGATE_CASES);
    }

    #[test]
    fn abs_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Abs", ABS_CASES);
    }

    #[test]
    fn not_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Not", NOT_CASES);
    }

    #[test]
    fn floor_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Floor", FLOOR_CASES);
    }

    #[test]
    fn ceil_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Ceil", CEIL_CASES);
    }

    #[test]
    fn trunc_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Trunc", TRUNC_CASES);
    }

    #[test]
    fn frac_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Frac", FRAC_CASES);
    }

    #[test]
    fn sign_literal_expectations_hold_on_every_backend() {
        check_literal_cases("Sign", SIGN_CASES);
    }
}
