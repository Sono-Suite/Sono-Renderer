//! Executable tests for the statically established findings targeted at Phase 1 and
//! Phase 2 (VM-DISP-02). Source: the local finding register (compatibility research
//! records, kept outside the repository). Only the finding identifiers are cited here.
//!
//! Each case has an expected value derived independently of production, from the
//! documented contract (official engine-spec pages) or from the mathematical
//! definition. The Testing VM must reproduce every expectation.
//!
//! Production (the desktop interpreter `WatchVm`) is a consistency check only. A
//! mismatch must be listed in `KNOWN_INTERPRETER_DISCREPANCIES`. The list fails on a
//! new mismatch and on a stale entry (listed but now agreeing). Discrepancies in the
//! compiled graph, Sono-GCC and the WASM JIT are not reachable from this crate, so
//! they are listed in `NOT_EXECUTABLE_HERE` with the finding ID and the reason, and
//! their status is not claimed here.

use super::skip_report::report_skip;
use super::*;

/// One finding-derived case: a graph, optional seeded memory and the expected result.
pub(super) struct Case {
    pub(super) finding: &'static str,
    pub(super) name: String,
    pub(super) build: Box<dyn Fn(&mut Graph) -> usize>,
    pub(super) mem: &'static [(i64, usize, f64)],
    pub(super) expected: f64,
    /// Absolute tolerance. Zero means exact. Easing endpoints use a rounding tolerance:
    /// the standard formulas evaluate to about 2.2e-16 at 0 (not a semantic difference).
    pub(super) tol: f64,
}

/// Rounding tolerance for easing endpoint expectations (formula evaluation noise).
const EASE_ENDPOINT_TOL: f64 = 1e-12;

pub(super) fn within(actual: f64, expected: f64, tol: f64) -> bool {
    if actual.is_nan() || expected.is_nan() {
        return actual.is_nan() && expected.is_nan();
    }
    if tol == 0.0 {
        return same_f64_bits(actual, expected);
    }
    (actual - expected).abs() <= tol
}

fn case(
    finding: &'static str,
    name: &str,
    build: impl Fn(&mut Graph) -> usize + 'static,
    mem: &'static [(i64, usize, f64)],
    expected: f64,
) -> Case {
    Case {
        finding,
        name: name.to_owned(),
        build: Box::new(build),
        mem,
        expected,
        tol: 0.0,
    }
}

fn ease_case(
    finding: &'static str,
    name: &str,
    build: impl Fn(&mut Graph) -> usize + 'static,
    expected: f64,
) -> Case {
    Case {
        tol: EASE_ENDPOINT_TOL,
        ..case(finding, name, build, &[], expected)
    }
}

/// Interpreter mismatches that are known and not yet corrected (finding, case).
/// Empty means the interpreter agrees with every executable expectation.
const KNOWN_INTERPRETER_DISCREPANCIES: &[(&str, &str)] = &[
    // Production reads the old value before the value operand runs; 1.1.5 reads it after.
    ("B4-DV5", "set_add_reads_old_value_after_value_operand"),
    // Production errors on a Break with no enclosing Block; 1.1.5 ignores it.
    ("B6-BR", "break_leaves_the_enclosing_block_not_the_loop"),
];

/// Findings whose divergent backend cannot run from this crate. Recorded with the
/// reason; these are not evidence that the backend is correct or incorrect.
const NOT_EXECUTABLE_HERE: &[(&str, &str, &str)] = &[
    (
        "B2-D1",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B2-D2",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B2-D3a",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B2-D4",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B2-D5",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B4-DV1",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B4-DV2",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B4-DV3",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B4-DV4",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B4-DV5",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B5-DV1",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B5-DV2",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B5-DV3",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B5-DV4",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
    (
        "B6-BR",
        "wasm_jit",
        "WASM JIT: executed by web/scripts/watch-jit-findings-run.mjs; expectations guarded by findings_jit_manifest_matches_testing_vm",
    ),
];

fn bin2(g: &mut Graph, func: &str, a: f64, b: f64) -> usize {
    let x = g.val(a);
    let y = g.val(b);
    g.call(func, &[x, y])
}

fn zero_over_zero_nan(g: &mut Graph) -> usize {
    let z = g.val(0.0);
    g.call("Divide", &[z, z])
}

fn ease_name(dir: &str, fam: &str) -> String {
    format!("Ease{dir}{fam}")
}

pub(super) fn cases() -> Vec<Case> {
    const DIRS: &[&str] = &["In", "Out", "InOut", "OutIn"];
    const FAMS: &[&str] = &[
        "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
    ];
    let mut out = vec![
        // B2-D1: unguarded binary32 division gives IEEE infinities.
        case(
            "B2-D1",
            "divide_by_zero_positive",
            |g| bin2(g, "Divide", 1.0, 0.0),
            &[],
            f64::INFINITY,
        ),
        case(
            "B2-D1",
            "divide_by_zero_negative",
            |g| bin2(g, "Divide", -1.0, 0.0),
            &[],
            f64::NEG_INFINITY,
        ),
        // B2-D2: Unlerp(min, max, value) = (value - min) / (max - min); equal bounds give +Inf.
        case(
            "B2-D2",
            "unlerp_equal_bounds_gives_positive_infinity",
            |g| {
                let min = g.val(2.0);
                let max = g.val(2.0);
                let value = g.val(3.0);
                g.call("Unlerp", &[min, max, value])
            },
            &[],
            f64::INFINITY,
        ),
        // B2-D3a: a NaN operand is ignored by Min; the other operand is returned.
        case(
            "B2-D3a",
            "min_nan_left_returns_other_operand",
            |g| {
                let nan = zero_over_zero_nan(g);
                let two = g.val(2.0);
                g.call("Min", &[nan, two])
            },
            &[],
            2.0,
        ),
        case(
            "B2-D3a",
            "min_nan_right_returns_other_operand",
            |g| {
                let nan = zero_over_zero_nan(g);
                let two = g.val(2.0);
                g.call("Min", &[two, nan])
            },
            &[],
            2.0,
        ),
        // B2-D4: reversed bounds follow the documented branch order: x < a returns a.
        case(
            "B2-D4",
            "clamp_reversed_bounds_follow_branch_order",
            |g| {
                let x = g.val(5.0);
                let a = g.val(10.0);
                let b = g.val(0.0);
                g.call("Clamp", &[x, a, b])
            },
            &[],
            10.0,
        ),
        // B2-D5: exact remainder with a large quotient. 9586980 * 1.75 = 16777215, so 0.
        case(
            "B2-D5",
            "rem_large_quotient_is_exact",
            |g| bin2(g, "Rem", 16777215.0, 1.75),
            &[],
            0.0,
        ),
        case(
            "B2-D5",
            "mod_large_quotient_is_exact",
            |g| bin2(g, "Mod", 16777215.0, 1.75),
            &[],
            0.0,
        ),
        // B2-COV-01 (coverage): Lerp and LerpClamped with documented formulas.
        case(
            "B2-COV-01",
            "lerp_linear_interpolation",
            |g| {
                let a = g.val(2.0);
                let b = g.val(6.0);
                let t = g.val(0.25);
                g.call("Lerp", &[a, b, t])
            },
            &[],
            3.0,
        ),
        case(
            "B2-COV-01",
            "lerp_clamped_clamps_parameter_to_one",
            |g| {
                let a = g.val(2.0);
                let b = g.val(6.0);
                let t = g.val(1.5);
                g.call("LerpClamped", &[a, b, t])
            },
            &[],
            6.0,
        ),
        case(
            "B2-COV-01",
            "round_positive_infinity_is_infinity",
            |g| {
                let inf = bin2(g, "Divide", 1.0, 0.0);
                g.call("Round", &[inf])
            },
            &[],
            f64::INFINITY,
        ),
        // B4-DV1: Copy returns 0 and copies the source range.
        case(
            "B4-DV1",
            "copy_returns_zero_and_copies_range",
            |g| {
                let dst_blk = g.val(10000.0);
                let dst = g.val(20.0);
                let src_blk = g.val(10000.0);
                let src = g.val(10.0);
                let count = g.val(2.0);
                g.call("Copy", &[src_blk, src, dst_blk, dst, count])
            },
            &[(10000, 10, 7.0), (10000, 11, 8.0)],
            0.0,
        ),
        // B4-DV2: Pre returns the old value; Post returns the new value.
        case(
            "B4-DV2",
            "increment_pre_returns_old_value",
            |g| {
                let b = g.val(10000.0);
                let s = g.val(7.0);
                g.call("IncrementPre", &[b, s])
            },
            &[(10000, 7, 5.0)],
            5.0,
        ),
        case(
            "B4-DV2",
            "increment_post_returns_new_value",
            |g| {
                let b = g.val(10000.0);
                let s = g.val(7.0);
                g.call("IncrementPost", &[b, s])
            },
            &[(10000, 7, 5.0)],
            6.0,
        ),
        // B4-DV3: GetShifted(id, x, y, s) reads Get(id, x + y*s).
        case(
            "B4-DV3",
            "get_shifted_uses_stride",
            |g| {
                let b = g.val(10000.0);
                let x = g.val(1.0);
                let y = g.val(2.0);
                let s = g.val(3.0);
                g.call("GetShifted", &[b, x, y, s])
            },
            &[(10000, 7, 99.0)],
            99.0,
        ),
        // B4-DV4: SetShifted returns the assigned value and writes Set(id, x+y*s, value).
        case(
            "B4-DV4",
            "set_shifted_writes_value_at_shifted_index",
            |g| {
                let b = g.val(10000.0);
                let x = g.val(1.0);
                let y = g.val(2.0);
                let s = g.val(3.0);
                let v = g.val(42.0);
                g.call("SetShifted", &[b, x, y, s, v])
            },
            &[],
            42.0,
        ),
        case(
            "B4-DV4",
            "set_add_shifted_reads_value_argument",
            |g| {
                let b = g.val(10000.0);
                let x = g.val(1.0);
                let y = g.val(2.0);
                let s = g.val(3.0);
                let v = g.val(5.0);
                g.call("SetAddShifted", &[b, x, y, s, v])
            },
            &[(10000, 7, 10.0)],
            15.0,
        ),
        // B4-DV5: the value operand runs before the compound operation reads the old value.
        case(
            "B4-DV5",
            "set_add_reads_old_value_after_value_operand",
            |g| {
                let b = g.val(10000.0);
                let s = g.val(1.0);
                let inner_b = g.val(10000.0);
                let inner_s = g.val(1.0);
                let inner_v = g.val(10.0);
                let inner = g.call("Set", &[inner_b, inner_s, inner_v]);
                g.call("SetAdd", &[b, s, inner])
            },
            &[(10000, 1, 3.0)],
            20.0,
        ),
        // B5-DV3: JumpLoop repeats through the selected branches and returns the last branch result.
        case(
            "B5-DV3",
            "jumploop_continues_until_last_branch_then_returns_its_result",
            |g| {
                let a = g.val(1.0);
                let b = g.val(2.0);
                let c = g.val(42.0);
                g.call("JumpLoop", &[a, b, c])
            },
            &[],
            42.0,
        ),
        // B5-DV4: a selector that matches no branch gives 0, not the selector value.
        case(
            "B5-DV4",
            "jumploop_invalid_selector_returns_zero",
            |g| {
                let a = g.val(7.0);
                let c = g.val(42.0);
                g.call("JumpLoop", &[a, c])
            },
            &[],
            0.0,
        ),
        // B6-BR: only Block is a Break level in 1.1.5, so Break(1) inside a loop leaves the
        // enclosing Block.
        case(
            "B6-BR",
            "break_leaves_the_enclosing_block_not_the_loop",
            |g| {
                let one = g.val(1.0);
                let five = g.val(5.0);
                let seven = g.val(7.0);
                let br = g.call("Break", &[one, five]);
                let w = g.call("While", &[one, br]);
                let d = g.call("DoWhile", &[br, one]);
                let body = g.call("Execute", &[w, d, seven]);
                g.call("Block", &[body])
            },
            &[],
            5.0,
        ),
        // B5-DV5: SwitchInteger selects a branch only when the discriminant equals its
        // integer index. 1.5 equals no integer, so the result is 0 (not branch 1).
        case(
            "B5-DV5",
            "switch_integer_fractional_discriminant_selects_nothing",
            |g| {
                let d = g.val(1.5);
                let a = g.val(10.0);
                let b = g.val(20.0);
                g.call("SwitchInteger", &[d, a, b])
            },
            &[],
            0.0,
        ),
        // B5-DV1: And returns the last operand when every operand is non-zero.
        case(
            "B5-DV1",
            "and_returns_last_operand_value",
            |g| bin2(g, "And", 2.0, 5.0),
            &[],
            5.0,
        ),
        // B5-DV2: Or returns the first non-zero operand.
        case(
            "B5-DV2",
            "or_returns_first_nonzero_operand",
            |g| bin2(g, "Or", 3.0, 5.0),
            &[],
            3.0,
        ),
    ];
    // B3-F06: all 36 easing names. Endpoints are fixed for every curve; the symmetric
    // In-Out family maps 0.5 to 0.5.
    for dir in DIRS {
        for fam in FAMS {
            let name = ease_name(dir, fam);
            for (x, expected) in [(0.0, 0.0), (1.0, 1.0)] {
                let n = name.clone();
                out.push(ease_case(
                    "B3-F06",
                    &format!("{name}_at_{x}"),
                    move |g| {
                        let v = g.val(x);
                        g.call(&n, &[v])
                    },
                    expected,
                ));
            }
            if *dir == "InOut" {
                let n = name.clone();
                out.push(ease_case(
                    "B3-F06",
                    &format!("{name}_at_half"),
                    move |g| {
                        let v = g.val(0.5);
                        g.call(&n, &[v])
                    },
                    0.5,
                ));
            }
        }
    }
    out
}

#[test]
fn findings_testing_vm_expectations_hold() {
    for case in cases() {
        let mut g = Graph::new();
        let entry = (case.build)(&mut g);
        let mut vm = RefVm::new(&g.nodes);
        for &(b, s, v) in case.mem {
            vm.set_mem(b, s, v);
        }
        let actual = vm
            .execute(entry)
            .unwrap_or_else(|e| panic!("[{}] {}: {e}", case.finding, case.name));
        assert!(
            within(actual, case.expected, case.tol),
            "[{}] {}: actual {actual:e}, expected {:e} (tol {:e})",
            case.finding,
            case.name,
            case.expected,
            case.tol
        );
    }
}

#[test]
fn differential_findings_interpreter_agrees_or_is_known() {
    let mut stale = Vec::new();
    let mut unexpected = Vec::new();
    for case in cases() {
        let mut g = Graph::new();
        let entry = (case.build)(&mut g);
        let mut vm = WatchVm::new(&g.nodes);
        for &(b, s, v) in case.mem {
            vm.memory.set(b, s, v);
        }
        let agrees = match vm.execute(entry) {
            Ok(actual) => within(actual, case.expected, case.tol),
            Err(_) => false,
        };
        let listed = KNOWN_INTERPRETER_DISCREPANCIES
            .iter()
            .any(|&(f, n)| f == case.finding && n == case.name);
        match (agrees, listed) {
            (true, true) => stale.push(format!("{} {}", case.finding, case.name)),
            (false, false) => unexpected.push(format!("{} {}", case.finding, case.name)),
            _ => {}
        }
    }
    assert!(
        stale.is_empty(),
        "stale known interpreter discrepancies: {stale:?}"
    );
    assert!(
        unexpected.is_empty(),
        "new interpreter discrepancies not in the known list: {unexpected:?}"
    );
}

#[test]
fn findings_known_lists_reference_only_registered_cases() {
    let all = cases();
    for &(finding, name) in KNOWN_INTERPRETER_DISCREPANCIES {
        assert!(
            all.iter().any(|c| c.finding == finding && c.name == name),
            "known interpreter discrepancy {finding} {name} has no case"
        );
    }
    let mut seen = BTreeSet::new();
    for &(finding, backend, reason) in NOT_EXECUTABLE_HERE {
        assert!(
            seen.insert((finding, backend)),
            "duplicate entry {finding} {backend}"
        );
        assert!(!reason.is_empty());
    }
}

/// Findings whose expectations the WASM JIT findings parity module must reproduce. The
/// manifest written by `emits_findings_parity_test_module` (renderer-core) must cover exactly
/// the cases of these findings, with the same expected values.
const JIT_PARITY_SCOPE: &[&str] = &[
    "B2-D1", "B2-D2", "B2-D3a", "B2-D4", "B2-D5", "B4-DV1", "B4-DV2", "B4-DV3", "B4-DV4", "B4-DV5",
    "B5-DV1", "B5-DV2", "B5-DV3", "B5-DV4", "B6-BR",
];

fn jit_expected_from_manifest(value: &serde_json::Value) -> f64 {
    match value {
        serde_json::Value::Number(n) => n.as_f64().expect("finite manifest number"),
        serde_json::Value::String(s) => match s.as_str() {
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            "NaN" => f64::NAN,
            other => panic!("unknown manifest expected token {other:?}"),
        },
        other => panic!("unexpected manifest expected value {other}"),
    }
}

/// Guard for the WASM JIT findings parity module: the expected values written into the
/// manifest must equal the Testing VM expectations here, case by case. Skipped with a visible
/// record when the manifest has not been emitted (`cargo test -p renderer-core --lib
/// emits_findings_parity_test_module` from `web/`).
#[test]
fn findings_jit_manifest_matches_testing_vm() {
    let dir = match std::env::var_os("SONO_WATCH_JIT_PARITY_OUT") {
        Some(dir) => std::path::PathBuf::from(dir),
        None => std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/artifacts/native-export-cycle/browser-vm-profile"
        )),
    };
    let path = dir.join("parity-findings-manifest.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        report_skip(
            "findings_jit_manifest_matches_testing_vm",
            &format!("{} not found", path.display()),
        );
        return;
    };
    let manifest: serde_json::Value = serde_json::from_str(&text).expect("manifest is JSON");
    let entries = manifest["cases"].as_array().expect("manifest cases array");
    let scoped: Vec<Case> = cases()
        .into_iter()
        .filter(|c| JIT_PARITY_SCOPE.contains(&c.finding))
        .collect();
    assert_eq!(
        entries.len(),
        scoped.len(),
        "manifest case count differs from the Testing VM scope"
    );
    for case in &scoped {
        let entry = entries
            .iter()
            .find(|e| e["finding"] == case.finding && e["name"] == case.name.as_str())
            .unwrap_or_else(|| panic!("[{}] {} missing from manifest", case.finding, case.name));
        let manifest_expected = jit_expected_from_manifest(&entry["expected"]);
        assert!(
            within(manifest_expected, case.expected, 0.0),
            "[{}] {}: manifest expects {manifest_expected:e}, Testing VM expects {:e}",
            case.finding,
            case.name,
            case.expected
        );
    }
}
