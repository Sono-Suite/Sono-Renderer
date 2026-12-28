//! Comparison harness across production backends (VM-TEST-03/07, VM-EX-04).
//!
//! This module is deliberately NOT in the guard's scanned set: it must name the
//! compiled graph and Sono-GCC backends, which the reference modules may not.
//! It supplies comparison only. Every expected value comes from the hand-written
//! tables in `composition.rs`, `math_literals.rs` and the literal tables in
//! `reference_vm_oracle.rs`. Backend outputs are compared against those tables
//! or against RefVm; they are never copied into an expectation.
//!
//! Execution classes (per executed root, `ExecutionClass`):
//! - Direct: the backend's own fast path ran the root (compiled op, native
//!   Sono-GCC callback, or the interpreter for `WatchVm`).
//! - Fallback: the root ran through another evaluator inside the backend.
//! - Rejected: the backend returned an error or refused to compile the graph.

use super::backend_adapters::{differential_interpreter_run, ref_run, BlockState, ExecutionClass};
use super::composition::CASES;
use super::math_literals::{
    EQUAL_LITERALS, GREATER_LITERALS, GREATER_OR_LITERALS, JUDGE_LITERALS, JUDGE_SIMPLE_LITERALS,
    LESS_LITERALS, LESS_OR_LITERALS, NOT_EQUAL_LITERALS,
};
use super::*;
use renderer::vm_test_entry::{run_compiled_graph, run_sono_gcc, sono_gcc_native_roots, TestRun};
use std::collections::BTreeMap;

const PATTERN: [f64; 14] = [
    0.5, -2.0, 3.0, 0.0, -0.0, 1.5, 7.0, -4.25, 2.0, 0.25, 9.0, -1.0, 5.0, 0.75,
];

/// One backend's observed result for one root.
struct Observed {
    class: ExecutionClass,
    outcome: Result<f64, String>,
    block: BTreeMap<usize, u64>,
}

fn class_label(class: ExecutionClass) -> &'static str {
    match class {
        ExecutionClass::Direct => "direct",
        ExecutionClass::Fallback => "fallback",
        ExecutionClass::Rejected => "rejected",
        ExecutionClass::Unreachable => "unreachable",
    }
}

fn from_test_run(run: TestRun) -> Observed {
    let class = match (&run.outcome, run.root_direct) {
        (Err(_), _) => ExecutionClass::Rejected,
        (Ok(_), true) => ExecutionClass::Direct,
        (Ok(_), false) => ExecutionClass::Fallback,
    };
    Observed {
        class,
        outcome: run.outcome,
        block: run
            .block
            .into_iter()
            .map(|(slot, value)| (slot, value.to_bits()))
            .collect(),
    }
}

fn compiled(nodes: &[EngineNode], root: usize, preset: &[(i64, usize, f64)]) -> Observed {
    from_test_run(run_compiled_graph(nodes, root, preset, LITERAL_RAW_BLOCK))
}

fn sono(nodes: &[EngineNode], root: usize, preset: &[(i64, usize, f64)]) -> Observed {
    from_test_run(run_sono_gcc(nodes, root, preset, LITERAL_RAW_BLOCK))
}

fn interp(nodes: &[EngineNode], root: usize, preset: &[(i64, usize, f64)]) -> Observed {
    let run = differential_interpreter_run(nodes, root, preset, LITERAL_RAW_BLOCK);
    Observed {
        class: run.class,
        outcome: run.outcome,
        block: run.block,
    }
}

/// NaN equals NaN; otherwise both must be errors, or both values with equal bits.
fn same_outcome(a: &Result<f64, String>, b: &Result<f64, String>) -> bool {
    match (a, b) {
        (Ok(x), Ok(y)) => (x.is_nan() && y.is_nan()) || x.to_bits() == y.to_bits(),
        (Err(_), Err(_)) => true,
        _ => false,
    }
}

fn expected_state(list: &[(usize, f64)]) -> BTreeMap<usize, u64> {
    list.iter()
        .filter(|(_, v)| v.to_bits() != 0)
        .map(|&(s, v)| (s, v.to_bits()))
        .collect()
}

#[test]
fn backend_matrix_composition_cases_on_every_reachable_backend() {
    let mut failures = Vec::new();
    let mut summary = Vec::new();
    for case in CASES {
        let mut g = Graph::new();
        let root = (case.build)(&mut g);
        let preset: Vec<(i64, usize, f64)> = case
            .preset
            .iter()
            .map(|&(slot, value)| (LITERAL_RAW_BLOCK, slot, value))
            .collect();
        let expected_block = case.expect_block.map(expected_state);
        let runs: Vec<(&str, Observed)> = vec![
            ("RefVm", {
                let r = ref_run(&g.nodes, root, &preset, LITERAL_RAW_BLOCK);
                Observed {
                    class: r.class,
                    outcome: r.outcome,
                    block: r.block,
                }
            }),
            ("interpreter", interp(&g.nodes, root, &preset)),
            ("compiled_graph", compiled(&g.nodes, root, &preset)),
            ("sono_gcc", sono(&g.nodes, root, &preset)),
        ];
        let mut line = format!("{:<40}", case.id);
        for (backend, observed) in &runs {
            line.push_str(&format!(" {backend}={}", class_label(observed.class)));
            if !literal_matches(&observed.outcome, case.expect) {
                failures.push(format!(
                    "{}: {backend} outcome expected {} got {:?}",
                    case.id, case.expect, observed.outcome
                ));
            }
            if let Some(expected) = &expected_block {
                if &observed.block != expected {
                    failures.push(format!(
                        "{}: {backend} block state expected {:?} got {:?}",
                        case.id, expected, observed.block
                    ));
                }
            }
        }
        summary.push(line);
    }
    eprintln!("composition backend matrix:\n{}", summary.join("\n"));
    assert!(
        failures.is_empty(),
        "composition cases disagree with hand-derived expectations:\n{}",
        failures.join("\n")
    );
}

/// Literal tables of the oracle and math_literals, run on each reachable backend.
fn literal_tables() -> Vec<(&'static str, &'static [LiteralCase])> {
    vec![
        ("Add", ADD_LITERALS),
        ("Subtract", SUBTRACT_LITERALS),
        ("Multiply", MULTIPLY_LITERALS),
        ("Negate", NEGATE_LITERALS),
        ("Abs", ABS_LITERALS),
        ("Not", NOT_LITERALS),
        ("Floor", FLOOR_LITERALS),
        ("Ceil", CEIL_LITERALS),
        ("Trunc", TRUNC_LITERALS),
        ("Frac", FRAC_LITERALS),
        ("Sign", SIGN_LITERALS),
        ("Equal", EQUAL_LITERALS),
        ("NotEqual", NOT_EQUAL_LITERALS),
        ("Greater", GREATER_LITERALS),
        ("GreaterOr", GREATER_OR_LITERALS),
        ("Less", LESS_LITERALS),
        ("LessOr", LESS_OR_LITERALS),
        ("Judge", JUDGE_LITERALS),
        ("JudgeSimple", JUDGE_SIMPLE_LITERALS),
    ]
}

/// A native Sono-GCC region needs at least two compiled nodes, so a lone
/// operation over memory loads never qualifies. The root is therefore
/// `Multiply(op, 1.0)`; IEEE multiplication by 1.0 is exact for every operand
/// (signed zero and NaN included), so the expected values are unchanged.
fn wrap_for_native(g: &mut Graph, op: &str, args: &[usize]) -> usize {
    let inner = g.call(op, args);
    let one = g.val(1.0);
    g.call("Multiply", &[inner, one])
}

/// Build a batch where every operand is read with `Get` from a preset slot.
/// Constant-only graphs contain no dynamic region, so Sono-GCC cannot compile
/// them; this variant exercises the native path (VM-TEST-03).
fn dynamic_batch(table: &[LiteralCase]) -> (Vec<EngineNode>, Vec<usize>, Vec<(i64, usize, f64)>) {
    let mut g = Graph::new();
    let mut preset = Vec::new();
    let mut roots = Vec::new();
    let mut slot = 0usize;
    for case in table {
        let args: Vec<usize> = case
            .1
            .iter()
            .map(|&value| {
                let block = g.val(LITERAL_RAW_BLOCK as f64);
                let index = g.val(slot as f64);
                preset.push((LITERAL_RAW_BLOCK, slot, value));
                slot += 1;
                g.call("Get", &[block, index])
            })
            .collect();
        roots.push(wrap_for_native(&mut g, case.0, &args));
    }
    (g.nodes, roots, preset)
}

#[test]
fn backend_matrix_literal_tables_on_every_reachable_backend() {
    let mut failures = Vec::new();
    let mut tally: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (op, table) in literal_tables() {
        let mut batch = LiteralBatch::new();
        for case in table {
            assert_eq!(case.0, op, "table entry under the wrong operation");
            batch.push_case(case);
        }
        let nodes = batch.graph.nodes.clone();
        let preset: Vec<(i64, usize, f64)> = batch
            .raw
            .iter()
            .map(|&(slot, value)| (LITERAL_RAW_BLOCK, slot, value))
            .collect();
        let (dyn_nodes, dyn_roots, dyn_preset) = dynamic_batch(table);
        let variants = [
            (
                "constant",
                nodes.clone(),
                batch.roots.clone(),
                preset.clone(),
            ),
            ("dynamic", dyn_nodes, dyn_roots, dyn_preset),
        ];
        for (variant, nodes, roots, preset) in &variants {
            for (case, &root) in table.iter().zip(roots) {
                let observations = [
                    ("RefVm", {
                        let r = ref_run(&nodes, root, &preset, LITERAL_RAW_BLOCK);
                        Observed {
                            class: r.class,
                            outcome: r.outcome,
                            block: r.block,
                        }
                    }),
                    ("interpreter", interp(&nodes, root, &preset)),
                    ("compiled_graph", compiled(&nodes, root, &preset)),
                    ("sono_gcc", sono(&nodes, root, &preset)),
                ];
                for (backend, observed) in &observations {
                    *tally
                        .entry((*backend, class_label(observed.class)))
                        .or_default() += 1;
                    if !literal_matches(&observed.outcome, case.2) {
                        failures.push(format!(
                            "{op}{:?} [{variant}]: {backend} expected {} got {:?}",
                            case.1, case.2, observed.outcome
                        ));
                    }
                }
            }
        }
    }
    eprintln!("literal-table backend classes (constant and dynamic operands): {tally:?}");
    assert!(
        failures.is_empty(),
        "literal tables disagree on a backend:\n{}",
        failures.join("\n")
    );
}

/// Known RefVm-versus-production disagreements (VM-TEST-07). Each entry is a
/// discrepancy to be resolved in a later phase; production is not changed here
/// and RefVm is not changed to match it. Categories:
/// - `no-configured-map`: production errors without a BPM or time map; RefVm
///   returns the 1.1.5 not-found default that the matrix records.
/// - `non-integer-id`: production rejects a fractional id; RefVm returns 0 for
///   some ops (unspecified by the wiki).
/// - `non-integer-offset`: RefVm rejects fractional stack offsets; production
///   returns 0 (unspecified by the wiki).
/// - `instance-id-origin`: RefVm starts instance ids at 1 (matrix assumption);
///   production returns 0 for the first instance.
const KNOWN_ARITY_DISCREPANCIES: &[(&str, &str)] = &[
    ("BeatToBPM", "no-configured-map"),
    ("BeatToStartingBeat", "no-configured-map"),
    ("TimeToScaledTime", "no-configured-map"),
    ("TimeToStartingScaledTime", "no-configured-map"),
    ("DestroyParticleEffect", "non-integer-id"),
    ("Play", "non-integer-id"),
    ("PlayScheduled", "non-integer-id"),
    ("Spawn", "non-integer-id"),
    ("StopLooped", "non-integer-id"),
    ("StopLoopedScheduled", "non-integer-id"),
    ("StackEnter", "non-integer-offset"),
    ("StackGrow", "non-integer-offset"),
    ("StackGet", "non-integer-offset"),
    ("StackSet", "non-integer-offset"),
    ("StackGetFrame", "non-integer-offset"),
    ("StackSetFrame", "non-integer-offset"),
    ("StackSetPointer", "non-integer-offset"),
    ("StackSetFramePointer", "non-integer-offset"),
    ("PlayLooped", "instance-id-origin"),
    ("PlayLoopedScheduled", "instance-id-origin"),
];

/// Value and arity differential over every executed official name. RefVm is the
/// reference; the interpreter and compiled graph must agree with it. Random
/// streams are excluded: RefVm and WatchVm use different seeds by design.
#[test]
fn backend_arity_value_differential_over_executed_names() {
    let matrix: serde_json::Value =
        serde_json::from_str(include_str!("../../docs/vm-conformance-matrix.json"))
            .expect("matrix JSON parses");
    let rows = matrix["official"].as_array().expect("official array");
    let excluded = ["Random", "RandomInteger"];
    let mut disagreements = Vec::new();
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut report = Vec::new();
    for row in rows {
        let name = row["name"].as_str().unwrap();
        if row["testing_vm"].as_str() != Some("executed") || excluded.contains(&name) {
            continue;
        }
        let mut arities: Vec<usize> = row["testing_vm_accepted_arities"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_u64().map(|x| x as usize))
                    .collect()
            })
            .unwrap_or_default();
        if arities.is_empty() {
            arities = row["testing_vm_rejected_arities"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_u64().map(|x| x as usize))
                        .collect()
                })
                .unwrap_or_default();
        }
        for &arity in arities.iter().filter(|&&a| a <= 6) {
            for (vector, values) in [
                ("ones", vec![1.0_f64; arity]),
                ("pattern", PATTERN[..arity].to_vec()),
            ] {
                let mut g = Graph::new();
                let args: Vec<usize> = values.iter().map(|&v| g.val(v)).collect();
                let root = g.call(name, &args);
                let reference = ref_run(&g.nodes, root, &[], LITERAL_RAW_BLOCK);
                let observed = [
                    ("interpreter", interp(&g.nodes, root, &[])),
                    ("compiled_graph", compiled(&g.nodes, root, &[])),
                ];
                let mut entry = format!(
                    "{name}/{arity}/{vector}: ref={}",
                    if reference.outcome.is_ok() {
                        "ok"
                    } else {
                        "err"
                    }
                );
                for (backend, obs) in &observed {
                    *tally
                        .entry(format!("{backend}:{}", class_label(obs.class)))
                        .or_default() += 1;
                    if !same_outcome(&reference.outcome, &obs.outcome) {
                        disagreements.push(format!(
                            "{name} arity {arity} {vector}: {backend} {:?} vs RefVm {:?}",
                            obs.outcome, reference.outcome
                        ));
                    }
                    entry.push_str(&format!(" {backend}={}", class_label(obs.class)));
                }
                report.push(entry);
            }
        }
    }
    if let Ok(path) = std::env::var("VM_BACKEND_DIFF_OUT") {
        std::fs::write(&path, report.join("\n")).expect("write differential report");
    }
    eprintln!("arity/value differential classes: {tally:?}");
    let is_known = |line: &str| {
        KNOWN_ARITY_DISCREPANCIES
            .iter()
            .any(|(op, _)| line.starts_with(&format!("{op} arity ")))
    };
    let unknown: Vec<&String> = disagreements.iter().filter(|d| !is_known(d)).collect();
    assert!(
        unknown.is_empty(),
        "new backend disagreement with RefVm (record as known discrepancy with evidence):\n{}",
        unknown
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    // A recorded discrepancy must still reproduce; otherwise remove it.
    for (op, category) in KNOWN_ARITY_DISCREPANCIES {
        assert!(
            disagreements
                .iter()
                .any(|d| d.starts_with(&format!("{op} arity "))),
            "known discrepancy {op} ({category}) no longer reproduces; remove it"
        );
    }
}

/// Native-root coverage measured by one Sono-GCC batch compile. Roots are the
/// first eligible arity of each executed name with all-one arguments; each
/// root's native callback presence is reported, and executed native results are
/// compared with RefVm.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "Sono-GCC native compilation is available only on Windows"
)]
fn backend_sono_gcc_native_roots_match_reference_where_compiled() {
    let matrix: serde_json::Value =
        serde_json::from_str(include_str!("../../docs/vm-conformance-matrix.json"))
            .expect("matrix JSON parses");
    let rows = matrix["official"].as_array().expect("official array");
    let mut g = Graph::new();
    let mut preset: Vec<(i64, usize, f64)> = Vec::new();
    let mut slot = 0usize;
    let mut roots: Vec<(String, usize, usize)> = Vec::new();
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let Some(arities) = row["sono_gcc_eligible_arities"].as_array() else {
            continue;
        };
        let Some(arity) = arities.first().and_then(|v| v.as_u64()) else {
            continue;
        };
        let arity = arity as usize;
        // Dynamic operands: each argument is read from memory (value 1.0).
        let args: Vec<usize> = (0..arity)
            .map(|_| {
                let block = g.val(LITERAL_RAW_BLOCK as f64);
                let index = g.val(slot as f64);
                preset.push((LITERAL_RAW_BLOCK, slot, 1.0));
                slot += 1;
                g.call("Get", &[block, index])
            })
            .collect();
        let root = wrap_for_native(&mut g, name, &args);
        roots.push((name.to_owned(), arity, root));
    }
    let root_ids: Vec<usize> = roots.iter().map(|(_, _, r)| *r).collect();
    let native = sono_gcc_native_roots(&g.nodes, &root_ids)
        .expect("Sono-GCC batch compile (requires a native toolchain)");
    let mut mismatches = Vec::new();
    let mut native_count = 0;
    for ((name, arity, root), has_native) in roots.iter().zip(&native) {
        let reference = ref_run(&g.nodes, *root, &preset, LITERAL_RAW_BLOCK);
        let via_sono = sono(&g.nodes, *root, &preset);
        if *has_native {
            native_count += 1;
        }
        if !same_outcome(&reference.outcome, &via_sono.outcome) {
            mismatches.push(format!(
                "{name} arity {arity}: sono_gcc {:?} vs RefVm {:?}",
                via_sono.outcome, reference.outcome
            ));
        }
    }
    eprintln!(
        "sono-gcc native roots: {native_count} of {} eligible roots have a native callback",
        roots.len()
    );
    assert!(
        mismatches.is_empty(),
        "Sono-GCC disagrees with RefVm:\n{}",
        mismatches.join("\n")
    );
}

/// VM-DISP-02, B5-DV5 (Sono-GCC). Establishes the reachability of the inline
/// `SwitchInteger` arm rather than assuming it. `SwitchInteger` is a VM cut in the
/// Sono-GCC region builder, so a graph whose only operations are cut has no native
/// region, and a native region reaches the switch through the VM. The documented
/// result for a fractional discriminant is 0 on every route, and the inline
/// truncation cannot be triggered through this dispatch.
#[test]
fn findings_sono_gcc_switch_integer_fractional_discriminant() {
    // Root-only switch: no native region exists; the VM fallback must give 0.
    let mut g = Graph::new();
    let d = g.val(1.5);
    let a = g.val(10.0);
    let b = g.val(20.0);
    let sw = g.call("SwitchInteger", &[d, a, b]);
    let run = run_sono_gcc(&g.nodes, sw, &[], LITERAL_RAW_BLOCK);
    assert!(
        !run.root_direct,
        "a root-only cut switch must not be native"
    );
    assert!(
        run.native_error.is_some(),
        "no native region is expected here"
    );
    assert_eq!(run.outcome, Ok(0.0));

    // Native region (Multiply is compiled) with the switch as a VM-cut child.
    let mut g = Graph::new();
    let two = g.val(2.0);
    let x = g.val(1.5);
    let mul = g.call("Multiply", &[two, x]);
    let d = g.val(1.5);
    let a = g.val(10.0);
    let b = g.val(20.0);
    let sw = g.call("SwitchInteger", &[d, a, b]);
    let root = g.call("Add", &[mul, sw]);
    let run = run_sono_gcc(&g.nodes, root, &[], LITERAL_RAW_BLOCK);
    assert_eq!(
        run.outcome,
        Ok(3.0),
        "3 + documented 0 for the fractional switch"
    );
}

/// Finding-derived cases (VM-DISP-02 Rust-reachable findings) on the compiled graph and
/// Sono-GCC, scalar outcome only. Expected values are the Testing VM literals in
/// `findings_dispositions.rs`; backend output is compared to them, never copied.
/// Each mismatch must be listed as (backend, finding, name). The list fails on a new
/// mismatch and on a stale entry. Listed items are reported for Phase 2, not fixed here.
const KNOWN_BACKEND_FINDING_DISCREPANCIES: &[(&str, &str, &str)] = &[];

#[test]
fn findings_compiled_graph_and_sono_gcc_agree_or_are_known() {
    let mut unexpected = Vec::new();
    let mut stale = Vec::new();
    for case in super::findings_dispositions::cases() {
        let mut g = Graph::new();
        let entry = (case.build)(&mut g);
        let runs = [
            (
                "compiled-graph",
                run_compiled_graph(&g.nodes, entry, case.mem, LITERAL_RAW_BLOCK),
            ),
            (
                "sono-gcc",
                run_sono_gcc(&g.nodes, entry, case.mem, LITERAL_RAW_BLOCK),
            ),
        ];
        // Complete-state comparison (VM-TEST-06): the Testing VM's block state for the
        // reported block is the reference; the scalar result is compared with the
        // hand-written finding expectation as before.
        let reference_block = ref_run(&g.nodes, entry, case.mem, LITERAL_RAW_BLOCK).block;
        for (backend, run) in runs {
            let observed_block: BlockState = run
                .block
                .iter()
                .filter(|(_, value)| value.to_bits() != 0)
                .map(|&(slot, value)| (slot, value.to_bits()))
                .collect();
            let state_agrees = observed_block == reference_block;
            let agrees = match run.outcome {
                Ok(actual) => {
                    super::findings_dispositions::within(actual, case.expected, case.tol)
                        && state_agrees
                }
                Err(_) => false,
            };
            let class = if run.root_direct {
                "direct"
            } else {
                "fallback"
            };
            eprintln!(
                "[findings] {backend} {} {} {class} {} state={}",
                case.finding,
                case.name,
                if agrees { "AGREE" } else { "DIFFER" },
                if state_agrees { "match" } else { "differ" }
            );
            let listed = KNOWN_BACKEND_FINDING_DISCREPANCIES
                .iter()
                .any(|&(b, f, n)| b == backend && f == case.finding && n == case.name);
            match (agrees, listed) {
                (true, true) => stale.push(format!("{backend} {} {}", case.finding, case.name)),
                (false, false) => {
                    unexpected.push(format!("{backend} {} {}", case.finding, case.name))
                }
                _ => {}
            }
        }
    }
    assert!(stale.is_empty(), "stale known discrepancies: {stale:?}");
    assert!(
        unexpected.is_empty(),
        "new backend discrepancies not in the known list: {unexpected:?}"
    );
}

/// Official StackSet and StackSetFrame pages: both return the assigned value. The stack is
/// initialised first so the write lands in Temporary Memory on every backend.
#[test]
fn stack_setters_return_the_assigned_value_on_every_backend() {
    for name in ["StackSet", "StackSetFrame"] {
        let mut g = Graph::new();
        let init = g.call("StackInit", &[]);
        let offset = g.val(0.0);
        let value = g.val(7.0);
        let set = g.call(name, &[offset, value]);
        let entry = g.call("Execute", &[init, set]);
        for run in [
            ("interpreter", interp(&g.nodes, entry, &[])),
            ("compiled-graph", compiled(&g.nodes, entry, &[])),
            ("sono-gcc", sono(&g.nodes, entry, &[])),
        ] {
            assert!(
                same_outcome(&run.1.outcome, &Ok(7.0)),
                "{name} on {}: {:?}",
                run.0,
                run.1.outcome
            );
        }
    }
}
