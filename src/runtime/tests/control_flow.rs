use super::super::*;

#[cfg(test)]
mod watch_switch_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    fn append_value(nodes: &mut Vec<Value>, value: f64) -> usize {
        let index = nodes.len();
        nodes.push(json!({"value": value}));
        index
    }

    fn append_logged_value(nodes: &mut Vec<Value>, value: f64) -> usize {
        let value_node = append_value(nodes, value);
        let log_node = nodes.len();
        nodes.push(json!({"func": "DebugLog", "args": [value_node]}));
        let execute_node = nodes.len();
        nodes.push(json!({"func": "Execute", "args": [log_node, value_node]}));
        execute_node
    }

    fn event_values(vm: &WatchVm<'_>) -> Vec<f64> {
        vm.debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                other => panic!("unexpected debug event: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn explicit_switches_test_in_order_and_evaluate_only_the_selected_consequent() {
        for (function, has_default) in [("Switch", false), ("SwitchWithDefault", true)] {
            let mut nodes = vec![json!({"value": 42.0})];
            let test_0 = append_logged_value(&mut nodes, 10.0);
            let consequent_0 = append_logged_value(&mut nodes, 100.0);
            let test_1 = append_logged_value(&mut nodes, 42.0);
            let consequent_1 = append_logged_value(&mut nodes, 101.0);
            let test_2 = append_logged_value(&mut nodes, 30.0);
            let consequent_2 = append_logged_value(&mut nodes, 102.0);
            let default = append_logged_value(&mut nodes, 103.0);

            let mut args = vec![
                0,
                test_0,
                consequent_0,
                test_1,
                consequent_1,
                test_2,
                consequent_2,
            ];
            if has_default {
                args.push(default);
            }
            let root = nodes.len();
            nodes.push(json!({"func": function, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(root).unwrap(), 101.0, "{function}");
            assert_eq!(event_values(&vm), [10.0, 42.0, 101.0], "{function}");
        }
    }

    #[test]
    fn integer_switches_select_one_branch_or_the_documented_fallback() {
        for function in ["SwitchInteger", "SwitchIntegerWithDefault"] {
            let mut nodes = vec![];
            let discriminant = append_logged_value(&mut nodes, 1.0);
            let branch_0 = nodes.len();
            nodes.push(json!({"func": "UnselectedSwitchBranchMustRemainLazy"}));
            let branch_1 = append_logged_value(&mut nodes, 20.0);
            let branch_2 = nodes.len();
            nodes.push(json!({"func": "AnotherUnselectedSwitchBranchMustRemainLazy"}));
            let mut args = vec![discriminant, branch_0, branch_1, branch_2];
            if function == "SwitchIntegerWithDefault" {
                args.push(append_logged_value(&mut nodes, 99.0));
            }
            let root = nodes.len();
            nodes.push(json!({"func": function, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(root).unwrap(), 20.0, "{function}");
            assert_eq!(event_values(&vm), [1.0, 20.0], "{function}");

            let mut nodes = vec![];
            let discriminant = append_logged_value(&mut nodes, 4.5);
            let branch_0 = nodes.len();
            nodes.push(json!({"func": "UnmatchedSwitchBranchMustRemainLazy"}));
            let branch_1 = nodes.len();
            nodes.push(json!({"func": "AnotherUnmatchedSwitchBranchMustRemainLazy"}));
            let branch_2 = nodes.len();
            nodes.push(json!({"func": "ThirdUnmatchedSwitchBranchMustRemainLazy"}));
            let mut args = vec![discriminant, branch_0, branch_1, branch_2];
            if function == "SwitchIntegerWithDefault" {
                args.push(append_logged_value(&mut nodes, 99.0));
            }
            let root = nodes.len();
            nodes.push(json!({"func": function, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            let expected = if function == "SwitchIntegerWithDefault" {
                99.0
            } else {
                0.0
            };
            assert_eq!(vm.execute(root).unwrap(), expected, "{function} fallback");
            let expected_events = if function == "SwitchIntegerWithDefault" {
                vec![4.5, 99.0]
            } else {
                vec![4.5]
            };
            assert_eq!(event_values(&vm), expected_events, "{function} fallback");
        }
    }

    #[test]
    fn switch_functions_ignore_an_unpaired_operand() {
        // Sonolus 1.1.5: the unpaired operand is neither matched nor run.
        for (function, args, expected) in [
            ("Switch", vec![0, 2], 0.0),
            ("SwitchWithDefault", vec![0, 2, 1], 9.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 7.0}, {"value": 9.0}, {"func": "DebugLog", "args": [0]},
                {"func": function, "args": args}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            assert_eq!(vm.execute(3).unwrap(), expected, "{function}");
            assert!(vm.debug_events.is_empty(), "{function}");
        }
    }

    #[test]
    fn switch_functions_reject_missing_discriminants_and_defaults() {
        for (function, args) in [
            ("Switch", vec![]),
            ("SwitchWithDefault", vec![]),
            ("SwitchWithDefault", vec![0]),
            ("SwitchInteger", vec![]),
            ("SwitchIntegerWithDefault", vec![]),
            ("SwitchIntegerWithDefault", vec![0]),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 7.0}, {"value": 9.0}, {"value": 11.0},
                {"func": function, "args": args}
            ]))
            .unwrap();

            assert!(
                WatchVm::new(&nodes).execute(3).is_err(),
                "{function} must reject argument shape {args:?}"
            );
        }
    }
}

#[cfg(test)]
mod watch_execute_function_tests {
    use super::{
        watch_operation_implementation, DebugEvent, WatchOperationImplementation, WatchVm,
    };
    use crate::watch::EngineNode;
    use serde_json::json;

    fn event_values(vm: &WatchVm<'_>) -> Vec<f64> {
        vm.debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                other => panic!("unexpected debug event: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn execute_runs_each_argument_once_in_order_and_returns_the_last_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 4.0}, {"func": "DebugLog", "args": [0]},
            {"value": 9.0}, {"func": "DebugLog", "args": [2]},
            {"value": 7.0}, {"func": "Execute", "args": [1, 3, 4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(5).unwrap(), 7.0);
        assert_eq!(event_values(&vm), [4.0, 9.0]);
    }

    #[test]
    fn execute0_runs_each_argument_once_in_order_and_returns_zero() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 4.0}, {"func": "DebugLog", "args": [0]},
            {"value": 9.0}, {"func": "DebugLog", "args": [2]},
            {"value": 7.0}, {"func": "Execute0", "args": [1, 3, 4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(5).unwrap(), 0.0);
        assert_eq!(event_values(&vm), [4.0, 9.0]);
    }

    #[test]
    fn execute0_accepts_zero_arguments_and_is_reported_as_implemented() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"func": "Execute0", "args": []}
        ]))
        .unwrap();

        assert_eq!(WatchVm::new(&nodes).execute(0).unwrap(), 0.0);
        assert_eq!(
            watch_operation_implementation("Execute0"),
            WatchOperationImplementation::Supported
        );
    }

    #[test]
    fn execute0_propagates_break_before_evaluating_later_arguments() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 42.0}, {"func": "Break", "args": [0, 1]},
            {"value": 9.0}, {"func": "DebugLog", "args": [3]},
            {"func": "Execute0", "args": [2, 4]}, {"func": "Block", "args": [5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(6).unwrap(), 42.0);
        assert!(vm.debug_events.is_empty());
    }
}

#[cfg(test)]
mod watch_control_flow_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn if_evaluates_only_the_selected_branch() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"func": "DebugPause", "args": []},
            {"value": 10.0},
            {"func": "Execute", "args": [1, 2]},
            {"func": "DebugPause", "args": []},
            {"value": 20.0},
            {"func": "Execute", "args": [4, 5]},
            {"func": "If", "args": [0, 3, 6]},
            {"value": 0.0},
            {"func": "If", "args": [8, 3, 6]}
        ]))
        .unwrap();

        let mut true_vm = WatchVm::new(&nodes);
        assert_eq!(true_vm.execute(7).unwrap(), 10.0);
        assert_eq!(true_vm.debug_events.len(), 1);

        let mut false_vm = WatchVm::new(&nodes);
        assert_eq!(false_vm.execute(9).unwrap(), 20.0);
        assert_eq!(false_vm.debug_events.len(), 1);
    }

    #[test]
    fn and_stops_at_zero_and_returns_the_last_nonzero_value() {
        let short_circuit_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 0.0},
            {"func": "DebugPause", "args": []},
            {"value": 7.0},
            {"func": "And", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut short_circuit_vm = WatchVm::new(&short_circuit_nodes);
        assert_eq!(short_circuit_vm.execute(3).unwrap(), 0.0);
        assert!(short_circuit_vm.debug_events.is_empty());

        let result_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0},
            {"value": -3.0},
            {"func": "And", "args": [0, 1]}
        ]))
        .unwrap();
        let mut result_vm = WatchVm::new(&result_nodes);
        assert_eq!(result_vm.execute(2).unwrap(), -3.0);
    }

    #[test]
    fn or_stops_at_first_nonzero_and_returns_that_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0},
            {"func": "DebugPause", "args": []},
            {"value": -3.0},
            {"func": "Or", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(3).unwrap(), 2.0);
        assert!(vm.debug_events.is_empty());

        let negative_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 0.0},
            {"value": -3.0},
            {"func": "DebugPause", "args": []},
            {"func": "Or", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut negative_vm = WatchVm::new(&negative_nodes);

        assert_eq!(negative_vm.execute(3).unwrap(), -3.0);
        assert!(negative_vm.debug_events.is_empty());
    }

    #[test]
    fn while_single_body_repeats_until_break_and_preserves_break_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"value": 1.0}, {"value": 3.0},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "Get", "args": [0, 1]},
            {"func": "GreaterOr", "args": [5, 3]},
            {"value": 1.0}, {"value": 99.0},
            {"func": "Break", "args": [7, 8]},
            {"func": "DebugLog", "args": [5]},
            {"func": "If", "args": [6, 9, 10]},
            {"func": "Execute", "args": [4, 11]},
            {"func": "While", "args": [12]},
            {"func": "Get", "args": [0, 1]},
            {"func": "Block", "args": [13]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        // Only a Block is a Break level, so the loop is left through one.
        assert_eq!(vm.execute(15).unwrap(), 99.0);
        assert_eq!(vm.memory.get(10000, 0), 3.0);
        assert_eq!(vm.execute(14).unwrap(), 3.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value: first, .. }, DebugEvent::Log { value: second, .. }]
                if *first == 1.0 && *second == 2.0
        ));
    }

    #[test]
    fn while_condition_body_repeats_until_false_and_returns_zero() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"value": 1.0}, {"value": 3.0},
            {"func": "Get", "args": [0, 1]},
            {"func": "Less", "args": [4, 3]},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "While", "args": [5, 6]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(7).unwrap(), 0.0);
        assert_eq!(vm.memory.get(10000, 0), 3.0);
        vm.memory.set(10000, 0, 3.0);
        assert_eq!(vm.execute(7).unwrap(), 0.0);
        assert_eq!(vm.memory.get(10000, 0), 3.0);
    }

    #[test]
    fn while_condition_body_preserves_break_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 1.0}, {"value": 73.0},
            {"func": "Break", "args": [1, 2]},
            {"func": "While", "args": [0, 3]},
            {"func": "Block", "args": [4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(5).unwrap(), 73.0);
    }

    #[test]
    fn while_rejects_too_few_operands_and_ignores_surplus_operands() {
        let build = |values: &[f64]| {
            let mut nodes = Vec::new();
            let mut args = Vec::new();
            for &operand in values {
                let value = nodes.len();
                nodes.push(serde_json::from_value(json!({"value": operand})).unwrap());
                let log = nodes.len();
                nodes.push(
                    serde_json::from_value(json!({"func": "DebugLog", "args": [value]})).unwrap(),
                );
                args.push(log);
            }
            let operation = nodes.len();
            nodes.push(serde_json::from_value(json!({"func": "While", "args": args})).unwrap());
            (nodes, operation)
        };

        // Too few operands is still an error, and nothing runs before the check.
        let (nodes, operation) = build(&[]);
        let mut vm = WatchVm::new(&nodes);
        assert!(
            vm.execute(operation).is_err(),
            "While must reject 0 operands"
        );
        assert!(vm.debug_events.is_empty());

        // The condition (0) ends the loop at once, so the body and the surplus
        // operand never run: the result and the log match the exact-count call.
        let (exact_nodes, exact_operation) = build(&[0.0, 5.0]);
        let mut exact = WatchVm::new(&exact_nodes);
        let exact_result = exact.execute(exact_operation).unwrap();
        let (nodes, operation) = build(&[0.0, 5.0, 7.0]);
        let mut surplus = WatchVm::new(&nodes);
        assert_eq!(surplus.execute(operation).unwrap(), exact_result);
        assert_eq!(surplus.debug_events.len(), exact.debug_events.len());
        assert!(matches!(
            surplus.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 0.0
        ));
    }

    #[test]
    fn do_while_executes_body_before_test_and_returns_zero() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"value": 1.0},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "Get", "args": [0, 1]},
            {"func": "DebugLog", "args": [4]},
            {"func": "DoWhile", "args": [3, 5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(6).unwrap(), 0.0);
        assert_eq!(vm.memory.get(10000, 0), 1.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 1.0
        ));
    }

    #[test]
    fn do_while_repeats_body_while_test_is_truthy() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"value": 1.0},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "Get", "args": [0, 1]},
            {"value": 3.0},
            {"func": "Less", "args": [4, 5]},
            {"func": "DoWhile", "args": [3, 6]},
            {"func": "Get", "args": [0, 1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(7).unwrap(), 0.0);
        assert_eq!(vm.execute(8).unwrap(), 3.0);
    }
}

#[cfg(test)]
mod watch_scheduled_life_tests {
    use super::{ScheduledLifeChange, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn add_life_scheduled_returns_zero_and_records_ordered_operands_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":5000.0}, {"value":0.0}, {"value":1.0},
            {"func":"Set","args":[0,1,2]},
            {"value":2.0}, {"func":"SetAdd","args":[0,1,4]},
            {"func":"AddLifeScheduled","args":[3,5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(0);
        vm.context.time = 2.0;

        assert_eq!(vm.execute(6).unwrap(), 0.0);
        assert_eq!(vm.memory.get(5000, 0), 3.0);
        assert_eq!(
            vm.scheduled_life_changes,
            vec![ScheduledLifeChange {
                value: 1.0,
                time: 3.0,
                requested_at: 2.0,
            }]
        );
    }

    #[test]
    fn add_life_scheduled_rejects_too_few_and_ignores_surplus_operands_in_preprocessing() {
        for args in [vec![], vec![3]] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value":5000.0}, {"value":0.0}, {"value":9.0},
                {"func":"Set","args":[0,1,2]},
                {"func":"AddLifeScheduled","args":args}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.context.lifecycle_stage = Some(0);
            assert!(vm.execute(4).is_err());
            assert_eq!(vm.memory.get(5000, 0), 0.0);
            assert!(vm.scheduled_life_changes.is_empty());
        }

        // A surplus operand never runs: node 3 (the Set) is past the two-operand
        // count, so the memory stays untouched and the request matches the exact call.
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":5000.0}, {"value":0.0}, {"value":9.0},
            {"func":"Set","args":[0,1,2]}, {"value":10.0},
            {"func":"AddLifeScheduled","args":[4,4]},
            {"func":"AddLifeScheduled","args":[4,4,3]}
        ]))
        .unwrap();
        let mut exact = WatchVm::new(&nodes);
        exact.context.lifecycle_stage = Some(0);
        let exact_result = exact.execute(5).unwrap();
        let mut surplus = WatchVm::new(&nodes);
        surplus.context.lifecycle_stage = Some(0);
        assert_eq!(surplus.execute(6).unwrap(), exact_result);
        assert_eq!(surplus.memory.get(5000, 0), 0.0);
        assert_eq!(surplus.scheduled_life_changes, exact.scheduled_life_changes);
        assert_eq!(surplus.scheduled_life_changes.len(), 1);

        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":5000.0}, {"value":0.0}, {"value":9.0},
            {"func":"Set","args":[0,1,2]}, {"value":10.0},
            {"func":"AddLifeScheduled","args":[3,4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(4);
        // Outside preprocessing the operands run and the request is dropped.
        assert_eq!(vm.execute(5).unwrap(), 0.0);
        assert_eq!(vm.memory.get(5000, 0), 0.0);
        assert!(vm.scheduled_life_changes.is_empty());
    }
}

#[cfg(test)]
mod watch_judge_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(name: &str, values: &[f64]) -> anyhow::Result<f64> {
        let mut nodes = values
            .iter()
            .map(|value| json!({"value": value}))
            .collect::<Vec<_>>();
        let args = (0..values.len()).collect::<Vec<_>>();
        nodes.push(json!({"func": name, "args": args}));
        let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes))?;
        WatchVm::new(&nodes).execute(values.len())
    }

    #[test]
    fn judge_uses_signed_distance_and_returns_the_first_matching_grade() {
        let bounds = [-1.0, 1.0, -2.0, 2.0, -3.0, 3.0];
        for (distance, expected) in [
            (-3.1, 0.0),
            (-3.0, 3.0),
            (-2.1, 3.0),
            (-2.0, 2.0),
            (-1.1, 2.0),
            (-1.0, 1.0),
            (0.0, 1.0),
            (1.0, 1.0),
            (1.1, 2.0),
            (2.0, 2.0),
            (2.1, 3.0),
            (3.0, 3.0),
            (3.1, 0.0),
        ] {
            let mut args = vec![100.0 + distance, 100.0];
            args.extend(bounds);
            assert_eq!(
                execute("Judge", &args).unwrap(),
                expected,
                "distance {distance}"
            );
        }
    }

    #[test]
    fn judge_simple_matches_judge_with_symmetric_windows() {
        for (distance, expected) in [
            (-3.1, 0.0),
            (-3.0, 3.0),
            (-2.0, 2.0),
            (-1.0, 1.0),
            (0.0, 1.0),
            (1.0, 1.0),
            (2.0, 2.0),
            (3.0, 3.0),
            (3.1, 0.0),
        ] {
            assert_eq!(
                execute("JudgeSimple", &[distance, 0.0, 1.0, 2.0, 3.0]).unwrap(),
                expected
            );
            assert_eq!(
                execute("Judge", &[distance, 0.0, -1.0, 1.0, -2.0, 2.0, -3.0, 3.0]).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn judgment_functions_evaluate_each_argument_once_from_left_to_right() {
        for (name, argument_count) in [("Judge", 8), ("JudgeSimple", 5)] {
            let mut nodes = Vec::new();
            for value in 0..argument_count {
                nodes.push(json!({"value": value as f64}));
                nodes.push(json!({"func": "DebugLog", "args": [nodes.len() - 1]}));
            }
            let args = (0..argument_count)
                .map(|value| value * 2 + 1)
                .collect::<Vec<_>>();
            nodes.push(json!({"func": name, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            vm.execute(nodes.len() - 1).unwrap();
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    events if events.len() == argument_count
                        && events.iter().enumerate().all(|(index, event)| matches!(
                            event,
                            DebugEvent::Log { value, .. } if *value == index as f64
                        ))
                ),
                "{name} must evaluate each argument once from left to right"
            );
        }
    }

    #[test]
    fn judgment_functions_reject_missing_arguments_and_ignore_surplus_arguments() {
        let values = [0.0, -1.0, 1.0, -2.0, 2.0, -3.0, 3.0, -4.0];
        for (name, expected_count) in [("Judge", 8), ("JudgeSimple", 5)] {
            let error = format!(
                "{:#}",
                execute(name, &values[..expected_count - 1]).unwrap_err()
            );
            assert!(
                error.contains(&format!(
                    "{name} requires exactly {expected_count} arguments"
                )),
                "{error}"
            );

            // A surplus DebugLog operand past the count never runs, so the result
            // and the log match the exact-count call.
            let run = |surplus: bool| {
                let mut nodes = values[..expected_count]
                    .iter()
                    .map(|value| json!({"value": value}))
                    .collect::<Vec<_>>();
                let mut args = (0..expected_count).collect::<Vec<_>>();
                if surplus {
                    nodes.push(json!({"value": 9.0}));
                    nodes.push(json!({"func": "DebugLog", "args": [expected_count]}));
                    args.push(expected_count + 1);
                }
                nodes.push(json!({"func": name, "args": args}));
                let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(nodes.len() - 1).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(true), run(false), "{name} surplus operand");
            assert_eq!(run(true).1, 0, "{name} must not run a surplus operand");
        }
    }
}

#[cfg(test)]
mod watch_jump_loop_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn unmatched_branch_results_return_zero_without_running_another_branch() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.5}, {"value": 42.0}, {"func": "DebugLog", "args": [1]},
            {"value": 123.0}, {"func": "JumpLoop", "args": [0, 2, 3]},
            {"value": 0.0}, {"func": "Divide", "args": [5, 5]},
            {"func": "JumpLoop", "args": [6, 2, 3]},
            {"value": 1.0}, {"func": "Divide", "args": [8, 5]},
            {"func": "JumpLoop", "args": [9, 2, 3]},
            {"value": -1.0}, {"func": "Divide", "args": [11, 5]},
            {"func": "JumpLoop", "args": [12, 2, 3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        for entry in [4, 7, 10, 13] {
            assert_eq!(vm.execute(entry).unwrap(), 0.0, "entry {entry}");
            assert!(
                vm.debug_events.is_empty(),
                "an unmatched branch result must not execute the following branch"
            );
        }
    }
}

#[cfg(test)]
mod watch_block_break_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn block_returns_body_value_and_break_unwinds_one_nested_block() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 7.0},
            {"func": "Break", "args": [0, 1]},
            {"func": "Block", "args": [2]},
            {"value": 2.0}, {"func": "Add", "args": [3, 4]},
            {"func": "Block", "args": [5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(6).unwrap(), 9.0);
    }

    #[test]
    fn break_count_unwinds_requested_nested_blocks_and_skips_later_operands() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0}, {"value": 77.0},
            {"func": "Break", "args": [0, 1]},
            {"func": "Block", "args": [2]},
            {"value": 99.0}, {"func": "DebugLog", "args": [4]},
            {"func": "Add", "args": [3, 5]},
            {"func": "Block", "args": [6]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(7).unwrap(), 77.0);
        assert!(
            vm.debug_events.is_empty(),
            "Break must stop evaluation of later arguments before the target block unwinds"
        );
    }

    #[test]
    fn break_aborts_side_effects_in_the_function_it_unwinds_through() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2000.0}, {"value": 0.0},
            {"value": 1.0}, {"value": 11.0},
            {"func": "Break", "args": [2, 3]},
            {"func": "Set", "args": [0, 1, 4]},
            {"func": "Block", "args": [5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(2000, 0, 5.0);

        assert_eq!(vm.execute(6).unwrap(), 11.0);
        assert_eq!(
            vm.memory.get(2000, 0),
            5.0,
            "Set must not commit after Break aborts its value argument"
        );
    }

    #[test]
    fn break_unwinds_through_jump_loop_and_restores_loop_trace() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 55.0},
            {"func": "Break", "args": [0, 1]},
            {"func": "JumpLoop", "args": [2]},
            {"func": "Block", "args": [3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(4).unwrap(), 55.0);
        assert!(
            vm.loop_trace.is_empty(),
            "Break must pop the JumpLoop frame"
        );
    }

    #[test]
    fn break_leaves_the_block_around_a_loop_from_its_condition_or_body() {
        let while_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 31.0}, {"func": "Break", "args": [0, 1]},
            {"func": "DebugPause", "args": []},
            {"func": "While", "args": [2, 3]},
            {"func": "Block", "args": [4]}
        ]))
        .unwrap();
        let mut while_vm = WatchVm::new(&while_nodes);

        assert_eq!(while_vm.execute(5).unwrap(), 31.0);
        assert!(while_vm.debug_events.is_empty());

        let do_while_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 47.0}, {"func": "Break", "args": [0, 1]},
            {"func": "DebugLog", "args": [1]},
            {"func": "DoWhile", "args": [3, 2]},
            {"func": "Block", "args": [4]}
        ]))
        .unwrap();
        let mut do_while_vm = WatchVm::new(&do_while_nodes);

        assert_eq!(do_while_vm.execute(5).unwrap(), 47.0);
        assert!(matches!(
            do_while_vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 47.0
        ));
    }

    #[test]
    fn block_restores_depth_when_its_body_returns_an_error() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"func": "Break", "args": [0]},
            {"func": "Block", "args": [1]},
            {"value": 1.0}, {"value": 42.0},
            {"func": "Break", "args": [3, 4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert!(vm.execute(2).is_err(), "the malformed body must fail");
        assert_eq!(
            vm.execute(5).unwrap(),
            42.0,
            "a failed Block body must not leak its depth: this Break leaves nothing"
        );
    }

    #[test]
    fn break_evaluates_count_then_value_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 10.0}, {"func": "DebugLog", "args": [1]},
            {"func": "Add", "args": [0, 2]},
            {"value": 42.0}, {"value": 99.0}, {"func": "DebugLog", "args": [5]},
            {"func": "Add", "args": [4, 6]},
            {"func": "Break", "args": [3, 7]},
            {"func": "Block", "args": [8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(9).unwrap(), 42.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [
                DebugEvent::Log { value: first, .. },
                DebugEvent::Log { value: second, .. }
            ] if *first == 10.0 && *second == 99.0
        ));
    }

    #[test]
    fn break_rejects_missing_arguments_and_ignores_surplus_arguments() {
        for args in [&[][..], &[0][..]] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                {"func": "Break", "args": args}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(3).unwrap_err();
            assert!(
                format!("{error:#}").contains("Break requires a block count and return value"),
                "Break must reject {} arguments",
                args.len()
            );
        }

        // A surplus DebugLog operand past the two-operand count never runs, so the
        // result and the log match the exact-count call.
        let run = |args: Vec<usize>| {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                {"func": "Break", "args": args},
                {"func": "DebugLog", "args": [2]},
                {"func": "Block", "args": [3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            let result = vm.execute(5).unwrap();
            (result, vm.debug_events.len())
        };
        assert_eq!(run(vec![0, 1, 4]), run(vec![0, 1]));
        assert_eq!(run(vec![0, 1, 4]).1, 0);
    }
}
