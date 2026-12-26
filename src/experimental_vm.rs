//! Isolated, `wasm32`-compatible Experimental VM foundation module.
//!
//! This module is intentionally decoupled from the strict Sonolus 1.1.5 Watch
//! runtime (`src/runtime.rs`), `src/sono_gcc.rs`, and the browser Watch-to-WASM
//! JIT. It provides:
//!
//! 1. The runtime mode activation matrix (`Strict`, `Additive`, `FullExperimental`).
//! 2. The experimental instruction registry and precedence validation rules.
//! 3. `ExperimentalMemory` with genuine `f64`, `i64`, and `u64` storage, entry
//!    budgets, fuel accounting, and snapshot/restore checkpoints.
//! 4. Pure FP64 and genuine 64-bit integer Priority A core operations shared
//!    across desktop and `wasm32`.

use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

// ---------------------------------------------------------------------------
// 1. Runtime mode activation matrix
// ---------------------------------------------------------------------------

/// Environment variable that enables `FullExperimental` overrides when GUI
/// experimental mode is also enabled.
pub const ENV_EXTENDED_OVERRIDES: &str = "SONO_EXTENDED_OVERRIDES";

/// Active execution mode for a Watch graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuntimeMode {
    /// Strict Sonolus 1.1.5 Watch semantics; eligible for `sono_gcc` and WASM JIT.
    Strict,
    /// Official Sonolus semantics take precedence; registered `Additive`
    /// instructions are permitted via the experimental VM.
    Additive,
    /// Full experimental mode: both `Additive` and `Override` instructions are
    /// permitted and FP64 memory semantics are active.
    FullExperimental,
}

/// Resolves the effective [`RuntimeMode`] from the three activation inputs.
///
/// Activation matrix:
/// - `(false, _, _)` => [`RuntimeMode::Strict`]
/// - `(true, false, false)` => [`RuntimeMode::Strict`]
/// - `(true, false, true)` => [`RuntimeMode::Additive`]
/// - `(true, true, _)` => [`RuntimeMode::FullExperimental`]
pub fn resolve_runtime_mode(
    gui_enabled: bool,
    env_overrides_enabled: bool,
    graph_uses_extended: bool,
) -> RuntimeMode {
    match (gui_enabled, env_overrides_enabled, graph_uses_extended) {
        (false, false, _) | (false, true, _) => RuntimeMode::Strict,
        (true, false, false) => RuntimeMode::Strict,
        (true, false, true) => RuntimeMode::Additive,
        (true, true, _) => RuntimeMode::FullExperimental,
    }
}

/// Returns `true` when `SONO_EXTENDED_OVERRIDES=1` on native targets.
/// Always returns `false` on `wasm32`.
pub fn env_overrides_enabled() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var(ENV_EXTENDED_OVERRIDES).as_deref() == Ok("1")
    }
}

impl RuntimeMode {
    /// Returns `true` if `sono_gcc` compiled execution is allowed.
    /// Only [`RuntimeMode::Strict`] is eligible.
    pub fn allows_sono_gcc(&self) -> bool {
        matches!(self, RuntimeMode::Strict)
    }

    /// Returns `true` if the browser Watch-to-WASM JIT is allowed.
    /// Only [`RuntimeMode::Strict`] is eligible.
    pub fn allows_wasm_jit(&self) -> bool {
        matches!(self, RuntimeMode::Strict)
    }

    /// Returns a unique cache namespace string per mode so compiled artifacts
    /// can never be reused across modes.
    pub fn cache_namespace(&self) -> &'static str {
        match self {
            RuntimeMode::Strict => "strict",
            RuntimeMode::Additive => "additive",
            RuntimeMode::FullExperimental => "full_experimental",
        }
    }

    /// Returns `true` if FP64 memory semantics are active.
    pub fn uses_fp64_memory(&self) -> bool {
        matches!(self, RuntimeMode::FullExperimental)
    }
}

// ---------------------------------------------------------------------------
// 2. Instruction registry & precedence
// ---------------------------------------------------------------------------

/// Classification of an instruction for precedence and mode gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstructionCategory {
    Official,
    Legacy,
    Additive,
    Override,
}

/// Metadata entry for an instruction in the experimental VM registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExperimentalInstructionMeta {
    pub name: &'static str,
    pub category: InstructionCategory,
    pub min_arity: usize,
    pub max_arity: Option<usize>,
    pub deterministic: bool,
    /// `true` when this build provides an execution implementation for the instruction.
    /// Unimplemented candidate entries must NOT trigger `RuntimeMode::Additive`.
    pub implemented: bool,
    pub description: &'static str,
}

const fn meta(
    name: &'static str,
    category: InstructionCategory,
    min_arity: usize,
    max_arity: Option<usize>,
    description: &'static str,
) -> ExperimentalInstructionMeta {
    ExperimentalInstructionMeta {
        name,
        category,
        min_arity,
        max_arity,
        deterministic: true,
        implemented: true,
        description,
    }
}

static INSTRUCTION_REGISTRY: &[ExperimentalInstructionMeta] = &[
    // Extended scalar math
    meta(
        "Fma",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Fused multiply-add (a * b + c) in FP64",
    ),
    meta(
        "Hypot",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Euclidean distance sqrt(x^2 + y^2) without intermediate overflow",
    ),
    meta(
        "CopySign",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Copies sign bit of y onto magnitude of x",
    ),
    meta(
        "NextAfter",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Next representable f64 from x toward y",
    ),
    meta(
        "IsNaN",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Returns 1 if x is NaN, else 0",
    ),
    meta(
        "IsFinite",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Returns 1 if x is finite, else 0",
    ),
    meta(
        "IsInfinite",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Returns 1 if x is +/-infinity, else 0",
    ),
    meta(
        "SignBit",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Returns 1 if the sign bit of x is negative, else 0",
    ),
    meta(
        "Expm1",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Accurate exp(x) - 1 near zero",
    ),
    meta(
        "Log1p",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Accurate ln(1 + x) near zero",
    ),
    meta(
        "Log2",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Base-2 logarithm",
    ),
    meta(
        "Cbrt",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Cube root",
    ),
    meta(
        "RoundEven",
        InstructionCategory::Additive,
        1,
        Some(1),
        "IEEE 754 round-to-nearest ties-to-even",
    ),
    meta(
        "Saturate",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Clamps x to [0, 1]",
    ),
    meta(
        "Smoothstep",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Cubic Hermite smoothstep interpolation",
    ),
    meta(
        "Smootherstep",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Quintic smoothstep interpolation",
    ),
    meta(
        "Asinh",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Inverse hyperbolic sine",
    ),
    meta(
        "Acosh",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Inverse hyperbolic cosine",
    ),
    meta(
        "Atanh",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Inverse hyperbolic tangent",
    ),
    meta(
        "Factorial",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Factorial n! in FP64",
    ),
    meta(
        "Binomial",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Binomial coefficient C(n, k) in FP64",
    ),
    meta(
        "Gcd",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Greatest common divisor of two i64 values",
    ),
    meta(
        "Lcm",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Least common multiple of two i64 values",
    ),
    meta(
        "DegreesToRadians",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Converts degrees to radians",
    ),
    meta(
        "RadiansToDegrees",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Converts radians to degrees",
    ),
    meta(
        "WrapAngle",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Wraps angle into [-pi, pi)",
    ),
    meta(
        "AngleDifference",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Shortest signed angle difference from a to b in [-pi, pi)",
    ),
    meta(
        "AngleLerp",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Shortest-arc angular linear interpolation",
    ),
    meta(
        "MoveTowards",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Moves current toward target by at most max_delta",
    ),
    // Bezier curves & custom easing
    meta(
        "BezierLinear",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Linear Bezier evaluation",
    ),
    meta(
        "BezierQuadratic",
        InstructionCategory::Additive,
        4,
        Some(4),
        "Quadratic Bezier evaluation",
    ),
    meta(
        "BezierCubic",
        InstructionCategory::Additive,
        5,
        Some(5),
        "Cubic Bezier evaluation",
    ),
    meta(
        "BezierEvaluate",
        InstructionCategory::Additive,
        2,
        None,
        "General de Casteljau Bezier evaluation",
    ),
    meta(
        "BezierEase",
        InstructionCategory::Additive,
        5,
        Some(5),
        "CSS cubic-bezier easing solving x(t) = progress -> y(t)",
    ),
    // Bulk arithmetic & reductions
    meta(
        "BulkAdd",
        InstructionCategory::Additive,
        7,
        Some(7),
        "Element-wise addition across memory slices",
    ),
    meta(
        "BulkSubtract",
        InstructionCategory::Additive,
        7,
        Some(7),
        "Element-wise subtraction across memory slices",
    ),
    meta(
        "BulkMultiply",
        InstructionCategory::Additive,
        7,
        Some(7),
        "Element-wise multiplication across memory slices",
    ),
    meta(
        "BulkDivide",
        InstructionCategory::Additive,
        7,
        Some(7),
        "Element-wise division across memory slices",
    ),
    meta(
        "BulkMin",
        InstructionCategory::Additive,
        7,
        Some(7),
        "Element-wise minimum across memory slices",
    ),
    meta(
        "BulkMax",
        InstructionCategory::Additive,
        7,
        Some(7),
        "Element-wise maximum across memory slices",
    ),
    meta(
        "BulkClamp",
        InstructionCategory::Additive,
        7,
        Some(7),
        "Element-wise clamp across a memory slice",
    ),
    meta(
        "BulkLerp",
        InstructionCategory::Additive,
        8,
        Some(8),
        "Element-wise linear interpolation across memory slices",
    ),
    meta(
        "BulkFill",
        InstructionCategory::Additive,
        4,
        Some(4),
        "Fills a memory slice with a constant value",
    ),
    meta(
        "ReduceSum",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Sum reduction over a memory slice",
    ),
    meta(
        "ReduceProduct",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Product reduction over a memory slice",
    ),
    meta(
        "ReduceMin",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Minimum reduction over a memory slice",
    ),
    meta(
        "ReduceMax",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Maximum reduction over a memory slice",
    ),
    meta(
        "ReduceMean",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Arithmetic mean reduction over a memory slice",
    ),
    meta(
        "ReduceVariance",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Population variance reduction (Welford) over a memory slice",
    ),
    meta(
        "ReduceStddev",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Population standard deviation reduction over a memory slice",
    ),
    meta(
        "ReduceArgmin",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Index of minimum element in a memory slice",
    ),
    meta(
        "ReduceArgmax",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Index of maximum element in a memory slice",
    ),
    meta(
        "PrefixSum",
        InstructionCategory::Additive,
        5,
        Some(5),
        "Inclusive prefix sum over a memory slice",
    ),
    meta(
        "ArrayReverse",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Reverses a memory slice in place",
    ),
    meta(
        "ArraySort",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Sorts a memory slice deterministically via total_cmp",
    ),
    meta(
        "ArrayBinarySearch",
        InstructionCategory::Additive,
        4,
        Some(4),
        "Binary searches a sorted memory slice via total_cmp",
    ),
    // Typed Int64 / UInt64 & bitwise
    meta(
        "IntAddWrapping",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Wrapping i64 addition",
    ),
    meta(
        "IntAddChecked",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Checked i64 addition",
    ),
    meta(
        "IntAddSaturating",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Saturating i64 addition",
    ),
    meta(
        "IntSubWrapping",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Wrapping i64 subtraction",
    ),
    meta(
        "IntMulWrapping",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Wrapping i64 multiplication",
    ),
    meta(
        "IntDivChecked",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Checked i64 division (errors on zero or MIN / -1)",
    ),
    meta(
        "IntRemChecked",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Checked i64 remainder (errors on zero or MIN % -1)",
    ),
    meta(
        "IntNegateWrapping",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Wrapping i64 negation",
    ),
    meta(
        "IntAbsWrapping",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Wrapping i64 absolute value",
    ),
    meta(
        "IntMin",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Minimum of two i64 values",
    ),
    meta(
        "IntMax",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Maximum of two i64 values",
    ),
    meta(
        "IntClamp",
        InstructionCategory::Additive,
        3,
        Some(3),
        "Clamps an i64 value to [lo, hi]",
    ),
    meta(
        "BitAnd",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Bitwise AND on u64",
    ),
    meta(
        "BitOr",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Bitwise OR on u64",
    ),
    meta(
        "BitXor",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Bitwise XOR on u64",
    ),
    meta(
        "BitNot",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Bitwise NOT on u64",
    ),
    meta(
        "ShiftLeft",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Logical left shift on u64",
    ),
    meta(
        "ShiftRightArith",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Arithmetic right shift on i64",
    ),
    meta(
        "ShiftRightUnsigned",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Logical right shift on u64",
    ),
    meta(
        "RotateLeft",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Bitwise rotate left on u64",
    ),
    meta(
        "RotateRight",
        InstructionCategory::Additive,
        2,
        Some(2),
        "Bitwise rotate right on u64",
    ),
    meta(
        "PopCount",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Count of set bits in u64",
    ),
    meta(
        "CountLeadingZeros",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Leading zero bit count in u64",
    ),
    meta(
        "CountTrailingZeros",
        InstructionCategory::Additive,
        1,
        Some(1),
        "Trailing zero bit count in u64",
    ),
    // Vector, matrix & quaternion (FP64)
    meta(
        "Vec3Dot",
        InstructionCategory::Additive,
        6,
        Some(6),
        "3D vector dot product",
    ),
    meta(
        "Vec3Cross",
        InstructionCategory::Additive,
        8,
        Some(8),
        "3D vector cross product written to (dst_block, dst_start)",
    ),
    meta(
        "Vec3LenSq",
        InstructionCategory::Additive,
        3,
        Some(3),
        "3D vector squared length",
    ),
    meta(
        "Vec3Len",
        InstructionCategory::Additive,
        3,
        Some(3),
        "3D vector length",
    ),
    meta(
        "Vec3Normalize",
        InstructionCategory::Additive,
        5,
        Some(5),
        "3D vector normalization written to (dst_block, dst_start)",
    ),
    meta(
        "Vec3Distance",
        InstructionCategory::Additive,
        6,
        Some(6),
        "3D Euclidean distance",
    ),
    meta(
        "Mat4Mul",
        InstructionCategory::Additive,
        34,
        Some(34),
        "Row-major 4x4 matrix multiplication written to (dst_block, dst_start)",
    ),
    meta(
        "Mat4Transpose",
        InstructionCategory::Additive,
        18,
        Some(18),
        "4x4 matrix transpose written to (dst_block, dst_start)",
    ),
    meta(
        "QuatMul",
        InstructionCategory::Additive,
        10,
        Some(10),
        "Quaternion multiplication ([x, y, z, w]) written to (dst_block, dst_start)",
    ),
    meta(
        "QuatNormalize",
        InstructionCategory::Additive,
        6,
        Some(6),
        "Quaternion normalization ([x, y, z, w]) written to (dst_block, dst_start)",
    ),
    meta(
        "QuatSlerp",
        InstructionCategory::Additive,
        11,
        Some(11),
        "Shortest-path spherical linear interpolation of quaternions written to (dst_block, dst_start)",
    ),
];

/// Returns the full static instruction metadata registry.
pub fn registry() -> &'static [ExperimentalInstructionMeta] {
    INSTRUCTION_REGISTRY
}

/// Looks up instruction metadata by exact name.
pub fn lookup_instruction(name: &str) -> Option<&'static ExperimentalInstructionMeta> {
    INSTRUCTION_REGISTRY.iter().find(|entry| entry.name == name)
}

/// Returns `true` if `name` is registered as an experimental (`Additive` or
/// `Override`) instruction.
pub fn is_registered_experimental(name: &str) -> bool {
    matches!(
        lookup_instruction(name).map(|m| m.category),
        Some(InstructionCategory::Additive | InstructionCategory::Override)
    )
}

/// Returns `true` if `name` is registered as an experimental (`Additive` or
/// `Override`) instruction and is implemented in this build.
pub fn is_implemented_experimental(name: &str) -> bool {
    lookup_instruction(name).is_some_and(|entry| {
        entry.implemented
            && matches!(
                entry.category,
                InstructionCategory::Additive | InstructionCategory::Override
            )
    })
}

/// Returns `true` if any operation name in the iterator is a registered
/// experimental instruction.
pub fn graph_uses_experimental<'a>(op_names: impl IntoIterator<Item = &'a str>) -> bool {
    op_names.into_iter().any(is_registered_experimental)
}

/// Returns `true` if any operation name in the iterator is a registered and
/// implemented experimental instruction.
pub fn graph_uses_implemented_experimental<'a>(
    op_names: impl IntoIterator<Item = &'a str>,
) -> bool {
    op_names.into_iter().any(is_implemented_experimental)
}

fn require_exact_arity(name: &str, args: &[f64], expected: usize) -> Result<()> {
    if args.len() != expected {
        bail!(
            "experimental instruction `{name}` requires exactly {expected} argument(s), got {}",
            args.len()
        );
    }
    Ok(())
}

/// Evaluates a Priority A extended scalar math or Bézier easing instruction.
///
/// Returns:
/// - `Some(Ok(value))` when `name` is a supported scalar/Bézier op and arity matches.
/// - `Some(Err(err))` when `name` matches a scalar/Bézier op but arity or input is invalid.
/// - `None` when `name` is not handled by this scalar dispatcher.
pub fn eval_experimental_scalar_op(name: &str, args: &[f64]) -> Option<Result<f64>> {
    let result = match name {
        "Fma" => require_exact_arity(name, args, 3).map(|()| fma(args[0], args[1], args[2])),
        "Hypot" => require_exact_arity(name, args, 2).map(|()| hypot(args[0], args[1])),
        "CopySign" => require_exact_arity(name, args, 2).map(|()| copysign(args[0], args[1])),
        "NextAfter" => require_exact_arity(name, args, 2).map(|()| next_after(args[0], args[1])),
        "IsNaN" => {
            require_exact_arity(name, args, 1).map(|()| if is_nan(args[0]) { 1.0 } else { 0.0 })
        }
        "IsFinite" => {
            require_exact_arity(name, args, 1).map(|()| if is_finite(args[0]) { 1.0 } else { 0.0 })
        }
        "IsInfinite" => {
            require_exact_arity(name, args, 1)
                .map(|()| if is_infinite(args[0]) { 1.0 } else { 0.0 })
        }
        "SignBit" => {
            require_exact_arity(name, args, 1).map(|()| if sign_bit(args[0]) { 1.0 } else { 0.0 })
        }
        "Expm1" => require_exact_arity(name, args, 1).map(|()| expm1(args[0])),
        "Log1p" => require_exact_arity(name, args, 1).map(|()| log1p(args[0])),
        "Log2" => require_exact_arity(name, args, 1).map(|()| log2(args[0])),
        "Cbrt" => require_exact_arity(name, args, 1).map(|()| cbrt(args[0])),
        "RoundEven" => require_exact_arity(name, args, 1).map(|()| round_even(args[0])),
        "Saturate" => require_exact_arity(name, args, 1).map(|()| saturate(args[0])),
        "Smoothstep" => {
            require_exact_arity(name, args, 3).map(|()| smoothstep(args[0], args[1], args[2]))
        }
        "Smootherstep" => {
            require_exact_arity(name, args, 3).map(|()| smootherstep(args[0], args[1], args[2]))
        }
        "Asinh" => require_exact_arity(name, args, 1).map(|()| asinh(args[0])),
        "Acosh" => require_exact_arity(name, args, 1).map(|()| acosh(args[0])),
        "Atanh" => require_exact_arity(name, args, 1).map(|()| atanh(args[0])),
        "Factorial" => require_exact_arity(name, args, 1).map(|()| {
            let x = args[0];
            if x.is_nan() || x.is_sign_negative() {
                f64::NAN
            } else if x.is_infinite() {
                f64::INFINITY
            } else {
                factorial(x as i64)
            }
        }),
        "Binomial" => require_exact_arity(name, args, 2).map(|()| {
            let (n, k) = (args[0], args[1]);
            if !n.is_finite() || !k.is_finite() {
                f64::NAN
            } else {
                binomial(n as i64, k as i64)
            }
        }),
        "Gcd" => {
            require_exact_arity(name, args, 2).map(|()| gcd(args[0] as i64, args[1] as i64) as f64)
        }
        "Lcm" => {
            require_exact_arity(name, args, 2).map(|()| lcm(args[0] as i64, args[1] as i64) as f64)
        }
        "DegreesToRadians" => {
            require_exact_arity(name, args, 1).map(|()| degrees_to_radians(args[0]))
        }
        "RadiansToDegrees" => {
            require_exact_arity(name, args, 1).map(|()| radians_to_degrees(args[0]))
        }
        "WrapAngle" => require_exact_arity(name, args, 1).map(|()| wrap_angle(args[0])),
        "AngleDifference" => {
            require_exact_arity(name, args, 2).map(|()| angle_difference(args[0], args[1]))
        }
        "AngleLerp" => {
            require_exact_arity(name, args, 3).map(|()| angle_lerp(args[0], args[1], args[2]))
        }
        "MoveTowards" => {
            require_exact_arity(name, args, 3).map(|()| move_towards(args[0], args[1], args[2]))
        }
        "BezierLinear" => {
            require_exact_arity(name, args, 3).map(|()| bezier_linear(args[0], args[1], args[2]))
        }
        "BezierQuadratic" => require_exact_arity(name, args, 4)
            .map(|()| bezier_quadratic(args[0], args[1], args[2], args[3])),
        "BezierCubic" => require_exact_arity(name, args, 5)
            .map(|()| bezier_cubic(args[0], args[1], args[2], args[3], args[4])),
        "BezierEvaluate" => {
            if args.len() < 2 {
                Err(anyhow::anyhow!(
                    "experimental instruction `BezierEvaluate` requires at least 2 argument(s), got {}",
                    args.len()
                ))
            } else {
                bezier_evaluate(&args[..args.len() - 1], args[args.len() - 1])
            }
        }
        "BezierEase" => require_exact_arity(name, args, 5)
            .map(|()| bezier_ease(args[0], args[1], args[2], args[3], args[4])),
        // Typed Int64 / UInt64 & bitwise (stateless)
        "IntAddWrapping" => require_exact_arity(name, args, 2)
            .map(|()| int_add_wrapping(args[0] as i64, args[1] as i64) as f64),
        "IntAddChecked" => require_exact_arity(name, args, 2)
            .and_then(|()| int_add_checked(args[0] as i64, args[1] as i64).map(|v| v as f64)),
        "IntAddSaturating" => require_exact_arity(name, args, 2)
            .map(|()| int_add_saturating(args[0] as i64, args[1] as i64) as f64),
        "IntSubWrapping" => require_exact_arity(name, args, 2)
            .map(|()| int_sub_wrapping(args[0] as i64, args[1] as i64) as f64),
        "IntMulWrapping" => require_exact_arity(name, args, 2)
            .map(|()| int_mul_wrapping(args[0] as i64, args[1] as i64) as f64),
        "IntDivChecked" => require_exact_arity(name, args, 2)
            .and_then(|()| int_div_checked(args[0] as i64, args[1] as i64).map(|v| v as f64)),
        "IntRemChecked" => require_exact_arity(name, args, 2)
            .and_then(|()| int_rem_checked(args[0] as i64, args[1] as i64).map(|v| v as f64)),
        "IntNegateWrapping" => {
            require_exact_arity(name, args, 1).map(|()| int_negate_wrapping(args[0] as i64) as f64)
        }
        "IntAbsWrapping" => {
            require_exact_arity(name, args, 1).map(|()| int_abs_wrapping(args[0] as i64) as f64)
        }
        "IntMin" => require_exact_arity(name, args, 2)
            .map(|()| int_min(args[0] as i64, args[1] as i64) as f64),
        "IntMax" => require_exact_arity(name, args, 2)
            .map(|()| int_max(args[0] as i64, args[1] as i64) as f64),
        "IntClamp" => require_exact_arity(name, args, 3)
            .map(|()| int_clamp(args[0] as i64, args[1] as i64, args[2] as i64) as f64),
        "BitAnd" => require_exact_arity(name, args, 2)
            .map(|()| bit_and(args[0] as u64, args[1] as u64) as f64),
        "BitOr" => require_exact_arity(name, args, 2)
            .map(|()| bit_or(args[0] as u64, args[1] as u64) as f64),
        "BitXor" => require_exact_arity(name, args, 2)
            .map(|()| bit_xor(args[0] as u64, args[1] as u64) as f64),
        "BitNot" => require_exact_arity(name, args, 1).map(|()| bit_not(args[0] as u64) as f64),
        "ShiftLeft" => require_exact_arity(name, args, 2)
            .map(|()| shift_left(args[0] as u64, parse_shift_arg(args[1])) as f64),
        "ShiftRightArith" => require_exact_arity(name, args, 2)
            .map(|()| shift_right_arith(args[0] as i64, parse_shift_arg(args[1])) as f64),
        "ShiftRightUnsigned" => require_exact_arity(name, args, 2)
            .map(|()| shift_right_unsigned(args[0] as u64, parse_shift_arg(args[1])) as f64),
        "RotateLeft" => require_exact_arity(name, args, 2)
            .map(|()| rotate_left(args[0] as u64, parse_shift_arg(args[1])) as f64),
        "RotateRight" => require_exact_arity(name, args, 2)
            .map(|()| rotate_right(args[0] as u64, parse_shift_arg(args[1])) as f64),
        "PopCount" => require_exact_arity(name, args, 1).map(|()| pop_count(args[0] as u64) as f64),
        "CountLeadingZeros" => {
            require_exact_arity(name, args, 1).map(|()| count_leading_zeros(args[0] as u64) as f64)
        }
        "CountTrailingZeros" => {
            require_exact_arity(name, args, 1).map(|()| count_trailing_zeros(args[0] as u64) as f64)
        }
        // Scalar-returning vector operations (FP64)
        "Vec3Dot" => require_exact_arity(name, args, 6)
            .map(|()| vec3_dot([args[0], args[1], args[2]], [args[3], args[4], args[5]])),
        "Vec3LenSq" => {
            require_exact_arity(name, args, 3).map(|()| vec3_len_sq([args[0], args[1], args[2]]))
        }
        "Vec3Len" => {
            require_exact_arity(name, args, 3).map(|()| vec3_len([args[0], args[1], args[2]]))
        }
        "Vec3Distance" => require_exact_arity(name, args, 6)
            .map(|()| vec3_distance([args[0], args[1], args[2]], [args[3], args[4], args[5]])),
        _ => return None,
    };
    Some(result)
}

fn parse_shift_arg(arg: f64) -> u32 {
    if !arg.is_finite() || arg < 0.0 {
        0
    } else if arg >= u32::MAX as f64 {
        u32::MAX
    } else {
        arg as u32
    }
}

fn parse_block_arg(name: &str, arg: f64) -> Result<i64> {
    if !arg.is_finite() {
        bail!("experimental instruction `{name}` requires a finite block id, got {arg}");
    }
    Ok(arg as i64)
}

fn parse_usize_arg(name: &str, arg: f64) -> Result<usize> {
    if !arg.is_finite() || arg < 0.0 {
        bail!("experimental instruction `{name}` requires a non-negative finite index/length, got {arg}");
    }
    Ok(arg as usize)
}

fn copy_mat4_arg(args: &[f64]) -> [f64; 16] {
    let mut out = [0.0_f64; 16];
    out.copy_from_slice(&args[..16]);
    out
}

/// Evaluates a Priority A stateful / memory-backed experimental instruction
/// against [`ExperimentalMemory`].
///
/// Covers:
/// - Bulk arithmetic, reductions, prefix sum, reverse, sort, binary search.
/// - Multi-component FP64 vector, matrix, and quaternion operations whose
///   first two arguments are `(dst_block, dst_start)` and which write the full
///   result slice into `mem` (returning component `0`).
///
/// Returns:
/// - `Some(Ok(value))` when `name` is supported and executes successfully.
/// - `Some(Err(err))` when `name` matches a memory op but arity, arguments,
///   budget, or fuel checks fail.
/// - `None` when `name` is not handled by this memory dispatcher.
pub fn eval_experimental_memory_op(
    name: &str,
    args: &[f64],
    mem: &mut ExperimentalMemory,
) -> Option<Result<f64>> {
    let result = match name {
        // Bulk arithmetic (7 args: dst_block, dst_start, a_block, a_start, b_block, b_start, len)
        "BulkAdd" | "BulkSubtract" | "BulkMultiply" | "BulkDivide" | "BulkMin" | "BulkMax" => {
            (|| {
                require_exact_arity(name, args, 7)?;
                let dst_block = parse_block_arg(name, args[0])?;
                let dst_start = parse_usize_arg(name, args[1])?;
                let a_block = parse_block_arg(name, args[2])?;
                let a_start = parse_usize_arg(name, args[3])?;
                let b_block = parse_block_arg(name, args[4])?;
                let b_start = parse_usize_arg(name, args[5])?;
                let len = parse_usize_arg(name, args[6])?;
                match name {
                    "BulkAdd" => bulk_add(
                        mem, dst_block, dst_start, a_block, a_start, b_block, b_start, len,
                    )?,
                    "BulkSubtract" => bulk_subtract(
                        mem, dst_block, dst_start, a_block, a_start, b_block, b_start, len,
                    )?,
                    "BulkMultiply" => bulk_multiply(
                        mem, dst_block, dst_start, a_block, a_start, b_block, b_start, len,
                    )?,
                    "BulkDivide" => bulk_divide(
                        mem, dst_block, dst_start, a_block, a_start, b_block, b_start, len,
                    )?,
                    "BulkMin" => bulk_min(
                        mem, dst_block, dst_start, a_block, a_start, b_block, b_start, len,
                    )?,
                    "BulkMax" => bulk_max(
                        mem, dst_block, dst_start, a_block, a_start, b_block, b_start, len,
                    )?,
                    _ => unreachable!(),
                }
                Ok(len as f64)
            })()
        }
        // (dst_block, dst_start, src_block, src_start, lo, hi, len)
        "BulkClamp" => (|| {
            require_exact_arity(name, args, 7)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let src_block = parse_block_arg(name, args[2])?;
            let src_start = parse_usize_arg(name, args[3])?;
            let len = parse_usize_arg(name, args[6])?;
            bulk_clamp(
                mem, dst_block, dst_start, src_block, src_start, args[4], args[5], len,
            )?;
            Ok(len as f64)
        })(),
        // (dst_block, dst_start, a_block, a_start, b_block, b_start, t, len)
        "BulkLerp" => (|| {
            require_exact_arity(name, args, 8)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let a_block = parse_block_arg(name, args[2])?;
            let a_start = parse_usize_arg(name, args[3])?;
            let b_block = parse_block_arg(name, args[4])?;
            let b_start = parse_usize_arg(name, args[5])?;
            let len = parse_usize_arg(name, args[7])?;
            bulk_lerp(
                mem, dst_block, dst_start, a_block, a_start, b_block, b_start, args[6], len,
            )?;
            Ok(len as f64)
        })(),
        // (dst_block, dst_start, value, len)
        "BulkFill" => (|| {
            require_exact_arity(name, args, 4)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let len = parse_usize_arg(name, args[3])?;
            bulk_fill(mem, dst_block, dst_start, args[2], len)?;
            Ok(len as f64)
        })(),
        // Reductions (3 args: block, start, len)
        "ReduceSum" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_sum(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
        })(),
        "ReduceProduct" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_product(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
        })(),
        "ReduceMin" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_min(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
        })(),
        "ReduceMax" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_max(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
        })(),
        "ReduceMean" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_mean(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
        })(),
        "ReduceVariance" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_variance(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
        })(),
        "ReduceStddev" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_stddev(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
        })(),
        "ReduceArgmin" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_argmin(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
            .map(|idx| idx as f64)
        })(),
        "ReduceArgmax" => (|| {
            require_exact_arity(name, args, 3)?;
            reduce_argmax(
                mem,
                parse_block_arg(name, args[0])?,
                parse_usize_arg(name, args[1])?,
                parse_usize_arg(name, args[2])?,
            )
            .map(|idx| idx as f64)
        })(),
        // (dst_block, dst_start, src_block, src_start, len)
        "PrefixSum" => (|| {
            require_exact_arity(name, args, 5)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let src_block = parse_block_arg(name, args[2])?;
            let src_start = parse_usize_arg(name, args[3])?;
            let len = parse_usize_arg(name, args[4])?;
            prefix_sum(mem, dst_block, dst_start, src_block, src_start, len)?;
            Ok(len as f64)
        })(),
        "ArrayReverse" => (|| {
            require_exact_arity(name, args, 3)?;
            let block = parse_block_arg(name, args[0])?;
            let start = parse_usize_arg(name, args[1])?;
            let len = parse_usize_arg(name, args[2])?;
            array_reverse(mem, block, start, len)?;
            Ok(len as f64)
        })(),
        "ArraySort" => (|| {
            require_exact_arity(name, args, 3)?;
            let block = parse_block_arg(name, args[0])?;
            let start = parse_usize_arg(name, args[1])?;
            let len = parse_usize_arg(name, args[2])?;
            array_sort(mem, block, start, len)?;
            Ok(len as f64)
        })(),
        "ArrayBinarySearch" => (|| {
            require_exact_arity(name, args, 4)?;
            let block = parse_block_arg(name, args[0])?;
            let start = parse_usize_arg(name, args[1])?;
            let len = parse_usize_arg(name, args[2])?;
            match array_binary_search(mem, block, start, len, args[3])? {
                Some(idx) => Ok(idx as f64),
                None => Ok(-1.0),
            }
        })(),
        // Multi-component Vector / Matrix / Quaternion (leading dst_block, dst_start)
        "Vec3Cross" => (|| {
            require_exact_arity(name, args, 8)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let out = vec3_cross([args[2], args[3], args[4]], [args[5], args[6], args[7]]);
            mem.write_f64_slice(dst_block, dst_start, &out)?;
            Ok(out[0])
        })(),
        "Vec3Normalize" => (|| {
            require_exact_arity(name, args, 5)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let out = vec3_normalize([args[2], args[3], args[4]]);
            mem.write_f64_slice(dst_block, dst_start, &out)?;
            Ok(out[0])
        })(),
        "Mat4Mul" => (|| {
            require_exact_arity(name, args, 34)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let a = copy_mat4_arg(&args[2..18]);
            let b = copy_mat4_arg(&args[18..34]);
            let out = mat4_mul(a, b);
            mem.write_f64_slice(dst_block, dst_start, &out)?;
            Ok(out[0])
        })(),
        "Mat4Transpose" => (|| {
            require_exact_arity(name, args, 18)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let m = copy_mat4_arg(&args[2..18]);
            let out = mat4_transpose(m);
            mem.write_f64_slice(dst_block, dst_start, &out)?;
            Ok(out[0])
        })(),
        "QuatMul" => (|| {
            require_exact_arity(name, args, 10)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let out = quat_mul(
                [args[2], args[3], args[4], args[5]],
                [args[6], args[7], args[8], args[9]],
            );
            mem.write_f64_slice(dst_block, dst_start, &out)?;
            Ok(out[0])
        })(),
        "QuatNormalize" => (|| {
            require_exact_arity(name, args, 6)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let out = quat_normalize([args[2], args[3], args[4], args[5]]);
            mem.write_f64_slice(dst_block, dst_start, &out)?;
            Ok(out[0])
        })(),
        "QuatSlerp" => (|| {
            require_exact_arity(name, args, 11)?;
            let dst_block = parse_block_arg(name, args[0])?;
            let dst_start = parse_usize_arg(name, args[1])?;
            let out = quat_slerp(
                [args[2], args[3], args[4], args[5]],
                [args[6], args[7], args[8], args[9]],
                args[10],
            );
            mem.write_f64_slice(dst_block, dst_start, &out)?;
            Ok(out[0])
        })(),
        _ => return None,
    };
    Some(result)
}

/// Validates whether instruction `name` is permitted in `mode`.
///
/// Precedence rules:
/// - In [`RuntimeMode::Strict`]: only official instructions are allowed.
/// - In [`RuntimeMode::Additive`]: official instructions always take precedence;
///   otherwise only registered and implemented [`InstructionCategory::Additive`]
///   instructions are allowed (`Override` and `Legacy` are rejected).
/// - In [`RuntimeMode::FullExperimental`]: official and registered implemented
///   experimental instructions (including [`InstructionCategory::Override`] and
///   [`InstructionCategory::Legacy`]) are allowed.
/// - Unknown instructions always return an explicit `Err`.
pub fn validate_instruction_allowed(
    name: &str,
    mode: RuntimeMode,
    is_official: bool,
) -> Result<()> {
    validate_instruction_allowed_with_meta(name, mode, is_official, lookup_instruction(name))
}

fn validate_instruction_allowed_with_meta(
    name: &str,
    mode: RuntimeMode,
    is_official: bool,
    entry: Option<&ExperimentalInstructionMeta>,
) -> Result<()> {
    match mode {
        RuntimeMode::Strict => {
            if is_official {
                Ok(())
            } else if entry.is_some_and(|e| {
                matches!(
                    e.category,
                    InstructionCategory::Additive | InstructionCategory::Override
                )
            }) {
                bail!("experimental instruction `{name}` is not allowed in Strict mode")
            } else {
                bail!("unknown instruction `{name}` in Strict mode")
            }
        }
        RuntimeMode::Additive => {
            if is_official {
                return Ok(());
            }
            match entry {
                Some(entry) => match entry.category {
                    InstructionCategory::Additive if entry.implemented => Ok(()),
                    InstructionCategory::Additive => {
                        bail!("experimental instruction `{name}` is not yet implemented")
                    }
                    InstructionCategory::Override => {
                        bail!("override instruction `{name}` requires FullExperimental mode")
                    }
                    InstructionCategory::Legacy => {
                        bail!("legacy instruction `{name}` requires FullExperimental mode")
                    }
                    InstructionCategory::Official => Ok(()),
                },
                None => bail!("unknown instruction `{name}` in Additive mode"),
            }
        }
        RuntimeMode::FullExperimental => {
            if is_official {
                return Ok(());
            }
            match entry {
                Some(entry) if entry.implemented => Ok(()),
                Some(_) => bail!("experimental instruction `{name}` is not yet implemented"),
                None => bail!("unknown instruction `{name}` in FullExperimental mode"),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 3. FP64 + genuine Int64/UInt64 memory, fuel accounting, checkpoints
// ---------------------------------------------------------------------------

/// Default maximum total entries across `f64`, `i64`, and `u64` maps.
pub const DEFAULT_MAX_ENTRIES: usize = 1_048_576;

/// Default execution fuel limit.
pub const DEFAULT_FUEL_LIMIT: u64 = 50_000_000;

/// Snapshot of [`ExperimentalMemory`] for deterministic checkpoint/restore.
#[derive(Debug, Clone, PartialEq)]
pub struct ExperimentalSnapshot {
    f64_slots: BTreeMap<(i64, usize), f64>,
    i64_slots: BTreeMap<(i64, usize), i64>,
    u64_slots: BTreeMap<(i64, usize), u64>,
    fuel_used: u64,
}

/// Memory store with genuine FP64, signed Int64, and unsigned UInt64 slots,
/// explicit allocation budget, fuel accounting, and checkpoint/restore.
#[derive(Debug, Clone)]
pub struct ExperimentalMemory {
    f64_slots: BTreeMap<(i64, usize), f64>,
    i64_slots: BTreeMap<(i64, usize), i64>,
    u64_slots: BTreeMap<(i64, usize), u64>,
    pub max_entries: usize,
    pub fuel_used: u64,
    pub fuel_limit: u64,
}

impl Default for ExperimentalMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl ExperimentalMemory {
    /// Creates an empty memory store with default limits.
    pub fn new() -> Self {
        Self::with_limits(DEFAULT_MAX_ENTRIES, DEFAULT_FUEL_LIMIT)
    }

    /// Creates an empty memory store with explicit entry and fuel limits.
    pub fn with_limits(max_entries: usize, fuel_limit: u64) -> Self {
        Self {
            f64_slots: BTreeMap::new(),
            i64_slots: BTreeMap::new(),
            u64_slots: BTreeMap::new(),
            max_entries,
            fuel_used: 0,
            fuel_limit,
        }
    }

    /// Total allocated entries across all three typed maps.
    pub fn total_entries(&self) -> usize {
        self.f64_slots.len() + self.i64_slots.len() + self.u64_slots.len()
    }

    /// Consumes `cost` fuel units, returning `Err` without mutating state if
    /// doing so would overflow or exceed `fuel_limit`.
    pub fn consume_fuel(&mut self, cost: u64) -> Result<()> {
        let next = self
            .fuel_used
            .checked_add(cost)
            .ok_or_else(|| anyhow::anyhow!("experimental VM fuel overflow"))?;
        if next > self.fuel_limit {
            bail!(
                "experimental VM fuel limit exceeded ({next} > {})",
                self.fuel_limit
            );
        }
        self.fuel_used = next;
        Ok(())
    }

    /// Resets `fuel_used` to zero.
    pub fn reset_fuel(&mut self) {
        self.fuel_used = 0;
    }

    /// Clears all typed memory slots and resets `fuel_used` to zero.
    pub fn reset(&mut self) {
        self.f64_slots.clear();
        self.i64_slots.clear();
        self.u64_slots.clear();
        self.fuel_used = 0;
    }

    /// Validates that `start + len` does not overflow and does not exceed `max_entries`.
    pub fn validate_range(start: usize, len: usize, max_entries: usize) -> Result<usize> {
        let end = start
            .checked_add(len)
            .ok_or_else(|| anyhow::anyhow!("slice range overflow: {start} + {len}"))?;
        if len > max_entries {
            bail!("slice length {len} exceeds allocation budget {max_entries}");
        }
        Ok(end)
    }

    /// Reads an exact `f64` slot (defaults to `0.0` if unset).
    pub fn get_f64(&self, block: i64, index: usize) -> f64 {
        self.f64_slots.get(&(block, index)).copied().unwrap_or(0.0)
    }

    /// Writes an exact `f64` slot without narrowing to `f32`.
    pub fn set_f64(&mut self, block: i64, index: usize, value: f64) -> Result<()> {
        let key = (block, index);
        if !self.f64_slots.contains_key(&key) && self.total_entries() >= self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({})",
                self.max_entries
            );
        }
        self.f64_slots.insert(key, value);
        Ok(())
    }

    /// Reads a genuine `i64` slot (defaults to `0` if unset).
    pub fn get_i64(&self, block: i64, index: usize) -> i64 {
        self.i64_slots.get(&(block, index)).copied().unwrap_or(0)
    }

    /// Writes a genuine `i64` slot.
    pub fn set_i64(&mut self, block: i64, index: usize, value: i64) -> Result<()> {
        let key = (block, index);
        if !self.i64_slots.contains_key(&key) && self.total_entries() >= self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({})",
                self.max_entries
            );
        }
        self.i64_slots.insert(key, value);
        Ok(())
    }

    /// Reads a genuine `u64` slot (defaults to `0` if unset).
    pub fn get_u64(&self, block: i64, index: usize) -> u64 {
        self.u64_slots.get(&(block, index)).copied().unwrap_or(0)
    }

    /// Writes a genuine `u64` slot.
    pub fn set_u64(&mut self, block: i64, index: usize, value: u64) -> Result<()> {
        let key = (block, index);
        if !self.u64_slots.contains_key(&key) && self.total_entries() >= self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({})",
                self.max_entries
            );
        }
        self.u64_slots.insert(key, value);
        Ok(())
    }

    /// Captures a deterministic snapshot of all slots and fuel usage.
    pub fn checkpoint(&self) -> ExperimentalSnapshot {
        ExperimentalSnapshot {
            f64_slots: self.f64_slots.clone(),
            i64_slots: self.i64_slots.clone(),
            u64_slots: self.u64_slots.clone(),
            fuel_used: self.fuel_used,
        }
    }

    /// Restores memory contents and fuel usage from a previously captured snapshot.
    pub fn restore(&mut self, snap: ExperimentalSnapshot) {
        self.f64_slots = snap.f64_slots;
        self.i64_slots = snap.i64_slots;
        self.u64_slots = snap.u64_slots;
        self.fuel_used = snap.fuel_used;
    }

    /// Reads an `f64` slice into a temporary `Vec`, charging fuel proportional to `len`.
    pub fn read_f64_slice(&mut self, block: i64, start: usize, len: usize) -> Result<Vec<f64>> {
        Self::validate_range(start, len, self.max_entries)?;
        self.consume_fuel(len as u64)?;
        let mut out = Vec::with_capacity(len);
        for offset in 0..len {
            out.push(self.get_f64(block, start + offset));
        }
        Ok(out)
    }

    /// Writes an `f64` slice safely after validating range and allocation budget.
    pub fn write_f64_slice(&mut self, block: i64, start: usize, values: &[f64]) -> Result<()> {
        let len = values.len();
        Self::validate_range(start, len, self.max_entries)?;
        let mut new_keys = 0usize;
        for offset in 0..len {
            if !self.f64_slots.contains_key(&(block, start + offset)) {
                new_keys += 1;
            }
        }
        let projected = self
            .total_entries()
            .checked_add(new_keys)
            .ok_or_else(|| anyhow::anyhow!("experimental VM entry count overflow"))?;
        if projected > self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({projected} > {})",
                self.max_entries
            );
        }
        self.consume_fuel(len as u64)?;
        for (offset, &val) in values.iter().enumerate() {
            self.f64_slots.insert((block, start + offset), val);
        }
        Ok(())
    }

    /// Copies an `f64` slice between potentially overlapping ranges safely.
    pub fn copy_f64_slice(
        &mut self,
        src_block: i64,
        src_start: usize,
        dst_block: i64,
        dst_start: usize,
        len: usize,
    ) -> Result<()> {
        let buf = self.read_f64_slice(src_block, src_start, len)?;
        self.write_f64_slice(dst_block, dst_start, &buf)
    }

    /// Reads an `i64` slice into a temporary `Vec`, charging fuel proportional to `len`
    /// before allocating.
    pub fn read_i64_slice(&mut self, block: i64, start: usize, len: usize) -> Result<Vec<i64>> {
        Self::validate_range(start, len, self.max_entries)?;
        self.consume_fuel(len as u64)?;
        let mut out = Vec::with_capacity(len);
        for offset in 0..len {
            out.push(self.get_i64(block, start + offset));
        }
        Ok(out)
    }

    /// Writes an `i64` slice safely after validating range, allocation budget, and fuel.
    pub fn write_i64_slice(&mut self, block: i64, start: usize, values: &[i64]) -> Result<()> {
        let len = values.len();
        Self::validate_range(start, len, self.max_entries)?;
        let mut new_keys = 0usize;
        for offset in 0..len {
            if !self.i64_slots.contains_key(&(block, start + offset)) {
                new_keys += 1;
            }
        }
        let projected = self
            .total_entries()
            .checked_add(new_keys)
            .ok_or_else(|| anyhow::anyhow!("experimental VM entry count overflow"))?;
        if projected > self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({projected} > {})",
                self.max_entries
            );
        }
        self.consume_fuel(len as u64)?;
        for (offset, &val) in values.iter().enumerate() {
            self.i64_slots.insert((block, start + offset), val);
        }
        Ok(())
    }

    /// Reads a `u64` slice into a temporary `Vec`, charging fuel proportional to `len`
    /// before allocating.
    pub fn read_u64_slice(&mut self, block: i64, start: usize, len: usize) -> Result<Vec<u64>> {
        Self::validate_range(start, len, self.max_entries)?;
        self.consume_fuel(len as u64)?;
        let mut out = Vec::with_capacity(len);
        for offset in 0..len {
            out.push(self.get_u64(block, start + offset));
        }
        Ok(out)
    }

    /// Writes a `u64` slice safely after validating range, allocation budget, and fuel.
    pub fn write_u64_slice(&mut self, block: i64, start: usize, values: &[u64]) -> Result<()> {
        let len = values.len();
        Self::validate_range(start, len, self.max_entries)?;
        let mut new_keys = 0usize;
        for offset in 0..len {
            if !self.u64_slots.contains_key(&(block, start + offset)) {
                new_keys += 1;
            }
        }
        let projected = self
            .total_entries()
            .checked_add(new_keys)
            .ok_or_else(|| anyhow::anyhow!("experimental VM entry count overflow"))?;
        if projected > self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({projected} > {})",
                self.max_entries
            );
        }
        self.consume_fuel(len as u64)?;
        for (offset, &val) in values.iter().enumerate() {
            self.u64_slots.insert((block, start + offset), val);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 4. Priority A core instruction implementations
// ---------------------------------------------------------------------------

// --- Extended scalar math (FP64 / Int64) ---

pub fn fma(a: f64, b: f64, c: f64) -> f64 {
    libm::fma(a, b, c)
}

pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}

pub fn copysign(x: f64, y: f64) -> f64 {
    libm::copysign(x, y)
}

pub fn next_after(x: f64, y: f64) -> f64 {
    libm::nextafter(x, y)
}

pub fn is_nan(x: f64) -> bool {
    x.is_nan()
}

pub fn is_finite(x: f64) -> bool {
    x.is_finite()
}

pub fn is_infinite(x: f64) -> bool {
    x.is_infinite()
}

pub fn sign_bit(x: f64) -> bool {
    x.is_sign_negative()
}

pub fn expm1(x: f64) -> f64 {
    libm::expm1(x)
}

pub fn log1p(x: f64) -> f64 {
    libm::log1p(x)
}

pub fn log2(x: f64) -> f64 {
    libm::log2(x)
}

pub fn cbrt(x: f64) -> f64 {
    libm::cbrt(x)
}

/// IEEE 754 round-to-nearest ties-to-even.
pub fn round_even(x: f64) -> f64 {
    libm::rint(x)
}

pub fn saturate(x: f64) -> f64 {
    if x.is_nan() {
        f64::NAN
    } else {
        x.clamp(0.0, 1.0)
    }
}

pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    if edge0 == edge1 {
        return f64::NAN;
    }
    let t = saturate((x - edge0) / (edge1 - edge0));
    t * t * (3.0 - 2.0 * t)
}

pub fn smootherstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    if edge0 == edge1 {
        return f64::NAN;
    }
    let t = saturate((x - edge0) / (edge1 - edge0));
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

pub fn asinh(x: f64) -> f64 {
    libm::asinh(x)
}

pub fn acosh(x: f64) -> f64 {
    libm::acosh(x)
}

pub fn atanh(x: f64) -> f64 {
    libm::atanh(x)
}

pub fn factorial(n: i64) -> f64 {
    if n < 0 {
        return f64::NAN;
    }
    if n > 170 {
        return f64::INFINITY;
    }
    let mut acc = 1.0_f64;
    for i in 2..=n {
        acc *= i as f64;
    }
    acc
}

pub fn binomial(n: i64, k: i64) -> f64 {
    if n < 0 {
        return f64::NAN;
    }
    if k < 0 || k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut acc = 1.0_f64;
    for i in 0..k {
        acc = acc * ((n - i) as f64) / ((i + 1) as f64);
        if !acc.is_finite() {
            return acc;
        }
    }
    acc
}

pub fn gcd(a: i64, b: i64) -> i64 {
    let mut x = a.unsigned_abs();
    let mut y = b.unsigned_abs();
    while y != 0 {
        let r = x % y;
        x = y;
        y = r;
    }
    x as i64
}

pub fn lcm(a: i64, b: i64) -> i64 {
    if a == 0 || b == 0 {
        return 0;
    }
    let g = gcd(a, b) as u64;
    let prod = (a.unsigned_abs() / g).wrapping_mul(b.unsigned_abs());
    prod as i64
}

pub fn degrees_to_radians(deg: f64) -> f64 {
    deg * (PI / 180.0)
}

pub fn radians_to_degrees(rad: f64) -> f64 {
    rad * (180.0 / PI)
}

/// Wraps an angle in radians into `[-pi, pi)`.
pub fn wrap_angle(angle: f64) -> f64 {
    if !angle.is_finite() {
        return f64::NAN;
    }
    let mut wrapped = (angle + PI).rem_euclid(TAU) - PI;
    if wrapped >= PI {
        wrapped -= TAU;
    }
    wrapped
}

/// Shortest signed angular difference from `a` to `b` in `[-pi, pi)`.
pub fn angle_difference(a: f64, b: f64) -> f64 {
    wrap_angle(b - a)
}

pub fn angle_lerp(a: f64, b: f64, t: f64) -> f64 {
    a + angle_difference(a, b) * t
}

pub fn move_towards(current: f64, target: f64, max_delta: f64) -> f64 {
    if current.is_nan() || target.is_nan() || max_delta.is_nan() {
        return f64::NAN;
    }
    let diff = target - current;
    if diff.abs() <= max_delta {
        target
    } else {
        current + libm::copysign(max_delta, diff)
    }
}

// --- Bezier curves & custom easing ---

pub fn bezier_linear(p0: f64, p1: f64, t: f64) -> f64 {
    p0 + (p1 - p0) * t
}

pub fn bezier_quadratic(p0: f64, p1: f64, p2: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    mt * mt * p0 + 2.0 * mt * t * p1 + t * t * p2
}

pub fn bezier_cubic(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    let mt2 = mt * mt;
    let t2 = t * t;
    mt2 * mt * p0 + 3.0 * mt2 * t * p1 + 3.0 * mt * t2 * p2 + t2 * t * p3
}

/// Evaluates an arbitrary-degree Bezier curve via de Casteljau's algorithm.
pub fn bezier_evaluate(control_points: &[f64], t: f64) -> Result<f64> {
    if control_points.is_empty() {
        bail!("bezier_evaluate requires at least one control point");
    }
    let mut work = control_points.to_vec();
    let n = work.len();
    for level in 1..n {
        for i in 0..(n - level) {
            work[i] = work[i] + (work[i + 1] - work[i]) * t;
        }
    }
    Ok(work[0])
}

#[inline]
fn cubic_bezier_sample(p1: f64, p2: f64, t: f64) -> f64 {
    bezier_cubic(0.0, p1, p2, 1.0, t)
}

#[inline]
fn cubic_bezier_derivative(p1: f64, p2: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    3.0 * mt * mt * p1 + 6.0 * mt * t * (p2 - p1) + 3.0 * t * t * (1.0 - p2)
}

/// Evaluates a CSS `cubic-bezier(x1, y1, x2, y2)` easing function at `progress`
/// by solving `x(t) = progress` with bounded Newton-Raphson + bisection fallback,
/// then returning `y(t)`. `y1` and `y2` are intentionally unclamped to support overshoot.
pub fn bezier_ease(x1: f64, y1: f64, x2: f64, y2: f64, progress: f64) -> f64 {
    if progress.is_nan() || x1.is_nan() || y1.is_nan() || x2.is_nan() || y2.is_nan() {
        return f64::NAN;
    }
    if progress <= 0.0 {
        return 0.0;
    }
    if progress >= 1.0 {
        return 1.0;
    }
    let x1 = x1.clamp(0.0, 1.0);
    let x2 = x2.clamp(0.0, 1.0);
    if (x1 - y1).abs() < 1e-12 && (x2 - y2).abs() < 1e-12 {
        return progress;
    }

    const EPS: f64 = 1e-10;
    // Bounded Newton-Raphson starting from progress.
    let mut t = progress;
    for _ in 0..8 {
        let err = cubic_bezier_sample(x1, x2, t) - progress;
        if err.abs() < EPS {
            return cubic_bezier_sample(y1, y2, t);
        }
        let deriv = cubic_bezier_derivative(x1, x2, t);
        if deriv.abs() < 1e-12 {
            break;
        }
        let next = t - err / deriv;
        if !(0.0..=1.0).contains(&next) {
            break;
        }
        t = next;
    }

    // Bounded bisection fallback on [0, 1].
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    t = progress;
    for _ in 0..64 {
        let x = cubic_bezier_sample(x1, x2, t);
        let err = x - progress;
        if err.abs() < EPS || (hi - lo) < 1e-13 {
            break;
        }
        if x < progress {
            lo = t;
        } else {
            hi = t;
        }
        t = 0.5 * (lo + hi);
    }
    cubic_bezier_sample(y1, y2, t)
}

// --- Bulk arithmetic & reductions (fuel proportional to slice length) ---

#[allow(clippy::too_many_arguments)]
fn bulk_binary_op(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
    op: fn(f64, f64) -> f64,
) -> Result<()> {
    let a = mem.read_f64_slice(a_block, a_start, len)?;
    let b = mem.read_f64_slice(b_block, b_start, len)?;
    let out: Vec<f64> = a.into_iter().zip(b).map(|(x, y)| op(x, y)).collect();
    mem.write_f64_slice(dst_block, dst_start, &out)
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_add(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        |x, y| x + y,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_subtract(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        |x, y| x - y,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_multiply(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        |x, y| x * y,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_divide(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        |x, y| x / y,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_min(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        f64::min,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_max(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        f64::max,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_clamp(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    src_block: i64,
    src_start: usize,
    lo: f64,
    hi: f64,
    len: usize,
) -> Result<()> {
    let src = mem.read_f64_slice(src_block, src_start, len)?;
    let out: Vec<f64> = src
        .into_iter()
        .map(|v| {
            if v.is_nan() {
                f64::NAN
            } else {
                v.clamp(lo, hi)
            }
        })
        .collect();
    mem.write_f64_slice(dst_block, dst_start, &out)
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_lerp(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    t: f64,
    len: usize,
) -> Result<()> {
    let a = mem.read_f64_slice(a_block, a_start, len)?;
    let b = mem.read_f64_slice(b_block, b_start, len)?;
    let out: Vec<f64> = a.into_iter().zip(b).map(|(x, y)| x + (y - x) * t).collect();
    mem.write_f64_slice(dst_block, dst_start, &out)
}

pub fn bulk_fill(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    value: f64,
    len: usize,
) -> Result<()> {
    ExperimentalMemory::validate_range(dst_start, len, mem.max_entries)?;
    let mut new_keys = 0usize;
    for offset in 0..len {
        if !mem.f64_slots.contains_key(&(dst_block, dst_start + offset)) {
            new_keys += 1;
        }
    }
    let projected = mem
        .total_entries()
        .checked_add(new_keys)
        .ok_or_else(|| anyhow::anyhow!("experimental VM entry count overflow"))?;
    if projected > mem.max_entries {
        bail!(
            "experimental VM allocation budget exceeded ({projected} > {})",
            mem.max_entries
        );
    }
    mem.consume_fuel(len as u64)?;
    for offset in 0..len {
        mem.f64_slots.insert((dst_block, dst_start + offset), value);
    }
    Ok(())
}

pub fn reduce_sum(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    let values = mem.read_f64_slice(block, start, len)?;
    Ok(values.into_iter().sum())
}

pub fn reduce_product(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    let values = mem.read_f64_slice(block, start, len)?;
    Ok(values.into_iter().product())
}

pub fn reduce_min(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    if len == 0 {
        bail!("reduce_min requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut best = values[0];
    for &v in &values[1..] {
        if v.total_cmp(&best).is_lt() {
            best = v;
        }
    }
    Ok(best)
}

pub fn reduce_max(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    if len == 0 {
        bail!("reduce_max requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut best = values[0];
    for &v in &values[1..] {
        if v.total_cmp(&best).is_gt() {
            best = v;
        }
    }
    Ok(best)
}

pub fn reduce_mean(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    if len == 0 {
        bail!("reduce_mean requires a non-empty slice");
    }
    let sum = reduce_sum(mem, block, start, len)?;
    Ok(sum / (len as f64))
}

/// Population variance using Welford's single-pass algorithm.
pub fn reduce_variance(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    if len == 0 {
        bail!("reduce_variance requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut mean = 0.0_f64;
    let mut m2 = 0.0_f64;
    for (idx, v) in values.into_iter().enumerate() {
        let count = (idx + 1) as f64;
        let delta = v - mean;
        mean += delta / count;
        let delta2 = v - mean;
        m2 += delta * delta2;
    }
    Ok(m2 / (len as f64))
}

pub fn reduce_stddev(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    Ok(reduce_variance(mem, block, start, len)?.sqrt())
}

pub fn reduce_argmin(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<usize> {
    if len == 0 {
        bail!("reduce_argmin requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut best_idx = 0;
    let mut best_val = values[0];
    for (idx, &v) in values.iter().enumerate().skip(1) {
        if v.total_cmp(&best_val).is_lt() {
            best_val = v;
            best_idx = idx;
        }
    }
    Ok(best_idx)
}

pub fn reduce_argmax(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<usize> {
    if len == 0 {
        bail!("reduce_argmax requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut best_idx = 0;
    let mut best_val = values[0];
    for (idx, &v) in values.iter().enumerate().skip(1) {
        if v.total_cmp(&best_val).is_gt() {
            best_val = v;
            best_idx = idx;
        }
    }
    Ok(best_idx)
}

pub fn prefix_sum(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    src_block: i64,
    src_start: usize,
    len: usize,
) -> Result<()> {
    let src = mem.read_f64_slice(src_block, src_start, len)?;
    let mut acc = 0.0_f64;
    let out: Vec<f64> = src
        .into_iter()
        .map(|v| {
            acc += v;
            acc
        })
        .collect();
    mem.write_f64_slice(dst_block, dst_start, &out)
}

pub fn array_reverse(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<()> {
    let mut values = mem.read_f64_slice(block, start, len)?;
    values.reverse();
    mem.write_f64_slice(block, start, &values)
}

pub fn array_sort(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<()> {
    let mut values = mem.read_f64_slice(block, start, len)?;
    if len > 1 {
        let log_factor = (usize::BITS - (len - 1).leading_zeros()) as u64;
        mem.consume_fuel((len as u64).saturating_mul(log_factor))?;
        values.sort_by(f64::total_cmp);
    }
    mem.write_f64_slice(block, start, &values)
}

pub fn array_binary_search(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
    target: f64,
) -> Result<Option<usize>> {
    ExperimentalMemory::validate_range(start, len, mem.max_entries)?;
    if len == 0 {
        return Ok(None);
    }
    let log_cost = (usize::BITS - len.leading_zeros()) as u64;
    mem.consume_fuel(log_cost.max(1))?;
    let mut lo = 0usize;
    let mut hi = len;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let val = mem.get_f64(block, start + mid);
        match val.total_cmp(&target) {
            std::cmp::Ordering::Equal => return Ok(Some(mid)),
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    Ok(None)
}

// --- Typed Int64 / UInt64 & bitwise ---

pub fn int_add_wrapping(a: i64, b: i64) -> i64 {
    a.wrapping_add(b)
}

pub fn int_add_checked(a: i64, b: i64) -> Result<i64> {
    a.checked_add(b)
        .ok_or_else(|| anyhow::anyhow!("i64 addition overflow: {a} + {b}"))
}

pub fn int_add_saturating(a: i64, b: i64) -> i64 {
    a.saturating_add(b)
}

pub fn int_sub_wrapping(a: i64, b: i64) -> i64 {
    a.wrapping_sub(b)
}

pub fn int_mul_wrapping(a: i64, b: i64) -> i64 {
    a.wrapping_mul(b)
}

pub fn int_div_checked(a: i64, b: i64) -> Result<i64> {
    if b == 0 {
        bail!("i64 division by zero");
    }
    a.checked_div(b)
        .ok_or_else(|| anyhow::anyhow!("i64 division overflow: {a} / {b}"))
}

pub fn int_rem_checked(a: i64, b: i64) -> Result<i64> {
    if b == 0 {
        bail!("i64 remainder by zero");
    }
    a.checked_rem(b)
        .ok_or_else(|| anyhow::anyhow!("i64 remainder overflow: {a} % {b}"))
}

pub fn int_negate_wrapping(a: i64) -> i64 {
    a.wrapping_neg()
}

pub fn int_abs_wrapping(a: i64) -> i64 {
    a.wrapping_abs()
}

pub fn int_min(a: i64, b: i64) -> i64 {
    a.min(b)
}

pub fn int_max(a: i64, b: i64) -> i64 {
    a.max(b)
}

pub fn int_clamp(x: i64, lo: i64, hi: i64) -> i64 {
    x.clamp(lo, hi)
}

pub fn bit_and(a: u64, b: u64) -> u64 {
    a & b
}

pub fn bit_or(a: u64, b: u64) -> u64 {
    a | b
}

pub fn bit_xor(a: u64, b: u64) -> u64 {
    a ^ b
}

pub fn bit_not(a: u64) -> u64 {
    !a
}

/// Logical left shift; returns `0` when `shift >= 64`.
pub fn shift_left(a: u64, shift: u32) -> u64 {
    if shift >= 64 {
        0
    } else {
        a << shift
    }
}

/// Arithmetic right shift; fills with sign bit when `shift >= 64`.
pub fn shift_right_arith(a: i64, shift: u32) -> i64 {
    if shift >= 64 {
        a >> 63
    } else {
        a >> shift
    }
}

/// Logical right shift; returns `0` when `shift >= 64`.
pub fn shift_right_unsigned(a: u64, shift: u32) -> u64 {
    if shift >= 64 {
        0
    } else {
        a >> shift
    }
}

pub fn rotate_left(a: u64, n: u32) -> u64 {
    a.rotate_left(n)
}

pub fn rotate_right(a: u64, n: u32) -> u64 {
    a.rotate_right(n)
}

pub fn pop_count(a: u64) -> u32 {
    a.count_ones()
}

pub fn count_leading_zeros(a: u64) -> u32 {
    a.leading_zeros()
}

pub fn count_trailing_zeros(a: u64) -> u32 {
    a.trailing_zeros()
}

// --- Vector, matrix & quaternion (FP64) ---

pub fn vec3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn vec3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn vec3_len_sq(v: [f64; 3]) -> f64 {
    vec3_dot(v, v)
}

pub fn vec3_len(v: [f64; 3]) -> f64 {
    vec3_len_sq(v).sqrt()
}

pub fn vec3_normalize(v: [f64; 3]) -> [f64; 3] {
    let len = vec3_len(v);
    if len == 0.0 || !len.is_finite() {
        [0.0, 0.0, 0.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

pub fn vec3_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    vec3_len([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// Row-major 4x4 matrix multiplication (`a * b`).
pub fn mat4_mul(a: [f64; 16], b: [f64; 16]) -> [f64; 16] {
    let mut out = [0.0_f64; 16];
    for row in 0..4 {
        for col in 0..4 {
            let mut sum = 0.0_f64;
            for k in 0..4 {
                sum += a[row * 4 + k] * b[k * 4 + col];
            }
            out[row * 4 + col] = sum;
        }
    }
    out
}

/// 4x4 matrix transpose.
pub fn mat4_transpose(m: [f64; 16]) -> [f64; 16] {
    let mut out = [0.0_f64; 16];
    for row in 0..4 {
        for col in 0..4 {
            out[col * 4 + row] = m[row * 4 + col];
        }
    }
    out
}

/// Quaternion multiplication using `[x, y, z, w]` layout.
pub fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// Quaternion normalization using `[x, y, z, w]` layout.
/// Returns identity `[0.0, 0.0, 0.0, 1.0]` for zero-length inputs.
pub fn quat_normalize(q: [f64; 4]) -> [f64; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len == 0.0 || !len.is_finite() {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    }
}

/// Shortest-path spherical linear interpolation between quaternions (`[x, y, z, w]`).
pub fn quat_slerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let a = quat_normalize(a);
    let mut b = quat_normalize(b);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];

    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }

    if dot > 1.0 - 1e-6 {
        return quat_normalize([
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]);
    }

    let theta = libm::acos(dot.clamp(-1.0, 1.0));
    let sin_theta = libm::sin(theta);
    let wa = libm::sin((1.0 - t) * theta) / sin_theta;
    let wb = libm::sin(t * theta) / sin_theta;
    quat_normalize([
        wa * a[0] + wb * b[0],
        wa * a[1] + wb * b[1],
        wa * a[2] + wb * b[2],
        wa * a[3] + wb * b[3],
    ])
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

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
        assert!(
            validate_instruction_allowed("Bogus", RuntimeMode::FullExperimental, false).is_err()
        );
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
}
