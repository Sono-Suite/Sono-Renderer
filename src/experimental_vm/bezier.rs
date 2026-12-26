//! Bézier curve evaluation and CSS cubic-bezier easing.

use anyhow::{bail, Result};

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
pub(super) fn cubic_bezier_sample(p1: f64, p2: f64, t: f64) -> f64 {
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
