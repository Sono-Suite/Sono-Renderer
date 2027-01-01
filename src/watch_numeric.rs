use anyhow::{Context, Result};

#[path = "watch_float_math.rs"]
mod float_math;

/// Round a renderer-hosted Watch value to the binary32 precision used by the
/// Sonolus 1.1.4 node, stack, and memory representations. The renderer keeps
/// these values in `f64` containers for its platform-independent APIs, so this
/// conversion is applied at Watch value boundaries.
pub(crate) fn watch_single(value: f64) -> f64 {
    f64::from(value as f32)
}

/// Evaluate Sonolus `Add` by folding from the first value to the last.
///
/// Starting with the first value matters for a single-argument input such as
/// negative zero: no addition operation should change that value.
pub(crate) fn add_values(values: &[f64]) -> Result<f64> {
    let (first, rest) = values
        .split_first()
        .context("variadic function requires an argument")?;
    Ok(rest.iter().fold(watch_single(*first), |result, value| {
        watch_single(result + watch_single(*value))
    }))
}

/// Evaluate Sonolus `Multiply` by folding from the first value to the last.
pub(crate) fn multiply_values(values: &[f64]) -> Result<f64> {
    let (first, rest) = values
        .split_first()
        .context("variadic function requires an argument")?;
    Ok(rest.iter().fold(watch_single(*first), |result, value| {
        watch_single(result * watch_single(*value))
    }))
}

/// Evaluate variadic Watch arithmetic with a binary32 rounding point after
/// every operation, matching the single-precision interpreter stack.
fn fold_single(values: &[f64], mut apply: impl FnMut(f64, f64) -> f64) -> Result<f64> {
    let (first, rest) = values
        .split_first()
        .context("variadic function requires an argument")?;
    Ok(rest.iter().fold(watch_single(*first), |result, value| {
        watch_single(apply(result, watch_single(*value)))
    }))
}

pub(crate) fn subtract_values(values: &[f64]) -> Result<f64> {
    fold_single(values, |left, right| left - right)
}

pub(crate) fn divide_values(values: &[f64]) -> Result<f64> {
    fold_single(values, |left, right| left / right)
}

pub(crate) fn power_values(values: &[f64]) -> Result<f64> {
    fold_single(values, power)
}

pub(crate) fn modulus_values(values: &[f64]) -> Result<f64> {
    let (first, rest) = values
        .split_first()
        .context("variadic function requires an argument")?;
    rest.iter().try_fold(watch_single(*first), |result, value| {
        mathematical_modulus(result, watch_single(*value)).map(watch_single)
    })
}

/// `Power`: binary32 with the C `pow` special cases.
pub(crate) fn power(base: f64, exponent: f64) -> f64 {
    f64::from(float_math::pow(base as f32, exponent as f32))
}

/// IEEE 754 minNum: a NaN operand is ignored and -0.0 orders below +0.0.
pub(crate) fn minimum(left: f64, right: f64) -> f64 {
    if left.is_nan() || (!right.is_nan() && right.total_cmp(&left).is_lt()) {
        right
    } else {
        left
    }
}

/// IEEE 754 maxNum, the counterpart of `minimum`.
pub(crate) fn maximum(left: f64, right: f64) -> f64 {
    if left.is_nan() || (!right.is_nan() && right.total_cmp(&left).is_gt()) {
        right
    } else {
        left
    }
}

/// `max(low, min(high, value))`: NaN `value` gives `high`, inverted bounds give `low`.
pub(crate) fn clamp(value: f64, low: f64, high: f64) -> f64 {
    maximum(low, minimum(high, value))
}

/// `value` limited to [0, 1]; NaN becomes 1 and negative zero becomes positive zero.
pub(crate) fn clamp_unit(value: f64) -> f64 {
    maximum(minimum(value, 1.0), 0.0)
}

macro_rules! single_unary {
    ($($name:ident => $routine:ident),*) => {$(
        pub(crate) fn $name(value: f64) -> f64 {
            f64::from(float_math::$routine(value as f32))
        }
    )*};
}

single_unary!(
    sine => sin, cosine => cos, tangent => tan, arcsine => asin, arccosine => acos,
    arctangent => atan, hyperbolic_sine => sinh, hyperbolic_cosine => cosh,
    hyperbolic_tangent => tanh, natural_log => ln
);

pub(crate) fn arctangent2(y: f64, x: f64) -> f64 {
    f64::from(float_math::atan2(y as f32, x as f32))
}

/// `RemapClamped` limits the result, not the ratio, to the ordered output bounds.
pub(crate) fn clamp_between(value: f64, first: f64, second: f64) -> f64 {
    clamp(value, minimum(first, second), maximum(first, second))
}

/// `Radian`: a binary32 product with the binary32 constant.
pub(crate) fn radians(value: f64) -> f64 {
    value * f64::from(std::f32::consts::PI / 180.0)
}

/// `Degree`: a binary32 product with the binary32 constant.
pub(crate) fn degrees(value: f64) -> f64 {
    value * f64::from(57.295_78_f32)
}

/// `LifeScheduled` values are 32-bit integers: truncated, saturated, NaN 0.
pub(crate) fn life_value(value: f64) -> f64 {
    f64::from(value as f32 as i32)
}

pub(crate) fn remainder_values(values: &[f64]) -> Result<f64> {
    fold_single(values, remainder)
}

pub(crate) fn single_add(left: f64, right: f64) -> f64 {
    watch_single(watch_single(left) + watch_single(right))
}

pub(crate) fn single_subtract(left: f64, right: f64) -> f64 {
    watch_single(watch_single(left) - watch_single(right))
}

pub(crate) fn single_multiply(left: f64, right: f64) -> f64 {
    watch_single(watch_single(left) * watch_single(right))
}

pub(crate) fn single_divide(left: f64, right: f64) -> f64 {
    watch_single(watch_single(left) / watch_single(right))
}

/// Evaluate Sonolus 1.1.5 `Mod`: `rem(b + rem(a, b), b)`.
pub(crate) fn mathematical_modulus(left: f64, right: f64) -> Result<f64> {
    let divisor = watch_single(right);
    Ok(remainder(
        single_add(divisor, remainder(left, divisor)),
        divisor,
    ))
}

/// Evaluate Sonolus `Rem`: a dividend smaller in magnitude than the divisor is
/// returned unchanged, otherwise `a - trunc(a / b) * b` in binary64, rounded.
pub(crate) fn remainder(left: f64, right: f64) -> f64 {
    let (left, right) = (watch_single(left), watch_single(right));
    if left.abs() < right.abs() {
        return left;
    }
    watch_single(left - (left / right).trunc() * right)
}

/// Returns the greatest integer less than or equal to `value`.
pub(crate) fn floor(value: f64) -> f64 {
    value.floor()
}

/// Returns the smallest integer greater than or equal to `value`.
pub(crate) fn ceil(value: f64) -> f64 {
    value.ceil()
}

/// `Round`: halves to even; a zero result keeps the sign of the operand.
pub(crate) fn round(value: f64) -> f64 {
    value.round_ties_even()
}

/// Returns the integer part of `value`, truncated toward zero.
pub(crate) fn trunc(value: f64) -> f64 {
    value.trunc()
}

#[cfg(test)]
mod tests {
    use super::{
        add_values, divide_values, mathematical_modulus, multiply_values, remainder,
        subtract_values,
    };

    #[test]
    fn variadic_add_and_multiply_fold_from_the_first_value_in_order() {
        assert_eq!(add_values(&[1.0e16, -1.0e16, 1.0]).unwrap(), 1.0);
        assert!(multiply_values(&[1.0e308, 1.0e308, 0.0]).unwrap().is_nan());
    }

    #[test]
    fn single_argument_add_preserves_negative_zero() {
        assert_eq!(add_values(&[-0.0]).unwrap().to_bits(), (-0.0_f64).to_bits());
    }

    #[test]
    fn variadic_add_and_subtract_round_each_intermediate_result_to_binary32() {
        assert_eq!(
            add_values(&[16_777_216.0, 1.0, -16_777_216.0]).unwrap(),
            0.0
        );
        assert_eq!(
            subtract_values(&[16_777_216.0, 1.0, 16_777_216.0]).unwrap(),
            -1.0
        );
        assert_eq!(
            divide_values(&[1.0, 3.0, 3.0]).unwrap(),
            f64::from((1.0f32 / 3.0) / 3.0)
        );
    }

    #[test]
    fn mathematical_modulus_matches_sonolus_v1_1_5_fmodf_formula() {
        // Verified against Sonolus v1.1.5 `Mod` semantics:
        // fmodf(fmodf(lhs, rhs) + rhs, rhs).
        for (left, right, expected) in [
            (-7.0, 3.0, 2.0),
            (7.0, 3.0, 1.0),
            (-7.5, 2.0, 0.5),
            (-7.0, -3.0, -1.0),
            (7.0, -3.0, -2.0),
            (-1.0e-20, 1.0, 0.0),
            // In binary32, fmodf(1.0, 1e30) + 1e30 rounds to 1e30, then fmodf returns 0.0.
            (1.0, 1.0e30, 0.0),
        ] {
            assert_eq!(
                mathematical_modulus(left, right).unwrap(),
                expected,
                "{left} Mod {right}"
            );
        }
        assert!(mathematical_modulus(1.0, 0.0).unwrap().is_nan());
        assert!(mathematical_modulus(1.0, -0.0).unwrap().is_nan());
    }

    #[test]
    fn remainder_keeps_the_dividend_sign_and_follows_ieee_zero_divisor_behavior() {
        assert_eq!(remainder(-7.0, 3.0), -1.0);
        assert_eq!(remainder(1.0, 1.0e308), 1.0);
        assert!(remainder(1.0, 0.0).is_nan());
    }
}
