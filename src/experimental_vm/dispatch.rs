//! Dispatchers, argument parsers, and mode/precedence validation for
//! experimental VM instructions.

use anyhow::{bail, Result};

use super::bezier::{bezier_cubic, bezier_ease, bezier_evaluate, bezier_linear, bezier_quadratic};
use super::bulk::{
    array_binary_search, array_reverse, array_sort, bulk_add, bulk_clamp, bulk_divide, bulk_fill,
    bulk_lerp, bulk_max, bulk_min, bulk_multiply, bulk_subtract, prefix_sum, reduce_argmax,
    reduce_argmin, reduce_max, reduce_mean, reduce_min, reduce_product, reduce_stddev, reduce_sum,
    reduce_variance,
};
use super::integer::{
    bit_and, bit_not, bit_or, bit_xor, count_leading_zeros, count_trailing_zeros, int_abs_wrapping,
    int_add_checked, int_add_saturating, int_add_wrapping, int_clamp, int_div_checked, int_max,
    int_min, int_mul_wrapping, int_negate_wrapping, int_rem_checked, int_sub_wrapping, pop_count,
    rotate_left, rotate_right, shift_left, shift_right_arith, shift_right_unsigned,
};
use super::linalg::{
    mat4_mul, mat4_transpose, quat_mul, quat_normalize, quat_slerp, vec3_cross, vec3_distance,
    vec3_dot, vec3_len, vec3_len_sq, vec3_normalize,
};
use super::memory::ExperimentalMemory;
use super::mode::RuntimeMode;
use super::registry::{lookup_instruction, ExperimentalInstructionMeta, InstructionCategory};
use super::scalar_math::{
    acosh, angle_difference, angle_lerp, asinh, atanh, binomial, cbrt, copysign,
    degrees_to_radians, expm1, factorial, fma, gcd, hypot, is_finite, is_infinite, is_nan, lcm,
    log1p, log2, move_towards, next_after, radians_to_degrees, round_even, saturate, sign_bit,
    smootherstep, smoothstep, wrap_angle,
};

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

pub(super) fn validate_instruction_allowed_with_meta(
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
