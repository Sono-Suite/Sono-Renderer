/// Match Sonolus v1.1.5 `Instructions.RandomInteger.Interpret` (`0x2d4cfd0`):
/// `FCVTZS W9, S0; FMOV S1, +Inf; FCMP S0, S1; CSEL W1, 0x80000000, W9, EQ`.
pub(super) fn random_integer_bound(value: f64) -> i32 {
    let value = value as f32;
    if value == f32::INFINITY {
        i32::MIN
    } else if value.is_nan() {
        0
    } else {
        // Rust `f32 as i32` truncates toward zero and saturates to
        // `i32::MIN..=i32::MAX`, matching ARM64 `FCVTZS`.
        value as i32
    }
}

pub(super) fn stack_integer(value: f64) -> i32 {
    // The inspected Sonolus interpreter stores Stack values as binary32 and
    // converts them with ARM FCVTZS. That instruction truncates toward zero;
    // invalid/out-of-range inputs produce the signed integer indefinite value.
    let value = value as f32;
    if !value.is_finite() || value < i32::MIN as f32 || value >= 2_147_483_648.0_f32 {
        i32::MIN
    } else {
        value.trunc() as i32
    }
}

pub(super) fn approximate_operation_warning(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "Random" | "RandomInteger" => Some((
            "random",
            "Compatibility warning: This engine uses Random/RandomInteger. Sono-Renderer matches Sonolus v1.1.5 Unity.Mathematics.Random xorshift32 stepping, but uses a deterministic renderer seed instead of UnityEngine.Random.value.",
        )),
        "StackInit"
        | "StackEnter"
        | "StackLeave"
        | "StackGrow"
        | "StackPush"
        | "StackPop"
        | "StackGet"
        | "StackSet"
        | "StackGetFrame"
        | "StackSetFrame"
        | "StackGetPointer"
        | "StackSetPointer"
        | "StackGetFramePointer"
        | "StackSetFramePointer" => Some((
            "stack",
            "Compatibility warning: This engine uses stack operations. Sono-Renderer follows the archived Sonolus Android 1.1.4 Temporary Memory pointer ABI and bounds stack data to memory reserved for runtime use; other Sonolus versions and invalid memory accesses may differ.",
        )),
        _ => None,
    }
}

pub(super) fn stream_value(events: &[(f64, f64)], key: f64) -> f64 {
    if events.is_empty() {
        return 0.0;
    }
    if key <= events[0].0 {
        return events[0].1;
    }
    for pair in events.windows(2) {
        let (left_key, left_value) = pair[0];
        let (right_key, right_value) = pair[1];
        if key <= right_key {
            return left_value
                + (right_value - left_value) * ((key - left_key) / (right_key - left_key));
        }
    }
    events.last().map(|(_, value)| *value).unwrap_or(0.0)
}

pub(super) fn truth(value: bool) -> f64 {
    if value {
        1.0
    } else {
        0.0
    }
}

pub(super) fn trace_value(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else if value == f64::INFINITY {
        "+Infinity".to_owned()
    } else if value == f64::NEG_INFINITY {
        "-Infinity".to_owned()
    } else {
        value.to_string()
    }
}

pub(super) fn memory_origin_key(
    entity_id: Option<usize>,
    block: i64,
    slot: usize,
) -> (Option<usize>, i64, usize) {
    let owner = matches!(block, 4000 | 4001 | 4002)
        .then_some(entity_id)
        .flatten();
    (owner, block, slot)
}
