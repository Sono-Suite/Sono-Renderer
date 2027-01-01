//! VM-TEST-02 guard: the Testing VM reference modules must not use production
//! execution helpers.
//!
//! The scanned modules are `tests/reference_vm_oracle.rs` and every file under
//! `tests/reference_vm/` except this one. The guard reads their source text at
//! compile time and checks non-comment code lines only.
//!
//! Allowed production imports (exact code lines; each is a comparison or input
//! type, never an expected-value source):
//! - `use renderer::runtime::WatchVm;` — the production subject of consistency
//!   comparisons. Usable only inside comparison harnesses (see below).
//! - `use renderer::watch::EngineNode;` — the JSON-shaped graph node type that
//!   both VMs consume as input.
//! - `use renderer::runtime::{AudioEffectEvent, ParticleEffectEvent};` — shapes
//!   of production host-effect records, used only to compare recorded effects.
//!
//! `WatchVm` may appear only inside functions whose name starts with
//! `differential_` or `literal_`, or is one of `assert_parity_with_memory`,
//! `assert_state_parity` or `check_literal_cases`. Any other `renderer::` path,
//! and any forbidden production helper name (compiled graph, Sono-GCC, WASM JIT,
//! production numeric or memory-layout helpers, diagnostics), fails the guard.
//!
//! The guard is a lexical check. It does not prove independence by itself; it
//! prevents accidental drift into production helpers.

const SCANNED_MODULES: &[(&str, &str)] = &[
    (
        "tests/reference_vm_oracle.rs",
        include_str!("../reference_vm_oracle.rs"),
    ),
    (
        "tests/reference_vm/easing_interior.rs",
        include_str!("easing_interior.rs"),
    ),
    ("tests/reference_vm/effects.rs", include_str!("effects.rs")),
    (
        "tests/reference_vm/float_math.rs",
        include_str!("float_math.rs"),
    ),
    (
        "tests/reference_vm/float_math_table.rs",
        include_str!("float_math_table.rs"),
    ),
    ("tests/reference_vm/random.rs", include_str!("random.rs")),
    (
        "tests/reference_vm/streams_loops.rs",
        include_str!("streams_loops.rs"),
    ),
    (
        "tests/reference_vm/mode_contracts.rs",
        include_str!("mode_contracts.rs"),
    ),
    (
        "tests/reference_vm/time_beat.rs",
        include_str!("time_beat.rs"),
    ),
    (
        "tests/reference_vm/math_literals.rs",
        include_str!("math_literals.rs"),
    ),
    (
        "tests/reference_vm/backend_adapters.rs",
        include_str!("backend_adapters.rs"),
    ),
    (
        "tests/reference_vm/composition.rs",
        include_str!("composition.rs"),
    ),
    (
        "tests/reference_vm/b6_regression_cases.rs",
        include_str!("b6_regression_cases.rs"),
    ),
    (
        "tests/reference_vm/block_write_permissions.rs",
        include_str!("block_write_permissions.rs"),
    ),
    (
        "tests/reference_vm/curved_and_scheduled.rs",
        include_str!("curved_and_scheduled.rs"),
    ),
    (
        "tests/reference_vm/documented_operations.rs",
        include_str!("documented_operations.rs"),
    ),
    (
        "tests/reference_vm/findings_dispositions.rs",
        include_str!("findings_dispositions.rs"),
    ),
    (
        "tests/reference_vm/oracle_core.rs",
        include_str!("oracle_core.rs"),
    ),
    (
        "tests/reference_vm/oracle_helpers.rs",
        include_str!("oracle_helpers.rs"),
    ),
    (
        "tests/reference_vm/oracle_comparison.rs",
        include_str!("oracle_comparison.rs"),
    ),
    (
        "tests/reference_vm/oracle_unit.rs",
        include_str!("oracle_unit.rs"),
    ),
    (
        "tests/reference_vm/oracle_differential.rs",
        include_str!("oracle_differential.rs"),
    ),
    (
        "tests/reference_vm/oracle_randomized.rs",
        include_str!("oracle_randomized.rs"),
    ),
    (
        "tests/reference_vm/oracle_families.rs",
        include_str!("oracle_families.rs"),
    ),
    (
        "tests/reference_vm/oracle_lifecycle.rs",
        include_str!("oracle_lifecycle.rs"),
    ),
    (
        "tests/reference_vm/oracle_literals.rs",
        include_str!("oracle_literals.rs"),
    ),
    (
        "tests/reference_vm/oracle_matrix_probe.rs",
        include_str!("oracle_matrix_probe.rs"),
    ),
    (
        "tests/reference_vm/control_flow_compat.rs",
        include_str!("control_flow_compat.rs"),
    ),
    (
        "tests/reference_vm/memory_compat.rs",
        include_str!("memory_compat.rs"),
    ),
    (
        "tests/reference_vm/numeric_compat.rs",
        include_str!("numeric_compat.rs"),
    ),
];

/// Comparison modules in `tests/reference_vm/` that call production backends by
/// design (compiled graph, Sono-GCC, experimental modes). They are listed here
/// explicitly and are not scanned by the reference-module rules above, so the
/// forbidden-helper and allowlist rules are not widened for reference code.
/// Each entry must exist on disk; the completeness test fails on any other
/// unclassified file.
const COMPARISON_MODULES: &[&str] = &[
    "backend_runs.rs",
    "conformance_sweep.rs",
    "mode_backends.rs",
];

const ALLOWED_RENDERER_IMPORTS: &[&str] = &[
    "use renderer::runtime::WatchVm;",
    "use renderer::runtime::{AudioEffectEvent, DebugEvent, WatchVm};",
    "use renderer::watch::EngineNode;",
    "use renderer::runtime::{AudioEffectEvent, ParticleEffectEvent};",
];

const COMPARISON_FN_PREFIXES: &[&str] = &["differential_", "literal_", "state_comparison_"];
const COMPARISON_FN_NAMES: &[&str] = &[
    "assert_parity_with_memory",
    "state_mismatches",
    "prod_effect_records",
    "check_literal_cases",
];

/// Named exceptions: functions that assert hand-written RefVm expectations and
/// additionally run WatchVm as a consistency check. Their WatchVm output is
/// never used as an expected value. Any new entry needs the same justification.
const PRODUCTION_CONSISTENCY_FNS: &[&str] = &[
    "both_ok",
    "prod_stream",
    "prod_unary",
    "ref_random_interval_shape_and_arity_errors",
    "ref_random_integer_half_open_and_trunc_toward_zero",
];

const FORBIDDEN_HELPERS: &[&str] = &[
    "CompiledWatchGraph",
    "compiled_graph",
    "SonoGcc",
    "sono_gcc",
    "watch_wasm_jit",
    "WasmJit",
    "watch_numeric",
    "watch_single",
    "watch_block_policy",
    "watch_memory_address",
    "zip_member",
    "entity_mem",
    "watch_diagnostics",
    "Memory::",
];

/// Returns the code part of each non-comment line, with 1-based line numbers.
fn code_lines(source: &str) -> Vec<(usize, &str)> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim_start().starts_with("//"))
        .map(|(index, line)| (index + 1, line.split("//").next().unwrap_or("")))
        .collect()
}

/// Name of the function declared on this line, if any.
fn declared_fn_name(code: &str) -> Option<String> {
    let at = code.find("fn ")?;
    let before_ok = at == 0 || !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
    if !before_ok {
        return None;
    }
    let name: String = code[at + 3..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

fn is_comparison_fn(name: &str) -> bool {
    COMPARISON_FN_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
        || COMPARISON_FN_NAMES.contains(&name)
        || PRODUCTION_CONSISTENCY_FNS.contains(&name)
}

/// Returns one message per violation found in `source`.
fn audit_source(name: &str, source: &str) -> Vec<String> {
    let mut violations = Vec::new();
    let mut current_fn = String::new();
    for (line_no, code) in code_lines(source) {
        if let Some(fn_name) = declared_fn_name(code) {
            current_fn = fn_name;
        }
        let trimmed = code.trim();
        let is_allowed_import = ALLOWED_RENDERER_IMPORTS.contains(&trimmed);
        if code.contains("renderer::") && !is_allowed_import {
            violations.push(format!(
                "{name}:{line_no}: production import not on the allowlist: `{trimmed}`"
            ));
        }
        if code.contains("WatchVm") && !is_allowed_import && !is_comparison_fn(&current_fn) {
            violations.push(format!(
                "{name}:{line_no}: production execution (WatchVm) outside a comparison harness, in fn `{current_fn}`"
            ));
        }
        for helper in FORBIDDEN_HELPERS {
            if code.contains(helper) {
                violations.push(format!(
                    "{name}:{line_no}: forbidden production helper `{helper}`"
                ));
            }
        }
    }
    violations
}

#[test]
fn guard_reference_modules_use_only_allowlisted_production_imports() {
    let mut violations = Vec::new();
    for (name, source) in SCANNED_MODULES {
        violations.extend(
            audit_source(name, source)
                .into_iter()
                .filter(|v| v.contains("allowlist")),
        );
    }
    assert!(
        violations.is_empty(),
        "reference modules import production paths outside the allowlist:\n{}",
        violations.join("\n")
    );
}

#[test]
fn guard_production_execution_only_in_comparison_harnesses() {
    let mut violations = Vec::new();
    for (name, source) in SCANNED_MODULES {
        violations.extend(
            audit_source(name, source)
                .into_iter()
                .filter(|v| v.contains("outside a comparison harness")),
        );
    }
    assert!(
        violations.is_empty(),
        "production execution appears in reference code:\n{}",
        violations.join("\n")
    );
}

#[test]
fn guard_forbidden_production_helpers_absent_from_reference_code() {
    let mut violations = Vec::new();
    for (name, source) in SCANNED_MODULES {
        violations.extend(
            audit_source(name, source)
                .into_iter()
                .filter(|v| v.contains("forbidden production helper")),
        );
    }
    assert!(
        violations.is_empty(),
        "forbidden production helpers referenced:\n{}",
        violations.join("\n")
    );
}

#[test]
fn every_reference_vm_file_is_classified_for_the_guard() {
    // A new file under tests/reference_vm/ must be either scanned as reference
    // code or listed explicitly as a comparison module. Nothing is skipped silently.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference_vm");
    let on_disk: std::collections::BTreeSet<String> = std::fs::read_dir(dir)
        .expect("tests/reference_vm is readable")
        .map(|entry| {
            entry
                .expect("directory entry is readable")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".rs") && name != "guard.rs")
        .collect();

    let mut classified: Vec<String> = SCANNED_MODULES
        .iter()
        .filter_map(|(path, _)| path.strip_prefix("tests/reference_vm/"))
        .map(str::to_owned)
        .collect();
    classified.extend(COMPARISON_MODULES.iter().map(|name| (*name).to_owned()));

    let mut seen = std::collections::BTreeSet::new();
    let duplicates: Vec<&String> = classified
        .iter()
        .filter(|name| !seen.insert((*name).clone()))
        .collect();
    assert!(
        duplicates.is_empty(),
        "guard classification lists duplicates: {duplicates:?}"
    );

    let unclassified: Vec<&String> = on_disk
        .iter()
        .filter(|name| !seen.contains(*name))
        .collect();
    assert!(
        unclassified.is_empty(),
        "reference_vm files neither scanned nor listed as comparison modules: {unclassified:?}"
    );
    let stale: Vec<&String> = seen
        .iter()
        .filter(|name| !on_disk.contains(*name))
        .collect();
    assert!(
        stale.is_empty(),
        "guard lists files that do not exist: {stale:?}"
    );
}

#[test]
fn guard_detects_seeded_violations() {
    // The guard must flag each class of violation when it is present.
    let seeded = "\
fn ref_eval_node() {
    use renderer::runtime::Memory;
    let graph = CompiledWatchGraph::new();
    let vm = WatchVm::new(&nodes);
}
fn differential_ok() {
    let vm = WatchVm::new(&nodes);
}
";
    let violations = audit_source("synthetic", seeded);
    assert!(violations
        .iter()
        .any(|v| v.contains("allowlist") && v.contains(":2:")));
    assert!(violations
        .iter()
        .any(|v| v.contains("forbidden production helper `CompiledWatchGraph`")));
    assert!(violations
        .iter()
        .any(|v| v.contains("outside a comparison harness") && v.contains(":4:")));
    assert!(
        !violations.iter().any(|v| v.contains(":7:")),
        "WatchVm inside a differential_ harness must be allowed: {violations:?}"
    );
}

#[test]
fn guard_accepts_allowlisted_imports_and_comments() {
    let clean = "\
//! Mentions CompiledWatchGraph and renderer::runtime::Memory only in docs.
use renderer::runtime::WatchVm;
use renderer::watch::EngineNode;
// fn ref_x() { WatchVm::new(&n); }
fn ref_value() -> f64 { 1.0 }
fn literal_add_expectations() { let _ = WatchVm::new(&n); }
";
    assert!(audit_source("synthetic", clean).is_empty());
}

#[test]
fn guard_shared_reference_helpers_are_defined_once() {
    // VM-TEST-02 / VM-REF-01: the f32-boundary, Mod and variadic-fold helpers are the
    // reference arithmetic. They are defined once in oracle_helpers.rs, with no production
    // import, so a second copy elsewhere (which could drift from the first) fails here.
    const HELPERS: &[&str] = &["f32_boundary", "math_mod_f32", "fold_f32"];
    const HOME: &str = "tests/reference_vm/oracle_helpers.rs";
    let mut elsewhere = Vec::new();
    let mut found_home = 0usize;
    for (name, source) in SCANNED_MODULES {
        for (line_no, code) in code_lines(source) {
            for helper in HELPERS {
                if declared_fn_name(code).as_deref() == Some(*helper) {
                    if *name == HOME {
                        found_home += 1;
                    } else {
                        elsewhere.push(format!("{name}:{line_no}: `fn {helper}` redefined"));
                    }
                }
            }
        }
    }
    assert!(
        elsewhere.is_empty(),
        "reference arithmetic helpers defined outside {HOME}:\n{}",
        elsewhere.join("\n")
    );
    assert_eq!(
        found_home,
        HELPERS.len(),
        "each shared reference helper must be defined exactly once in {HOME}"
    );
}
