//! VM-TEST-09 comparison harness: production `experimental_vm` mode functions against the
//! literal contracts in `mode_contracts.rs`.
//!
//! This module is a comparison harness. It is not in the guard's scanned set, because it
//! reads production mode functions as the subject. Every expected value comes from
//! `mode_contracts.rs` (literals); production output is never copied into an expectation.

use super::mode_contracts::{
    fp64_probe_value, ContractMode, ACTIVATION_MATRIX, ADDITIVE_SAMPLE, CONTRACTS, OFFICIAL_SAMPLE,
    PRECEDENCE, UNKNOWN_SAMPLE,
};
use renderer::experimental_vm::{
    lookup_instruction, registry, resolve_runtime_mode, validate_instruction_allowed,
    ExperimentalMemory, InstructionCategory, RuntimeMode,
};

fn runtime_mode(mode: ContractMode) -> RuntimeMode {
    match mode {
        ContractMode::Strict => RuntimeMode::Strict,
        ContractMode::Additive => RuntimeMode::Additive,
        ContractMode::FullExperimental => RuntimeMode::FullExperimental,
    }
}

fn contract(mode: ContractMode) -> &'static super::mode_contracts::ModeContract {
    CONTRACTS
        .iter()
        .find(|c| c.mode == mode)
        .expect("every mode has a literal contract")
}

#[test]
fn literal_activation_matrix_matches_production() {
    for case in ACTIVATION_MATRIX {
        let actual = resolve_runtime_mode(
            case.gui_enabled,
            case.env_overrides_enabled,
            case.graph_uses_extended,
        );
        assert_eq!(
            actual,
            runtime_mode(case.mode),
            "activation (gui={}, env={}, extended={})",
            case.gui_enabled,
            case.env_overrides_enabled,
            case.graph_uses_extended
        );
    }
}

#[test]
fn literal_official_precedence_matches_production() {
    for case in PRECEDENCE {
        let actual =
            validate_instruction_allowed(case.name, runtime_mode(case.mode), case.is_official);
        assert_eq!(
            actual.is_ok(),
            case.allowed,
            "{:?} {} (official={}): got {:?}",
            case.mode,
            case.name,
            case.is_official,
            actual.err().map(|e| e.to_string())
        );
    }
}

#[test]
fn literal_cache_namespaces_are_fixed_and_distinct() {
    let mut seen = std::collections::BTreeSet::new();
    for c in CONTRACTS {
        let actual = runtime_mode(c.mode).cache_namespace();
        assert_eq!(actual, c.cache_namespace, "{:?}", c.mode);
        assert!(
            seen.insert(actual),
            "cache namespace {actual} is shared between modes"
        );
    }
    assert_eq!(seen.len(), CONTRACTS.len());
}

#[test]
fn literal_mode_capabilities_match_production() {
    for c in CONTRACTS {
        let mode = runtime_mode(c.mode);
        assert_eq!(
            mode.allows_sono_gcc(),
            c.native_compiled_eligible,
            "native compiled {:?}",
            c.mode
        );
        assert_eq!(
            mode.allows_wasm_jit(),
            c.wasm_jit_eligible,
            "wasm_jit {:?}",
            c.mode
        );
        assert_eq!(mode.uses_fp64_memory(), c.fp64_memory, "fp64 {:?}", c.mode);
    }
}

/// FullExperimental keeps binary64 storage: the probe is stored and read back exactly.
#[test]
fn literal_fullexperimental_fp64_storage_keeps_binary64_value() {
    assert!(contract(ContractMode::FullExperimental).fp64_memory);
    let mut memory = ExperimentalMemory::new();
    memory
        .set_f64(10000, 3, fp64_probe_value())
        .expect("write within the default entry budget");
    let read = memory.get_f64(10000, 3);
    assert_eq!(read.to_bits(), fp64_probe_value().to_bits());
    assert_ne!(
        read, 1.0,
        "binary64 storage must not round the probe to binary32"
    );
}

/// Sample names classify as the literal table assumes: the official sample is not registered,
/// the Additive sample is registered and implemented, and the unknown sample is not registered.
#[test]
fn literal_sample_names_are_classified_as_assumed() {
    assert!(lookup_instruction(OFFICIAL_SAMPLE).is_none());
    assert!(lookup_instruction(UNKNOWN_SAMPLE).is_none());
    let additive = lookup_instruction(ADDITIVE_SAMPLE).expect("Fma is registered");
    assert_eq!(additive.category, InstructionCategory::Additive);
    assert!(additive.implemented);
}

/// Gap record: the registry has no Override or Legacy entries, so the rule that those
/// categories need FullExperimental cannot be exercised through the public API yet. The test
/// fails if such entries are added, so the gap is reviewed rather than silently covered.
#[test]
fn literal_registry_has_no_override_or_legacy_entries_yet() {
    let unexpected: Vec<&str> = registry()
        .iter()
        .filter(|e| !matches!(e.category, InstructionCategory::Additive))
        .map(|e| e.name)
        .collect();
    assert!(
        unexpected.is_empty(),
        "registry now has non-Additive entries {unexpected:?}: add literal Override/Legacy precedence rows"
    );
}
