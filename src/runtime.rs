//! Portable Watch node execution primitives.
//!
//! This is the scalar VM/display-list boundary. Platform rendering and host
//! services are deliberately kept out of this module.

use crate::watch_memory_address::{
    fixed_block_len, pointed_cell, shifted_index, to_index, watch_block, watch_cell, watch_slot,
};
use crate::watch_numeric::{
    add_values, arccosine, arcsine, arctangent, arctangent2, ceil, clamp, clamp_between,
    clamp_unit, cosine, degrees, divide_values, floor, hyperbolic_cosine, hyperbolic_sine,
    hyperbolic_tangent, life_value, mathematical_modulus, maximum, minimum, modulus_values,
    multiply_values, natural_log, power, power_values, radians, remainder, remainder_values, round,
    sine, single_add, single_divide, single_multiply, single_subtract, subtract_values, tangent,
    trunc, watch_single,
};
use crate::watch_runtime::LifecycleStage;
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

const MAX_EVALUATIONS: usize = 5_000_000;
/// Host cap for one setup (preprocess) callback. It only guards against a
/// callback that never ends.
pub(crate) const MAX_PREPROCESS_EVALUATIONS: usize = 500_000_000;
const MAX_CALL_DEPTH: usize = 2048;
const ENGINE_ROM_BLOCK: i64 = 3000;
const RUNTIME_UPDATE_BLOCK: i64 = 1001;
const RUNTIME_SKIN_TRANSFORM_BLOCK: i64 = 1002;
pub(crate) const RUNTIME_PARTICLE_TRANSFORM_BLOCK: i64 = 1003;
const ENTITY_DATA_ARRAY_BLOCK: i64 = 4101;
const ENTITY_SHARED_MEMORY_ARRAY_BLOCK: i64 = 4102;
const ENTITY_INFO_ARRAY_BLOCK: i64 = 4103;
const LEGACY_ENTITY_DATA_LENGTH: usize = crate::watch::DEFAULT_ENTITY_DATA_LENGTH as usize;
const LEGACY_ENTITY_SHARED_MEMORY_LENGTH: usize =
    crate::watch::DEFAULT_ENTITY_SHARED_MEMORY_LENGTH as usize;
const TEMPORARY_MEMORY_BLOCK: i64 = 10000;
const TEMPORARY_MEMORY_SLOTS: usize = 4096;
// Sonolus 1.1.4 stores the logical signed pointers in the last two
// Temporary Memory slots. Stack data grows down from the slot before them.
const STACK_FRAME_POINTER_SLOT: usize = TEMPORARY_MEMORY_SLOTS - 2;
const STACK_POINTER_SLOT: usize = TEMPORARY_MEMORY_SLOTS - 1;
const STACK_DATA_END_SLOT: usize = TEMPORARY_MEMORY_SLOTS - 3;
pub(crate) const MAX_RUNTIME_STREAM_ENTRIES: usize = 1_000_000;
/// Longest `Copy` into a block with no fixed size.
const MAX_COPY_SLOTS: i64 = 1 << 20;

/// Host requests that only some callbacks may make.
#[derive(Clone, Copy)]
enum HostGate {
    Spawn,
    Render,
    Audio,
    Particle,
}

fn compound_result(name: &str, old: f64, value: f64) -> Result<f64> {
    let operation = name
        .strip_suffix("Shifted")
        .or_else(|| name.strip_suffix("Pointed"))
        .unwrap_or(name);
    Ok(match operation {
        "Set" => value,
        "SetAdd" => old + value,
        "SetSubtract" => old - value,
        "SetMultiply" => old * value,
        "SetDivide" => old / value,
        "SetMod" => mathematical_modulus(old, value)?,
        "SetRem" => remainder(old, value),
        "SetPower" => power(old, value),
        _ => bail!("unsupported compound operation {name}"),
    })
}

pub const DEFAULT_WATCH_RANDOM_SEED: u64 = 0x6a09_e667_f3bc_c909;

#[derive(Debug)]
struct BreakUnwind;

impl std::fmt::Display for BreakUnwind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Watch Break unwinding")
    }
}

impl std::error::Error for BreakUnwind {}

fn is_break_unwind(error: &anyhow::Error) -> bool {
    error
        .chain()
        .any(|cause| cause.downcast_ref::<BreakUnwind>().is_some())
}

/// Delegate official Watch write permissions to the source shared with the
/// browser VM.
fn watch_block_write_allowed(block: i64, stage: Option<u8>) -> Option<bool> {
    crate::watch_block_policy::watch_block_write_allowed(block, stage)
}

#[path = "runtime/op_policy.rs"]
mod op_policy;
#[cfg(test)]
use op_policy::is_supported_easing;
pub use op_policy::{
    watch_operation_implementation, WatchCompatibilityPolicy, WatchOperationImplementation,
};

#[path = "runtime/display_list.rs"]
mod display_list;
pub use display_list::*;

/// A deferred entity creation requested by WatchData's `Spawn` function.

#[path = "runtime/events.rs"]
mod events;
pub use events::*;

#[path = "runtime/memory.rs"]
mod memory;
#[cfg(test)]
use memory::same_entry;
pub use memory::Memory;
use memory::{DENSE_ENTITY_MEM_CAP, ENTITY_MEMORY_BLOCK};

#[path = "runtime/constants.rs"]
mod constants;
pub use constants::{normalize_constant_zeros, surplus_may_run};

#[path = "runtime/compiled_graph.rs"]
mod compiled_graph;
pub(crate) use compiled_graph::CompiledWatchGraph;
use compiled_graph::{FastReadRefs, WatchOp};

#[path = "runtime/easing.rs"]
mod easing;
pub(crate) use easing::{ease_curve, ease_instruction};

#[path = "runtime/timing.rs"]
mod timing;
pub(crate) use helpers::stream_table_key;
pub(crate) use op_policy::operand_count;
pub(crate) use timing::{build_bpm_map, validate_standard_timing_entity_data};

#[cfg(any(target_arch = "wasm32", not(feature = "browser-core")))]
#[path = "runtime/jit_bridge.rs"]
pub mod jit_bridge;
#[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
#[path = "runtime/native_jit.rs"]
mod native_jit;
#[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
pub(crate) use native_jit::NativeProgram;

#[path = "runtime/helpers.rs"]
mod helpers;
use helpers::{
    approximate_operation_warning, last_key_at_or_before, memory_origin_key, random_integer_bound,
    resource_id, spawn_archetype, stream_search, stream_value, trace_value, truth,
};

/// The `block=… index=…` wording of memory events; the loop report parses it.
fn cell_label(cell: Option<(i64, usize)>) -> String {
    match cell {
        Some((block, slot)) => format!("block={block} index={slot}"),
        None => "block=none index=none".to_string(),
    }
}

pub struct WatchVm<'a> {
    nodes: &'a [crate::watch::EngineNode],
    pub memory: Memory,
    pub display_list: DisplayList,
    /// Entities requested by `Spawn`; a Watch host drains this at its next
    /// spawning-system boundary.
    pub spawn_queue: Vec<SpawnRequest>,
    pub scheduled_effects: Vec<ScheduledEffect>,
    pub scheduled_life_changes: Vec<ScheduledLifeChange>,
    pub scheduled_looped_effects: Vec<ScheduledLoopedEffect>,
    pub scheduled_looped_effect_stops: Vec<ScheduledLoopedEffectStop>,
    pub audio_events: Vec<AudioEffectEvent>,
    pub destroyed_particle_effects: Vec<DestroyedParticleEffect>,
    pub particle_events: Vec<ParticleEffectEvent>,
    pub debug_events: Vec<DebugEvent>,
    evaluations: usize,
    depth: usize,
    block_depth: usize,
    break_signal: Option<(usize, f64)>,
    compatibility_warnings: BTreeMap<String, String>,
    pub context: VmContext,
    pub function_counts: BTreeMap<String, u64>,
    pub skin_checks: Vec<(i64, bool)>,
    /// Optional bounded VM execution diagnostics.
    diagnostics: Option<VmDiagnostics>,
    loop_trace: Vec<LoopTraceFrame>,
    execution_trace_frames: Vec<(usize, Vec<Option<String>>)>,
    max_evaluations: usize,
    trace_draws: bool,
    capture_draw_argument_values: bool,
    profiling: bool,
    collect_accounting: bool,
    sono_gcc_program: Option<Arc<crate::sono_gcc::SonoGccProgram>>,
    sono_gcc_regions_executed: u64,
    sono_gcc_vm_to_native_cut_calls: u64,
    sono_gcc_overflow_input_regions: u64,
    sono_gcc_region_size_executions: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    sono_gcc_region_size_cut_calls: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    sono_gcc_small_region_bypasses: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    sono_gcc_cut_operation_counts: HashMap<&'a str, u64>,
    sono_gcc_region_dispatch_time: std::time::Duration,
    sono_gcc_vm_cut_evaluation_time: std::time::Duration,
    sono_gcc_native_execution_time: std::time::Duration,
    pub(crate) profile_function_dispatches: u64,
    draw_argument_values: BTreeMap<usize, f64>,
    draw_argument_value_texts: BTreeMap<usize, String>,
    draw_memory_reads: Vec<MemoryReadTrace>,
    draw_memory_operations: Vec<MemoryOperationTrace>,
    last_memory_writes: BTreeMap<(i64, usize), (usize, f64)>,
    compiled_graph: Option<&'a CompiledWatchGraph>,
    experimental_mode: crate::experimental_vm::RuntimeMode,
    experimental_memory: Option<Box<crate::experimental_vm::ExperimentalMemory>>,
    temp_fast_enabled: bool,
    temp_fast: Vec<f64>,
    temp_high_water: usize,
}

/// Owned results from one completed callback. This lets a persistent worker
/// execute a VM that borrows a shared graph and return only commit-ready data.
pub(crate) struct WatchVmCallbackOutput {
    pub result: Result<f64>,
    pub memory: Memory,
    pub display_list: DisplayList,
    pub spawn_queue: Vec<SpawnRequest>,
    pub scheduled_effects: Vec<ScheduledEffect>,
    pub scheduled_life_changes: Vec<ScheduledLifeChange>,
    pub scheduled_looped_effects: Vec<ScheduledLoopedEffect>,
    pub scheduled_looped_effect_stops: Vec<ScheduledLoopedEffectStop>,
    pub audio_events: Vec<AudioEffectEvent>,
    pub destroyed_particle_effects: Vec<DestroyedParticleEffect>,
    pub particle_events: Vec<ParticleEffectEvent>,
    pub debug_events: Vec<DebugEvent>,
    pub compatibility_warnings: BTreeMap<String, String>,
    pub function_counts: BTreeMap<String, u64>,
    pub skin_checks: Vec<(i64, bool)>,
    pub evaluations: usize,
    pub function_dispatches: u64,
    pub sono_gcc_regions_executed: u64,
    pub sono_gcc_vm_to_native_cut_calls: u64,
    pub sono_gcc_overflow_input_regions: u64,
    pub sono_gcc_region_size_executions: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    pub sono_gcc_region_size_cut_calls: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    pub sono_gcc_small_region_bypasses: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    pub sono_gcc_cut_operation_counts: BTreeMap<String, u64>,
    pub sono_gcc_profile_times: (
        std::time::Duration,
        std::time::Duration,
        std::time::Duration,
    ),
}

struct VmDiagnostics {
    capacity: usize,
    capture_after_evaluation: usize,
    events: VecDeque<String>,
}

#[derive(Clone, Copy)]
struct LoopTraceFrame {
    node: usize,
    iteration: usize,
    branch: usize,
}

#[derive(Debug, Clone, Default)]
pub struct VmContext {
    pub execution_trace: Option<crate::watch_diagnostics::SharedWatchTrace>,
    pub time: f64,
    pub beat: f64,
    pub timescale: f64,
    pub starting_time: f64,
    pub starting_beat: f64,
    pub skin_sprites: BTreeSet<u32>,
    pub effect_clips: BTreeSet<u32>,
    pub particle_effects: BTreeSet<u32>,
    /// Number of archetypes in the level; `Spawn` ids outside it spawn nothing.
    pub archetype_count: Option<usize>,
    /// Runtime Background quad in Sonolus BL, TL, TR, BR order, flattened x/y.
    pub runtime_background: Arc<RwLock<[f64; 8]>>,
    /// Live particle instances are shared across callback VMs in a Watch run.
    pub particle_instances: Arc<RwLock<ParticleEffectState>>,
    /// Replay input and mutable StreamSet output share one ordered store for
    /// the lifetime of this Watch runtime.
    pub streams: Arc<RwLock<BTreeMap<(i64, i64), Vec<(f64, f64)>>>>,
    pub stream_entry_count: Arc<AtomicUsize>,
    pub random_state: Arc<AtomicU64>,
    pub compatibility_policy: WatchCompatibilityPolicy,
    pub time_map: Vec<(f64, f64)>,
    pub timescale_map: Vec<(f64, f64)>,
    pub bpm_map: Vec<(f64, f64)>,
    /// Shared diagnostic provenance for memory values that survive between
    /// callbacks. This map is only read or written with Draw tracing enabled.
    pub memory_write_origins: Arc<RwLock<BTreeMap<(Option<usize>, i64, usize), MemoryWriteOrigin>>>,
    /// Immutable Engine Rom values shared cheaply by each callback VM.
    pub engine_rom: Arc<Vec<f64>>,
    /// Live rows of entity data indexed by entity ID. WatchRuntime supplies
    /// the engine-declared row length; None retains the legacy standalone VM
    /// behavior for callers without a Watch host.
    pub entity_data_array: Arc<RwLock<Vec<f64>>>,
    /// Host-shared rows for non-spawned level entities.
    pub entity_shared_memory_array: Arc<RwLock<Vec<f64>>>,
    pub entity_memory_length: Option<usize>,
    pub entity_data_length: Option<usize>,
    pub entity_shared_memory_length: Option<usize>,
    /// Three-value rows: entity index, archetype index, and active flag.
    pub entity_info_array: Arc<RwLock<Vec<f64>>>,
    pub entity_archetype: Option<String>,
    pub callback_name: Option<String>,
    pub callback_node: Option<usize>,
    /// Current entity's Entity Info block, unavailable to spawned entities.
    pub entity_info: Option<[f64; 3]>,
    /// Lifecycle permissions for mutable host blocks.
    pub lifecycle_stage: Option<u8>,
    /// Current non-spawned entity ID for entity-local block views.
    pub entity_id: Option<usize>,
    pub has_entity_data: bool,
    pub has_entity_shared_memory: bool,
    /// Entity Data Array writes are permitted only during preprocessing.
    pub entity_data_array_writable: bool,
}

impl<'a> WatchVm<'a> {
    pub fn new(nodes: &'a [crate::watch::EngineNode]) -> Self {
        Self {
            nodes,
            memory: Memory::default(),
            display_list: DisplayList::default(),
            spawn_queue: Vec::new(),
            scheduled_effects: Vec::new(),
            scheduled_life_changes: Vec::new(),
            scheduled_looped_effects: Vec::new(),
            scheduled_looped_effect_stops: Vec::new(),
            audio_events: Vec::new(),
            destroyed_particle_effects: Vec::new(),
            particle_events: Vec::new(),
            debug_events: Vec::new(),
            evaluations: 0,
            depth: 0,
            block_depth: 0,
            break_signal: None,
            compatibility_warnings: BTreeMap::new(),
            context: VmContext {
                timescale: 1.0,
                random_state: Arc::new(AtomicU64::new(DEFAULT_WATCH_RANDOM_SEED)),
                ..VmContext::default()
            },
            function_counts: BTreeMap::new(),
            skin_checks: Vec::new(),
            diagnostics: None,
            loop_trace: Vec::new(),
            execution_trace_frames: Vec::new(),
            max_evaluations: MAX_EVALUATIONS,
            trace_draws: false,
            capture_draw_argument_values: false,
            profiling: false,
            collect_accounting: true,
            sono_gcc_program: None,
            sono_gcc_regions_executed: 0,
            sono_gcc_vm_to_native_cut_calls: 0,
            sono_gcc_overflow_input_regions: 0,
            sono_gcc_region_size_executions: [0; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
            sono_gcc_region_size_cut_calls: [0; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
            sono_gcc_small_region_bypasses: [0; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
            sono_gcc_cut_operation_counts: HashMap::new(),
            sono_gcc_region_dispatch_time: std::time::Duration::ZERO,
            sono_gcc_vm_cut_evaluation_time: std::time::Duration::ZERO,
            sono_gcc_native_execution_time: std::time::Duration::ZERO,
            profile_function_dispatches: 0,
            draw_argument_values: BTreeMap::new(),
            draw_argument_value_texts: BTreeMap::new(),
            draw_memory_reads: Vec::new(),
            draw_memory_operations: Vec::new(),
            last_memory_writes: BTreeMap::new(),
            compiled_graph: None,
            experimental_mode: crate::experimental_vm::RuntimeMode::Strict,
            experimental_memory: None,
            temp_fast_enabled: false,
            temp_fast: Vec::new(),
            temp_high_water: 0,
        }
    }

    pub(crate) fn set_compiled_graph(&mut self, graph: Option<&'a CompiledWatchGraph>) {
        self.compiled_graph = graph;
    }

    pub fn set_experimental_mode(&mut self, mode: crate::experimental_vm::RuntimeMode) {
        self.experimental_mode = mode;
        self.memory.set_fp64_mode(mode.uses_fp64_memory());
    }

    pub fn experimental_mode(&self) -> crate::experimental_vm::RuntimeMode {
        self.experimental_mode
    }

    pub fn set_experimental_memory(
        &mut self,
        memory: Option<Box<crate::experimental_vm::ExperimentalMemory>>,
    ) {
        self.experimental_memory = memory;
    }

    pub fn take_experimental_memory(
        &mut self,
    ) -> Option<Box<crate::experimental_vm::ExperimentalMemory>> {
        self.experimental_memory.take()
    }

    pub(crate) fn set_fast_temp_memory(&mut self, enabled: bool) {
        self.temp_fast_enabled = enabled;
    }

    pub(crate) fn set_temp_scratch(&mut self, mut buf: Vec<f64>, high_water: usize) {
        let clear_len = high_water.min(buf.len());
        if clear_len > 0 {
            buf[..clear_len].fill(0.0);
        }
        self.temp_fast = buf;
        self.temp_high_water = 0;
    }

    pub(crate) fn take_temp_scratch(&mut self) -> (Vec<f64>, usize) {
        let high_water = std::mem::take(&mut self.temp_high_water);
        (std::mem::take(&mut self.temp_fast), high_water)
    }

    pub fn set_draw_tracing(&mut self, enabled: bool) {
        self.trace_draws = enabled;
        self.capture_draw_argument_values = enabled;
    }

    pub(crate) fn set_profiling(&mut self, enabled: bool) {
        self.profiling = enabled;
    }

    pub(crate) fn set_accounting(&mut self, enabled: bool) {
        self.collect_accounting = enabled;
    }

    pub(crate) fn set_sono_gcc_program(
        &mut self,
        program: Option<Arc<crate::sono_gcc::SonoGccProgram>>,
    ) {
        self.sono_gcc_program = program;
    }

    pub(crate) fn take_compatibility_warnings(&mut self) -> BTreeMap<String, String> {
        std::mem::take(&mut self.compatibility_warnings)
    }

    fn note_approximate_operation(&mut self, name: &str) -> Result<()> {
        let Some((family, warning)) = approximate_operation_warning(name) else {
            return Ok(());
        };
        if self.context.compatibility_policy == WatchCompatibilityPolicy::Strict {
            bail!("Watch operation {name} requires approximate compatibility semantics; Strict policy rejects it because exact Sonolus client behavior is not established");
        }
        self.compatibility_warnings
            .entry(family.to_owned())
            .or_insert_with(|| warning.to_owned());
        Ok(())
    }

    /// Advance the xorshift32 state used by Sonolus
    /// v1.1.5 `Random` and
    /// `RandomInteger`, returning the
    /// pre-step state word used by the caller.
    fn next_unity_random_u32(&self) -> u32 {
        loop {
            let current = self.context.random_state.load(Ordering::Relaxed);
            let state = current as u32;
            let mut next = state;
            next ^= next << 13;
            next ^= next >> 17;
            next ^= next << 5;
            if self
                .context
                .random_state
                .compare_exchange_weak(
                    current,
                    u64::from(next),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                )
                .is_ok()
            {
                return state;
            }
        }
    }

    fn stack_pointer(&self) -> i32 {
        to_index(self.memory_get_untraced(TEMPORARY_MEMORY_BLOCK, STACK_POINTER_SLOT))
    }

    fn stack_frame_pointer(&self) -> i32 {
        to_index(self.memory_get_untraced(TEMPORARY_MEMORY_BLOCK, STACK_FRAME_POINTER_SLOT))
    }

    fn set_stack_pointer(&mut self, pointer: i32, node: usize) -> Result<()> {
        self.memory_set(
            TEMPORARY_MEMORY_BLOCK,
            STACK_POINTER_SLOT,
            f64::from(pointer),
            node,
        )
    }

    fn set_stack_frame_pointer(&mut self, pointer: i32, node: usize) -> Result<()> {
        self.memory_set(
            TEMPORARY_MEMORY_BLOCK,
            STACK_FRAME_POINTER_SLOT,
            f64::from(pointer),
            node,
        )
    }

    /// The Temporary Memory slot `offset` above the logical index `base`: the stack
    /// grows downward from below the two pointer slots, with 32-bit wrapping. An
    /// index outside the block names nothing.
    fn stack_slot(base: i32, offset: i32) -> Option<usize> {
        let slots = TEMPORARY_MEMORY_SLOTS as i32;
        let top = STACK_DATA_END_SLOT as i32 - slots;
        let from_end = top.wrapping_sub(base).wrapping_sub(offset);
        (-slots..0)
            .contains(&from_end)
            .then(|| (slots + from_end) as usize)
    }

    fn stack_read(&self, base: i32, offset: f64) -> f64 {
        Self::stack_slot(base, to_index(offset))
            .map_or(0.0, |slot| self.memory_get(TEMPORARY_MEMORY_BLOCK, slot))
    }

    fn stack_write(&mut self, base: i32, offset: f64, value: f64, node: usize) -> Result<()> {
        match Self::stack_slot(base, to_index(offset)) {
            Some(slot) => self.memory_set(TEMPORARY_MEMORY_BLOCK, slot, value, node),
            None => Ok(()),
        }
    }

    pub(crate) fn sono_gcc_regions_executed(&self) -> u64 {
        self.sono_gcc_regions_executed
    }

    pub(crate) fn sono_gcc_vm_to_native_cut_calls(&self) -> u64 {
        self.sono_gcc_vm_to_native_cut_calls
    }

    pub(crate) fn sono_gcc_overflow_input_regions(&self) -> u64 {
        self.sono_gcc_overflow_input_regions
    }

    pub(crate) fn sono_gcc_region_size_profile(
        &self,
    ) -> (
        [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
        [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
        [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    ) {
        (
            self.sono_gcc_region_size_executions,
            self.sono_gcc_region_size_cut_calls,
            self.sono_gcc_small_region_bypasses,
        )
    }

    pub(crate) fn sono_gcc_cut_operation_counts(&self) -> &HashMap<&'a str, u64> {
        &self.sono_gcc_cut_operation_counts
    }

    pub(crate) fn sono_gcc_profile_times(
        &self,
    ) -> (
        std::time::Duration,
        std::time::Duration,
        std::time::Duration,
    ) {
        (
            self.sono_gcc_region_dispatch_time,
            self.sono_gcc_vm_cut_evaluation_time,
            self.sono_gcc_native_execution_time,
        )
    }

    pub(crate) fn into_callback_output(self, result: Result<f64>) -> WatchVmCallbackOutput {
        let sono_gcc_profile_times = self.sono_gcc_profile_times();
        let sono_gcc_cut_operation_counts = self
            .sono_gcc_cut_operation_counts
            .into_iter()
            .map(|(name, count)| (name.to_owned(), count))
            .collect();
        WatchVmCallbackOutput {
            result,
            memory: self.memory,
            display_list: self.display_list,
            spawn_queue: self.spawn_queue,
            scheduled_effects: self.scheduled_effects,
            scheduled_life_changes: self.scheduled_life_changes,
            scheduled_looped_effects: self.scheduled_looped_effects,
            scheduled_looped_effect_stops: self.scheduled_looped_effect_stops,
            audio_events: self.audio_events,
            destroyed_particle_effects: self.destroyed_particle_effects,
            particle_events: self.particle_events,
            debug_events: self.debug_events,
            compatibility_warnings: self.compatibility_warnings,
            function_counts: self.function_counts,
            skin_checks: self.skin_checks,
            evaluations: self.evaluations,
            function_dispatches: self.profile_function_dispatches,
            sono_gcc_regions_executed: self.sono_gcc_regions_executed,
            sono_gcc_vm_to_native_cut_calls: self.sono_gcc_vm_to_native_cut_calls,
            sono_gcc_overflow_input_regions: self.sono_gcc_overflow_input_regions,
            sono_gcc_region_size_executions: self.sono_gcc_region_size_executions,
            sono_gcc_region_size_cut_calls: self.sono_gcc_region_size_cut_calls,
            sono_gcc_small_region_bypasses: self.sono_gcc_small_region_bypasses,
            sono_gcc_cut_operation_counts,
            sono_gcc_profile_times,
        }
    }

    /// Capture a bounded VM trace from the start of the next execution.
    /// Intended for small, targeted diagnostic calls and tests.
    pub fn enable_diagnostics(&mut self, capacity: usize) -> Result<()> {
        self.enable_diagnostics_after(capacity, 0)
    }

    /// Capture only the tail of a potentially expensive execution. The
    /// evaluation cap and VM operation semantics remain unchanged.
    pub fn enable_limit_diagnostics(&mut self, capacity: usize) -> Result<()> {
        self.enable_diagnostics_after(capacity, self.max_evaluations.saturating_sub(16_384))
    }

    pub(crate) fn set_evaluation_limit(&mut self, limit: usize) {
        self.max_evaluations = limit.max(1);
    }

    fn enable_diagnostics_after(
        &mut self,
        capacity: usize,
        capture_after_evaluation: usize,
    ) -> Result<()> {
        if !(1..=4096).contains(&capacity) {
            bail!("diagnostic event capacity must be in 1..=4096");
        }
        self.diagnostics = Some(VmDiagnostics {
            capacity,
            capture_after_evaluation,
            events: VecDeque::with_capacity(capacity),
        });
        Ok(())
    }

    /// Return bounded diagnostics for an enabled VM, including runtime time
    /// values and the most recent node, loop, and memory events.
    pub fn diagnostic_report(&self) -> Option<String> {
        let diagnostics = self.diagnostics.as_ref()?;
        let current_time = self.memory_get(RUNTIME_UPDATE_BLOCK, 0);
        let delta_time = self.memory_get(RUNTIME_UPDATE_BLOCK, 1);
        let mut report = format!(
            "Watch VM diagnostic: evaluations={}, time={}, deltaTime={}, timescale={}",
            self.evaluations, current_time, delta_time, self.context.timescale
        );
        if !self.loop_trace.is_empty() {
            let active = self
                .loop_trace
                .iter()
                .filter_map(|frame| {
                    let body = self
                        .nodes
                        .get(frame.node)
                        .and_then(|node| node.args.get(frame.branch))
                        .and_then(serde_json::Value::as_u64);
                    body.map(|body| {
                        format!(
                            "node={} iteration={} branch={} body_node={body}",
                            frame.node, frame.iteration, frame.branch
                        )
                    })
                })
                .collect::<Vec<_>>();
            if !active.is_empty() {
                report.push_str(&format!("\nActive loop fingerprint: {}", active.join("; ")));
            }
        }
        if diagnostics.events.is_empty() {
            report.push_str("\n(no events captured before execution stopped)");
        } else {
            let mut loop_branches = BTreeMap::<usize, BTreeSet<(usize, usize)>>::new();
            let mut memory_slots = BTreeMap::<i64, BTreeSet<usize>>::new();
            for event in &diagnostics.events {
                if let Some(rest) = event.split("JumpLoop node=").nth(1) {
                    let mut fields = rest.split_whitespace();
                    let node = fields.next().and_then(|v| v.parse::<usize>().ok());
                    let branch = rest
                        .split("selected_branch=")
                        .nth(1)
                        .and_then(|v| v.split_whitespace().next())
                        .and_then(|v| v.parse::<usize>().ok());
                    let body = rest
                        .split("branch_node=")
                        .nth(1)
                        .and_then(|v| v.split_whitespace().next())
                        .and_then(|v| v.parse::<usize>().ok());
                    if let (Some(node), Some(branch), Some(body)) = (node, branch, body) {
                        loop_branches
                            .entry(node)
                            .or_default()
                            .insert((branch, body));
                    }
                }
                if let (Some(block), Some(slot)) = (
                    event
                        .split(" block=")
                        .nth(1)
                        .and_then(|v| v.split_whitespace().next())
                        .and_then(|v| v.parse::<i64>().ok()),
                    event
                        .split(" index=")
                        .nth(1)
                        .and_then(|v| v.split_whitespace().next())
                        .and_then(|v| v.parse::<usize>().ok()),
                ) {
                    memory_slots.entry(block).or_default().insert(slot);
                }
            }
            if !loop_branches.is_empty() {
                let summaries = loop_branches
                    .iter()
                    .map(|(node, branches)| {
                        let branches = branches
                            .iter()
                            .map(|(branch, body)| format!("{branch}->{body}"))
                            .collect::<Vec<_>>()
                            .join(",");
                        format!("JumpLoop {node} branches [{branches}]")
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                report.push_str(&format!("\nLoop fingerprint in trace window: {summaries}"));
            }
            if !memory_slots.is_empty() {
                let accesses = memory_slots
                    .iter()
                    .map(|(block, slots)| {
                        format!(
                            "{block}=[{}]",
                            slots
                                .iter()
                                .map(usize::to_string)
                                .collect::<Vec<_>>()
                                .join(",")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                report.push_str(&format!(
                    "\nMemory block/index pairs in trace window: {accesses}"
                ));
            }
            report.push_str(&format!(
                "\nlast {} VM events (bounded capacity {}) :",
                diagnostics.events.len(),
                diagnostics.capacity
            ));
            for event in &diagnostics.events {
                report.push_str("\n  ");
                report.push_str(event);
            }
        }
        Some(report)
    }

    fn record_diagnostic(&mut self, message: impl FnOnce() -> String) {
        let Some(diagnostics) = self.diagnostics.as_mut() else {
            return;
        };
        if self.evaluations < diagnostics.capture_after_evaluation {
            return;
        }
        if diagnostics.events.len() == diagnostics.capacity {
            diagnostics.events.pop_front();
        }
        let loops = self
            .loop_trace
            .iter()
            .map(|frame| format!("{}#{}:branch{}", frame.node, frame.iteration, frame.branch))
            .collect::<Vec<_>>()
            .join("/");
        let loop_context = if loops.is_empty() {
            String::new()
        } else {
            format!(" loop={loops}")
        };
        diagnostics.events.push_back(format!(
            "eval={}{} {}",
            self.evaluations,
            loop_context,
            message()
        ));
    }

    pub fn execute(&mut self, entry: usize) -> Result<f64> {
        self.evaluations = 0;
        self.depth = 0;
        self.break_signal = None;
        if let Some(graph) = self.compiled_graph {
            if self.context.execution_trace.is_none()
                && self.diagnostics.is_none()
                && !self.trace_draws
                && !self.capture_draw_argument_values
                && !self.collect_accounting
            {
                let eda_arc = (!self.context.entity_data_array_writable)
                    .then(|| Arc::clone(&self.context.entity_data_array));
                let esma_arc = (!matches!(self.context.lifecycle_stage, Some(0 | 5)))
                    .then(|| Arc::clone(&self.context.entity_shared_memory_array));
                let eia_arc = Arc::clone(&self.context.entity_info_array);
                let bg_arc = (!matches!(self.context.lifecycle_stage, Some(0 | 5)))
                    .then(|| Arc::clone(&self.context.runtime_background));
                let eda_guard = eda_arc.as_ref().and_then(|arc| arc.read().ok());
                let esma_guard = esma_arc.as_ref().and_then(|arc| arc.read().ok());
                let eia_guard = eia_arc.read().ok();
                let bg_guard = bg_arc.as_ref().and_then(|arc| arc.read().ok());
                let refs = FastReadRefs {
                    entity_data_array: eda_guard.as_deref().map(Vec::as_slice),
                    entity_shared_memory_array: esma_guard.as_deref().map(Vec::as_slice),
                    entity_info_array: eia_guard.as_deref().map(Vec::as_slice),
                    runtime_background: bg_guard.as_deref(),
                };
                #[cfg(target_arch = "wasm32")]
                if let Some(function) = jit_bridge::lookup(entry) {
                    return self.execute_jit(function, graph, refs);
                }
                #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
                if let Some(program) = self.sono_gcc_program.clone() {
                    if let Some(function) = program.native.function(entry) {
                        return self.execute_jit(function, graph, refs);
                    }
                }
                return self.eval_compiled(graph, entry, refs);
            }
        }
        self.eval(entry)
    }

    pub fn evaluation_count(&self) -> usize {
        self.evaluations
    }

    fn eval(&mut self, index: usize) -> Result<f64> {
        self.evaluations += 1;
        if self.evaluations > self.max_evaluations {
            bail!("Watch execution exceeded the evaluation limit");
        }
        if self.depth >= MAX_CALL_DEPTH {
            bail!("Watch execution exceeded the recursion limit at node {index}");
        }
        let node = self
            .nodes
            .get(index)
            .with_context(|| format!("Watch node index {index} is out of bounds"))?;
        if let Some(value) = node
            .value
            .as_ref()
            .and_then(serde_json::Value::as_f64)
            // A constant zero is +0.0, and `-0.0 + 0.0` is +0.0.
            .map(|value| watch_single(value) + 0.0)
        {
            if self.capture_draw_argument_values {
                self.draw_argument_values.insert(index, value);
                self.draw_argument_value_texts
                    .insert(index, trace_value(value));
            }
            if self.context.execution_trace.is_some() {
                self.record_execution_trace(
                    index,
                    "Constant",
                    "evaluation",
                    serde_json::json!({"children":[],"arguments":[],"result":trace_value(value)}),
                );
            }
            return Ok(value);
        }
        let function = node.func.as_deref().with_context(|| {
            format!("Watch node {index} has neither a numeric value nor a function")
        })?;
        self.record_diagnostic(|| format!("node={index} function={function}"));
        if self.context.execution_trace.is_some() {
            self.execution_trace_frames
                .push((index, vec![None; node.args.len()]));
        }
        self.depth += 1;
        let particle_event_count = self.particle_events.len();
        let result = if self.experimental_mode.uses_fp64_memory()
            || (self.experimental_mode != crate::experimental_vm::RuntimeMode::Strict
                && crate::experimental_vm::is_implemented_experimental(function))
        {
            self.eval_function(index, function)
        } else {
            // A pure function of constants is a constant, and constant zeros are +0.0.
            self.eval_function(index, function).map(|value| {
                let value = watch_single(value);
                if value.to_bits() == (-0.0_f64).to_bits()
                    && constants::is_constant_expression(self.nodes, index)
                {
                    0.0
                } else {
                    value
                }
            })
        };
        self.depth -= 1;
        if self.context.execution_trace.is_some() {
            let (_, arguments) = self.execution_trace_frames.pop().unwrap();
            let kind = if matches!(
                function,
                "Play"
                    | "PlayScheduled"
                    | "PlayLooped"
                    | "PlayLoopedScheduled"
                    | "StopLooped"
                    | "StopLoopedScheduled"
            ) {
                "audio"
            } else if function == "AddLifeScheduled" {
                "life"
            } else if matches!(
                function,
                "SpawnParticleEffect" | "MoveParticleEffect" | "DestroyParticleEffect"
            ) {
                "particle_host"
            } else {
                "evaluation"
            };
            let mut data = serde_json::json!({"children": self.nodes[index].args, "arguments": arguments,
                "result": result.as_ref().ok().map(|v| trace_value(*v)), "error":result.as_ref().err().map(|e| e.to_string())});
            if kind == "audio" && result.is_ok() {
                data["event"] = match function {
                    "PlayScheduled" => serde_json::to_value(self.scheduled_effects.last())?,
                    "PlayLoopedScheduled" => {
                        serde_json::to_value(self.scheduled_looped_effects.last())?
                    }
                    "StopLoopedScheduled" => {
                        serde_json::to_value(self.scheduled_looped_effect_stops.last())?
                    }
                    _ => serde_json::to_value(self.audio_events.last())?,
                };
            }
            if kind == "life" && result.is_ok() {
                data["event"] = serde_json::to_value(self.scheduled_life_changes.last())?;
            }
            if kind == "particle_host" && result.is_ok() {
                data["event"] = if self.particle_events.len() > particle_event_count {
                    serde_json::to_value(self.particle_events.last())?
                } else {
                    serde_json::Value::Null
                };
            }
            self.record_execution_trace(index, function, kind, data);
        }
        let result =
            result.with_context(|| format!("executing Watch function {function} at node {index}"));
        if self.capture_draw_argument_values {
            if let Ok(value) = result.as_ref() {
                self.draw_argument_values.insert(index, *value);
                self.draw_argument_value_texts
                    .insert(index, trace_value(*value));
            }
        }
        result
    }

    fn arg(&mut self, node_index: usize, arg_index: usize) -> Result<f64> {
        let index = self
            .nodes
            .get(node_index)
            .and_then(|n| n.args.get(arg_index))
            .with_context(|| format!("missing argument {arg_index} at node {node_index}"))?;
        let index = index.as_u64().with_context(|| {
            format!("argument {arg_index} of node {node_index} is not a node index")
        })? as usize;
        let value = self.eval(index)?;
        if let Some((_, arguments)) = self.execution_trace_frames.last_mut() {
            if let Some(argument) = arguments.get_mut(arg_index) {
                *argument = Some(trace_value(value));
            }
        }
        Ok(value)
    }

    fn finish_execution_block(&mut self, depth: usize, result: Result<f64>) -> Result<f64> {
        match result {
            Err(error) if is_break_unwind(&error) => match self.break_signal {
                Some((target, value)) if target == depth => {
                    self.break_signal = None;
                    Ok(value)
                }
                _ => Err(error),
            },
            result => result,
        }
    }

    /// `Break`: the count is truncated toward zero. A count below 1 or above the
    /// open Block levels leaves nothing, and `Break` yields its value.
    fn leave_blocks(&mut self, levels: f64, value: f64) -> Result<f64> {
        match usize::try_from(to_index(levels)) {
            Ok(levels) if levels >= 1 && levels <= self.block_depth => {
                self.break_signal = Some((self.block_depth - levels + 1, value));
                Err(anyhow::Error::new(BreakUnwind))
            }
            _ => Ok(value),
        }
    }

    fn record_execution_trace(
        &self,
        node: usize,
        operation: &str,
        kind: &str,
        data: serde_json::Value,
    ) {
        if let Some(trace) = &self.context.execution_trace {
            let loops = self
                .loop_trace
                .iter()
                .map(|f| (f.node, f.iteration, f.branch))
                .collect::<Vec<_>>();
            if let Ok(mut trace) = trace.lock() {
                trace.record(&self.context, node, operation, kind, &loops, data);
            }
        }
    }

    fn memory_get(&self, block: i64, slot: usize) -> f64 {
        let value = self.memory_get_untraced(block, slot);
        if let Some((node, _)) = self.execution_trace_frames.last() {
            self.record_execution_trace(
                *node,
                self.nodes[*node].func.as_deref().unwrap_or("?"),
                "memory_read",
                serde_json::json!({"block":block,"index":slot,"value":trace_value(value)}),
            );
        }
        value
    }

    /// Entity Score and Entity Life are the current entity's slots of the
    /// Entity Score Array (1 per entity) and Entity Life Array (4 per entity).
    /// The other entity blocks share their array's storage where they are read.
    #[inline(always)]
    fn entity_slice(&self, block: i64, slot: usize) -> (i64, usize) {
        let (array, stride) = match block {
            4005 => (4105, 1),
            4006 => (4106, 4),
            _ => return (block, slot),
        };
        match self.context.entity_id {
            Some(id) if slot < stride => (array, id * stride + slot),
            _ => (block, slot),
        }
    }

    fn memory_get_untraced(&self, block: i64, slot: usize) -> f64 {
        let (block, slot) = self.entity_slice(block, slot);
        if self.temp_fast_enabled
            && block == TEMPORARY_MEMORY_BLOCK
            && slot < TEMPORARY_MEMORY_SLOTS
        {
            return self.temp_fast.get(slot).copied().unwrap_or(0.0);
        }
        if block == 1004 {
            self.context
                .runtime_background
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else if block == ENGINE_ROM_BLOCK {
            self.context.engine_rom.get(slot).copied().unwrap_or(0.0)
        } else if block == ENTITY_DATA_ARRAY_BLOCK {
            self.context
                .entity_data_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else if block == 4000 {
            if self
                .context
                .entity_memory_length
                .is_some_and(|length| slot >= length)
            {
                0.0
            } else {
                self.memory.get(block, slot)
            }
        } else if block == 4001 {
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            self.context
                .entity_id
                .filter(|_| self.context.has_entity_data && slot < length)
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
                .and_then(|index| {
                    self.context
                        .entity_data_array
                        .read()
                        .ok()
                        .and_then(|values| values.get(index).copied())
                })
                .unwrap_or(0.0)
        } else if block == 4002 {
            let length = self
                .context
                .entity_shared_memory_length
                .unwrap_or(LEGACY_ENTITY_SHARED_MEMORY_LENGTH);
            self.context
                .entity_id
                .filter(|_| self.context.has_entity_shared_memory && slot < length)
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
                .and_then(|index| {
                    self.context
                        .entity_shared_memory_array
                        .read()
                        .ok()
                        .and_then(|values| values.get(index).copied())
                })
                .unwrap_or(0.0)
        } else if block == ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            self.context
                .entity_shared_memory_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else if block == ENTITY_INFO_ARRAY_BLOCK {
            self.context
                .entity_info_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else if block == 4003 {
            self.context
                .entity_info
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else {
            self.memory.get(block, slot)
        }
    }

    /// Instruction-level read: an address that names nothing reads 0, and so do the
    /// entity blocks at `updateSpawn`, which runs without an entity.
    fn read_cell(&self, cell: Option<(i64, usize)>) -> f64 {
        match cell {
            Some((block, _)) if self.entity_blocks_hidden(block) => 0.0,
            Some((block, slot)) => self.memory_get(block, slot),
            None => 0.0,
        }
    }

    fn entity_blocks_hidden(&self, block: i64) -> bool {
        (4000..=4006).contains(&block)
            && self.context.lifecycle_stage == Some(LifecycleStage::UpdateSpawn as u8)
    }

    /// The cell of a pointed operation, reading the pointer pair from memory.
    fn pointed(&self, block: f64, pointer: f64, offset: f64) -> Option<(i64, usize)> {
        pointed_cell(block, pointer, offset, |cell| self.read_cell(cell))
    }

    /// Whether the current callback may make a request of this kind. A request it
    /// may not make is dropped without an error; its operands still run.
    fn host_accepts(&self, gate: HostGate) -> bool {
        use LifecycleStage as Stage;
        let Some(stage) = self.context.lifecycle_stage else {
            return true;
        };
        let is = |wanted: Stage| stage == wanted as u8;
        let frame = is(Stage::Initialize)
            || is(Stage::UpdateSequential)
            || is(Stage::UpdateParallel)
            || is(Stage::Terminate);
        match gate {
            HostGate::Spawn => is(Stage::Preprocess),
            HostGate::Render | HostGate::Particle => frame,
            HostGate::Audio => frame || is(Stage::Preprocess),
        }
    }

    /// The identifier of a scheduled loop or particle effect: a `Random(1, 2)` draw.
    fn next_instance_handle(&self) -> f32 {
        f32::from_bits(0x3f80_0000 | (self.next_unity_random_u32() >> 9))
    }

    /// `Copy`: the destination is clipped to the writable slots and overlapping
    /// ranges copy like a move.
    fn copy_memory(&mut self, operands: [f64; 5], node: usize) -> Result<()> {
        let [source, source_index, destination, destination_index, count] = operands;
        let source = watch_block(source);
        let Some(block) = watch_block(destination).filter(|block| {
            watch_block_write_allowed(*block, self.context.lifecycle_stage) != Some(false)
                && !matches!(block, 1001 | 2002 | 3000 | 4003 | 4103)
        }) else {
            return Ok(());
        };
        let source_index = to_index(source_index);
        let destination_index = to_index(destination_index);
        // The end, the direction and the source address use 32-bit arithmetic.
        let length = fixed_block_len(block).map_or(i32::MAX, |length| length as i32);
        let start = destination_index.max(0);
        let end = destination_index.wrapping_add(to_index(count)).min(length);
        let delta = source_index.wrapping_sub(destination_index);
        let forwards = source_index > destination_index;
        let last = end.wrapping_sub(1);
        if (forwards && start >= end) || (!forwards && last < start) {
            return Ok(());
        }
        let last = if forwards { end - 1 } else { last };
        let slots = i64::from(last) - i64::from(start) + 1;
        if slots > MAX_COPY_SLOTS {
            bail!("Copy of {slots} slots exceeds the renderer limit");
        }
        for step in 0..slots as i32 {
            let slot = if forwards { start + step } else { last - step };
            let from = Some(slot.wrapping_add(delta));
            let value = self.read_cell(
                source
                    .zip(from)
                    .and_then(|(source, from)| watch_slot(source, from).map(|s| (source, s))),
            );
            self.memory_set(block, slot as usize, value, node)?;
        }
        Ok(())
    }

    fn memory_set(&mut self, block: i64, slot: usize, value: f64, node: usize) -> Result<()> {
        if self.context.execution_trace.is_none() {
            return self.memory_set_untraced(block, slot, value, node);
        }
        let old = self.memory_get_untraced(block, slot);
        let result = self.memory_set_untraced(block, slot, value, node);
        self.record_execution_trace(node, self.nodes[node].func.as_deref().unwrap_or("?"), "memory_write",
            serde_json::json!({"block":block,"index":slot,"old":trace_value(old),"value":trace_value(value),"committed":result.is_ok(),"error":result.as_ref().err().map(|e|e.to_string())}));
        result
    }

    fn memory_set_untraced(
        &mut self,
        block: i64,
        slot: usize,
        value: f64,
        node: usize,
    ) -> Result<()> {
        let value = if self.experimental_mode.uses_fp64_memory() {
            value
        } else {
            watch_single(value)
        };
        // Enforce the official Watch write-access table before modifying the
        // memory overlay. Verified against Sonolus v1.1.5 Watch semantics
        // (write-access table): when the
        // writable range is 0 (denied), the write is silently skipped and the
        // caller still returns the assigned/computed value.
        if watch_block_write_allowed(block, self.context.lifecycle_stage) == Some(false) {
            return Ok(());
        }
        if block == 4000
            && self
                .context
                .entity_memory_length
                .is_some_and(|length| slot >= length)
        {
            return Ok(());
        }
        if block == RUNTIME_SKIN_TRANSFORM_BLOCK {
            if slot >= 16 {
                return Ok(());
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == RUNTIME_PARTICLE_TRANSFORM_BLOCK {
            if slot >= 16 {
                return Ok(());
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 1006 {
            if slot >= 10 {
                return Ok(());
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 1004 {
            let mut values = self
                .context
                .runtime_background
                .write()
                .map_err(|_| anyhow::anyhow!("Runtime Background lock was poisoned"))?;
            let Some(target) = values.get_mut(slot) else {
                return Ok(());
            };
            *target = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == ENGINE_ROM_BLOCK {
            return Ok(());
        }
        if block == ENTITY_DATA_ARRAY_BLOCK {
            if !self.context.entity_data_array_writable {
                return Ok(());
            }
            let mut values = self
                .context
                .entity_data_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Data Array lock was poisoned"))?;
            if slot >= values.len() {
                return Ok(());
            }
            values[slot] = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            let mut values = self
                .context
                .entity_shared_memory_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Shared Memory Array lock was poisoned"))?;
            if slot >= values.len() {
                return Ok(());
            }
            values[slot] = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 4001 {
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            if !self.context.has_entity_data || slot >= length {
                return Ok(());
            }
            let Some(index) = self
                .context
                .entity_id
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
            else {
                return Ok(());
            };
            let mut values = self
                .context
                .entity_data_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Data Array lock was poisoned"))?;
            let Some(target) = values.get_mut(index) else {
                return Ok(());
            };
            *target = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 4002 {
            let length = self
                .context
                .entity_shared_memory_length
                .unwrap_or(LEGACY_ENTITY_SHARED_MEMORY_LENGTH);
            if !self.context.has_entity_shared_memory || slot >= length {
                return Ok(());
            }
            let Some(index) = self
                .context
                .entity_id
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
            else {
                return Ok(());
            };
            let mut values = self
                .context
                .entity_shared_memory_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Shared Memory Array lock was poisoned"))?;
            let Some(target) = values.get_mut(index) else {
                return Ok(());
            };
            *target = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == ENTITY_INFO_ARRAY_BLOCK || block == 4003 {
            return Ok(());
        }
        let (block, slot) = self.entity_slice(block, slot);
        if self.temp_fast_enabled
            && block == TEMPORARY_MEMORY_BLOCK
            && slot < TEMPORARY_MEMORY_SLOTS
        {
            if slot >= self.temp_fast.len() {
                let new_len = (slot + 1)
                    .next_power_of_two()
                    .clamp(64, TEMPORARY_MEMORY_SLOTS);
                self.temp_fast.resize(new_len, 0.0);
            }
            self.temp_fast[slot] = value;
            if slot + 1 > self.temp_high_water {
                self.temp_high_water = slot + 1;
            }
            return Ok(());
        }
        self.memory.set(block, slot, value);
        if self.capture_draw_argument_values && block != 10000 {
            let operation = self
                .draw_memory_operations
                .iter()
                .rev()
                .find(|operation| operation.node == node)
                .cloned();
            let (expression_values, expression_reads) = if block == 2000 {
                self.trace_memory_write_expression(node)
            } else {
                (BTreeMap::new(), Vec::new())
            };
            if let Ok(mut origins) = self.context.memory_write_origins.write() {
                origins.insert(
                    memory_origin_key(self.context.entity_id, block, slot),
                    MemoryWriteOrigin {
                        node,
                        entity_id: self.context.entity_id,
                        archetype: self.context.entity_archetype.clone(),
                        callback: self.context.callback_name.clone(),
                        callback_node: self.context.callback_node,
                        value: trace_value(value),
                        operation,
                        expression_values,
                        expression_reads,
                    },
                );
            }
        }
        if self.capture_draw_argument_values {
            self.last_memory_writes.insert((block, slot), (node, value));
        }
        Ok(())
    }

    fn trace_memory_write_expression(
        &self,
        writer_node: usize,
    ) -> (BTreeMap<usize, String>, Vec<MemoryReadTrace>) {
        let Some(root) = self
            .nodes
            .get(writer_node)
            .and_then(|node| node.args.last())
            .and_then(serde_json::Value::as_u64)
            .map(|node| node as usize)
        else {
            return (BTreeMap::new(), Vec::new());
        };
        let mut pending = vec![root];
        let mut seen = BTreeSet::new();
        let mut values = BTreeMap::new();
        let mut reads = BTreeMap::<usize, MemoryReadTrace>::new();
        while let Some(index) = pending.pop() {
            if !seen.insert(index) {
                continue;
            }
            if let Some(value) = self.draw_argument_value_texts.get(&index) {
                values.insert(index, value.clone());
            }
            if let Some(read) = self
                .draw_memory_reads
                .iter()
                .rev()
                .find(|read| read.node == index)
            {
                reads.insert(index, read.clone());
            }
            if let Some(node) = self.nodes.get(index) {
                pending.extend(
                    node.args
                        .iter()
                        .filter_map(serde_json::Value::as_u64)
                        .map(|node| node as usize),
                );
            }
        }
        (values, reads.into_values().collect())
    }

    fn all_args(&mut self, node_index: usize) -> Result<Vec<f64>> {
        let node = self
            .nodes
            .get(node_index)
            .with_context(|| format!("Watch node index {node_index} is out of bounds"))?;
        let given = node.args.len();
        let count = node
            .func
            .as_deref()
            .map_or(given, |name| operand_count(name, given));
        (0..count)
            .map(|index| self.arg(node_index, index))
            .collect()
    }

    fn eval_function(&mut self, index: usize, name: &str) -> Result<f64> {
        if self.profiling {
            self.profile_function_dispatches += 1;
        }
        if self.collect_accounting {
            *self.function_counts.entry(name.to_owned()).or_default() += 1;
        }
        let given = self.nodes[index].args.len();
        let count = operand_count(name, given);
        if count == given {
            return self.dispatch_function(index, name, count);
        }
        let value = self.dispatch_function(index, name, count)?;
        Ok(self.run_surplus(index, name, count)?.unwrap_or(value))
    }

    /// Run the surplus operands of a call that constants show to do nothing.
    /// A write or `Break` then returns its last operand.
    fn run_surplus(&mut self, index: usize, name: &str, count: usize) -> Result<Option<f64>> {
        if self.experimental_mode.uses_fp64_memory()
            || !constants::surplus_may_run(self.nodes, index)
        {
            return Ok(None);
        }
        // The first operand is constant, so evaluating it again has no effect.
        let first = self.arg(index, 0)?;
        let loaded = |set: &BTreeSet<u32>| resource_id(first).is_some_and(|id| set.contains(&id));
        let does_nothing = match name {
            "Break" => first <= 0.0,
            "Play" => true,
            "PlayScheduled" | "PlayLoopedScheduled" => !loaded(&self.context.effect_clips),
            "SpawnParticleEffect" => !loaded(&self.context.particle_effects),
            "Set" | "SetShifted" => !watch_block(first).is_some_and(|block| {
                watch_block_write_allowed(block, self.context.lifecycle_stage) != Some(false)
            }),
            "SetPointed" => {
                let constant_index = self.nodes[index].args[1]
                    .as_u64()
                    .is_some_and(|arg| constants::is_constant_expression(self.nodes, arg as usize));
                watch_block(first).is_none() && constant_index
            }
            _ => !loaded(&self.context.skin_sprites),
        };
        if !does_nothing {
            return Ok(None);
        }
        let mut last = 0.0;
        for operand in count..self.nodes[index].args.len() {
            last = self.arg(index, operand)?;
            if self.break_signal.is_some() {
                break;
            }
        }
        let returns_last = matches!(name, "Break" | "Set" | "SetShifted" | "SetPointed");
        Ok(returns_last.then_some(last))
    }

    fn dispatch_function(&mut self, index: usize, name: &str, count: usize) -> Result<f64> {
        let unary = |this: &mut Self| -> Result<f64> { this.arg(index, 0) };
        let fixed_unary = |this: &mut Self| -> Result<f64> {
            if count != 1 {
                bail!("{name} requires exactly one argument");
            }
            this.arg(index, 0)
        };
        let binary = |this: &mut Self| -> Result<(f64, f64)> {
            if count != 2 {
                bail!("{name} requires exactly two arguments");
            }
            Ok((this.arg(index, 0)?, this.arg(index, 1)?))
        };
        match name {
            "DebugLog" => {
                if count == 0 {
                    bail!("DebugLog requires a value");
                }
                // Unlike other fixed counts, surplus operands of DebugLog run.
                let value = unary(self)?;
                for surplus in 1..count {
                    self.arg(index, surplus)?;
                }
                self.debug_events.push(DebugEvent::Log {
                    value,
                    value_text: DebugEvent::display_value(value),
                    entity_id: self.context.entity_id,
                    archetype: self.context.entity_archetype.clone(),
                    callback: self.context.callback_name.clone(),
                    callback_node: self.context.callback_node,
                    node: index,
                });
                Ok(0.0)
            }
            "DebugPause" => {
                // Its arguments are never run.
                self.debug_events.push(DebugEvent::Pause {
                    entity_id: self.context.entity_id,
                    archetype: self.context.entity_archetype.clone(),
                    callback: self.context.callback_name.clone(),
                    callback_node: self.context.callback_node,
                    node: index,
                });
                Ok(0.0)
            }
            "Execute" => {
                let mut result = 0.0;
                for arg in 0..count {
                    result = self.arg(index, arg)?;
                    if self.break_signal.is_some() {
                        break;
                    }
                }
                Ok(result)
            }
            "Execute0" => {
                for arg in 0..count {
                    self.arg(index, arg)?;
                }
                Ok(0.0)
            }
            "If" => {
                if count != 3 {
                    bail!("If requires exactly three arguments");
                }
                let test = unary(self)?;
                let selected = if test == 0.0 { 2 } else { 1 };
                self.record_diagnostic(|| {
                    format!("If node={index} condition={test} selected_argument={selected}")
                });
                self.arg(index, selected)
            }
            "HasSkinSprite" | "HasEffectClip" | "HasParticleEffect" => {
                if count != 1 {
                    bail!("{name} requires exactly one argument, got {count}");
                }
                let value = self.arg(index, 0)?;
                let resource = resource_id(value);
                let exists = resource.is_some_and(|id| match name {
                    "HasSkinSprite" => self.context.skin_sprites.contains(&id),
                    "HasEffectClip" => self.context.effect_clips.contains(&id),
                    _ => self.context.particle_effects.contains(&id),
                });
                if name == "HasSkinSprite" && self.collect_accounting {
                    if let Some(id) = resource {
                        self.skin_checks.push((i64::from(id), exists));
                    }
                }
                Ok(truth(exists))
            }
            "TimeToTimeScale" => {
                let time = fixed_unary(self)?;
                self.context.time_to_timescale(time)
            }
            "TimeToScaledTime" => {
                let time = fixed_unary(self)?;
                self.context.scaled_time(time)
            }
            "TimeToStartingTime" => {
                let time = fixed_unary(self)?;
                self.context.time_to_starting_time(time)
            }
            "TimeToStartingScaledTime" => {
                let time = fixed_unary(self)?;
                self.context.time_to_starting_scaled_time(time)
            }
            "BeatToTime" => {
                let beat = fixed_unary(self)?;
                self.context.beat_to_time(beat)
            }
            "BeatToStartingTime" => {
                let beat = fixed_unary(self)?;
                self.context.beat_to_starting_time(beat)
            }
            "BeatToStartingBeat" => {
                let beat = fixed_unary(self)?;
                self.context.beat_to_starting_beat(beat)
            }
            "BeatToBPM" => {
                let beat = fixed_unary(self)?;
                self.context.bpm_at_beat(beat)
            }
            "Random" => {
                self.note_approximate_operation(name)?;
                if count != 2 {
                    bail!("Random requires exactly two arguments, got {count}");
                }
                let min = self.arg(index, 0)?;
                let max = self.arg(index, 1)?;
                // No bounds check: reversed and non-finite bounds use the same
                // formula, and the generator always advances.
                let unit =
                    f32::from_bits(0x3f80_0000 | (self.next_unity_random_u32() >> 9)) - 1.0_f32;
                let min = min as f32;
                Ok(f64::from((max as f32 - min) * unit + min))
            }
            "RandomInteger" => {
                self.note_approximate_operation(name)?;
                if count != 2 {
                    bail!("RandomInteger requires exactly two arguments, got {count}");
                }
                let min = random_integer_bound(self.arg(index, 0)?);
                let max = random_integer_bound(self.arg(index, 1)?);
                // Sonolus v1.1.5 `RandomInteger` semantics:
                // uint range = (uint)(max - min);
                // uint offset = (uint)(((ulong)state * (ulong)range) >> 32);
                // return min + (int)offset;  (wrapping i32, cast to Single)
                let range = (max as u32).wrapping_sub(min as u32);
                let sample = self.next_unity_random_u32();
                let offset = ((u64::from(sample) * u64::from(range)) >> 32) as u32;
                Ok(f64::from(min.wrapping_add(offset as i32) as f32))
            }
            "StreamHas" | "StreamGetValue" | "StreamGetPreviousKey" | "StreamGetNextKey" => {
                if count != 2 {
                    bail!("{name} requires exactly two arguments, got {count}");
                }
                let stream = stream_table_key(self.arg(index, 0)?);
                let time = self.arg(index, 1)?;
                let streams = self
                    .context
                    .streams
                    .read()
                    .map_err(|_| anyhow::anyhow!("Watch stream state lock was poisoned"))?;
                let events = streams.get(&stream).map(Vec::as_slice).unwrap_or(&[]);
                match name {
                    "StreamHas" => Ok(truth(
                        last_key_at_or_before(events, time).is_some_and(|i| events[i].0 == time),
                    )),
                    "StreamGetValue" => Ok(stream_value(events, time)),
                    "StreamGetPreviousKey" => Ok(stream_search(events, |t| t < time)
                        .checked_sub(1)
                        .map_or(time, |i| events[i].0)),
                    // The key after the last one at or before `time`, so a NaN
                    // query gives the first key.
                    _ => Ok(events
                        .get(last_key_at_or_before(events, time).map_or(0, |i| i + 1))
                        .map_or(time, |(t, _)| *t)),
                }
            }
            "StreamSet" => {
                // Sonolus v1.1.5 `StreamSet` semantics
                // is a no-op; operands are evaluated for side effects
                // three operands and returns without mutating Watch streams.
                if count != 3 {
                    bail!("StreamSet requires exactly three arguments, got {count}");
                }
                let _id = self.arg(index, 0)?;
                let _key = self.arg(index, 1)?;
                let _value = self.arg(index, 2)?;
                Ok(0.0)
            }
            "ExportValue" => {
                // Sonolus v1.1.5 `ExportValue` is a no-op; the
                // compiled instruction evaluates both operands and pushes 0.
                if count != 2 {
                    bail!("ExportValue requires exactly two arguments, got {count}");
                }
                let _index = self.arg(index, 0)?;
                let _value = self.arg(index, 1)?;
                Ok(0.0)
            }
            "StackInit" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackInit does not take arguments, got {count}");
                }
                self.set_stack_pointer(-1, index)?;
                self.set_stack_frame_pointer(-1, index)?;
                Ok(0.0)
            }
            "StackEnter" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackEnter requires exactly one size argument, got {count}");
                }
                let size = to_index(self.arg(index, 0)?);
                let next_frame_pointer = self.stack_pointer().wrapping_add(1);
                self.set_stack_pointer(next_frame_pointer, index)?;
                let previous_frame_pointer = self.stack_frame_pointer();
                self.stack_write(
                    next_frame_pointer,
                    0.0,
                    f64::from(previous_frame_pointer),
                    index,
                )?;
                self.set_stack_frame_pointer(next_frame_pointer, index)?;
                // The write above may have replaced the pointer slot.
                let top = self.stack_pointer();
                self.set_stack_pointer(top.wrapping_add(size), index)?;
                Ok(0.0)
            }
            "StackLeave" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackLeave does not take arguments, got {count}");
                }
                let frame_pointer = self.stack_frame_pointer();
                self.set_stack_pointer(frame_pointer, index)?;
                let previous_frame_pointer = to_index(self.stack_read(frame_pointer, 0.0));
                self.set_stack_frame_pointer(previous_frame_pointer, index)?;
                let top = self.stack_pointer();
                self.set_stack_pointer(top.wrapping_sub(1), index)?;
                Ok(0.0)
            }
            "StackGrow" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackGrow requires exactly one size argument, got {count}");
                }
                let size = to_index(self.arg(index, 0)?);
                let pointer = self.stack_pointer().wrapping_add(size);
                self.set_stack_pointer(pointer, index)?;
                Ok(f64::from(pointer))
            }
            "StackPush" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackPush requires exactly one value argument, got {count}");
                }
                let value = self.arg(index, 0)?;
                let pointer = self.stack_pointer().wrapping_add(1);
                self.set_stack_pointer(pointer, index)?;
                self.stack_write(pointer, 0.0, value, index)?;
                Ok(f64::from(pointer))
            }
            "StackPop" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackPop does not take arguments, got {count}");
                }
                let pointer = self.stack_pointer();
                let value = self.stack_read(pointer, 0.0);
                let top = self.stack_pointer();
                self.set_stack_pointer(top.wrapping_sub(1), index)?;
                Ok(value)
            }
            "StackGet" | "StackGetFrame" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("{name} requires exactly one offset argument, got {count}");
                }
                let offset = self.arg(index, 0)?;
                let base = if name == "StackGet" {
                    self.stack_pointer()
                } else {
                    self.stack_frame_pointer()
                };
                Ok(self.stack_read(base, offset))
            }
            "StackSet" | "StackSetFrame" => {
                self.note_approximate_operation(name)?;
                if count != 2 {
                    bail!("{name} requires exactly an offset and value, got {count} arguments");
                }
                let offset = self.arg(index, 0)?;
                let value = self.arg(index, 1)?;
                let base = if name == "StackSet" {
                    self.stack_pointer()
                } else {
                    self.stack_frame_pointer()
                };
                self.stack_write(base, offset, value, index)?;
                // The return value is the assigned value, also when nothing is written.
                Ok(value)
            }
            "StackGetPointer" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackGetPointer does not take arguments, got {count}");
                }
                Ok(f64::from(self.stack_pointer()))
            }
            "StackSetPointer" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackSetPointer requires exactly one pointer argument, got {count}");
                }
                // The operand is the result; only the stored pointer is truncated.
                let value = self.arg(index, 0)?;
                self.set_stack_pointer(to_index(value), index)?;
                Ok(f64::from(value as f32))
            }
            "StackGetFramePointer" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackGetFramePointer does not take arguments, got {count}");
                }
                Ok(f64::from(self.stack_frame_pointer()))
            }
            "StackSetFramePointer" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!(
                        "StackSetFramePointer requires exactly one pointer argument, got {count}"
                    );
                }
                // The operand is the result; only the stored pointer is truncated.
                let value = self.arg(index, 0)?;
                self.set_stack_frame_pointer(to_index(value), index)?;
                Ok(f64::from(value as f32))
            }
            "SwitchWithDefault" => {
                let discriminant = self.arg(index, 0)?;
                if count < 2 {
                    bail!("SwitchWithDefault requires a discriminant and default branch");
                }
                let pair_count = (count - 2) / 2;
                for pair in 0..pair_count {
                    let test = self.arg(index, 1 + pair * 2)?;
                    if discriminant == test {
                        return self.arg(index, 2 + pair * 2);
                    }
                }
                self.arg(index, count - 1)
            }
            "SwitchIntegerWithDefault" => {
                let discriminant = self.arg(index, 0)?;
                if count < 2 {
                    bail!("SwitchIntegerWithDefault requires a discriminant and default branch");
                }
                // The specification defines matching by equality to branch n;
                // it does not require converting the discriminant to an integer.
                let selected = (0..count - 2)
                    .find(|branch| discriminant == *branch as f64)
                    .map(|branch| branch + 1)
                    .unwrap_or(count - 1);
                self.arg(index, selected)
            }
            "SwitchInteger" => {
                let discriminant = self.arg(index, 0)?;
                // A fractional value simply matches no integer-indexed branch.
                let selected =
                    (0..count.saturating_sub(1)).find(|branch| discriminant == *branch as f64);
                match selected {
                    Some(branch) => self.arg(index, branch + 1),
                    None => Ok(0.0),
                }
            }
            "Switch" => {
                // An unpaired last operand is ignored.
                if count == 0 {
                    bail!("Switch requires a discriminant");
                }
                let discriminant = self.arg(index, 0)?;
                for pair in 0..(count - 1) / 2 {
                    if discriminant == self.arg(index, 1 + pair * 2)? {
                        return self.arg(index, 2 + pair * 2);
                    }
                }
                Ok(0.0)
            }
            "JumpLoop" => {
                if count == 0 {
                    return Ok(0.0);
                }
                let mut selected = 0;
                self.loop_trace.push(LoopTraceFrame {
                    node: index,
                    iteration: 0,
                    branch: selected,
                });
                let result = (|| -> Result<f64> {
                    loop {
                        if let Some(frame) = self.loop_trace.last_mut() {
                            frame.iteration += 1;
                            frame.branch = selected;
                        }
                        let iteration = self
                            .loop_trace
                            .last()
                            .map(|frame| frame.iteration)
                            .unwrap_or_default();
                        let branch_node = self.nodes[index]
                            .args
                            .get(selected)
                            .and_then(serde_json::Value::as_u64)
                            .map(|value| value as usize)
                            .unwrap_or(usize::MAX);
                        self.record_diagnostic(|| {
                        format!(
                            "JumpLoop node={index} iteration={iteration} selected_branch={selected} branch_node={branch_node}"
                        )
                    });
                        let result = self.arg(index, selected)?;
                        if self.context.execution_trace.is_some() {
                            self.record_execution_trace(index, "JumpLoop", "route", serde_json::json!({"slot":selected,"child":branch_node,"next":trace_value(result),"last":selected == count-1,"break":self.break_signal}));
                        }
                        self.record_diagnostic(|| {
                            format!(
                            "JumpLoop node={index} iteration={iteration} branch_result={result}"
                        )
                        });
                        if self.break_signal.is_some() {
                            return Ok(result);
                        }
                        if selected == count - 1 {
                            return Ok(result);
                        }
                        if !result.is_finite()
                            || result.fract() != 0.0
                            || result < 0.0
                            || result >= count as f64
                        {
                            return Ok(0.0);
                        }
                        selected = result as usize;
                    }
                })();
                self.loop_trace.pop();
                result
            }
            // A loop is not a Break level, and yields the zero condition value
            // that ended it.
            "While" => {
                if count != 1 && count != 2 {
                    bail!("While requires a body, or a legacy condition and body; got {count} arguments");
                }
                let (condition, body) = if count == 1 { (None, 0) } else { (Some(0), 1) };
                loop {
                    if let Some(condition) = condition {
                        let test = self.arg(index, condition)?;
                        if test == 0.0 {
                            return Ok(test);
                        }
                    }
                    self.arg(index, body)?;
                }
            }
            "DoWhile" => {
                if count != 2 {
                    bail!("DoWhile requires body and test arguments, got {count}");
                }
                loop {
                    self.arg(index, 0)?;
                    let test = self.arg(index, 1)?;
                    if test == 0.0 {
                        return Ok(test);
                    }
                }
            }
            "Block" => {
                if count != 1 {
                    bail!("Block requires exactly one argument");
                }
                self.block_depth += 1;
                let depth = self.block_depth;
                let result = self.arg(index, 0);
                self.block_depth -= 1;
                self.finish_execution_block(depth, result)
            }
            "Break" => {
                if count != 2 {
                    bail!("Break requires a block count and return value");
                }
                let levels = self.arg(index, 0)?;
                let value = self.arg(index, 1)?;
                self.leave_blocks(levels, value)
            }
            "Get" => {
                let block = self.arg(index, 0)?;
                let slot = self.arg(index, 1)?;
                let Some((block, slot)) = watch_cell(block, to_index(slot)) else {
                    return Ok(0.0);
                };
                let value = self.read_cell(Some((block, slot)));

                if self.capture_draw_argument_values {
                    self.draw_memory_reads.push(MemoryReadTrace {
                        node: index,
                        block,
                        index: slot,
                        value,
                        last_write: self.last_memory_writes.get(&(block, slot)).copied(),
                        value_text: trace_value(value),
                        last_write_value_text: self
                            .last_memory_writes
                            .get(&(block, slot))
                            .map(|(_, value)| trace_value(*value)),
                        last_write_origin: self.context.memory_write_origins.read().ok().and_then(
                            |origins| {
                                origins
                                    .get(&memory_origin_key(self.context.entity_id, block, slot))
                                    .cloned()
                            },
                        ),
                    });
                }
                self.record_diagnostic(|| {
                    format!("Get node={index} block={block} index={slot} value={value}")
                });
                Ok(value)
            }
            "GetPointed" => {
                if count < 3 {
                    bail!("GetPointed requires at least three arguments");
                }
                // Exactly three operands run; later ones never do.
                let block = self.arg(index, 0)?;
                let pointer = self.arg(index, 1)?;
                let offset = self.arg(index, 2)?;
                let value = self.read_cell(self.pointed(block, pointer, offset));
                self.record_diagnostic(|| format!("GetPointed node={index} value={value}"));
                Ok(value)
            }
            "GetShifted" => {
                let block = self.arg(index, 0)?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let cell = watch_cell(block, shifted_index(x, y, stride));
                let value = self.read_cell(cell);
                self.record_diagnostic(|| {
                    format!(
                        "GetShifted node={index} {} x={x} y={y} stride={stride} value={value}",
                        cell_label(cell)
                    )
                });
                Ok(value)
            }
            "Set" | "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod"
            | "SetRem" | "SetPower" => {
                // Every operand runs before memory is read.
                let block = self.arg(index, 0)?;
                let slot = self.arg(index, 1)?;
                let value = self.arg(index, 2)?;
                let cell = watch_cell(block, to_index(slot));
                let old = if name == "Set" {
                    0.0
                } else {
                    self.read_cell(cell)
                };
                let result = compound_result(name, old, value)?;
                if let Some((block, slot)) = cell {
                    if self.capture_draw_argument_values {
                        self.draw_memory_operations.push(MemoryOperationTrace {
                            node: index,
                            function: name.to_owned(),
                            block,
                            index: slot,
                            old_value: trace_value(old),
                            operand: trace_value(value),
                            result: trace_value(result),
                        });
                    }
                    self.memory_set(block, slot, result, index)?;
                }

                self.record_diagnostic(|| {
                    format!(
                        "{name} node={index} {} old={old} new={result}",
                        cell_label(cell)
                    )
                });
                Ok(result)
            }
            "SetShifted" | "SetAddShifted" | "SetSubtractShifted" | "SetMultiplyShifted"
            | "SetDivideShifted" | "SetModShifted" | "SetRemShifted" | "SetPowerShifted" => {
                let block = self.arg(index, 0)?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let value = self.arg(index, 4)?;
                let cell = watch_cell(block, shifted_index(x, y, stride));
                let old = if name == "SetShifted" {
                    0.0
                } else {
                    self.read_cell(cell)
                };
                let result = compound_result(name, old, value)?;
                if let Some((block, slot)) = cell {
                    self.memory_set(block, slot, result, index)?;
                }
                self.record_diagnostic(|| {
                    format!(
                        "{name} node={index} {} x={x} y={y} stride={stride} old={old} new={result}",
                        cell_label(cell)
                    )
                });
                Ok(result)
            }
            "SetPointed" | "SetAddPointed" | "SetSubtractPointed" | "SetMultiplyPointed"
            | "SetDividePointed" | "SetModPointed" | "SetRemPointed" | "SetPowerPointed" => {
                if count < 4 {
                    bail!("{name} requires at least four arguments");
                }
                let block = self.arg(index, 0)?;
                let pointer = self.arg(index, 1)?;
                let offset = self.arg(index, 2)?;
                let value = self.arg(index, 3)?;
                for arg_index in 4..count {
                    self.arg(index, arg_index)?;
                }
                let cell = self.pointed(block, pointer, offset);
                let old = if name == "SetPointed" {
                    0.0
                } else {
                    self.read_cell(cell)
                };
                let result = compound_result(name, old, value)?;
                if let Some((block, slot)) = cell {
                    self.memory_set(block, slot, result, index)?;
                }
                self.record_diagnostic(|| {
                    format!("{name} node={index} target={cell:?} old={old} new={result}")
                });
                Ok(result)
            }
            "IncrementPre"
            | "IncrementPost"
            | "DecrementPre"
            | "DecrementPost"
            | "IncrementPrePointed"
            | "IncrementPostPointed"
            | "DecrementPrePointed"
            | "DecrementPostPointed" => {
                let pointed = name.ends_with("Pointed");
                let required_arguments = if pointed { 3 } else { 2 };
                if count != required_arguments {
                    bail!("{name} requires exactly {required_arguments} arguments, got {count}");
                }
                let address = if pointed {
                    let args = self.all_args(index)?;
                    self.pointed(args[0], args[1], args[2])
                } else {
                    let block = self.arg(index, 0)?;
                    let slot = self.arg(index, 1)?;
                    watch_cell(block, to_index(slot))
                };
                let old = self.read_cell(address);
                let new = if name.starts_with("Increment") {
                    old + 1.0
                } else {
                    old - 1.0
                };
                if let Some((block, slot)) = address {
                    self.memory_set(block, slot, new, index)?;
                }
                self.record_diagnostic(|| {
                    format!("{name} node={index} address={address:?} old={old} new={new}")
                });
                // Sonolus names the returned state: Pre returns the value
                // before the update, Post returns the value after it.
                Ok(if name.contains("Pre") { old } else { new })
            }
            "IncrementPreShifted"
            | "IncrementPostShifted"
            | "DecrementPreShifted"
            | "DecrementPostShifted" => {
                if count != 4 {
                    bail!("{name} requires exactly 4 arguments, got {count}");
                }
                let block = self.arg(index, 0)?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let address = watch_cell(block, shifted_index(x, y, stride));
                let old = self.read_cell(address);
                let new = if name.starts_with("Increment") {
                    old + 1.0
                } else {
                    old - 1.0
                };
                if let Some((block, slot)) = address {
                    self.memory_set(block, slot, new, index)?;
                }
                self.record_diagnostic(|| {
                    format!(
                        "{name} node={index} {} x={x} y={y} stride={stride} old={old} new={new}",
                        cell_label(address)
                    )
                });
                Ok(if name.contains("Pre") { old } else { new })
            }
            "DrawCurvedB" | "DrawCurvedBT" | "DrawCurvedL" | "DrawCurvedLR" | "DrawCurvedR"
            | "DrawCurvedT" => {
                let two_edges = matches!(name, "DrawCurvedBT" | "DrawCurvedLR");
                let required = if two_edges { 16 } else { 14 };
                if count < required {
                    bail!("{name} requires at least {required} arguments, got {count}");
                }
                // Missing z2..z4 are 0 and operands after them never run.
                let mut args = [0.0; 19];
                for (arg_index, value) in args.iter_mut().enumerate().take(count.min(required + 3))
                {
                    *value = self.arg(index, arg_index)?;
                }
                if !self.host_accepts(HostGate::Render) {
                    return Ok(0.0);
                }
                // Match Draw's exact no-sprite sentinel after eager argument
                // evaluation; other negative IDs still fail normal validation.
                if args[0] == -1.0 {
                    return Ok(0.0);
                }
                // An id naming no sprite, or no segment, draws nothing.
                let segment_count = to_index(args[11]).min(4096);
                let Some(sprite_id) = self.skin_sprite(args[0]).filter(|_| segment_count >= 1)
                else {
                    return Ok(0.0);
                };
                let segment_count = segment_count as usize;
                let corners = [
                    [args[1], args[2]],
                    [args[3], args[4]],
                    [args[5], args[6]],
                    [args[7], args[8]],
                ];
                let controls = if two_edges {
                    [[args[12], args[13]], [args[14], args[15]]]
                } else {
                    [[args[12], args[13]], [0.0, 0.0]]
                };
                let geometry = curved_sprite_patches(name, corners, controls, segment_count);
                let z = [
                    args[9],
                    args[required],
                    args[required + 1],
                    args[required + 2],
                ];
                let provenance = DrawProvenance {
                    entity_id: self.context.entity_id,
                    archetype: self.context.entity_archetype.clone(),
                    callback: self.context.callback_name.clone(),
                    callback_node: self.context.callback_node,
                    draw_node: index,
                };
                let trace = self.trace_draws.then(|| DrawTrace {
                    argument_nodes: self.nodes[index]
                        .args
                        .iter()
                        .map(|argument| {
                            argument
                                .as_u64()
                                .map(|node| node as usize)
                                .unwrap_or(usize::MAX)
                        })
                        .collect(),
                    node_values: self.draw_argument_values.clone(),
                    node_value_texts: self.draw_argument_value_texts.clone(),
                    memory_reads: self.draw_memory_reads.clone(),
                    memory_writes: self
                        .last_memory_writes
                        .iter()
                        .map(|(&(block, slot), &(node, value))| MemoryWriteTrace {
                            node,
                            block,
                            index: slot,
                            value,
                            value_text: trace_value(value),
                        })
                        .collect(),
                    memory_operations: self.draw_memory_operations.clone(),
                });
                self.display_list.sprites.extend(geometry.into_iter().map(
                    |(patch_corners, source_uv)| SpriteDraw {
                        sprite_id,
                        corners: patch_corners,
                        z,
                        alpha: args[10],
                        source_uv,
                        provenance: Some(provenance.clone()),
                        trace: trace.clone(),
                    },
                ));
                Ok(0.0)
            }
            "Draw" => {
                if count < 11 {
                    bail!("Draw requires at least 11 arguments, got {count}");
                }
                // Missing z2..z4 are 0 and operands after the 14th never run.
                let mut args = [0.0; 14];
                for (arg_index, value) in args.iter_mut().enumerate().take(count.min(14)) {
                    *value = self.arg(index, arg_index)?;
                }
                if !self.host_accepts(HostGate::Render) {
                    return Ok(0.0);
                }
                // A controlled Sonolus v1.1.4 Watch oracle showed that the
                // exact sprite sentinel -1 draws nothing and execution
                // continues. Keep this narrowly scoped; other negative IDs
                // still follow the normal integer/u32 validation below.
                if args[0] == -1.0 {
                    return Ok(0.0);
                }
                let Some(sprite_id) = self.skin_sprite(args[0]) else {
                    return Ok(0.0);
                };
                self.display_list.sprites.push(SpriteDraw {
                    sprite_id,
                    corners: [
                        [args[1], args[2]],
                        [args[3], args[4]],
                        [args[5], args[6]],
                        [args[7], args[8]],
                    ],
                    z: [args[9], args[11], args[12], args[13]],
                    alpha: args[10],
                    source_uv: full_source_uv(),
                    provenance: Some(DrawProvenance {
                        entity_id: self.context.entity_id,
                        archetype: self.context.entity_archetype.clone(),
                        callback: self.context.callback_name.clone(),
                        callback_node: self.context.callback_node,
                        draw_node: index,
                    }),
                    trace: self.trace_draws.then(|| DrawTrace {
                        argument_nodes: self.nodes[index]
                            .args
                            .iter()
                            .map(|argument| {
                                argument
                                    .as_u64()
                                    .map(|node| node as usize)
                                    .unwrap_or(usize::MAX)
                            })
                            .collect(),
                        node_values: self.draw_argument_values.clone(),
                        node_value_texts: self.draw_argument_value_texts.clone(),
                        memory_reads: self.draw_memory_reads.clone(),
                        memory_writes: self
                            .last_memory_writes
                            .iter()
                            .map(|(&(block, index), &(node, value))| MemoryWriteTrace {
                                node,
                                block,
                                index,
                                value,
                                value_text: trace_value(value),
                            })
                            .collect(),
                        memory_operations: self.draw_memory_operations.clone(),
                    }),
                });
                Ok(0.0)
            }
            "Spawn" => {
                if count == 0 {
                    bail!("Spawn requires an archetype identifier");
                }
                let args = self.all_args(index)?;
                if !self.host_accepts(HostGate::Spawn) {
                    return Ok(0.0);
                }
                let mut args = args.into_iter();
                let id = args.next().unwrap_or_default();
                let Some(archetype_id) = spawn_archetype(id, self.context.archetype_count) else {
                    return Ok(0.0);
                };
                self.spawn_queue.push(SpawnRequest {
                    archetype_id,
                    data: args.collect(),
                });
                Ok(0.0)
            }
            "AddLifeScheduled" => {
                if count != 2 {
                    bail!("AddLifeScheduled requires 2 arguments, got {count}");
                }
                let Some(stage) = self.context.lifecycle_stage else {
                    bail!("AddLifeScheduled may only be called during Watch preprocessing");
                };
                let value = life_value(self.arg(index, 0)?);
                let time = self.arg(index, 1)?;
                if stage == LifecycleStage::Preprocess as u8 {
                    self.scheduled_life_changes.push(ScheduledLifeChange {
                        value,
                        time,
                        requested_at: self.context.time,
                    });
                }
                Ok(0.0)
            }
            // Watch ignores immediate and looped playback: only the scheduled
            // forms act.
            "Play" => {
                if count != 2 {
                    bail!("Play requires 2 arguments, got {count}");
                }
                self.all_args(index)?;
                Ok(0.0)
            }
            "PlayLooped" | "StopLooped" => {
                if count != 1 {
                    bail!("{name} requires 1 argument, got {count}");
                }
                self.all_args(index)?;
                Ok(0.0)
            }
            "PlayScheduled" => {
                if count != 3 {
                    bail!("PlayScheduled requires 3 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let time = args[1];
                let minimum_distance = args[2];
                // An id naming no loaded clip is silent.
                let clip =
                    resource_id(args[0]).filter(|clip| self.context.effect_clips.contains(clip));
                if let Some(clip) = clip.filter(|_| self.host_accepts(HostGate::Audio)) {
                    self.scheduled_effects.push(ScheduledEffect {
                        clip_id: i64::from(clip),
                        time,
                        minimum_distance,
                        requested_at: self.context.time,
                        has_required_lead_time: time - self.context.time >= 0.5,
                    });
                }
                Ok(0.0)
            }
            "PlayLoopedScheduled" => {
                if count != 2 {
                    bail!("PlayLoopedScheduled requires 2 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let Some(clip) = resource_id(args[0])
                    .filter(|clip| self.context.effect_clips.contains(clip))
                    .filter(|_| self.host_accepts(HostGate::Audio))
                else {
                    return Ok(0.0);
                };
                let start_time = args[1];
                let handle = self.next_instance_handle();
                self.scheduled_looped_effects.push(ScheduledLoopedEffect {
                    instance_id: i64::from(handle.to_bits()),
                    clip_id: i64::from(clip),
                    start_time,
                    requested_at: self.context.time,
                    has_required_lead_time: start_time - self.context.time >= 0.5,
                });
                Ok(f64::from(handle))
            }
            "StopLoopedScheduled" => {
                if count != 2 {
                    bail!("StopLoopedScheduled requires 2 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let end_time = args[1];
                if self.host_accepts(HostGate::Audio) {
                    self.scheduled_looped_effect_stops
                        .push(ScheduledLoopedEffectStop {
                            instance_id: i64::from((args[0] as f32).to_bits()),
                            end_time,
                            requested_at: self.context.time,
                            has_required_lead_time: end_time - self.context.time >= 0.5,
                        });
                }
                Ok(0.0)
            }
            "DestroyParticleEffect" => {
                if count != 1 {
                    bail!("DestroyParticleEffect requires 1 argument, got {}", count);
                }
                let args = self.all_args(index)?;
                if !self.host_accepts(HostGate::Particle) {
                    return Ok(0.0);
                }
                let particle_id = {
                    let mut state = self.context.particle_instances.write().map_err(|_| {
                        anyhow::anyhow!("particle instance state lock was poisoned")
                    })?;
                    let Some(id) = state.handles.remove(&(args[0] as f32).to_bits()) else {
                        return Ok(0.0);
                    };
                    state.instances.remove(&id);
                    id
                };
                self.destroyed_particle_effects
                    .push(DestroyedParticleEffect { particle_id });
                self.particle_events.push(ParticleEffectEvent::Destroy {
                    instance_id: particle_id,
                });
                Ok(0.0)
            }
            "MoveParticleEffect" => {
                if count != 9 {
                    bail!("MoveParticleEffect requires 9 arguments, got {}", count);
                }
                let args = self.all_args(index)?;
                if !self.host_accepts(HostGate::Particle) {
                    return Ok(0.0);
                }
                let handle = (args[0] as f32).to_bits();
                let Some(instance_id) = self
                    .context
                    .particle_instances
                    .read()
                    .map_err(|_| anyhow::anyhow!("particle instance state lock was poisoned"))?
                    .handles
                    .get(&handle)
                    .copied()
                else {
                    return Ok(0.0);
                };
                let corners = [
                    [args[1], args[2]],
                    [args[3], args[4]],
                    [args[5], args[6]],
                    [args[7], args[8]],
                ];
                if let Some(instance) = self
                    .context
                    .particle_instances
                    .write()
                    .map_err(|_| anyhow::anyhow!("particle instance state lock was poisoned"))?
                    .instances
                    .get_mut(&instance_id)
                {
                    instance.corners = corners;
                }
                self.particle_events.push(ParticleEffectEvent::Move {
                    instance_id,
                    corners,
                });
                Ok(0.0)
            }
            "SpawnParticleEffect" => {
                if count != 11 {
                    bail!("SpawnParticleEffect requires 11 arguments, got {}", count);
                }
                let args = self.all_args(index)?;
                let Some(effect_id) = resource_id(args[0])
                    .filter(|id| self.context.particle_effects.contains(id))
                    .filter(|_| self.host_accepts(HostGate::Particle))
                    .map(i64::from)
                else {
                    return Ok(0.0);
                };
                let corners = [
                    [args[1], args[2]],
                    [args[3], args[4]],
                    [args[5], args[6]],
                    [args[7], args[8]],
                ];
                let duration = args[9];
                let is_looped = args[10] != 0.0;

                // The engine sees a random handle. The host keeps its own
                // increasing id, which orders and seeds the particles.
                let handle = self.next_instance_handle();
                let instance = {
                    let mut state = self.context.particle_instances.write().map_err(|_| {
                        anyhow::anyhow!("particle instance state lock was poisoned")
                    })?;
                    let instance_id = state.next_instance_id;
                    if instance_id > (1_i64 << 53) {
                        bail!("particle instance identifier space exhausted");
                    }
                    state.next_instance_id = instance_id
                        .checked_add(1)
                        .context("particle instance identifier space exhausted")?;
                    let instance = ParticleEffectInstance {
                        instance_id,
                        effect_id,
                        corners,
                        duration,
                        is_looped,
                        spawned_at: self.context.time,
                    };
                    state.handles.insert(handle.to_bits(), instance_id);
                    state.instances.insert(instance_id, instance.clone());
                    instance
                };
                self.particle_events
                    .push(ParticleEffectEvent::Spawn(instance.clone()));
                Ok(f64::from(handle))
            }
            "Copy" => {
                if count != 5 {
                    bail!("Copy requires exactly five arguments, got {count}");
                }
                let mut operands = [0.0; 5];
                for (arg_index, value) in operands.iter_mut().enumerate() {
                    *value = self.arg(index, arg_index)?;
                }
                self.copy_memory(operands, index)?;
                Ok(0.0)
            }
            // The result is the deciding operand's own value, so -0 survives.
            "And" => {
                if count == 0 {
                    bail!("And requires at least one argument");
                }
                let mut result = 0.0;
                for argument in 0..count {
                    result = self.arg(index, argument)?;
                    if result == 0.0 {
                        break;
                    }
                }
                Ok(result)
            }
            "Or" => {
                if count == 0 {
                    bail!("Or requires at least one argument");
                }
                let mut result = 0.0;
                for argument in 0..count {
                    result = self.arg(index, argument)?;
                    if result != 0.0 {
                        break;
                    }
                }
                Ok(result)
            }
            "Add" | "Multiply" => {
                let args = self.all_args(index)?;
                if self.experimental_mode.uses_fp64_memory() {
                    if args.is_empty() {
                        bail!("{name} requires at least 1 argument");
                    }
                    let mut acc = args[0];
                    for &v in &args[1..] {
                        if name == "Add" {
                            acc += v;
                        } else {
                            acc *= v;
                        }
                    }
                    Ok(acc)
                } else {
                    match name {
                        "Add" => add_values(&args),
                        "Multiply" => multiply_values(&args),
                        _ => unreachable!(),
                    }
                }
            }
            "Min" | "Max" => {
                let (lhs, rhs) = binary(self)?;
                Ok(if name == "Min" {
                    minimum(lhs, rhs)
                } else {
                    maximum(lhs, rhs)
                })
            }
            "Mod" | "Rem" => {
                let args = self.all_args(index)?;
                Ok(match name {
                    "Mod" => modulus_values(&args)?,
                    "Rem" => remainder_values(&args)?,
                    _ => unreachable!(),
                })
            }
            "Subtract" => {
                let args = self.all_args(index)?;
                if self.experimental_mode.uses_fp64_memory() {
                    if args.is_empty() {
                        bail!("Subtract requires at least 1 argument");
                    }
                    let mut acc = args[0];
                    for &v in &args[1..] {
                        acc -= v;
                    }
                    Ok(acc)
                } else {
                    subtract_values(&args)
                }
            }
            "Divide" | "Power" => {
                let args = self.all_args(index)?;
                if self.experimental_mode.uses_fp64_memory() && name == "Divide" {
                    if args.is_empty() {
                        bail!("Divide requires at least 1 argument");
                    }
                    let mut acc = args[0];
                    for &v in &args[1..] {
                        acc /= v;
                    }
                    Ok(acc)
                } else {
                    match name {
                        "Divide" => divide_values(&args),
                        "Power" => power_values(&args),
                        _ => unreachable!(),
                    }
                }
            }
            "Equal" | "NotEqual" | "Greater" | "GreaterOr" | "Less" | "LessOr" => {
                let (left, right) = binary(self)?;
                Ok(match name {
                    "Equal" => truth(left == right),
                    "NotEqual" => truth(left != right),
                    "Greater" => truth(left > right),
                    "GreaterOr" => truth(left >= right),
                    "Less" => truth(left < right),
                    "LessOr" => truth(left <= right),
                    _ => unreachable!(),
                })
            }
            "Judge" | "JudgeSimple" => {
                let expected_count = if name == "Judge" { 8 } else { 5 };
                if count != expected_count {
                    bail!("{name} requires exactly {expected_count} arguments, got {count}");
                }
                // Sonolus 1.1.5 `Judge`/`JudgeSimple` take Single operands and
                // subtract them in single precision. Standard mode rounds operands and
                // the difference to Single; fp64 experimental memory keeps f64.
                let single = !self.experimental_mode.uses_fp64_memory();
                let round = |v: f64| if single { watch_single(v) } else { v };
                let args: Vec<f64> = self.all_args(index)?.into_iter().map(round).collect();
                let distance = round(args[0] - args[1]);
                let (perfect, great, good) = if name == "Judge" {
                    ((args[2], args[3]), (args[4], args[5]), (args[6], args[7]))
                } else {
                    (
                        (-args[2], args[2]),
                        (-args[3], args[3]),
                        (-args[4], args[4]),
                    )
                };
                let in_range =
                    |(minimum, maximum): (f64, f64)| distance >= minimum && distance <= maximum;
                Ok(if in_range(perfect) {
                    1.0
                } else if in_range(great) {
                    2.0
                } else if in_range(good) {
                    3.0
                } else {
                    0.0
                })
            }
            "Arctan2" => {
                if count != 2 {
                    bail!("Arctan2 requires exactly two arguments");
                }
                let (y, x) = binary(self)?;
                Ok(arctangent2(y, x))
            }
            "Abs" | "Arctan" | "Ceil" | "Cos" | "Floor" | "Log" | "Negate" | "Not" | "Round"
            | "Sin" | "Trunc" | "Frac" | "Sign" | "Radian" | "Degree" | "Arcsin" | "Arccos"
            | "Tan" | "Cosh" | "Sinh" | "Tanh" => {
                let value = fixed_unary(self)?;
                Ok(match name {
                    "Abs" => value.abs(),
                    "Arctan" => arctangent(value),
                    "Ceil" => ceil(value),
                    "Cos" => cosine(value),
                    "Floor" => floor(value),
                    "Log" => natural_log(value),
                    "Negate" => -value,
                    "Not" => truth(value == 0.0),
                    "Round" => round(value),
                    "Sin" => sine(value),
                    "Trunc" => trunc(value),
                    // Sonolus 1.1.5 `Frac`: floor, then x - floor(x).
                    "Frac" => value - value.floor(),
                    // Sonolus 1.1.5 `Sign`: (x > 0) - (x < 0); zero and NaN give 0.
                    "Sign" => {
                        if value > 0.0 {
                            1.0
                        } else if value < 0.0 {
                            -1.0
                        } else {
                            0.0
                        }
                    }
                    "Radian" => radians(value),
                    "Degree" => degrees(value),
                    "Arcsin" => arcsine(value),
                    "Arccos" => arccosine(value),
                    "Tan" => tangent(value),
                    "Cosh" => hyperbolic_cosine(value),
                    "Sinh" => hyperbolic_sine(value),
                    "Tanh" => hyperbolic_tangent(value),
                    _ => unreachable!(),
                })
            }
            "Clamp" | "Lerp" | "LerpClamped" | "Unlerp" | "UnlerpClamped" | "Remap"
            | "RemapClamped" => {
                if matches!(
                    name,
                    "Clamp" | "Lerp" | "LerpClamped" | "Unlerp" | "UnlerpClamped"
                ) {
                    if count != 3 {
                        if name == "Clamp" {
                            bail!("Clamp requires exactly three arguments, got {count}");
                        }
                        bail!("{name} requires exactly 3 arguments, got {count}");
                    }
                }
                if matches!(name, "Remap" | "RemapClamped") {
                    if count != 5 {
                        bail!("{name} requires exactly 5 arguments, got {count}");
                    }
                }
                let args = self.all_args(index)?;
                if args.len() < 3 {
                    bail!("{name} requires at least three arguments");
                }
                let (x, a, b) = (args[0], args[1], args[2]);
                let result = match name {
                    "Clamp" => clamp(x, a, b),
                    "Lerp" | "LerpClamped" => {
                        let t = if name == "LerpClamped" {
                            clamp_unit(b)
                        } else {
                            b
                        };
                        single_add(x, single_multiply(single_subtract(a, x), t))
                    }
                    // Sonolus orders Unlerp arguments as (minimum, maximum, value),
                    // matching Lerp's endpoint-first convention.
                    "Unlerp" => single_divide(single_subtract(b, x), single_subtract(a, x)),
                    "UnlerpClamped" => {
                        clamp_unit(single_divide(single_subtract(b, x), single_subtract(a, x)))
                    }
                    "Remap" | "RemapClamped" if args.len() == 5 => {
                        let (from_min, from_max, to_min, to_max, value) =
                            (args[0], args[1], args[2], args[3], args[4]);
                        let t = single_divide(
                            single_subtract(value, from_min),
                            single_subtract(from_max, from_min),
                        );
                        let value =
                            single_add(to_min, single_multiply(single_subtract(to_max, to_min), t));
                        if name == "RemapClamped" {
                            clamp_between(value, to_min, to_max)
                        } else {
                            value
                        }
                    }
                    _ => bail!("{name} requires five arguments"),
                };
                Ok(result)
            }
            name if name.starts_with("Ease") => {
                let value = fixed_unary(self)?;
                let suffix = name.strip_prefix("Ease").unwrap_or_default();
                let (direction, family) = ["InOut", "OutIn", "In", "Out"]
                    .into_iter()
                    .find_map(|direction| {
                        suffix
                            .strip_prefix(direction)
                            .map(|family| (direction, family))
                    })
                    .context(format!("unsupported Watch function {name} at node {index}"))?;
                if !matches!(
                    family,
                    "Sine"
                        | "Quad"
                        | "Cubic"
                        | "Quart"
                        | "Quint"
                        | "Expo"
                        | "Circ"
                        | "Back"
                        | "Elastic"
                ) {
                    bail!("unsupported Watch function {name} at node {index}");
                }
                Ok(ease_instruction(family, direction, value))
            }
            _ => {
                if self.experimental_mode != crate::experimental_vm::RuntimeMode::Strict {
                    crate::experimental_vm::validate_instruction_allowed(
                        name,
                        self.experimental_mode,
                        false,
                    )?;
                    let args = self.all_args(index)?;
                    if let Some(result) =
                        crate::experimental_vm::eval_experimental_scalar_op(name, &args)
                    {
                        return result;
                    }
                    if let Some(mem) = self.experimental_memory.as_deref_mut() {
                        if let Some(result) =
                            crate::experimental_vm::eval_experimental_memory_op(name, &args, mem)
                        {
                            return result;
                        }
                    } else if crate::experimental_vm::is_implemented_experimental(name) {
                        bail!(
                            "experimental instruction `{name}` requires ExperimentalMemory at node {index}"
                        );
                    }
                }
                bail!("unsupported Watch function {name} at node {index}");
            }
        }
    }

    #[inline(always)]
    fn memory_get_fast(&self, block: i64, slot: usize, refs: FastReadRefs<'_>) -> f64 {
        let (block, slot) = self.entity_slice(block, slot);
        if self.temp_fast_enabled
            && block == TEMPORARY_MEMORY_BLOCK
            && slot < TEMPORARY_MEMORY_SLOTS
        {
            return self.temp_fast.get(slot).copied().unwrap_or(0.0);
        }
        if block == ENTITY_MEMORY_BLOCK && slot < DENSE_ENTITY_MEM_CAP {
            if self
                .context
                .entity_memory_length
                .is_some_and(|length| slot >= length)
            {
                return 0.0;
            }
            return self.memory.get(ENTITY_MEMORY_BLOCK, slot);
        }
        if block == ENTITY_DATA_ARRAY_BLOCK {
            if let Some(slice) = refs.entity_data_array {
                return slice.get(slot).copied().unwrap_or(0.0);
            }
            return self
                .context
                .entity_data_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0);
        }
        if block == ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            if let Some(slice) = refs.entity_shared_memory_array {
                return slice.get(slot).copied().unwrap_or(0.0);
            }
            return self
                .context
                .entity_shared_memory_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0);
        }
        if block == ENTITY_INFO_ARRAY_BLOCK {
            if let Some(slice) = refs.entity_info_array {
                return slice.get(slot).copied().unwrap_or(0.0);
            }
        }
        if block == 1004 {
            if let Some(bg) = refs.runtime_background {
                return bg.get(slot).copied().unwrap_or(0.0);
            }
        }
        if block == ENGINE_ROM_BLOCK {
            return self.context.engine_rom.get(slot).copied().unwrap_or(0.0);
        }
        if block == 4001 {
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            if !self.context.has_entity_data || slot >= length {
                return 0.0;
            }
            let Some(index) = self
                .context
                .entity_id
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
            else {
                return 0.0;
            };
            if let Some(slice) = refs.entity_data_array {
                return slice.get(index).copied().unwrap_or(0.0);
            }
        }
        if block == 4002 {
            let length = self
                .context
                .entity_shared_memory_length
                .unwrap_or(LEGACY_ENTITY_SHARED_MEMORY_LENGTH);
            if !self.context.has_entity_shared_memory || slot >= length {
                return 0.0;
            }
            let Some(index) = self
                .context
                .entity_id
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
            else {
                return 0.0;
            };
            if let Some(slice) = refs.entity_shared_memory_array {
                return slice.get(index).copied().unwrap_or(0.0);
            }
        }
        self.memory_get_untraced(block, slot)
    }

    /// `Draw` once its arguments are known, for the compiled paths.
    /// `vals` holds all 14 operands; missing ones are already 0.
    /// The skin sprite a draw names; a sprite the skin does not have draws nothing.
    fn skin_sprite(&self, value: f64) -> Option<u32> {
        resource_id(value).filter(|id| self.context.skin_sprites.contains(id))
    }

    fn push_draw(&mut self, vals: &[f64; 14], node: usize) -> Result<f64> {
        if !self.host_accepts(HostGate::Render) || vals[0] == -1.0 {
            return Ok(0.0);
        }
        let Some(sprite_id) = self.skin_sprite(vals[0]) else {
            return Ok(0.0);
        };
        self.display_list.sprites.push(SpriteDraw {
            sprite_id,
            corners: [
                [vals[1], vals[2]],
                [vals[3], vals[4]],
                [vals[5], vals[6]],
                [vals[7], vals[8]],
            ],
            z: [vals[9], vals[11], vals[12], vals[13]],
            alpha: vals[10],
            source_uv: full_source_uv(),
            provenance: Some(DrawProvenance {
                entity_id: self.context.entity_id,
                archetype: self.context.entity_archetype.clone(),
                callback: self.context.callback_name.clone(),
                callback_node: self.context.callback_node,
                draw_node: node,
            }),
            trace: None,
        });
        Ok(0.0)
    }

    #[inline(always)]
    fn read_fast(&self, cell: Option<(i64, usize)>, refs: FastReadRefs<'_>) -> f64 {
        match cell {
            Some((block, _)) if self.entity_blocks_hidden(block) => 0.0,
            Some((block, slot)) => self.memory_get_fast(block, slot, refs),
            None => 0.0,
        }
    }

    #[inline(always)]
    fn memory_set_fast(&mut self, block: i64, slot: usize, value: f64, node: usize) -> Result<()> {
        if self.temp_fast_enabled
            && block == TEMPORARY_MEMORY_BLOCK
            && slot < TEMPORARY_MEMORY_SLOTS
        {
            let value = if self.experimental_mode.uses_fp64_memory() {
                value
            } else {
                watch_single(value)
            };
            if slot >= self.temp_fast.len() {
                let new_len = (slot + 1)
                    .next_power_of_two()
                    .clamp(64, TEMPORARY_MEMORY_SLOTS);
                self.temp_fast.resize(new_len, 0.0);
            }
            self.temp_fast[slot] = value;
            if slot + 1 > self.temp_high_water {
                self.temp_high_water = slot + 1;
            }
            return Ok(());
        }
        if block == ENTITY_MEMORY_BLOCK && slot < DENSE_ENTITY_MEM_CAP {
            // A denied write is a silent skip that still returns the assigned
            // value (matches memory_set_untraced and the Testing VM); it must
            // not fail the callback.
            if watch_block_write_allowed(ENTITY_MEMORY_BLOCK, self.context.lifecycle_stage)
                == Some(false)
            {
                return Ok(());
            }
            if self
                .context
                .entity_memory_length
                .is_some_and(|length| slot >= length)
            {
                return Ok(());
            }
            if self.memory.entity_mem_set(slot, value) {
                return Ok(());
            }
        }
        self.memory_set_untraced(block, slot, value, node)
    }

    fn eval_compiled(
        &mut self,
        graph: &CompiledWatchGraph,
        index: usize,
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        let Some(&node) = graph.nodes.get(index) else {
            return self.eval(index);
        };
        if node.op == WatchOp::Const {
            self.evaluations += 1;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            if self.depth >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit at node {index}");
            }
            return Ok(f64::from_bits(node.payload));
        }
        if node.op == WatchOp::GetConst {
            // Accounts for Get + Const(block) + Const(slot) identically to eval_compiled.
            self.evaluations += 1;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            if self.depth >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit at node {index}");
            }
            if self.profiling {
                self.profile_function_dispatches += 1;
            }
            if self.depth + 1 >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit");
            }
            self.evaluations += 2;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            let block = i64::from((node.payload >> 32) as u32 as i32);
            let slot = (node.payload & 0xffff_ffff) as usize;
            return Ok(watch_single(self.read_fast(Some((block, slot)), refs)));
        }
        if node.op == WatchOp::SetConst {
            // Accounts for Set + Const(block) + Const(slot) identically, then evaluates value.
            self.evaluations += 1;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            if self.depth >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit at node {index}");
            }
            if self.profiling {
                self.profile_function_dispatches += 1;
            }
            let child_depth = self.depth + 1;
            if child_depth >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit");
            }
            self.evaluations += 2;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            let block = i64::from((node.payload >> 32) as u32 as i32);
            let slot = (node.payload & 0xffff_ffff) as usize;
            let value_node = node.args_len;
            self.depth = child_depth;
            let value_res = self.eval_compiled_arg(graph, value_node, refs);
            self.depth -= 1;
            let value = value_res?;
            self.memory_set_fast(block, slot, value, index)?;
            return Ok(watch_single(value));
        }
        if node.op == WatchOp::Generic {
            return self.eval(index);
        }
        self.evaluations += 1;
        if self.evaluations > self.max_evaluations {
            bail!("Watch execution exceeded the evaluation limit");
        }
        if self.depth >= MAX_CALL_DEPTH {
            bail!("Watch execution exceeded the recursion limit at node {index}");
        }
        if self.profiling {
            self.profile_function_dispatches += 1;
        }
        let start = node.payload as usize;
        let len = node.args_len as usize;
        let args = &graph.args[start..start + len];
        self.depth += 1;
        let result = self.eval_compiled_op(graph, index, node.op, args, refs);
        self.depth -= 1;
        result.map(watch_single)
    }

    #[inline(always)]
    fn eval_compiled_arg(
        &mut self,
        graph: &CompiledWatchGraph,
        child: u32,
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        let index = child as usize;
        if let Some(&node) = graph.nodes.get(index) {
            if node.op == WatchOp::Const {
                self.evaluations += 1;
                if self.evaluations > self.max_evaluations {
                    bail!("Watch execution exceeded the evaluation limit");
                }
                if self.depth >= MAX_CALL_DEPTH {
                    bail!("Watch execution exceeded the recursion limit at node {index}");
                }
                return Ok(f64::from_bits(node.payload));
            }
        }
        self.eval_compiled(graph, index, refs)
    }

    fn eval_compiled_op(
        &mut self,
        graph: &CompiledWatchGraph,
        index: usize,
        op: WatchOp,
        args: &[u32],
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        let count = args.len();
        match op {
            WatchOp::Execute => {
                let mut result = 0.0;
                for &child in args {
                    result = self.eval_compiled(graph, child as usize, refs)?;
                    if self.break_signal.is_some() {
                        break;
                    }
                }
                Ok(result)
            }
            WatchOp::Execute0 => {
                for &child in args {
                    self.eval_compiled(graph, child as usize, refs)?;
                }
                Ok(0.0)
            }
            WatchOp::If => {
                if count != 3 {
                    bail!("If requires exactly three arguments");
                }
                let test = self.eval_compiled_arg(graph, args[0], refs)?;
                let selected = if test == 0.0 { args[2] } else { args[1] };
                self.eval_compiled_arg(graph, selected, refs)
            }
            WatchOp::SwitchIntegerWithDefault => {
                let discriminant = self.eval_compiled_arg(graph, args[0], refs)?;
                if count < 2 {
                    bail!("SwitchIntegerWithDefault requires a discriminant and default branch");
                }
                let selected = (0..count - 2)
                    .find(|branch| discriminant == *branch as f64)
                    .map(|branch| branch + 1)
                    .unwrap_or(count - 1);
                self.eval_compiled_arg(graph, args[selected], refs)
            }
            WatchOp::SwitchInteger => {
                let discriminant = self.eval_compiled_arg(graph, args[0], refs)?;
                let selected =
                    (0..count.saturating_sub(1)).find(|branch| discriminant == *branch as f64);
                match selected {
                    Some(branch) => self.eval_compiled_arg(graph, args[branch + 1], refs),
                    None => Ok(0.0),
                }
            }
            WatchOp::SwitchWithDefault => {
                if count < 2 {
                    bail!("SwitchWithDefault requires a discriminant and default branch");
                }
                let discriminant = self.eval_compiled_arg(graph, args[0], refs)?;
                for pair in 0..(count - 2) / 2 {
                    if discriminant == self.eval_compiled_arg(graph, args[1 + pair * 2], refs)? {
                        return self.eval_compiled_arg(graph, args[2 + pair * 2], refs);
                    }
                }
                self.eval_compiled_arg(graph, args[count - 1], refs)
            }
            WatchOp::Switch => {
                if count == 0 {
                    bail!("Switch requires a discriminant");
                }
                let discriminant = self.eval_compiled_arg(graph, args[0], refs)?;
                for pair in 0..(count - 1) / 2 {
                    if discriminant == self.eval_compiled_arg(graph, args[1 + pair * 2], refs)? {
                        return self.eval_compiled_arg(graph, args[2 + pair * 2], refs);
                    }
                }
                Ok(0.0)
            }
            WatchOp::JumpLoop => {
                if count == 0 {
                    return Ok(0.0);
                }
                let mut selected = 0;
                loop {
                    let result = self.eval_compiled_arg(graph, args[selected], refs)?;
                    if self.break_signal.is_some() || selected == count - 1 {
                        return Ok(result);
                    }
                    if !result.is_finite()
                        || result.fract() != 0.0
                        || result < 0.0
                        || result >= count as f64
                    {
                        return Ok(0.0);
                    }
                    selected = result as usize;
                }
            }
            WatchOp::While => {
                if count != 1 && count != 2 {
                    bail!("While requires a body, or a legacy condition and body; got {count} arguments");
                }
                let (condition, body) = if count == 1 {
                    (None, args[0])
                } else {
                    (Some(args[0]), args[1])
                };
                loop {
                    if let Some(cond) = condition {
                        let test = self.eval_compiled_arg(graph, cond, refs)?;
                        if test == 0.0 {
                            return Ok(test);
                        }
                    }
                    self.eval_compiled_arg(graph, body, refs)?;
                }
            }
            WatchOp::DoWhile => {
                if count != 2 {
                    bail!("DoWhile requires body and test arguments, got {count}");
                }
                loop {
                    self.eval_compiled_arg(graph, args[0], refs)?;
                    let test = self.eval_compiled_arg(graph, args[1], refs)?;
                    if test == 0.0 {
                        return Ok(test);
                    }
                }
            }
            WatchOp::Block => {
                if count != 1 {
                    bail!("Block requires exactly one argument");
                }
                self.block_depth += 1;
                let depth = self.block_depth;
                let result = self.eval_compiled_arg(graph, args[0], refs);
                self.block_depth -= 1;
                self.finish_execution_block(depth, result)
            }
            WatchOp::Break => {
                if count != 2 {
                    bail!("Break requires a block count and return value");
                }
                let levels = self.eval_compiled_arg(graph, args[0], refs)?;
                let value = self.eval_compiled_arg(graph, args[1], refs)?;
                self.leave_blocks(levels, value)
            }
            WatchOp::Get => {
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let slot = self.eval_compiled_arg(graph, args[1], refs)?;
                Ok(self.read_fast(watch_cell(block, to_index(slot)), refs))
            }
            WatchOp::GetShifted => {
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                let y = self.eval_compiled_arg(graph, args[2], refs)?;
                let stride = self.eval_compiled_arg(graph, args[3], refs)?;
                Ok(self.read_fast(watch_cell(block, shifted_index(x, y, stride)), refs))
            }
            WatchOp::Set
            | WatchOp::SetAdd
            | WatchOp::SetSubtract
            | WatchOp::SetMultiply
            | WatchOp::SetDivide
            | WatchOp::SetMod
            | WatchOp::SetRem
            | WatchOp::SetPower => {
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let slot = self.eval_compiled_arg(graph, args[1], refs)?;
                let value = self.eval_compiled_arg(graph, args[2], refs)?;
                let cell = watch_cell(block, to_index(slot));
                let result = if op == WatchOp::Set {
                    value
                } else {
                    compiled_compound(op, self.read_fast(cell, refs), value)?
                };
                if let Some((block, slot)) = cell {
                    self.memory_set_fast(block, slot, result, index)?;
                }
                Ok(result)
            }
            WatchOp::SetShifted
            | WatchOp::SetAddShifted
            | WatchOp::SetSubtractShifted
            | WatchOp::SetMultiplyShifted
            | WatchOp::SetDivideShifted
            | WatchOp::SetModShifted
            | WatchOp::SetRemShifted
            | WatchOp::SetPowerShifted => {
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                let y = self.eval_compiled_arg(graph, args[2], refs)?;
                let stride = self.eval_compiled_arg(graph, args[3], refs)?;
                let value = self.eval_compiled_arg(graph, args[4], refs)?;
                let cell = watch_cell(block, shifted_index(x, y, stride));
                let result = if op == WatchOp::SetShifted {
                    value
                } else {
                    compiled_compound(op, self.read_fast(cell, refs), value)?
                };
                if let Some((block, slot)) = cell {
                    self.memory_set_fast(block, slot, result, index)?;
                }
                Ok(result)
            }
            WatchOp::IncrementPre
            | WatchOp::IncrementPost
            | WatchOp::DecrementPre
            | WatchOp::DecrementPost => {
                if count != 2 {
                    bail!("increment/decrement requires exactly 2 arguments, got {count}");
                }
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let slot = self.eval_compiled_arg(graph, args[1], refs)?;
                let cell = watch_cell(block, to_index(slot));
                let old = self.read_fast(cell, refs);
                let new = if matches!(op, WatchOp::IncrementPre | WatchOp::IncrementPost) {
                    old + 1.0
                } else {
                    old - 1.0
                };
                if let Some((block, slot)) = cell {
                    self.memory_set_fast(block, slot, new, index)?;
                }
                Ok(
                    if matches!(op, WatchOp::IncrementPre | WatchOp::DecrementPre) {
                        old
                    } else {
                        new
                    },
                )
            }
            WatchOp::Add => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc + v);
                }
                Ok(acc)
            }
            WatchOp::Subtract => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc - v);
                }
                Ok(acc)
            }
            WatchOp::Multiply => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc * v);
                }
                Ok(acc)
            }
            WatchOp::Divide => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc / v);
                }
                Ok(acc)
            }
            WatchOp::Power => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(power(acc, v));
                }
                Ok(acc)
            }
            WatchOp::Mod => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(mathematical_modulus(acc, v)?);
                }
                Ok(acc)
            }
            WatchOp::Rem => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(remainder(acc, v));
                }
                Ok(acc)
            }
            WatchOp::Min | WatchOp::Max => {
                if count != 2 {
                    bail!("Min/Max requires exactly two arguments");
                }
                let lhs = self.eval_compiled_arg(graph, args[0], refs)?;
                let rhs = self.eval_compiled_arg(graph, args[1], refs)?;
                Ok(if op == WatchOp::Min {
                    minimum(lhs, rhs)
                } else {
                    maximum(lhs, rhs)
                })
            }
            WatchOp::Equal
            | WatchOp::NotEqual
            | WatchOp::Greater
            | WatchOp::GreaterOr
            | WatchOp::Less
            | WatchOp::LessOr => {
                if count != 2 {
                    bail!("comparison requires exactly two arguments");
                }
                let left = self.eval_compiled_arg(graph, args[0], refs)?;
                let right = self.eval_compiled_arg(graph, args[1], refs)?;
                Ok(truth(match op {
                    WatchOp::Equal => left == right,
                    WatchOp::NotEqual => left != right,
                    WatchOp::Greater => left > right,
                    WatchOp::GreaterOr => left >= right,
                    WatchOp::Less => left < right,
                    WatchOp::LessOr => left <= right,
                    _ => unreachable!(),
                }))
            }
            WatchOp::And => {
                if count == 0 {
                    bail!("And requires at least one argument");
                }
                let mut result = 0.0;
                for &child in args {
                    result = self.eval_compiled_arg(graph, child, refs)?;
                    if result == 0.0 {
                        break;
                    }
                }
                Ok(result)
            }
            WatchOp::Or => {
                if count == 0 {
                    bail!("Or requires at least one argument");
                }
                let mut result = 0.0;
                for &child in args {
                    result = self.eval_compiled_arg(graph, child, refs)?;
                    if result != 0.0 {
                        break;
                    }
                }
                Ok(result)
            }
            WatchOp::Negate
            | WatchOp::Abs
            | WatchOp::Not
            | WatchOp::Trunc
            | WatchOp::Floor
            | WatchOp::Ceil
            | WatchOp::Round
            | WatchOp::Frac
            | WatchOp::Sign
            | WatchOp::Sin
            | WatchOp::Cos
            | WatchOp::Tan
            | WatchOp::Arcsin
            | WatchOp::Arccos
            | WatchOp::Arctan
            | WatchOp::Log
            | WatchOp::EaseInQuad
            | WatchOp::EaseOutQuad
            | WatchOp::EaseInOutQuad
            | WatchOp::EaseOutInQuad
            | WatchOp::EaseInCubic
            | WatchOp::EaseOutCubic
            | WatchOp::EaseInOutCubic
            | WatchOp::EaseOutInCubic => {
                if count != 1 {
                    bail!("unary Watch function requires exactly one argument");
                }
                let v = self.eval_compiled_arg(graph, args[0], refs)?;
                Ok(match op {
                    WatchOp::Negate => -v,
                    WatchOp::Abs => v.abs(),
                    WatchOp::Not => truth(v == 0.0),
                    WatchOp::Trunc => trunc(v),
                    WatchOp::Floor => floor(v),
                    WatchOp::Ceil => ceil(v),
                    WatchOp::Round => round(v),
                    WatchOp::Frac => v - v.floor(),
                    WatchOp::Sign => {
                        if v > 0.0 {
                            1.0
                        } else if v < 0.0 {
                            -1.0
                        } else {
                            0.0
                        }
                    }
                    WatchOp::Sin => sine(v),
                    WatchOp::Cos => cosine(v),
                    WatchOp::Tan => tangent(v),
                    WatchOp::Arcsin => arcsine(v),
                    WatchOp::Arccos => arccosine(v),
                    WatchOp::Arctan => arctangent(v),
                    WatchOp::Log => natural_log(v),
                    WatchOp::EaseInQuad => ease_instruction("Quad", "In", v),
                    WatchOp::EaseOutQuad => ease_instruction("Quad", "Out", v),
                    WatchOp::EaseInOutQuad => ease_instruction("Quad", "InOut", v),
                    WatchOp::EaseOutInQuad => ease_instruction("Quad", "OutIn", v),
                    WatchOp::EaseInCubic => ease_instruction("Cubic", "In", v),
                    WatchOp::EaseOutCubic => ease_instruction("Cubic", "Out", v),
                    WatchOp::EaseInOutCubic => ease_instruction("Cubic", "InOut", v),
                    WatchOp::EaseOutInCubic => ease_instruction("Cubic", "OutIn", v),
                    _ => unreachable!(),
                })
            }
            WatchOp::Arctan2 => {
                if count != 2 {
                    bail!("Arctan2 requires exactly two arguments");
                }
                let y = self.eval_compiled_arg(graph, args[0], refs)?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                Ok(arctangent2(y, x))
            }
            WatchOp::Clamp => {
                if count != 3 {
                    bail!("Clamp requires exactly three arguments, got {count}");
                }
                let x = self.eval_compiled_arg(graph, args[0], refs)?;
                let a = self.eval_compiled_arg(graph, args[1], refs)?;
                let b = self.eval_compiled_arg(graph, args[2], refs)?;
                Ok(clamp(x, a, b))
            }
            WatchOp::Lerp | WatchOp::LerpClamped => {
                if count != 3 {
                    bail!("Lerp requires exactly 3 arguments, got {count}");
                }
                let x = self.eval_compiled_arg(graph, args[0], refs)?;
                let a = self.eval_compiled_arg(graph, args[1], refs)?;
                let b = self.eval_compiled_arg(graph, args[2], refs)?;
                let t = if op == WatchOp::LerpClamped {
                    clamp_unit(b)
                } else {
                    b
                };
                Ok(single_add(x, single_multiply(single_subtract(a, x), t)))
            }
            WatchOp::Unlerp | WatchOp::UnlerpClamped => {
                if count != 3 {
                    bail!("Unlerp requires exactly 3 arguments, got {count}");
                }
                let x = self.eval_compiled_arg(graph, args[0], refs)?;
                let a = self.eval_compiled_arg(graph, args[1], refs)?;
                let b = self.eval_compiled_arg(graph, args[2], refs)?;
                let t = single_divide(single_subtract(b, x), single_subtract(a, x));
                Ok(if op == WatchOp::UnlerpClamped {
                    clamp_unit(t)
                } else {
                    t
                })
            }
            WatchOp::Remap | WatchOp::RemapClamped => {
                if count != 5 {
                    bail!("Remap requires exactly 5 arguments, got {count}");
                }
                let from_min = self.eval_compiled_arg(graph, args[0], refs)?;
                let from_max = self.eval_compiled_arg(graph, args[1], refs)?;
                let to_min = self.eval_compiled_arg(graph, args[2], refs)?;
                let to_max = self.eval_compiled_arg(graph, args[3], refs)?;
                let value = self.eval_compiled_arg(graph, args[4], refs)?;
                let t = single_divide(
                    single_subtract(value, from_min),
                    single_subtract(from_max, from_min),
                );
                let value = single_add(to_min, single_multiply(single_subtract(to_max, to_min), t));
                Ok(if op == WatchOp::RemapClamped {
                    clamp_between(value, to_min, to_max)
                } else {
                    value
                })
            }
            WatchOp::HasSkinSprite | WatchOp::HasEffectClip | WatchOp::HasParticleEffect => {
                if count != 1 {
                    bail!("Has* requires exactly one argument, got {count}");
                }
                let resource = resource_id(self.eval_compiled_arg(graph, args[0], refs)?);
                let exists = resource.is_some_and(|id| match op {
                    WatchOp::HasSkinSprite => self.context.skin_sprites.contains(&id),
                    WatchOp::HasEffectClip => self.context.effect_clips.contains(&id),
                    _ => self.context.particle_effects.contains(&id),
                });
                Ok(truth(exists))
            }
            WatchOp::BeatToTime => {
                if count != 1 {
                    bail!("BeatToTime requires exactly one argument");
                }
                let beat = self.eval_compiled_arg(graph, args[0], refs)?;
                self.context.beat_to_time(beat)
            }
            WatchOp::BeatToBPM => {
                if count != 1 {
                    bail!("BeatToBPM requires exactly one argument");
                }
                let beat = self.eval_compiled_arg(graph, args[0], refs)?;
                self.context.bpm_at_beat(beat)
            }
            WatchOp::TimeToScaledTime => {
                if count != 1 {
                    bail!("TimeToScaledTime requires exactly one argument");
                }
                let time = self.eval_compiled_arg(graph, args[0], refs)?;
                self.context.scaled_time(time)
            }
            WatchOp::TimeToTimeScale => {
                if count != 1 {
                    bail!("TimeToTimeScale requires exactly one argument");
                }
                let time = self.eval_compiled_arg(graph, args[0], refs)?;
                self.context.time_to_timescale(time)
            }
            WatchOp::Draw => {
                if count < 11 {
                    bail!("Draw requires at least 11 arguments, got {count}");
                }
                let mut vals = [0.0_f64; 14];
                for (value, &child) in vals.iter_mut().zip(args) {
                    *value = self.eval_compiled_arg(graph, child, refs)?;
                }
                self.push_draw(&vals, index)
            }
            WatchOp::Const | WatchOp::GetConst | WatchOp::SetConst | WatchOp::Generic => {
                self.eval(index)
            }
        }
    }
}

fn compiled_compound(op: WatchOp, old: f64, value: f64) -> Result<f64> {
    use WatchOp as Op;
    Ok(match op {
        Op::SetAdd | Op::SetAddShifted => old + value,
        Op::SetSubtract | Op::SetSubtractShifted => old - value,
        Op::SetMultiply | Op::SetMultiplyShifted => old * value,
        Op::SetDivide | Op::SetDivideShifted => old / value,
        Op::SetMod | Op::SetModShifted => mathematical_modulus(old, value)?,
        Op::SetRem | Op::SetRemShifted => remainder(old, value),
        Op::SetPower | Op::SetPowerShifted => power(old, value),
        _ => unreachable!("only compound writes reach here"),
    })
}

#[cfg(test)]
#[path = "legacy_memory_oracle.rs"]
mod legacy_memory_oracle;

#[cfg(test)]
#[path = "runtime/tests.rs"]
mod tests;
