//! Testing VM helpers: hand-written Sonolus 1.1.5 easing and float rules, the graph builder,
//! the seeded PRNG and small conversion helpers used by the reference tests.

use super::*;

pub(crate) fn ref_ease(name: &str, value: f64) -> Option<f64> {
    let suffix = name.strip_prefix("Ease")?;
    let (direction, family) = ["InOut", "OutIn", "In", "Out"]
        .into_iter()
        .find_map(|d| suffix.strip_prefix(d).map(|f| (d, f)))?;
    if !matches!(
        family,
        "Sine" | "Quad" | "Cubic" | "Quart" | "Quint" | "Expo" | "Circ" | "Back" | "Elastic"
    ) {
        return None;
    }

    pub(crate) fn ease_in(family: &str, x: f64) -> f64 {
        match family {
            "Sine" => 1.0 - (x * std::f64::consts::FRAC_PI_2).cos(),
            "Quad" => x * x,
            "Cubic" => x * x * x,
            "Quart" => x * x * x * x,
            "Quint" => x * x * x * x * x,
            "Expo" => {
                if x == 0.0 {
                    0.0
                } else {
                    (10.0 * x - 10.0).exp2()
                }
            }
            "Circ" => 1.0 - (1.0 - x * x).sqrt(),
            "Back" => {
                pub(crate) const C1: f64 = 1.70158;
                pub(crate) const C3: f64 = C1 + 1.0;
                C3 * x * x * x - C1 * x * x
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    -(10.0 * x - 10.0).exp2()
                        * ((x * 10.0 - 10.75) * (2.0 * std::f64::consts::PI / 3.0)).sin()
                }
            }
            _ => unreachable!(),
        }
    }

    pub(crate) fn ease_out(family: &str, x: f64) -> f64 {
        match family {
            "Sine" => (x * std::f64::consts::FRAC_PI_2).sin(),
            "Quad" => 1.0 - (1.0 - x) * (1.0 - x),
            "Cubic" => {
                let t = 1.0 - x;
                1.0 - t * t * t
            }
            "Quart" => {
                let t = 1.0 - x;
                1.0 - t * t * t * t
            }
            "Quint" => {
                let t = 1.0 - x;
                1.0 - t * t * t * t * t
            }
            "Expo" => {
                if x == 1.0 {
                    1.0
                } else {
                    -((-10.0 * x) * std::f64::consts::LN_2).exp_m1()
                }
            }
            "Circ" => (1.0 - (x - 1.0) * (x - 1.0)).sqrt(),
            "Back" => {
                pub(crate) const C1: f64 = 1.70158;
                pub(crate) const C3: f64 = C1 + 1.0;
                let t = x - 1.0;
                1.0 + C3 * t * t * t + C1 * t * t
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    (-10.0 * x).exp2()
                        * ((x * 10.0 - 0.75) * (2.0 * std::f64::consts::PI / 3.0)).sin()
                        + 1.0
                }
            }
            _ => unreachable!(),
        }
    }

    Some(match direction {
        "In" => ease_in(family, value),
        "Out" => ease_out(family, value),
        "InOut" => match family {
            "Back" => {
                pub(crate) const C1: f64 = 1.70158;
                let c2 = C1 * 1.525;
                if value < 0.5 {
                    let d = 2.0 * value;
                    d * d * ((c2 + 1.0) * d - c2) / 2.0
                } else {
                    let s = 2.0 * value - 2.0;
                    (s * s * ((c2 + 1.0) * s + c2) + 2.0) / 2.0
                }
            }
            "Elastic" => {
                if value == 0.0 {
                    0.0
                } else if value == 1.0 {
                    1.0
                } else {
                    let c5 = 2.0 * std::f64::consts::PI / 4.5;
                    if value < 0.5 {
                        -((20.0 * value - 10.0).exp2() * ((20.0 * value - 11.125) * c5).sin()) / 2.0
                    } else {
                        (((-20.0 * value + 10.0).exp2()) * ((20.0 * value - 11.125) * c5).sin())
                            / 2.0
                            + 1.0
                    }
                }
            }
            _ => {
                if value < 0.5 {
                    ease_in(family, value * 2.0) / 2.0
                } else {
                    ease_out(family, value * 2.0 - 1.0) / 2.0 + 0.5
                }
            }
        },
        "OutIn" => {
            if value < 0.5 {
                ease_out(family, value * 2.0) / 2.0
            } else {
                ease_in(family, value * 2.0 - 1.0) / 2.0 + 0.5
            }
        }
        _ => return None,
    })
}

pub(crate) fn f32_boundary(v: f64) -> f64 {
    f64::from(v as f32)
}

pub(crate) fn math_mod_f32(lhs: f64, rhs: f64) -> f64 {
    let l = lhs as f32;
    let r = rhs as f32;
    f64::from(((l % r) + r) % r)
}

pub(crate) fn fold_f32(values: &[f64], op: impl Fn(f64, f64) -> f64) -> Result<f64, String> {
    let (first, rest) = values
        .split_first()
        .ok_or_else(|| "variadic op requires at least one argument".to_owned())?;
    Ok(rest
        .iter()
        .fold(f32_boundary(*first), |acc, &v| f32_boundary(op(acc, v))))
}

pub(crate) fn require_arity(func: &str, got: usize, expected: usize) -> Result<(), String> {
    if got != expected {
        return Err(format!("{func} expects {expected} args, got {got}"));
    }
    Ok(())
}

pub(crate) fn to_i64(value: f64) -> Result<i64, String> {
    if !value.is_finite()
        || value.fract() != 0.0
        || value < i64::MIN as f64
        || value >= I64_UPPER_BOUND_EXCLUSIVE
    {
        return Err(format!("expected finite integer, got {value}"));
    }
    Ok(value as i64)
}

pub(crate) fn to_usize(value: f64) -> Result<usize, String> {
    let upper = (usize::MAX as u128 + 1) as f64;
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value >= upper {
        return Err(format!("expected finite non-negative integer, got {value}"));
    }
    Ok(value as usize)
}

pub(crate) fn to_usize_for_block(block: i64, value: f64) -> Result<Option<usize>, String> {
    if matches!(block, 4000..=4002) && value.is_finite() && value < 0.0 {
        return Ok(None);
    }
    to_usize(value).map(Some)
}

// ---------------- Graph builder helpers ----------------

pub(crate) struct Graph {
    pub(crate) nodes: Vec<EngineNode>,
}

impl Graph {
    pub(crate) fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    pub(crate) fn val(&mut self, v: f64) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(EngineNode {
            func: None,
            args: Vec::new(),
            value: Some(json!(v)),
            extra: BTreeMap::new(),
        });
        idx
    }

    pub(crate) fn call(&mut self, func: &str, args: &[usize]) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(EngineNode {
            func: Some(func.to_owned()),
            args: args.iter().map(|&a| json!(a)).collect(),
            value: None,
            extra: BTreeMap::new(),
        });
        idx
    }
}

/// Deterministic xorshift64 PRNG for seeded randomized testing.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub(crate) fn usize(&mut self, max: usize) -> usize {
        (self.next() as usize) % max
    }

    pub(crate) fn choice<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.usize(items.len())]
    }
}

pub(crate) fn assert_f64_same_value(actual: f64, expected: f64, context: &str) {
    if actual.is_nan() && expected.is_nan() {
        return;
    }
    assert_eq!(
        actual.to_bits(),
        expected.to_bits(),
        "{context}: bit mismatch (actual={actual} [0x{:016x}], expected={expected} [0x{:016x}])",
        actual.to_bits(),
        expected.to_bits()
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VmErrorKind {
    EvalLimit,
    StackDepth,
    WriteDenied,
    InvalidAddress,
    InvalidArg,
    UnsupportedOp,
    Other,
}

pub(crate) fn classify_vm_error(message: &str) -> VmErrorKind {
    let lower = message.to_ascii_lowercase();
    if lower.contains("evaluation limit") || lower.contains("eval limit") {
        VmErrorKind::EvalLimit
    } else if lower.contains("recursion limit") || lower.contains("stack depth") {
        VmErrorKind::StackDepth
    } else if lower.contains("read-only") || lower.contains("denied") {
        VmErrorKind::WriteDenied
    } else if lower.contains("stack index")
        || lower.contains("out of range")
        || lower.contains("out of bounds")
        || lower.contains("exceeds")
        || lower.contains("invalid node")
        || lower.contains("invalid address")
        || lower.contains("missing node")
        || lower.contains("address")
    {
        VmErrorKind::InvalidAddress
    } else if lower.contains("unsupported")
        || lower.contains("unknown")
        || lower.contains("strict policy rejects")
    {
        VmErrorKind::UnsupportedOp
    } else if lower.contains("requires")
        || lower.contains("expects")
        || lower.contains("expected finite")
        || lower.contains("does not take arguments")
        || lower.contains("must be")
        || lower.contains("invalid")
        || lower.contains("got ")
        || lower.contains("outside a block")
        || lower.contains("__ref_break__")
    {
        VmErrorKind::InvalidArg
    } else {
        VmErrorKind::Other
    }
}
