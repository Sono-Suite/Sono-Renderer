//! VM-INV routing probe: executed classification of each official matrix row
//! for the Sono-GCC eligibility classifier, through the public
//! `renderer::sono_gcc::inspect_operation_coverage` API.
//!
//! This is a routing classification, not semantic verification. It records
//! whether the production classifier would natively compile a node with each
//! arity. It never supplies an expected value. Native execution of compiled
//! regions is not exercised here (it needs a precompile and a native toolchain).
//! Writes JSON to `VM_MATRIX_ROUTING_OUT` when that variable is set.

use renderer::sono_gcc::inspect_operation_coverage;
use renderer::watch::EngineNode;
use serde_json::json;

fn constant(value: f64) -> EngineNode {
    EngineNode {
        func: None,
        args: Vec::new(),
        value: Some(json!(value)),
        extra: Default::default(),
    }
}

#[test]
fn matrix_routing_sono_gcc_eligibility_probe() {
    let matrix: serde_json::Value =
        serde_json::from_str(include_str!("../docs/vm-conformance-matrix.json"))
            .expect("matrix JSON parses");
    let rows = matrix["official"].as_array().expect("official array");
    let mut report = serde_json::Map::new();
    let mut mismatches = Vec::new();
    for row in rows {
        let name = row["name"].as_str().expect("row name");
        let mut eligible_arities = Vec::new();
        for arity in 0..=14usize {
            let mut nodes: Vec<EngineNode> = (0..arity).map(|i| constant(i as f64 + 1.0)).collect();
            let root = nodes.len();
            nodes.push(EngineNode {
                func: Some(name.to_owned()),
                args: (0..arity).map(|i| json!(i)).collect(),
                value: None,
                extra: Default::default(),
            });
            if inspect_operation_coverage(&nodes)[root] {
                eligible_arities.push(arity);
            }
        }
        let recorded: Vec<u64> = row["sono_gcc_eligible_arities"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();
        let executed: Vec<u64> = eligible_arities.iter().map(|&a| a as u64).collect();
        if recorded != executed {
            mismatches.push(format!(
                "{name}: recorded Sono-GCC arities {recorded:?} differ from probe {executed:?}"
            ));
        }
        report.insert(
            name.to_owned(),
            json!({ "sono_gcc_eligible_arities": eligible_arities }),
        );
    }
    if let Ok(path) = std::env::var("VM_MATRIX_ROUTING_OUT") {
        std::fs::write(&path, serde_json::to_string_pretty(&report).unwrap())
            .expect("write routing output");
    }
    assert!(
        mismatches.is_empty(),
        "matrix Sono-GCC routing disagrees with the public classifier probe:\n{}",
        mismatches.join("\n")
    );
}
