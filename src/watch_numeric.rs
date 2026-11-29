use anyhow::{bail, Context, Result};

/// Evaluate Sonolus `Add` by folding from the first value to the last.
///
/// Starting with the first value matters for a single-argument input such as
/// negative zero: no addition operation should change that value.
pub(crate) fn add_values(values: &[f64]) -> Result<f64> {
    let (first, rest) = values
        .split_first()
        .context("variadic function requires an argument")?;
    Ok(rest.iter().fold(*first, |result, value| result + value))
}

/// Evaluate Sonolus `Multiply` by folding from the first value to the last.
pub(crate) fn multiply_values(values: &[f64]) -> Result<f64> {
    let (first, rest) = values
        .split_first()
        .context("variadic function requires an argument")?;
    Ok(rest.iter().fold(*first, |result, value| result * value))
}

/// Evaluate the renderer's Sonolus `Mod` operation.
///
/// Sonolus 0.6.0 release notes say `Mod` changed to mathematical modulo, while
/// the separately documented `Rem` function was added in 0.7.0. The current
/// `Mod` function documentation does not specify the
/// negative-divisor convention, so this preserves the renderer's established
/// nonnegative residue convention while using `rem_euclid` to avoid the
/// precision loss caused by adding the modulus to every result.
pub(crate) fn mathematical_modulus(left: f64, right: f64) -> Result<f64> {
    if right == 0.0 {
        bail!("modulus by zero");
    }

    Ok(left.rem_euclid(right.abs()))
}

/// Evaluate Sonolus `Rem` using floating-point remainder semantics.
pub(crate) fn remainder(left: f64, right: f64) -> f64 {
    left % right
}

/// Returns the greatest integer less than or equal to `value`.
pub(crate) fn floor(value: f64) -> f64 {
    value.floor()
}

/// Returns the smallest integer greater than or equal to `value`.
pub(crate) fn ceil(value: f64) -> f64 {
    value.ceil()
}

/// Returns a nearest integer using Rust's current `f64::round` tie rule.
/// Sonolus documents the nearest-integer result but does not specify ties.
pub(crate) fn round(value: f64) -> f64 {
    value.round()
}

/// Returns the integer part of `value`, truncated toward zero.
pub(crate) fn trunc(value: f64) -> f64 {
    value.trunc()
}

#[cfg(test)]
mod tests {
    use super::{add_values, mathematical_modulus, multiply_values, remainder};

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
    fn mathematical_modulus_matches_floor_remainder_for_positive_divisors() {
        for (left, right, expected) in [
            (-7.0, 3.0, 2.0),
            (7.0, 3.0, 1.0),
            (-7.5, 2.0, 0.5),
            (1.0, 1.0e308, 1.0),
        ] {
            assert_eq!(
                mathematical_modulus(left, right).unwrap(),
                expected,
                "{left} Mod {right}"
            );
        }
    }

    #[test]
    fn mathematical_modulus_rejects_zero_divisors() {
        assert!(mathematical_modulus(1.0, 0.0)
            .unwrap_err()
            .to_string()
            .contains("modulus by zero"));
        assert!(mathematical_modulus(1.0, -0.0).is_err());
    }

    #[test]
    fn remainder_keeps_the_dividend_sign_and_follows_ieee_zero_divisor_behavior() {
        assert_eq!(remainder(-7.0, 3.0), -1.0);
        assert_eq!(remainder(1.0, 1.0e308), 1.0);
        assert!(remainder(1.0, 0.0).is_nan());
    }
}
