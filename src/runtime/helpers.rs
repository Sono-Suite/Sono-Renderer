use crate::watch_numeric::{single_add, single_divide, single_multiply, single_subtract};

/// Match Sonolus v1.1.5 `RandomInteger` bound conversion:
/// `+Inf` selects `0x80000000`; other values use a saturating truncation.
pub(super) fn random_integer_bound(value: f64) -> i32 {
    let value = value as f32;
    if value == f32::INFINITY {
        i32::MIN
    } else if value.is_nan() {
        0
    } else {
        // Rust `f32 as i32` truncates toward zero and saturates to
        // `i32::MIN..=i32::MAX`, matching a saturating float-to-integer conversion.
        value as i32
    }
}

pub(super) fn approximate_operation_warning(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "Random" | "RandomInteger" => Some((
            "random",
            "Compatibility warning: This engine uses Random/RandomInteger. Sono-Renderer matches Sonolus v1.1.5 xorshift32 stepping, but uses a deterministic renderer seed instead of a per-run random seed.",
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

/// Index of the last key at or before `key`; none for a NaN query.
pub(super) fn last_key_at_or_before(events: &[(f64, f64)], key: f64) -> Option<usize> {
    events.iter().rposition(|&(k, _)| k <= key)
}

/// Linear interpolation in binary32; before the first key (or NaN) the first value.
pub(super) fn stream_value(events: &[(f64, f64)], key: f64) -> f64 {
    let Some(&(_, first)) = events.first() else {
        return 0.0;
    };
    let Some(index) = last_key_at_or_before(events, key) else {
        return first;
    };
    let (start, from) = events[index];
    let Some(&(end, to)) = events.get(index + 1) else {
        return from;
    };
    if start == key {
        return from;
    }
    let t = single_divide(single_subtract(key, start), single_subtract(end, start));
    single_add(from, single_multiply(t, single_subtract(to, from)))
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

/// The resource a Single id names: fractional, negative and non-finite ids
/// name none.
pub(super) fn resource_id(value: f64) -> Option<u32> {
    let id = value as f32;
    (id >= 0.0 && id.fract() == 0.0 && f64::from(id) <= f64::from(u32::MAX)).then_some(id as u32)
}

/// The archetype `Spawn` names, if any. `count` is the level's archetype count.
pub(super) fn spawn_archetype(value: f64, count: Option<usize>) -> Option<i64> {
    let id = value as f32;
    let whole = id >= 0.0 && id < i32::MAX as f32 && id.fract() == 0.0;
    let id = id as i64;
    (whole && count.is_none_or(|count| id < count as i64)).then_some(id)
}
