//! Independent, test-only Reference VM Correctness Oracle for Sono-Renderer.
//!
//! This integration test intentionally avoids all production VM internals
//! (`CompiledWatchGraph`, Sono-GCC, WASM JIT, `Memory::entity_mem`, and
//! internal memory/numeric helpers). It implements a minimal, readable,
//! spec-oriented `RefVm` with plain `BTreeMap<(i64, usize), f64>` memory,
//! explicit evaluation/depth/block accounting, and a recorded side-effect log,
//! then compares results with the public `renderer::runtime::WatchVm` API.
//! That comparison is a production consistency check only: `WatchVm` output is
//! never used as an expected value, and agreement is not independent evidence.

//!
//! The oracle is split into modules under `tests/reference_vm/` (ownership in
//! `docs/VM_TEST_ARCHITECTURE.md`, section 7). Test names are unchanged.

use renderer::runtime::{AudioEffectEvent, DebugEvent, WatchVm};
use renderer::watch::EngineNode;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[path = "reference_vm/b6_regression_cases.rs"]
mod b6_regression_cases;
#[path = "reference_vm/backend_adapters.rs"]
mod backend_adapters;
#[path = "reference_vm/backend_runs.rs"]
mod backend_runs;
#[path = "reference_vm/block_write_permissions.rs"]
mod block_write_permissions;
#[path = "reference_vm/composition.rs"]
mod composition;
#[path = "reference_vm/conformance_sweep.rs"]
mod conformance_sweep;
#[path = "reference_vm/control_flow_compat.rs"]
mod control_flow_compat;
#[path = "reference_vm/curved_and_scheduled.rs"]
mod curved_and_scheduled;
#[path = "reference_vm/documented_operations.rs"]
mod documented_operations;
#[path = "reference_vm/easing_interior.rs"]
mod easing_interior;
#[path = "reference_vm/effects.rs"]
mod effects;
#[path = "reference_vm/findings_dispositions.rs"]
mod findings_dispositions;
#[path = "reference_vm/float_math.rs"]
mod float_math;
#[path = "reference_vm/guard.rs"]
mod guard;
#[path = "reference_vm/math_literals.rs"]
mod math_literals;
#[path = "reference_vm/memory_compat.rs"]
mod memory_compat;
#[path = "reference_vm/mode_backends.rs"]
mod mode_backends;
#[path = "reference_vm/mode_contracts.rs"]
mod mode_contracts;
#[path = "reference_vm/numeric_compat.rs"]
mod numeric_compat;
#[path = "reference_vm/random.rs"]
mod random;
#[path = "support/skip_report.rs"]
mod skip_report;
#[path = "reference_vm/streams_loops.rs"]
mod streams_loops;
#[path = "reference_vm/time_beat.rs"]
mod time_beat;

#[path = "reference_vm/oracle_comparison.rs"]
mod oracle_comparison;
#[path = "reference_vm/oracle_core.rs"]
mod oracle_core;
#[path = "reference_vm/oracle_differential.rs"]
mod oracle_differential;
#[path = "reference_vm/oracle_families.rs"]
mod oracle_families;
#[path = "reference_vm/oracle_helpers.rs"]
mod oracle_helpers;
#[path = "reference_vm/oracle_lifecycle.rs"]
mod oracle_lifecycle;
#[path = "reference_vm/oracle_literals.rs"]
mod oracle_literals;
#[path = "reference_vm/oracle_matrix_probe.rs"]
mod oracle_matrix_probe;
#[path = "reference_vm/oracle_randomized.rs"]
mod oracle_randomized;
#[path = "reference_vm/oracle_unit.rs"]
mod oracle_unit;

use oracle_comparison::*;
use oracle_core::*;
use oracle_helpers::*;
use oracle_literals::*;

const DEFAULT_MAX_EVALUATIONS: usize = 100_000;
const DEFAULT_MAX_DEPTH: usize = 2048;
const I64_UPPER_BOUND_EXCLUSIVE: f64 = 9_223_372_036_854_775_808.0;
const TEMP_BLOCK: i64 = 10000;
const TEMP_SLOTS: usize = 4096;
const STACK_FP_SLOT: usize = TEMP_SLOTS - 2;
const STACK_SP_SLOT: usize = TEMP_SLOTS - 1;
const STACK_DATA_END_SLOT: usize = TEMP_SLOTS - 3;
