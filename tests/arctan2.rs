// Expected values are written out as numbers on purpose.
#![allow(clippy::approx_constant)]

use renderer::{runtime::WatchVm, watch::EngineNode};

fn eval_arctan2(y: f64, x: f64) -> f64 {
    let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
        {"value": y},
        {"value": x},
        {"func": "Arctan2", "args": [0, 1]}
    ]))
    .unwrap();
    WatchVm::new(&nodes).execute(2).unwrap()
}

fn assert_close(actual: f64, expected: f64) {
    let expected = f64::from(expected as f32);
    assert!(
        (actual - expected).abs() <= 1e-12,
        "expected binary32 result {expected}, got {actual}"
    );
}

#[test]
fn arctan2_uses_sonolus_y_then_x_argument_order_across_axes_and_quadrants() {
    // Binary32 results of the Testing VM's atan2 (tests/reference_vm/float_math.rs).
    // The pi/4 and 3pi/4 cases differ from the std constants in the last bit.
    let cases = [
        (1.0, 0.0, f64::from(1.570_796_4_f32)),
        (0.0, 1.0, 0.0),
        (-1.0, 0.0, f64::from(-1.570_796_4_f32)),
        (0.0, -1.0, f64::from(3.141_592_7_f32)),
        (1.0, 1.0, f64::from(0.785_398_1_f32)),
        (1.0, -1.0, f64::from(2.356_194_5_f32)),
        (-1.0, -1.0, f64::from(-2.356_194_5_f32)),
        (-1.0, 1.0, f64::from(-0.785_398_1_f32)),
    ];

    for (y, x, expected) in cases {
        assert_close(eval_arctan2(y, x), expected);
    }
}

#[test]
fn arctan2_matches_the_oracle_fixture_in_execution_order() {
    let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
        {"value": 1}, {"value": 0}, {"func": "Arctan2", "args": [0, 1]},
        {"func": "DebugLog", "args": [2]},
        {"value": 0}, {"value": 1}, {"func": "Arctan2", "args": [4, 5]},
        {"func": "DebugLog", "args": [6]},
        {"value": -1}, {"value": 0}, {"func": "Arctan2", "args": [8, 9]},
        {"func": "DebugLog", "args": [10]},
        {"value": 0}, {"value": -1}, {"func": "Arctan2", "args": [12, 13]},
        {"func": "DebugLog", "args": [14]},
        {"value": 0}, {"value": 0}, {"func": "Arctan2", "args": [16, 17]},
        {"func": "DebugLog", "args": [18]},
        {"func": "Execute", "args": [3, 7, 11, 15, 19]}
    ]))
    .unwrap();

    let mut vm = WatchVm::new(&nodes);
    vm.execute(20).unwrap();
    let values: Vec<f64> = vm
        .debug_events
        .iter()
        .filter_map(|event| match event {
            renderer::runtime::DebugEvent::Log { value, .. } => Some(*value),
            renderer::runtime::DebugEvent::Pause { .. } => None,
        })
        .collect();
    let expected = [
        std::f64::consts::FRAC_PI_2,
        0.0,
        -std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
        0.0,
    ];
    assert_eq!(values.len(), expected.len());
    for (actual, expected) in values.into_iter().zip(expected) {
        assert_close(actual, expected);
    }
}

#[test]
fn arctan2_rejects_too_few_arguments_and_ignores_surplus_arguments() {
    let one_argument: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
        {"value": 1}, {"func": "Arctan2", "args": [0]}
    ]))
    .unwrap();
    assert!(WatchVm::new(&one_argument).execute(1).is_err());

    // The surplus DebugLog (node 2) never runs: the result matches the exact
    // two-argument call and the log stays empty.
    let run = |args: &[usize]| {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value": 1}, {"value": 2},
            {"func": "DebugLog", "args": [0]},
            {"func": "Arctan2", "args": args}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        let result = vm.execute(3).unwrap();
        (result, vm.debug_events.len())
    };
    assert_eq!(run(&[0, 1, 2]), run(&[0, 1]));
    assert_eq!(run(&[0, 1, 2]).1, 0);
}
