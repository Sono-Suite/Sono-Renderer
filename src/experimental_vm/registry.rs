//! Experimental instruction registry, metadata, and lookup helpers.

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
