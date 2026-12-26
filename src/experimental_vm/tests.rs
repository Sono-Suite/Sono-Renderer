use super::bezier::cubic_bezier_sample;
use super::dispatch::validate_instruction_allowed_with_meta;
use super::*;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

#[test]
fn activation_matrix_all_combinations() {
    let cases = [
        (false, false, false, RuntimeMode::Strict),
        (false, false, true, RuntimeMode::Strict),
        (false, true, false, RuntimeMode::Strict),
        (false, true, true, RuntimeMode::Strict),
        (true, false, false, RuntimeMode::Strict),
        (true, false, true, RuntimeMode::Additive),
        (true, true, false, RuntimeMode::FullExperimental),
        (true, true, true, RuntimeMode::FullExperimental),
    ];
    for (gui, env, ext, expected) in cases {
        assert_eq!(
            resolve_runtime_mode(gui, env, ext),
            expected,
            "failed for ({gui}, {env}, {ext})"
        );
    }
}

#[test]
fn compiler_exclusion_and_unique_cache_namespaces() {
    assert!(RuntimeMode::Strict.allows_sono_gcc());
    assert!(RuntimeMode::Strict.allows_wasm_jit());
    assert!(!RuntimeMode::Strict.uses_fp64_memory());

    assert!(!RuntimeMode::Additive.allows_sono_gcc());
    assert!(!RuntimeMode::Additive.allows_wasm_jit());
    assert!(!RuntimeMode::Additive.uses_fp64_memory());

    assert!(!RuntimeMode::FullExperimental.allows_sono_gcc());
    assert!(!RuntimeMode::FullExperimental.allows_wasm_jit());
    assert!(RuntimeMode::FullExperimental.uses_fp64_memory());

    let namespaces: BTreeSet<&str> = [
        RuntimeMode::Strict.cache_namespace(),
        RuntimeMode::Additive.cache_namespace(),
        RuntimeMode::FullExperimental.cache_namespace(),
    ]
    .into_iter()
    .collect();
    assert_eq!(namespaces.len(), 3);
}

#[test]
fn registry_precedence_and_unknown_errors() {
    assert!(is_registered_experimental("Fma"));
    assert!(is_registered_experimental("BezierEase"));
    assert!(!is_registered_experimental("NoSuchOp"));
    assert!(graph_uses_experimental(["Add", "Multiply", "QuatSlerp"]));
    assert!(!graph_uses_experimental(["Add", "Multiply", "Sin"]));

    // Strict: only official allowed.
    assert!(validate_instruction_allowed("Add", RuntimeMode::Strict, true).is_ok());
    assert!(validate_instruction_allowed("Fma", RuntimeMode::Strict, false).is_err());
    assert!(validate_instruction_allowed("Bogus", RuntimeMode::Strict, false).is_err());

    // Additive: official takes precedence, Additive allowed, unknown rejected.
    assert!(validate_instruction_allowed("Add", RuntimeMode::Additive, true).is_ok());
    assert!(validate_instruction_allowed("Fma", RuntimeMode::Additive, true).is_ok());
    assert!(validate_instruction_allowed("Fma", RuntimeMode::Additive, false).is_ok());
    assert!(validate_instruction_allowed("Bogus", RuntimeMode::Additive, false).is_err());

    // FullExperimental: official and registered allowed, unknown rejected.
    assert!(validate_instruction_allowed("Add", RuntimeMode::FullExperimental, true).is_ok());
    assert!(validate_instruction_allowed("Fma", RuntimeMode::FullExperimental, false).is_ok());
    assert!(validate_instruction_allowed("Bogus", RuntimeMode::FullExperimental, false).is_err());
}

#[test]
fn fp64_and_int64_full_precision() {
    let mut mem = ExperimentalMemory::new();

    // Impossible in f32 (24-bit significand), exact in f64 (53-bit significand < 2^53).
    let huge = 1e15_f64;
    assert_eq!((huge as f32) + 1.0_f32 - (huge as f32), 0.0_f32);
    mem.set_f64(1, 0, huge).unwrap();
    let sum = mem.get_f64(1, 0) + 1.0 - huge;
    assert_eq!(sum, 1.0);

    // Impossible in f64 (which only has 53 bits of integer precision).
    let base = 1_i64 << 60;
    mem.set_i64(2, 0, base).unwrap();
    mem.set_i64(2, 1, base + 1).unwrap();
    assert_ne!(mem.get_i64(2, 0), mem.get_i64(2, 1));
    assert_eq!(mem.get_i64(2, 1) - mem.get_i64(2, 0), 1);

    // Full u64 range.
    mem.set_u64(3, 0, u64::MAX).unwrap();
    assert_eq!(mem.get_u64(3, 0), u64::MAX);
}

#[test]
fn scalar_math_and_angle_helpers() {
    assert_eq!(fma(2.0, 3.0, 4.0), 10.0);
    assert!((hypot(3.0, 4.0) - 5.0).abs() < 1e-12);
    assert_eq!(copysign(3.0, -0.0), -3.0);
    assert!(next_after(1.0, 2.0) > 1.0);
    assert!(is_nan(f64::NAN));
    assert!(is_finite(1.0) && !is_finite(f64::INFINITY));
    assert!(is_infinite(f64::NEG_INFINITY));
    assert!(sign_bit(-0.0) && !sign_bit(0.0));
    assert!((expm1(1e-12) - 1e-12).abs() < 1e-22);
    assert!((log1p(1e-12) - 1e-12).abs() < 1e-22);
    assert_eq!(log2(8.0), 3.0);
    assert_eq!(cbrt(-27.0), -3.0);
    assert_eq!(round_even(2.5), 2.0);
    assert_eq!(round_even(3.5), 4.0);
    assert_eq!(saturate(-0.5), 0.0);
    assert_eq!(saturate(1.5), 1.0);
    assert_eq!(smoothstep(0.0, 1.0, 0.5), 0.5);
    assert_eq!(smootherstep(0.0, 1.0, 0.5), 0.5);
    assert!((asinh(0.0)).abs() < 1e-15);
    assert!((acosh(1.0)).abs() < 1e-15);
    assert!((atanh(0.0)).abs() < 1e-15);
    assert_eq!(factorial(5), 120.0);
    assert_eq!(factorial(0), 1.0);
    assert!(factorial(-1).is_nan());
    assert!(factorial(171).is_infinite());
    assert_eq!(binomial(10, 3), 120.0);
    assert_eq!(gcd(48, 18), 6);
    assert_eq!(gcd(i64::MIN, 0), i64::MIN);
    assert_eq!(lcm(12, 18), 36);
    assert!((degrees_to_radians(180.0) - PI).abs() < 1e-12);
    assert!((radians_to_degrees(PI) - 180.0).abs() < 1e-12);
    assert!((wrap_angle(3.0 * PI) - (-PI)).abs() < 1e-12);
    assert!((angle_difference(3.0, -3.0) - (TAU - 6.0)).abs() < 1e-12);
    assert!((angle_lerp(0.0, PI / 2.0, 0.5) - PI / 4.0).abs() < 1e-12);
    assert_eq!(move_towards(0.0, 10.0, 3.0), 3.0);
    assert_eq!(move_towards(8.0, 10.0, 3.0), 10.0);
}

#[test]
fn bezier_ease_solves_x_t_and_supports_overshoot() {
    // Linear curve.
    assert!((bezier_ease(0.0, 0.0, 1.0, 1.0, 0.37) - 0.37).abs() < 1e-9);

    // Strong asymmetric curve: verify y(progress) != bezier_ease(progress).
    let (x1, y1, x2, y2, progress) = (0.1, 0.9, 0.2, 1.0, 0.25);
    let eased = bezier_ease(x1, y1, x2, y2, progress);
    let naive_y = cubic_bezier_sample(y1, y2, progress);
    assert!((eased - naive_y).abs() > 0.05);

    // Overshoot curve (y2 > 1.0): output should exceed 1.0 near progress=0.7.
    let overshoot = bezier_ease(0.34, 1.56, 0.64, 1.0, 0.7);
    assert!(overshoot > 1.0, "expected overshoot > 1.0, got {overshoot}");

    // de Casteljau matches cubic.
    let pts = [1.0, 3.0, -2.0, 5.0];
    assert!(
        (bezier_evaluate(&pts, 0.4).unwrap() - bezier_cubic(1.0, 3.0, -2.0, 5.0, 0.4)).abs()
            < 1e-12
    );
    assert!(bezier_evaluate(&[], 0.5).is_err());
}

#[test]
fn int64_and_bitwise_operations() {
    assert_eq!(int_add_wrapping(i64::MAX, 1), i64::MIN);
    assert!(int_add_checked(i64::MAX, 1).is_err());
    assert_eq!(int_add_saturating(i64::MAX, 10), i64::MAX);
    assert_eq!(int_sub_wrapping(i64::MIN, 1), i64::MAX);
    assert_eq!(int_mul_wrapping(i64::MAX, 2), -2);
    assert!(int_div_checked(10, 0).is_err());
    assert!(int_div_checked(i64::MIN, -1).is_err());
    assert_eq!(int_div_checked(10, 3).unwrap(), 3);
    assert!(int_rem_checked(10, 0).is_err());
    assert!(int_rem_checked(i64::MIN, -1).is_err());
    assert_eq!(int_rem_checked(10, 3).unwrap(), 1);
    assert_eq!(int_negate_wrapping(i64::MIN), i64::MIN);
    assert_eq!(int_abs_wrapping(i64::MIN), i64::MIN);
    assert_eq!(int_min(-5, 3), -5);
    assert_eq!(int_max(-5, 3), 3);
    assert_eq!(int_clamp(20, 0, 10), 10);

    assert_eq!(bit_and(0b1100, 0b1010), 0b1000);
    assert_eq!(bit_or(0b1100, 0b1010), 0b1110);
    assert_eq!(bit_xor(0b1100, 0b1010), 0b0110);
    assert_eq!(bit_not(0), u64::MAX);
    assert_eq!(shift_left(1, 63), 1_u64 << 63);
    assert_eq!(shift_left(1, 64), 0);
    assert_eq!(shift_right_arith(-8, 2), -2);
    assert_eq!(shift_right_arith(-8, 64), -1);
    assert_eq!(shift_right_unsigned(u64::MAX, 60), 0xF);
    assert_eq!(shift_right_unsigned(u64::MAX, 64), 0);
    assert_eq!(rotate_left(1_u64 << 63, 1), 1);
    assert_eq!(rotate_right(1, 1), 1_u64 << 63);
    assert_eq!(pop_count(0b101101), 4);
    assert_eq!(count_leading_zeros(1), 63);
    assert_eq!(count_trailing_zeros(8), 3);
}

#[test]
fn bulk_overlap_safety_reductions_sort_and_search() {
    let mut mem = ExperimentalMemory::new();
    for (i, v) in [1.0, 2.0, 3.0, 4.0, 5.0].into_iter().enumerate() {
        mem.set_f64(0, i, v).unwrap();
    }
    // Overlapping copy forward.
    mem.copy_f64_slice(0, 0, 0, 1, 4).unwrap();
    assert_eq!(
        (0..5).map(|i| mem.get_f64(0, i)).collect::<Vec<_>>(),
        vec![1.0, 1.0, 2.0, 3.0, 4.0]
    );

    // Bulk ops & reductions.
    bulk_fill(&mut mem, 1, 0, 2.0, 4).unwrap();
    bulk_add(&mut mem, 0, 0, 0, 0, 1, 0, 4).unwrap();
    assert_eq!(reduce_sum(&mut mem, 0, 0, 4).unwrap(), 15.0);
    assert_eq!(reduce_product(&mut mem, 1, 0, 4).unwrap(), 16.0);
    assert_eq!(reduce_min(&mut mem, 0, 0, 4).unwrap(), 3.0);
    assert_eq!(reduce_max(&mut mem, 0, 0, 4).unwrap(), 5.0);
    assert_eq!(reduce_mean(&mut mem, 0, 0, 4).unwrap(), 3.75);
    assert_eq!(reduce_argmin(&mut mem, 0, 0, 4).unwrap(), 0);
    assert_eq!(reduce_argmax(&mut mem, 0, 0, 4).unwrap(), 3);
    assert!((reduce_variance(&mut mem, 1, 0, 4).unwrap()).abs() < 1e-12);
    assert!((reduce_stddev(&mut mem, 1, 0, 4).unwrap()).abs() < 1e-12);

    // Prefix sum in-place.
    prefix_sum(&mut mem, 1, 0, 1, 0, 4).unwrap();
    assert_eq!(
        (0..4).map(|i| mem.get_f64(1, i)).collect::<Vec<_>>(),
        vec![2.0, 4.0, 6.0, 8.0]
    );

    // Reverse, sort, binary search.
    array_reverse(&mut mem, 1, 0, 4).unwrap();
    assert_eq!(
        (0..4).map(|i| mem.get_f64(1, i)).collect::<Vec<_>>(),
        vec![8.0, 6.0, 4.0, 2.0]
    );
    array_sort(&mut mem, 1, 0, 4).unwrap();
    assert_eq!(
        (0..4).map(|i| mem.get_f64(1, i)).collect::<Vec<_>>(),
        vec![2.0, 4.0, 6.0, 8.0]
    );
    assert_eq!(
        array_binary_search(&mut mem, 1, 0, 4, 6.0).unwrap(),
        Some(2)
    );
    assert_eq!(array_binary_search(&mut mem, 1, 0, 4, 5.0).unwrap(), None);
}

#[test]
fn fuel_budget_and_checkpoint_restore() {
    let mut mem = ExperimentalMemory::with_limits(4, 10);
    mem.set_f64(0, 0, 42.0).unwrap();
    mem.set_i64(0, 0, -7).unwrap();
    mem.consume_fuel(6).unwrap();
    let snap = mem.checkpoint();

    mem.set_f64(0, 0, 99.0).unwrap();
    mem.set_f64(0, 1, 1.0).unwrap();
    mem.set_f64(0, 2, 2.0).unwrap();
    // Allocation budget exceeded (4 entries already present).
    assert!(mem.set_f64(0, 3, 3.0).is_err());
    // Fuel limit exceeded (6 + 5 > 10), leaving fuel_used unchanged.
    assert!(mem.consume_fuel(5).is_err());
    assert_eq!(mem.fuel_used, 6);

    mem.restore(snap);
    assert_eq!(mem.get_f64(0, 0), 42.0);
    assert_eq!(mem.get_f64(0, 1), 0.0);
    assert_eq!(mem.get_i64(0, 0), -7);
    assert_eq!(mem.fuel_used, 6);
}

#[test]
fn vector_matrix_and_quaternion_identities() {
    let x = [1.0, 0.0, 0.0];
    let y = [0.0, 1.0, 0.0];
    let z = [0.0, 0.0, 1.0];
    assert_eq!(vec3_dot(x, y), 0.0);
    assert_eq!(vec3_cross(x, y), z);
    assert_eq!(vec3_len_sq([3.0, 4.0, 0.0]), 25.0);
    assert_eq!(vec3_len([3.0, 4.0, 0.0]), 5.0);
    assert_eq!(vec3_normalize([0.0, 5.0, 0.0]), y);
    assert_eq!(vec3_distance(x, y), 2.0_f64.sqrt());

    let id = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let m = [
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0,
    ];
    assert_eq!(mat4_mul(id, m), m);
    assert_eq!(mat4_mul(m, id), m);
    assert_eq!(mat4_transpose(mat4_transpose(m)), m);

    let qid = [0.0, 0.0, 0.0, 1.0];
    let qz90 = [0.0, 0.0, (PI / 4.0).sin(), (PI / 4.0).cos()];
    assert_eq!(quat_mul(qid, qz90), qz90);
    let half = quat_slerp(qid, qz90, 0.5);
    let expected = [0.0, 0.0, (PI / 8.0).sin(), (PI / 8.0).cos()];
    for i in 0..4 {
        assert!((half[i] - expected[i]).abs() < 1e-12);
    }
}

#[test]
fn zero_overlap_between_additive_registry_and_official_watch_ops() {
    for entry in registry() {
        if entry.category == InstructionCategory::Additive {
            let status = crate::runtime::watch_operation_implementation(entry.name);
            assert_eq!(
                status,
                crate::runtime::WatchOperationImplementation::Unknown,
                "Additive instruction `{}` collides with official Watch operation ({status:?})",
                entry.name
            );
        }
    }
}

#[test]
fn legacy_override_and_unimplemented_gating() {
    let legacy = ExperimentalInstructionMeta {
        name: "LegacyOp",
        category: InstructionCategory::Legacy,
        min_arity: 0,
        max_arity: Some(0),
        deterministic: true,
        implemented: true,
        description: "test legacy op",
    };
    assert!(validate_instruction_allowed_with_meta(
        "LegacyOp",
        RuntimeMode::Additive,
        false,
        Some(&legacy)
    )
    .is_err());
    assert!(validate_instruction_allowed_with_meta(
        "LegacyOp",
        RuntimeMode::FullExperimental,
        false,
        Some(&legacy)
    )
    .is_ok());

    let unimpl = ExperimentalInstructionMeta {
        name: "FutureAdditiveOp",
        category: InstructionCategory::Additive,
        min_arity: 0,
        max_arity: Some(0),
        deterministic: true,
        implemented: false,
        description: "unimplemented candidate",
    };
    assert!(validate_instruction_allowed_with_meta(
        "FutureAdditiveOp",
        RuntimeMode::Additive,
        false,
        Some(&unimpl)
    )
    .is_err());
    assert!(validate_instruction_allowed_with_meta(
        "FutureAdditiveOp",
        RuntimeMode::FullExperimental,
        false,
        Some(&unimpl)
    )
    .is_err());
    assert!(!graph_uses_implemented_experimental(["Add", "NoSuchOp"]));
    assert!(graph_uses_implemented_experimental(["Add", "Fma"]));
}

#[test]
fn bulk_fill_checks_budget_and_fuel_before_mutating() {
    let mut mem = ExperimentalMemory::with_limits(4, 3);
    assert!(bulk_fill(&mut mem, 0, 0, 7.0, 5).is_err());
    assert_eq!(mem.total_entries(), 0);
    assert_eq!(mem.fuel_used, 0);

    assert!(bulk_fill(&mut mem, 0, 0, 7.0, 4).is_err());
    assert_eq!(mem.total_entries(), 0);
    assert_eq!(mem.fuel_used, 0);

    bulk_fill(&mut mem, 0, 0, 7.0, 3).unwrap();
    assert_eq!(mem.total_entries(), 3);
    assert_eq!(mem.fuel_used, 3);
    for i in 0..3 {
        assert_eq!(mem.get_f64(0, i), 7.0);
    }
}

#[test]
fn typed_i64_and_u64_slice_helpers() {
    let mut mem = ExperimentalMemory::with_limits(6, 20);
    let ints = [i64::MIN, -1, 1_i64 << 60];
    let uints = [0_u64, 42, u64::MAX];

    mem.write_i64_slice(1, 0, &ints).unwrap();
    mem.write_u64_slice(2, 0, &uints).unwrap();
    assert_eq!(mem.read_i64_slice(1, 0, 3).unwrap(), ints);
    assert_eq!(mem.read_u64_slice(2, 0, 3).unwrap(), uints);

    // Budget exceeded (6 entries already present).
    assert!(mem.write_i64_slice(1, 3, &[9]).is_err());
    assert!(mem.write_u64_slice(2, 3, &[9]).is_err());
    // Fuel exceeded (used 12, remaining 8).
    assert!(mem.read_i64_slice(1, 0, 9).is_err());
    assert!(mem.read_u64_slice(2, 0, 9).is_err());
}

fn val_node(value: f64) -> crate::watch::EngineNode {
    crate::watch::EngineNode {
        value: Some(serde_json::json!(value)),
        func: None,
        args: Vec::new(),
        extra: BTreeMap::new(),
    }
}

fn func_node(name: &str, args: Vec<usize>) -> crate::watch::EngineNode {
    crate::watch::EngineNode {
        value: None,
        func: Some(name.to_owned()),
        args: args.into_iter().map(|i| serde_json::json!(i)).collect(),
        extra: BTreeMap::new(),
    }
}

fn run_watch_vm(nodes: &[crate::watch::EngineNode], mode: RuntimeMode) -> Result<f64> {
    let mut vm = crate::runtime::WatchVm::new(nodes);
    assert_eq!(vm.experimental_mode(), RuntimeMode::Strict);
    vm.set_experimental_mode(mode);
    assert_eq!(vm.experimental_mode(), mode);
    vm.execute(nodes.len() - 1)
}

#[test]
fn watch_vm_strict_rejects_experimental_scalar_ops() {
    let fma_nodes = vec![
        val_node(2.0),
        val_node(3.0),
        val_node(4.0),
        func_node("Fma", vec![0, 1, 2]),
    ];
    assert!(run_watch_vm(&fma_nodes, RuntimeMode::Strict).is_err());

    let bezier_nodes = vec![
        val_node(0.34),
        val_node(1.56),
        val_node(0.64),
        val_node(1.0),
        val_node(0.7),
        func_node("BezierEase", vec![0, 1, 2, 3, 4]),
    ];
    assert!(run_watch_vm(&bezier_nodes, RuntimeMode::Strict).is_err());

    let log2_nodes = vec![val_node(8.0), func_node("Log2", vec![0])];
    assert!(run_watch_vm(&log2_nodes, RuntimeMode::Strict).is_err());
}

#[test]
fn watch_vm_additive_executes_priority_a_scalar_and_bezier_ops() {
    let fma_nodes = vec![
        val_node(2.0),
        val_node(3.0),
        val_node(4.0),
        func_node("Fma", vec![0, 1, 2]),
    ];
    assert_eq!(
        run_watch_vm(&fma_nodes, RuntimeMode::Additive).unwrap(),
        10.0
    );

    let hypot_nodes = vec![val_node(3.0), val_node(4.0), func_node("Hypot", vec![0, 1])];
    assert!((run_watch_vm(&hypot_nodes, RuntimeMode::Additive).unwrap() - 5.0).abs() < 1e-12);

    let log2_nodes = vec![val_node(8.0), func_node("Log2", vec![0])];
    assert_eq!(
        run_watch_vm(&log2_nodes, RuntimeMode::Additive).unwrap(),
        3.0
    );

    let smooth_nodes = vec![
        val_node(0.0),
        val_node(1.0),
        val_node(0.5),
        func_node("Smoothstep", vec![0, 1, 2]),
    ];
    assert_eq!(
        run_watch_vm(&smooth_nodes, RuntimeMode::Additive).unwrap(),
        0.5
    );

    let bezier_nodes = vec![
        val_node(0.34),
        val_node(1.56),
        val_node(0.64),
        val_node(1.0),
        val_node(0.7),
        func_node("BezierEase", vec![0, 1, 2, 3, 4]),
    ];
    let expected_ease = bezier_ease(
        f64::from(0.34_f32),
        f64::from(1.56_f32),
        f64::from(0.64_f32),
        1.0,
        f64::from(0.7_f32),
    );
    let got_ease = run_watch_vm(&bezier_nodes, RuntimeMode::Additive).unwrap();
    assert_eq!(
        got_ease, expected_ease,
        "BezierEase must keep full FP64 result"
    );

    let next_after_nodes = vec![
        val_node(1.0),
        val_node(2.0),
        func_node("NextAfter", vec![0, 1]),
    ];
    let got_next = run_watch_vm(&next_after_nodes, RuntimeMode::Additive).unwrap();
    assert!(got_next > 1.0, "NextAfter must preserve FP64 precision");
    assert_eq!(got_next, next_after(1.0, 2.0));

    let gcd_nodes = vec![val_node(48.0), val_node(18.0), func_node("Gcd", vec![0, 1])];
    assert_eq!(
        run_watch_vm(&gcd_nodes, RuntimeMode::Additive).unwrap(),
        6.0
    );

    let lcm_nodes = vec![val_node(12.0), val_node(18.0), func_node("Lcm", vec![0, 1])];
    assert_eq!(
        run_watch_vm(&lcm_nodes, RuntimeMode::Additive).unwrap(),
        36.0
    );

    let eval_nodes = vec![
        val_node(1.0),
        val_node(3.0),
        val_node(-2.0),
        val_node(5.0),
        val_node(0.5),
        func_node("BezierEvaluate", vec![0, 1, 2, 3, 4]),
    ];
    let got_eval = run_watch_vm(&eval_nodes, RuntimeMode::Additive).unwrap();
    assert!((got_eval - bezier_cubic(1.0, 3.0, -2.0, 5.0, 0.5)).abs() < 1e-12);
}

#[test]
fn watch_vm_official_precedence_and_experimental_arity_errors() {
    let log_nodes = vec![val_node(std::f64::consts::E), func_node("Log", vec![0])];
    let strict_log = run_watch_vm(&log_nodes, RuntimeMode::Strict).unwrap();
    let additive_log = run_watch_vm(&log_nodes, RuntimeMode::Additive).unwrap();
    assert_eq!(strict_log, additive_log);
    assert!((additive_log - 1.0).abs() < 1e-6);

    let bad_fma = vec![val_node(2.0), val_node(3.0), func_node("Fma", vec![0, 1])];
    assert!(run_watch_vm(&bad_fma, RuntimeMode::Additive).is_err());

    let bad_bezier_eval = vec![val_node(0.5), func_node("BezierEvaluate", vec![0])];
    assert!(run_watch_vm(&bad_bezier_eval, RuntimeMode::Additive).is_err());

    assert!(eval_experimental_scalar_op("NoSuchOp", &[1.0]).is_none());
    assert!(eval_experimental_scalar_op("BulkAdd", &[]).is_none());
}

fn run_watch_vm_with_mem(
    nodes: &[crate::watch::EngineNode],
    mode: RuntimeMode,
    mem: ExperimentalMemory,
) -> (Result<f64>, ExperimentalMemory) {
    let mut vm = crate::runtime::WatchVm::new(nodes);
    vm.set_experimental_mode(mode);
    vm.set_experimental_memory(Some(Box::new(mem)));
    let res = vm.execute(nodes.len() - 1);
    let mem_out = *vm
        .take_experimental_memory()
        .expect("experimental memory returned");
    (res, mem_out)
}

#[test]
fn all_implemented_registry_ops_are_dispatched_disjointly() {
    let mut mem = ExperimentalMemory::new();
    let mut scalar_count = 0usize;
    let mut memory_count = 0usize;
    for entry in registry() {
        if !entry.implemented {
            continue;
        }
        let scalar = eval_experimental_scalar_op(entry.name, &[]).is_some();
        let memory = eval_experimental_memory_op(entry.name, &[], &mut mem).is_some();
        assert!(
            scalar ^ memory,
            "registry op `{}` must be handled by exactly one dispatcher (scalar={scalar}, memory={memory})",
            entry.name
        );
        if scalar {
            scalar_count += 1;
        } else {
            memory_count += 1;
        }
    }
    assert_eq!(scalar_count, 62);
    assert_eq!(memory_count, 29);
    assert_eq!(scalar_count + memory_count, registry().len());
}

#[test]
fn watch_vm_strict_rejects_int_bulk_and_vec_mat_quat_ops() {
    let bit_nodes = vec![
        val_node(0b1100 as f64),
        val_node(0b1010 as f64),
        func_node("BitAnd", vec![0, 1]),
    ];
    assert!(run_watch_vm(&bit_nodes, RuntimeMode::Strict).is_err());

    let bulk_nodes = vec![
        val_node(0.0),
        val_node(0.0),
        val_node(3.0),
        val_node(4.0),
        func_node("BulkFill", vec![0, 1, 2, 3]),
    ];
    assert!(run_watch_vm(&bulk_nodes, RuntimeMode::Strict).is_err());

    let dot_nodes = vec![
        val_node(1.0),
        val_node(2.0),
        val_node(3.0),
        val_node(4.0),
        val_node(5.0),
        val_node(6.0),
        func_node("Vec3Dot", vec![0, 1, 2, 3, 4, 5]),
    ];
    assert!(run_watch_vm(&dot_nodes, RuntimeMode::Strict).is_err());
}

#[test]
fn watch_vm_additive_executes_int64_and_bitwise_ops() {
    let cases: &[(&str, Vec<f64>, f64)] = &[
        ("IntAddWrapping", vec![10.0, 25.0], 35.0),
        ("IntAddChecked", vec![10.0, 25.0], 35.0),
        ("IntAddSaturating", vec![10.0, -4.0], 6.0),
        ("IntSubWrapping", vec![10.0, 14.0], -4.0),
        ("IntMulWrapping", vec![6.0, 7.0], 42.0),
        ("IntDivChecked", vec![10.0, 3.0], 3.0),
        ("IntRemChecked", vec![10.0, 3.0], 1.0),
        ("IntNegateWrapping", vec![5.0], -5.0),
        ("IntAbsWrapping", vec![-9.0], 9.0),
        ("IntMin", vec![-5.0, 3.0], -5.0),
        ("IntMax", vec![-5.0, 3.0], 3.0),
        ("IntClamp", vec![20.0, 0.0, 10.0], 10.0),
        ("BitAnd", vec![0b1100 as f64, 0b1010 as f64], 0b1000 as f64),
        ("BitOr", vec![0b1100 as f64, 0b1010 as f64], 0b1110 as f64),
        ("BitXor", vec![0b1100 as f64, 0b1010 as f64], 0b0110 as f64),
        ("ShiftLeft", vec![1.0, 5.0], 32.0),
        ("ShiftRightArith", vec![-8.0, 2.0], -2.0),
        ("ShiftRightUnsigned", vec![32.0, 3.0], 4.0),
        ("PopCount", vec![0b101101 as f64], 4.0),
        ("CountLeadingZeros", vec![1.0], 63.0),
        ("CountTrailingZeros", vec![8.0], 3.0),
    ];
    for (op, args, expected) in cases {
        let mut nodes: Vec<_> = args.iter().map(|&v| val_node(v)).collect();
        let arg_indices: Vec<_> = (0..args.len()).collect();
        nodes.push(func_node(op, arg_indices));
        let got = run_watch_vm(&nodes, RuntimeMode::Additive)
            .unwrap_or_else(|e| panic!("{op} failed: {e}"));
        assert_eq!(got, *expected, "unexpected result for {op}");
    }

    // Checked division by zero must error.
    let div_zero = vec![
        val_node(10.0),
        val_node(0.0),
        func_node("IntDivChecked", vec![0, 1]),
    ];
    assert!(run_watch_vm(&div_zero, RuntimeMode::Additive).is_err());

    // Rotate / BitNot sanity via direct scalar dispatch (preserves full u64 precision).
    assert_eq!(
        eval_experimental_scalar_op("BitNot", &[0.0])
            .unwrap()
            .unwrap(),
        u64::MAX as f64
    );
    assert_eq!(
        eval_experimental_scalar_op("RotateLeft", &[(1_u64 << 63) as f64, 1.0])
            .unwrap()
            .unwrap(),
        1.0
    );
    assert_eq!(
        eval_experimental_scalar_op("RotateRight", &[1.0, 1.0])
            .unwrap()
            .unwrap(),
        (1_u64 << 63) as f64
    );
}

#[test]
fn watch_vm_additive_executes_bulk_reductions_and_array_ops() {
    let mut mem = ExperimentalMemory::new();
    for (i, v) in [4.0, 1.0, 3.0, 2.0].into_iter().enumerate() {
        mem.set_f64(0, i, v).unwrap();
    }

    // Missing ExperimentalMemory must fail cleanly.
    let fill_nodes = vec![
        val_node(1.0),
        val_node(0.0),
        val_node(2.0),
        val_node(4.0),
        func_node("BulkFill", vec![0, 1, 2, 3]),
    ];
    assert!(run_watch_vm(&fill_nodes, RuntimeMode::Additive).is_err());

    // BulkFill block 1 [0..4] with 2.0.
    let (res, mem) = run_watch_vm_with_mem(&fill_nodes, RuntimeMode::Additive, mem);
    assert_eq!(res.unwrap(), 4.0);

    // BulkAdd block 2 [0..4] = block 0 [0..4] + block 1 [0..4].
    let add_nodes = vec![
        val_node(2.0),
        val_node(0.0),
        val_node(0.0),
        val_node(0.0),
        val_node(1.0),
        val_node(0.0),
        val_node(4.0),
        func_node("BulkAdd", vec![0, 1, 2, 3, 4, 5, 6]),
    ];
    let (res, mem) = run_watch_vm_with_mem(&add_nodes, RuntimeMode::Additive, mem);
    assert_eq!(res.unwrap(), 4.0);

    // ReduceSum on block 2 [0..4] -> (6 + 3 + 5 + 4) = 18.0.
    let sum_nodes = vec![
        val_node(2.0),
        val_node(0.0),
        val_node(4.0),
        func_node("ReduceSum", vec![0, 1, 2]),
    ];
    let (res, mem) = run_watch_vm_with_mem(&sum_nodes, RuntimeMode::Additive, mem);
    assert_eq!(res.unwrap(), 18.0);

    // ArraySort on block 2 [0..4] -> [3, 4, 5, 6].
    let sort_nodes = vec![
        val_node(2.0),
        val_node(0.0),
        val_node(4.0),
        func_node("ArraySort", vec![0, 1, 2]),
    ];
    let (res, mem) = run_watch_vm_with_mem(&sort_nodes, RuntimeMode::Additive, mem);
    assert_eq!(res.unwrap(), 4.0);
    assert_eq!(
        (0..4).map(|i| mem.get_f64(2, i)).collect::<Vec<_>>(),
        vec![3.0, 4.0, 5.0, 6.0]
    );

    // ArrayBinarySearch for 5.0 -> index 2; for 9.0 -> -1.0.
    let search_hit = vec![
        val_node(2.0),
        val_node(0.0),
        val_node(4.0),
        val_node(5.0),
        func_node("ArrayBinarySearch", vec![0, 1, 2, 3]),
    ];
    let (res, mem) = run_watch_vm_with_mem(&search_hit, RuntimeMode::Additive, mem);
    assert_eq!(res.unwrap(), 2.0);

    let search_miss = vec![
        val_node(2.0),
        val_node(0.0),
        val_node(4.0),
        val_node(9.0),
        func_node("ArrayBinarySearch", vec![0, 1, 2, 3]),
    ];
    let (res, mem) = run_watch_vm_with_mem(&search_miss, RuntimeMode::Additive, mem);
    assert_eq!(res.unwrap(), -1.0);
    assert!(mem.fuel_used > 0);
}

#[test]
fn watch_vm_additive_executes_vec_mat_and_quat_ops() {
    // Stateless scalar vector ops.
    let dot_nodes = vec![
        val_node(1.0),
        val_node(2.0),
        val_node(3.0),
        val_node(4.0),
        val_node(5.0),
        val_node(6.0),
        func_node("Vec3Dot", vec![0, 1, 2, 3, 4, 5]),
    ];
    assert_eq!(
        run_watch_vm(&dot_nodes, RuntimeMode::Additive).unwrap(),
        32.0
    );

    let len_nodes = vec![
        val_node(3.0),
        val_node(4.0),
        val_node(0.0),
        func_node("Vec3Len", vec![0, 1, 2]),
    ];
    assert_eq!(
        run_watch_vm(&len_nodes, RuntimeMode::Additive).unwrap(),
        5.0
    );

    // Multi-component memory-backed ops.
    let mem = ExperimentalMemory::new();
    let cross_nodes = vec![
        val_node(5.0),
        val_node(0.0),
        val_node(1.0),
        val_node(0.0),
        val_node(0.0),
        val_node(0.0),
        val_node(1.0),
        val_node(0.0),
        func_node("Vec3Cross", vec![0, 1, 2, 3, 4, 5, 6, 7]),
    ];
    let (res, mem) = run_watch_vm_with_mem(&cross_nodes, RuntimeMode::Additive, mem);
    assert_eq!(res.unwrap(), 0.0);
    assert_eq!(
        (0..3).map(|i| mem.get_f64(5, i)).collect::<Vec<_>>(),
        vec![0.0, 0.0, 1.0]
    );

    let mut slerp_args = vec![
        6.0,
        0.0, // dst_block, dst_start
        0.0,
        0.0,
        0.0,
        1.0, // q_id
        0.0,
        0.0,
        (PI / 4.0).sin(),
        (PI / 4.0).cos(), // q_z90
        0.5,              // t
    ];
    let mut slerp_nodes: Vec<_> = slerp_args.drain(..).map(val_node).collect();
    slerp_nodes.push(func_node("QuatSlerp", (0..11).collect()));
    let (res, mem) = run_watch_vm_with_mem(&slerp_nodes, RuntimeMode::Additive, mem);
    assert_eq!(res.unwrap(), 0.0);
    let expected_q = quat_slerp(
        [0.0, 0.0, 0.0, 1.0],
        [
            0.0,
            0.0,
            f64::from(((PI / 4.0).sin()) as f32),
            f64::from(((PI / 4.0).cos()) as f32),
        ],
        0.5,
    );
    for (i, exp) in expected_q.into_iter().enumerate() {
        assert!((mem.get_f64(6, i) - exp).abs() < 1e-12);
    }

    // Mat4Transpose identity/row->col check via eval_experimental_memory_op.
    let mut mem2 = ExperimentalMemory::new();
    let mut m_args = vec![0.0, 0.0];
    for i in 1..=16 {
        m_args.push(i as f64);
    }
    assert_eq!(
        eval_experimental_memory_op("Mat4Transpose", &m_args, &mut mem2)
            .unwrap()
            .unwrap(),
        1.0
    );
    assert_eq!(mem2.get_f64(0, 1), 5.0);
    assert_eq!(mem2.get_f64(0, 4), 2.0);
}
