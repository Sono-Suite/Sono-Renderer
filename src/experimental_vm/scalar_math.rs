//! Extended FP64 scalar math, hyperbolic, combinatorics, and angle helpers.

use std::f64::consts::{PI, TAU};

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
