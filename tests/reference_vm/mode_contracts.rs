//! VM-TEST-09: literal contracts that keep `Strict`, `Additive` and `FullExperimental`
//! separate.
//!
//! Sources (documented contracts, not production output):
//! - activation matrix and mode predicates: the documentation on `resolve_runtime_mode`,
//!   `allows_sono_gcc`, `allows_wasm_jit`, `cache_namespace` and `uses_fp64_memory` in
//!   `src/experimental_vm/mode.rs`;
//! - official precedence: the precedence rules documented on `validate_instruction_allowed`
//!   in `src/experimental_vm/dispatch.rs` (Strict admits only official instructions; Additive
//!   keeps official precedence and admits implemented Additive instructions; FullExperimental
//!   admits official and implemented experimental instructions);
//! - Strict unchanged and opt-in only: `docs/EXPERIMENTAL_PARTICLE_BLENDING.md`;
//! - compiler eligibility (Strict only for Sono-GCC and the WASM JIT) and Additive as an
//!   interpreter-only mode: `docs/SONO_VM_ARCHITECTURE.md` section 5;
//! - Strict as the default and Additive preserving official instruction precedence:
//!   `docs/OPEN_CRITERIA.md` VM-4-32 and VM-V-06.
//!
//! The tables below are literals. `mode_backends.rs` compares the production subject with
//! them; nothing here reads production output. The Strict reference checks use `RefVm`, which
//! has no mode argument and fails closed on every non-official name.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContractMode {
    Strict,
    Additive,
    FullExperimental,
}

pub(crate) struct ActivationCase {
    pub gui_enabled: bool,
    pub env_overrides_enabled: bool,
    pub graph_uses_extended: bool,
    pub mode: ContractMode,
}

/// Activation matrix: `(gui, env, extended)` to the effective mode.
pub(crate) const ACTIVATION_MATRIX: &[ActivationCase] = &[
    ActivationCase {
        gui_enabled: false,
        env_overrides_enabled: false,
        graph_uses_extended: false,
        mode: ContractMode::Strict,
    },
    ActivationCase {
        gui_enabled: false,
        env_overrides_enabled: false,
        graph_uses_extended: true,
        mode: ContractMode::Strict,
    },
    ActivationCase {
        gui_enabled: false,
        env_overrides_enabled: true,
        graph_uses_extended: false,
        mode: ContractMode::Strict,
    },
    ActivationCase {
        gui_enabled: false,
        env_overrides_enabled: true,
        graph_uses_extended: true,
        mode: ContractMode::Strict,
    },
    ActivationCase {
        gui_enabled: true,
        env_overrides_enabled: false,
        graph_uses_extended: false,
        mode: ContractMode::Strict,
    },
    ActivationCase {
        gui_enabled: true,
        env_overrides_enabled: false,
        graph_uses_extended: true,
        mode: ContractMode::Additive,
    },
    ActivationCase {
        gui_enabled: true,
        env_overrides_enabled: true,
        graph_uses_extended: false,
        mode: ContractMode::FullExperimental,
    },
    ActivationCase {
        gui_enabled: true,
        env_overrides_enabled: true,
        graph_uses_extended: true,
        mode: ContractMode::FullExperimental,
    },
];

/// Sample names. `Add`, `Get` and `Set` are official 1.1.5 instructions and are not in the
/// experimental registry. `Fma` is an implemented Additive instruction. `NotAnOperation` is
/// unknown to every mode.
pub(crate) const OFFICIAL_SAMPLE: &str = "Add";
pub(crate) const ADDITIVE_SAMPLE: &str = "Fma";
pub(crate) const UNKNOWN_SAMPLE: &str = "NotAnOperation";

pub(crate) struct PrecedenceCase {
    pub mode: ContractMode,
    pub name: &'static str,
    pub is_official: bool,
    pub allowed: bool,
}

/// Official precedence: an official instruction is allowed in every mode. An Additive
/// instruction is rejected in Strict and allowed in Additive and FullExperimental. An unknown
/// instruction is rejected in every mode.
pub(crate) const PRECEDENCE: &[PrecedenceCase] = &[
    PrecedenceCase {
        mode: ContractMode::Strict,
        name: OFFICIAL_SAMPLE,
        is_official: true,
        allowed: true,
    },
    PrecedenceCase {
        mode: ContractMode::Strict,
        name: ADDITIVE_SAMPLE,
        is_official: false,
        allowed: false,
    },
    PrecedenceCase {
        mode: ContractMode::Strict,
        name: UNKNOWN_SAMPLE,
        is_official: false,
        allowed: false,
    },
    PrecedenceCase {
        mode: ContractMode::Additive,
        name: OFFICIAL_SAMPLE,
        is_official: true,
        allowed: true,
    },
    PrecedenceCase {
        mode: ContractMode::Additive,
        name: ADDITIVE_SAMPLE,
        is_official: false,
        allowed: true,
    },
    PrecedenceCase {
        mode: ContractMode::Additive,
        name: UNKNOWN_SAMPLE,
        is_official: false,
        allowed: false,
    },
    PrecedenceCase {
        mode: ContractMode::FullExperimental,
        name: OFFICIAL_SAMPLE,
        is_official: true,
        allowed: true,
    },
    PrecedenceCase {
        mode: ContractMode::FullExperimental,
        name: ADDITIVE_SAMPLE,
        is_official: false,
        allowed: true,
    },
    PrecedenceCase {
        mode: ContractMode::FullExperimental,
        name: UNKNOWN_SAMPLE,
        is_official: false,
        allowed: false,
    },
];

pub(crate) struct ModeContract {
    pub mode: ContractMode,
    pub cache_namespace: &'static str,
    pub native_compiled_eligible: bool,
    pub wasm_jit_eligible: bool,
    pub fp64_memory: bool,
}

/// Cache namespaces must be distinct, so compiled artifacts are never reused across modes.
/// Only Strict is eligible for Sono-GCC and the WASM JIT. FP64 memory is FullExperimental only.
pub(crate) const CONTRACTS: &[ModeContract] = &[
    ModeContract {
        mode: ContractMode::Strict,
        cache_namespace: "strict",
        native_compiled_eligible: true,
        wasm_jit_eligible: true,
        fp64_memory: false,
    },
    ModeContract {
        mode: ContractMode::Additive,
        cache_namespace: "additive",
        native_compiled_eligible: false,
        wasm_jit_eligible: false,
        fp64_memory: false,
    },
    ModeContract {
        mode: ContractMode::FullExperimental,
        cache_namespace: "full_experimental",
        native_compiled_eligible: false,
        wasm_jit_eligible: false,
        fp64_memory: true,
    },
];

/// `1 + 2^-40` is exact in binary64 and rounds to `1.0` in binary32.
pub(crate) fn fp64_probe_value() -> f64 {
    1.0 + 2f64.powi(-40)
}

/// Strict reference (binary32 arithmetic): the probe rounds to 1.0. This is the Strict side of
/// the FP64 separation; FullExperimental keeps the binary64 value (checked in mode_backends).
#[test]
fn literal_strict_reference_rounds_fp64_probe_to_binary32() {
    let mut g = Graph::new();
    let a = g.val(1.0);
    let b = g.val(2f64.powi(-40));
    let entry = g.call("Add", &[a, b]);
    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(entry).unwrap(), 1.0);
}

/// The Testing VM is Strict-only and fails closed: neither an Additive name nor an unknown
/// name is executed, so no Additive semantics can leak into the Strict reference.
#[test]
fn literal_strict_reference_fails_closed_on_non_official_names() {
    for name in [ADDITIVE_SAMPLE, UNKNOWN_SAMPLE] {
        let mut g = Graph::new();
        let a = g.val(1.0);
        let b = g.val(2.0);
        let c = g.val(3.0);
        let entry = g.call(name, &[a, b, c]);
        let mut vm = RefVm::new(&g.nodes);
        assert!(
            vm.execute(entry).is_err(),
            "RefVm executed the non-official name {name}"
        );
    }
}
