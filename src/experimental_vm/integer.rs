//! Typed Int64 / UInt64 arithmetic and bitwise operations.

use anyhow::{bail, Result};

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
