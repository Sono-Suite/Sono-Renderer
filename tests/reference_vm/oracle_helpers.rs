//! Testing VM helpers: hand-written Sonolus 1.1.5 easing and float rules, the graph builder,
//! the seeded PRNG and small conversion helpers used by the reference tests.

use super::*;

/// Sonolus clamps every easing input to [0, 1] and evaluates the curve in binary32
/// (compatibility research). NaN clamps to 1. Only the transcendental functions and
/// their argument conversion use binary64.
pub(crate) fn ref_ease(name: &str, value: f64) -> Option<f64> {
    let suffix = name.strip_prefix("Ease")?;
    let (direction, family) = ["InOut", "OutIn", "In", "Out"]
        .into_iter()
        .find_map(|d| suffix.strip_prefix(d).map(|f| (d, f)))?;
    let x = clamp01(value) as f32;
    let result = match family {
        "Sine" => ease_sine(direction, x),
        "Quad" => ease_power(direction, 2, x),
        "Cubic" => ease_power(direction, 3, x),
        "Quart" => ease_power(direction, 4, x),
        "Quint" => ease_power(direction, 5, x),
        "Expo" => ease_expo(direction, x),
        "Circ" => ease_circ(direction, x),
        "Back" => ease_back(direction, x),
        "Elastic" => ease_elastic(direction, x),
        _ => return None,
    };
    Some(f64::from(result))
}

/// `value` limited to [0, 1]; NaN becomes 1 and negative zero is kept.
pub(crate) fn clamp01(value: f64) -> f64 {
    let upper = if value > 1.0 || value.is_nan() {
        1.0
    } else {
        value
    };
    if upper < 0.0 {
        0.0
    } else {
        upper
    }
}

fn sin32(x: f32) -> f32 {
    f64::from(x).sin() as f32
}

fn cos32(x: f32) -> f32 {
    f64::from(x).cos() as f32
}

fn pow2(x: f32) -> f32 {
    2.0_f64.powf(f64::from(x)) as f32
}

fn ease_sine(direction: &str, x: f32) -> f32 {
    let pi = std::f32::consts::PI;
    match direction {
        "In" => 1.0 - cos32(x * pi * 0.5),
        "Out" => sin32(x * pi * 0.5),
        "InOut" => (cos32(x * pi) - 1.0) * -0.5,
        _ if x < 0.5 => sin32(x * pi) * 0.5,
        _ => cos32((x - 0.5) * pi) * -0.5 + 1.0,
    }
}

/// Quad, Cubic, Quart and Quint, multiplying one factor at a time.
fn ease_power(direction: &str, degree: u32, x: f32) -> f32 {
    let times = |start: f32, factor: f32| (1..degree).fold(start, |acc, _| acc * factor);
    match direction {
        "In" => times(x, x),
        "Out" => 1.0 - times(1.0 - x, 1.0 - x),
        "InOut" if x < 0.5 => times((1u32 << (degree - 1)) as f32 * x, x),
        "InOut" => {
            let u = 2.0 - (x + x);
            times(u, u) * -0.5 + 1.0
        }
        _ if x < 0.5 => {
            let u = 1.0 - (x + x);
            0.5 - times(u * 0.5, u)
        }
        _ => {
            let u = (x + x) - 1.0;
            times(u * 0.5, u) + 0.5
        }
    }
}

fn ease_expo(direction: &str, x: f32) -> f32 {
    match direction {
        "In" if x == 0.0 => 0.0,
        "In" => pow2(x * 10.0 - 10.0),
        "Out" if x == 1.0 => 1.0,
        "Out" => 1.0 - pow2(x * -10.0),
        _ if x == 0.0 => 0.0,
        _ if x == 1.0 => 1.0,
        "InOut" if x < 0.5 => pow2(x * 20.0 - 10.0) * 0.5,
        "InOut" => pow2(10.0 - x * 20.0) * -0.5 + 1.0,
        _ if x < 0.5 => 0.5 - pow2(x * -20.0) * 0.5,
        _ => pow2(x * 20.0 - 20.0) * 0.5 + 0.5,
    }
}

fn ease_circ(direction: &str, x: f32) -> f32 {
    match direction {
        "In" => 1.0 - (1.0 - x * x).sqrt(),
        "Out" => (1.0 - (x - 1.0) * (x - 1.0)).sqrt(),
        "InOut" if x < 0.5 => 0.5 - (x * -4.0 * x + 1.0).sqrt() * 0.5,
        "InOut" => {
            let u = 2.0 - (x + x);
            (1.0 - u * u).sqrt() * 0.5 + 0.5
        }
        _ => {
            let u = (x + x) - 1.0;
            let root = (1.0 - u * u).sqrt();
            if x < 0.5 {
                root * 0.5
            } else {
                root * -0.5 + 1.0
            }
        }
    }
}

/// The overshoot constants are the binary32 values of 1.70158 and derived products;
/// InOut and OutIn use no additional 1.525 factor.
fn ease_back(direction: &str, x: f32) -> f32 {
    const C1: f32 = 1.701_58;
    const C3: f32 = 2.701_58;
    const HIGH: f32 = 1.350_79;
    const LOW: f32 = 0.850_79;
    match direction {
        "In" => C3 * x * x * x - C1 * x * x,
        "Out" => {
            let t = x - 1.0;
            t * (t * (t * C3)) + 1.0 + t * (t * C1)
        }
        "InOut" if x < 0.5 => 10.806_32 * x * x * x - 3.403_16 * x * x,
        "InOut" => {
            let t = (x + x) - 2.0;
            t * (t * (t * HIGH)) + 1.0 + t * (t * LOW)
        }
        _ => {
            let t = (x + x) - 1.0;
            let square = t * (t * LOW);
            let signed = if x < 0.5 { square } else { -square };
            t * (t * (t * HIGH)) + 0.5 + signed
        }
    }
}

fn ease_elastic(direction: &str, x: f32) -> f32 {
    if x == 0.0 {
        return 0.0;
    }
    if x == 1.0 {
        return 1.0;
    }
    // The sine of `(shifted * 2 * pi) / 3`, where `shifted` includes the phase.
    let wave = |shifted: f32| sin32((shifted + shifted) * std::f32::consts::PI / 3.0);
    match direction {
        "In" => {
            let s = x * 10.0;
            -(pow2(s - 10.0) * wave(s - 10.75))
        }
        "Out" => wave(x * 10.0 - 0.75) * pow2(x * -10.0) + 1.0,
        "InOut" => {
            let s = x * 20.0;
            if x < 0.5 {
                wave(s - 10.75) * pow2(s - 10.0) * -0.5
            } else {
                wave(s - 10.75) * pow2(10.0 - s) * 0.5 + 1.0
            }
        }
        _ if x < 0.5 => pow2(x * -20.0) * 0.5 * wave(x * 20.0 - 0.75) + 0.5,
        _ => {
            let s = ((x + x) - 1.0) * 10.0;
            0.5 - pow2(s - 10.0) * 0.5 * wave(s - 10.75)
        }
    }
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

/// 1.1.5 looks resource ids up by exact Single value, so a fractional or non-finite id
/// names nothing and -0.0 names id 0.
pub(crate) fn resource_loaded(ids: &BTreeSet<u32>, id: f64) -> bool {
    let id = f64::from(id as f32);
    id >= 0.0 && id <= f64::from(u32::MAX) && id.fract() == 0.0 && ids.contains(&(id as u32))
}

/// 1.1.5 `CanSpawn`: a whole, non-negative 32-bit id below the archetype count.
pub(crate) fn can_spawn(id: f64, archetype_count: Option<u32>) -> bool {
    let id = id as f32;
    let whole = id >= 0.0 && id < i32::MAX as f32 && id.fract() == 0.0;
    whole && archetype_count.is_none_or(|count| (id as u32) < count)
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

// ---------------- Scalar operations with application-specific edge behaviour ----------------

/// NaN operands return NaN (so `Power(NaN, 0)` and `Power(1, NaN)` are NaN), -1 raised to
/// an infinity is NaN, and a zero result is positive.
pub(crate) fn ref_pow(base: f64, exponent: f64) -> f64 {
    if base.is_nan() || exponent.is_nan() || (base == -1.0 && exponent.is_infinite()) {
        return f64::NAN;
    }
    let result = base.powf(exponent);
    if result == 0.0 {
        0.0
    } else {
        result
    }
}

/// A NaN operand is ignored; equal operands (including signed zeros) give the second.
pub(crate) fn ref_min(a: f64, b: f64) -> f64 {
    if a < b || b.is_nan() {
        a
    } else {
        b
    }
}

/// As `ref_min`, for the larger operand.
pub(crate) fn ref_max(a: f64, b: f64) -> f64 {
    if a > b || b.is_nan() {
        a
    } else {
        b
    }
}

/// Upper bound first, then lower bound: NaN `x` gives `hi`, inverted bounds give `lo`.
pub(crate) fn ref_clamp(x: f64, lo: f64, hi: f64) -> f64 {
    let upper = if hi < x || x.is_nan() { hi } else { x };
    if upper < lo || upper.is_nan() {
        lo
    } else {
        upper
    }
}

/// Halves round to even; both zeros give positive zero, while values that round to zero
/// from below give negative zero.
pub(crate) fn ref_round(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        x.round_ties_even()
    }
}
