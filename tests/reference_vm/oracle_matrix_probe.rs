//! VM-INV: executed `RefVm` probe of every official matrix row.

use super::*;

// =========================================================================
// VM-INV: executed RefVm probe of every official matrix row
// =========================================================================

/// Rows probed up to 19 arguments: the curved draws take 17 or 19 operands
/// (`z2..z4` optional). Every other row keeps the 0..=14 window and its recorded arities.
pub(crate) const EXTENDED_PROBE_ROWS: &[&str] = &[
    "DrawCurvedB",
    "DrawCurvedBT",
    "DrawCurvedL",
    "DrawCurvedLR",
    "DrawCurvedR",
    "DrawCurvedT",
];

/// Executes each official operation through RefVm with 0..=14 constant
/// arguments (0..=19 for `EXTENDED_PROBE_ROWS`). `executes` means RefVm accepted the name (it returned a value or
/// a non-"unsupported opcode" error such as an arity or domain rejection);
/// `missing` means every probe returned "unsupported opcode".
/// Writes the probe result to `VM_MATRIX_PROBE_OUT` when that variable is set,
/// and checks the matrix `testing_vm` field against the executed result.
#[test]
fn matrix_probe_refvm_execution_status_matches_matrix() {
    let matrix: serde_json::Value =
        serde_json::from_str(include_str!("../../docs/vm-conformance-matrix.json"))
            .expect("matrix JSON parses");
    let rows = matrix["official"].as_array().expect("official array");
    let mut report = serde_json::Map::new();
    let mut mismatches = Vec::new();
    for row in rows {
        let name = row["name"].as_str().expect("row name");
        let mut accepted = Vec::new();
        let mut recognized_rejections = Vec::new();
        let max_arity = if EXTENDED_PROBE_ROWS.contains(&name) {
            19
        } else {
            14
        };
        for arity in 0..=max_arity {
            let mut graph = Graph::new();
            let args: Vec<usize> = (0..arity).map(|_| graph.val(1.0)).collect();
            let root = graph.call(name, &args);
            let mut vm = RefVm::new(&graph.nodes);
            match vm.execute(root) {
                Ok(_) => accepted.push(arity),
                Err(e) if e.contains("unsupported opcode") => {}
                Err(_) => recognized_rejections.push(arity),
            }
        }
        let status = if accepted.is_empty() && recognized_rejections.is_empty() {
            "missing"
        } else {
            "executes"
        };
        let matrix_missing = row["testing_vm"].as_str() == Some("missing");
        if matrix_missing != (status == "missing") {
            mismatches.push(format!(
                "{name}: matrix testing_vm={:?}, executed status={status}",
                row["testing_vm"]
            ));
        }
        let gap_flagged = row["coverage_gap"]
            .as_array()
            .is_some_and(|gaps| gaps.iter().any(|g| g == "Testing VM missing"));
        if gap_flagged != matrix_missing {
            mismatches.push(format!(
                "{name}: coverage_gap 'Testing VM missing' disagrees with testing_vm"
            ));
        }
        let recorded: Vec<u64> = row["testing_vm_accepted_arities"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();
        let executed: Vec<u64> = accepted.iter().map(|&a| a as u64).collect();
        if recorded != executed {
            mismatches.push(format!(
                "{name}: recorded accepted arities {recorded:?} differ from executed {executed:?}"
            ));
        }
        report.insert(
            name.to_owned(),
            json!({
                "status": status,
                "accepted_arities": accepted,
                "rejected_arities": recognized_rejections,
            }),
        );
    }
    if let Ok(path) = std::env::var("VM_MATRIX_PROBE_OUT") {
        std::fs::write(&path, serde_json::to_string_pretty(&report).unwrap())
            .expect("write probe output");
    }
    assert!(
        mismatches.is_empty(),
        "matrix testing_vm disagrees with executed RefVm probe:\n{}",
        mismatches.join("\n")
    );
}
