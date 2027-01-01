//! Portable Watch node execution primitives.
//!
//! This is the scalar VM/display-list boundary. Platform rendering and host
//! services are deliberately kept out of this module.

use crate::watch_memory_address::{
    index_of, integer, pointed_values, shifted_index, watch_memory_index,
};
use crate::watch_numeric::{
    add_values, ceil, divide_values, floor, mathematical_modulus, modulus_values, multiply_values,
    power_values, remainder, remainder_values, round, single_add, single_divide, single_multiply,
    single_subtract, subtract_values, trunc, watch_single,
};
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

const MAX_EVALUATIONS: usize = 5_000_000;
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

#[path = "runtime/compiled_graph.rs"]
mod compiled_graph;
pub(crate) use compiled_graph::CompiledWatchGraph;
use compiled_graph::{FastReadRefs, WatchOp};

#[path = "runtime/easing.rs"]
mod easing;
pub(crate) use easing::ease_curve;

#[path = "runtime/timing.rs"]
mod timing;
pub(crate) use timing::{
    build_bpm_map, temporary_memory_floor, validate_standard_timing_entity_data,
};

#[cfg(target_arch = "wasm32")]
#[path = "runtime/jit_bridge.rs"]
pub mod jit_bridge;

#[path = "runtime/helpers.rs"]
mod helpers;
use helpers::{
    approximate_operation_warning, memory_origin_key, random_integer_bound, stack_integer,
    stream_value, trace_value, truth,
};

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
    stack: WatchStack,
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
    sono_gcc_function_counts: [u64; crate::sono_gcc::NATIVE_FUNCTION_COUNT],
    sono_gcc_touched_functions: [u8; crate::sono_gcc::NATIVE_FUNCTION_COUNT],
    sono_gcc_touched_function_count: usize,
    sono_gcc_regions_executed: u64,
    sono_gcc_vm_to_native_cut_calls: u64,
    sono_gcc_overflow_input_regions: u64,
    sono_gcc_overflow_inputs: Vec<f64>,
    sono_gcc_active_depth: usize,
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

#[derive(Debug)]
struct WatchStack {
    stack_floor: usize,
}

impl Default for WatchStack {
    fn default() -> Self {
        Self { stack_floor: 0 }
    }
}

impl WatchStack {
    fn with_floor(stack_floor: usize) -> Self {
        Self {
            stack_floor: stack_floor.min(TEMPORARY_MEMORY_SLOTS),
        }
    }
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
    /// Runtime Background quad in Sonolus BL, TL, TR, BR order, flattened x/y.
    pub runtime_background: Arc<RwLock<[f64; 8]>>,
    /// Live particle instances are shared across callback VMs in a Watch run.
    pub particle_instances: Arc<RwLock<ParticleEffectState>>,
    /// Instance IDs are shared by all callback VMs in a Watch run.
    pub next_looped_effect_id: Arc<AtomicI64>,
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
        Self::new_with_stack_floor(nodes, temporary_memory_floor(nodes))
    }

    /// Build a callback VM with the immutable Watch graph's stack reservation
    /// already analyzed by its owning runtime. This avoids rescanning every
    /// engine node for every entity callback.
    pub(crate) fn new_with_stack_floor(
        nodes: &'a [crate::watch::EngineNode],
        stack_floor: usize,
    ) -> Self {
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
            stack: WatchStack::with_floor(stack_floor),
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
            sono_gcc_function_counts: [0; crate::sono_gcc::NATIVE_FUNCTION_COUNT],
            sono_gcc_touched_functions: [0; crate::sono_gcc::NATIVE_FUNCTION_COUNT],
            sono_gcc_touched_function_count: 0,
            sono_gcc_regions_executed: 0,
            sono_gcc_vm_to_native_cut_calls: 0,
            sono_gcc_overflow_input_regions: 0,
            sono_gcc_overflow_inputs: Vec::new(),
            sono_gcc_active_depth: 0,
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
        stack_integer(self.memory.get(TEMPORARY_MEMORY_BLOCK, STACK_POINTER_SLOT))
    }

    fn stack_frame_pointer(&self) -> i32 {
        stack_integer(
            self.memory
                .get(TEMPORARY_MEMORY_BLOCK, STACK_FRAME_POINTER_SLOT),
        )
    }

    fn set_stack_pointer(&mut self, pointer: i32) {
        self.memory
            .set(TEMPORARY_MEMORY_BLOCK, STACK_POINTER_SLOT, pointer as f64);
    }

    fn set_stack_frame_pointer(&mut self, pointer: i32) {
        self.memory.set(
            TEMPORARY_MEMORY_BLOCK,
            STACK_FRAME_POINTER_SLOT,
            pointer as f64,
        );
    }

    fn stack_slot(&self, base: i32, offset: f64, label: &str) -> Result<usize> {
        // Engine Tutorial's 1.1.4 context computes 4093 - pointer - offset.
        // These values arrive as binary32 and are converted to signed
        // integers by the official instruction interpreter.
        let slot = STACK_DATA_END_SLOT as i64 - i64::from(base) - i64::from(stack_integer(offset));
        usize::try_from(slot)
            .ok()
            .filter(|slot| *slot >= self.stack.stack_floor && *slot < TEMPORARY_MEMORY_SLOTS)
            .with_context(|| {
                format!("{label} addresses a slot outside bounded Temporary Memory stack storage")
            })
    }

    fn stack_read(&self, base: i32, offset: f64, label: &str) -> Result<f64> {
        let slot = self.stack_slot(base, offset, label)?;
        Ok(self.memory.get(TEMPORARY_MEMORY_BLOCK, slot))
    }

    fn stack_write(&mut self, base: i32, offset: f64, value: f64, label: &str) -> Result<()> {
        let slot = self.stack_slot(base, offset, label)?;
        self.memory.set(TEMPORARY_MEMORY_BLOCK, slot, value);
        Ok(())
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
                #[cfg(windows)]
                if let Some(cb) = self
                    .sono_gcc_program
                    .as_deref()
                    .and_then(|p| p.callback(entry))
                {
                    return self.execute_sono_gcc_callback(cb, graph, refs);
                }
                return self.eval_compiled(graph, entry, refs);
            }
        }
        let result = self.eval(entry);
        if self.collect_accounting {
            for touched in &self.sono_gcc_touched_functions[..self.sono_gcc_touched_function_count]
            {
                let index = usize::from(*touched);
                let count = self.sono_gcc_function_counts[index];
                let name = crate::sono_gcc::native_function_name(index);
                *self.function_counts.entry(name.to_owned()).or_default() += count;
                self.sono_gcc_function_counts[index] = 0;
            }
            self.sono_gcc_touched_function_count = 0;
        }
        result
    }

    pub fn evaluation_count(&self) -> usize {
        self.evaluations
    }

    fn eval(&mut self, index: usize) -> Result<f64> {
        if let Some(result) = self.try_sono_gcc_region(index) {
            return result.map(watch_single);
        }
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
            .map(watch_single)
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
            self.eval_function(index, function).map(watch_single)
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

    fn try_sono_gcc_region(&mut self, index: usize) -> Option<Result<f64>> {
        if self.context.execution_trace.is_some()
            || self.diagnostics.is_some()
            || self.trace_draws
            || self.capture_draw_argument_values
        {
            return None;
        }
        let dispatch_started = self.profiling.then(std::time::Instant::now);
        // SAFETY: `self.sono_gcc_program` is never mutated or dropped while evaluating
        // a Watch callback; only `set_sono_gcc_program` writes it outside execution.
        let program_ptr = Arc::as_ptr(self.sono_gcc_program.as_ref()?);
        let region = unsafe { &*program_ptr }.region_ref(index)?;
        if region.compiled_nodes.len() < crate::sono_gcc::MIN_NATIVE_REGION_NODES {
            if self.profiling {
                self.sono_gcc_small_region_bypasses[region.size_bucket()] += 1;
            }
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return None;
        }
        let base_depth = self.depth;
        if self
            .evaluations
            .checked_add(region.metrics.evaluations)
            .is_none_or(|total| total > self.max_evaluations)
            || base_depth.saturating_add(region.metrics.max_depth) >= MAX_CALL_DEPTH
        {
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return None;
        }

        let mut inline_inputs = [0.0_f64; crate::sono_gcc::INLINE_REGION_INPUTS];
        let mut overflow_inputs = Vec::new();
        let inputs: &mut [f64] = if region.cut_nodes.len() <= inline_inputs.len() {
            &mut inline_inputs[..region.cut_nodes.len()]
        } else {
            self.sono_gcc_overflow_input_regions += 1;
            overflow_inputs.resize(region.cut_nodes.len(), 0.0);
            &mut overflow_inputs
        };
        let cut_started = self.profiling.then(std::time::Instant::now);
        let mut cut_error = None;
        for ((&node, &relative_depth), value) in region
            .cut_nodes
            .iter()
            .zip(&region.cut_depths)
            .zip(inputs.iter_mut())
        {
            self.sono_gcc_vm_to_native_cut_calls += 1;
            if self.profiling {
                if let Some(operation) = self.nodes.get(node).and_then(|node| node.func.as_deref())
                {
                    *self
                        .sono_gcc_cut_operation_counts
                        .entry(operation)
                        .or_default() += 1;
                }
            }
            self.depth = base_depth + relative_depth;
            let result = self.eval(node);
            self.depth = base_depth;
            match result {
                Ok(result) => *value = result,
                Err(error) => {
                    cut_error = Some(error);
                    break;
                }
            }
        }
        if let Some(started) = cut_started {
            self.sono_gcc_vm_cut_evaluation_time += started.elapsed();
        }
        if let Some(error) = cut_error {
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return Some(Err(error));
        }

        self.evaluations += region.metrics.compiled_evaluations;
        if self.profiling {
            self.profile_function_dispatches += region.function_dispatch_count;
        }
        if self.collect_accounting {
            for &(operation, count) in &region.function_counts {
                let index = usize::from(operation);
                if self.sono_gcc_function_counts[index] == 0 {
                    self.sono_gcc_touched_functions[self.sono_gcc_touched_function_count] =
                        operation;
                    self.sono_gcc_touched_function_count += 1;
                }
                self.sono_gcc_function_counts[index] += count;
            }
        }
        self.sono_gcc_regions_executed += 1;
        if self.profiling {
            let bucket = region.size_bucket();
            self.sono_gcc_region_size_executions[bucket] += 1;
            self.sono_gcc_region_size_cut_calls[bucket] += region.cut_nodes.len() as u64;
        }
        let native_started = self.profiling.then(std::time::Instant::now);
        let result = region.run(inputs);
        if let Some(started) = native_started {
            self.sono_gcc_native_execution_time += started.elapsed();
        }
        if let Some(started) = dispatch_started {
            self.sono_gcc_region_dispatch_time += started.elapsed();
        }
        Some(Ok(result))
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

    fn memory_get_untraced(&self, block: i64, slot: usize) -> f64 {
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

    /// Resolve the address used by the documented pointed memory operations.
    /// `GetPointed(id, index, offset)` is specified as
    /// `Get(Get(id, index), Get(id, index + 1) + offset)`; pointed writes use
    /// the same two-cell pointer representation before applying Set.
    fn pointed_base_values(&self, block_value: f64, index_value: f64) -> (f64, f64) {
        // Read the documented nested-Get pointer pair separately from offset
        // evaluation so callers can preserve the expansion's argument order.
        pointed_values(block_value, index_value, 0.0, |block, slot| {
            self.memory_get(block, slot)
        })
    }

    fn pointed_location_from_base(
        &self,
        pointed_block_value: f64,
        target_index_base: f64,
        offset: f64,
        writing: bool,
    ) -> Result<Option<(i64, usize)>> {
        let target_index_value = target_index_base + offset;
        if writing {
            let target_block = integer(pointed_block_value, "block id")?;
            Ok(watch_memory_index(target_block, target_index_value)?
                .map(|target_index| (target_block, target_index)))
        } else {
            let target_block = integer(pointed_block_value, "block id").ok();
            let target_index = index_of(target_index_value).ok();
            Ok(target_block.zip(target_index))
        }
    }

    fn pointed_location_values(
        &self,
        block_value: f64,
        index_value: f64,
        offset: f64,
        writing: bool,
    ) -> Result<Option<(i64, usize)>> {
        let (pointed_block_value, target_index_base) =
            self.pointed_base_values(block_value, index_value);
        self.pointed_location_from_base(pointed_block_value, target_index_base, offset, writing)
    }

    fn allocate_looped_effect_id(&self) -> Result<i64> {
        self.context
            .next_looped_effect_id
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                // VM numeric values are f64, so every issued handle remains
                // exactly representable as well as within i64 range.
                (next <= 9_007_199_254_740_991)
                    .then(|| next.checked_add(1))
                    .flatten()
            })
            .map_err(|_| anyhow::anyhow!("looped effect instance ID space exhausted"))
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
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Runtime Skin Transform is read-only in this lifecycle stage");
            }
            if slot >= 16 {
                bail!("Runtime Skin Transform index {slot} exceeds 15");
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == RUNTIME_PARTICLE_TRANSFORM_BLOCK {
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Runtime Particle Transform is read-only in this lifecycle stage");
            }
            if slot >= 16 {
                bail!("Runtime Particle Transform index {slot} exceeds 15");
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 1006 {
            if self.context.lifecycle_stage != Some(0) {
                bail!("Runtime UI Configuration is read-only outside preprocessing");
            }
            if slot >= 10 {
                bail!("Runtime UI Configuration index {slot} exceeds 9");
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 1004 {
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Runtime Background is read-only in this lifecycle stage");
            }
            let mut values = self
                .context
                .runtime_background
                .write()
                .map_err(|_| anyhow::anyhow!("Runtime Background lock was poisoned"))?;
            let target = values
                .get_mut(slot)
                .with_context(|| format!("Runtime Background index {slot} exceeds 7"))?;
            *target = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == ENGINE_ROM_BLOCK {
            bail!("Engine Rom block is read-only");
        }
        if block == ENTITY_DATA_ARRAY_BLOCK {
            if !self.context.entity_data_array_writable {
                bail!("Entity Data Array block is read-only outside preprocessing");
            }
            let mut values = self
                .context
                .entity_data_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Data Array lock was poisoned"))?;
            if slot >= values.len() {
                bail!(
                    "Entity Data Array index {slot} is outside {} values",
                    values.len()
                );
            }
            values[slot] = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Entity Shared Memory Array is read-only in this lifecycle stage");
            }
            let mut values = self
                .context
                .entity_shared_memory_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Shared Memory Array lock was poisoned"))?;
            if slot >= values.len() {
                bail!(
                    "Entity Shared Memory Array index {slot} is outside {} values",
                    values.len()
                );
            }
            values[slot] = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 4001 {
            if self.context.lifecycle_stage != Some(0) {
                bail!("Entity Data is read-only outside preprocessing");
            }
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
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Entity Shared Memory is read-only in this lifecycle stage");
            }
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
        let count = self
            .nodes
            .get(node_index)
            .with_context(|| format!("Watch node index {node_index} is out of bounds"))?
            .args
            .len();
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
        let count = self.nodes[index].args.len();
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
                if count != 1 {
                    bail!("DebugLog requires exactly one value");
                }
                let value = unary(self)?;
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
                if count != 0 {
                    bail!("DebugPause does not take arguments");
                }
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
                let resource = integer(self.arg(index, 0)?, "resource id")?;
                let exists = match name {
                    "HasSkinSprite" => u32::try_from(resource)
                        .is_ok_and(|id| self.context.skin_sprites.contains(&id)),
                    "HasEffectClip" => u32::try_from(resource)
                        .is_ok_and(|id| self.context.effect_clips.contains(&id)),
                    _ => u32::try_from(resource)
                        .is_ok_and(|id| self.context.particle_effects.contains(&id)),
                };
                if name == "HasSkinSprite" {
                    if self.collect_accounting {
                        self.skin_checks.push((resource, exists));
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
                if !min.is_finite() || !max.is_finite() || min > max {
                    bail!("Random bounds must be finite and ordered, got [{min}, {max}]");
                }
                if min == max {
                    return Ok(min);
                }
                let unit =
                    f32::from_bits(0x3f80_0000 | (self.next_unity_random_u32() >> 9)) - 1.0_f32;
                let min_f = min as f32;
                let max_f = max as f32;
                Ok(f64::from((max_f - min_f) * unit + min_f).clamp(min, max))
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
                let stream = integer(self.arg(index, 0)?, "stream id")?;
                let time = self.arg(index, 1)?;
                let streams = self
                    .context
                    .streams
                    .read()
                    .map_err(|_| anyhow::anyhow!("Watch stream state lock was poisoned"))?;
                let key = streams.get(&(stream, 0));
                match name {
                    "StreamHas" => {
                        Ok(truth(key.is_some_and(|events| {
                            events.iter().any(|(t, _)| *t == time)
                        })))
                    }
                    "StreamGetValue" => {
                        Ok(stream_value(key.map(Vec::as_slice).unwrap_or(&[]), time))
                    }
                    "StreamGetPreviousKey" => Ok(key
                        .and_then(|events| events.iter().rev().find(|(t, _)| *t < time))
                        .map(|(t, _)| *t)
                        .unwrap_or(time)),
                    _ => Ok(key
                        .and_then(|events| events.iter().find(|(t, _)| *t > time))
                        .map(|(t, _)| *t)
                        .unwrap_or(time)),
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
                self.set_stack_pointer(-1);
                self.set_stack_frame_pointer(-1);
                Ok(0.0)
            }
            "StackEnter" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackEnter requires exactly one size argument, got {count}");
                }
                let size = stack_integer(self.arg(index, 0)?);
                let pointer = self.stack_pointer();
                let next_frame_pointer = pointer.wrapping_add(1);
                self.set_stack_pointer(next_frame_pointer);
                let previous_frame_pointer = self.stack_frame_pointer();
                self.stack_write(
                    next_frame_pointer,
                    0.0,
                    previous_frame_pointer as f64,
                    "stack frame",
                )?;
                self.set_stack_frame_pointer(next_frame_pointer);
                self.set_stack_pointer(next_frame_pointer.wrapping_add(size));
                Ok(0.0)
            }
            "StackLeave" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackLeave does not take arguments, got {count}");
                }
                let frame_pointer = self.stack_frame_pointer();
                self.set_stack_pointer(frame_pointer);
                let previous_frame_pointer =
                    stack_integer(self.stack_read(frame_pointer, 0.0, "stack frame")?);
                self.set_stack_frame_pointer(previous_frame_pointer);
                self.set_stack_pointer(frame_pointer.wrapping_sub(1));
                Ok(0.0)
            }
            "StackGrow" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackGrow requires exactly one size argument, got {count}");
                }
                let size = stack_integer(self.arg(index, 0)?);
                let pointer = self.stack_pointer().wrapping_add(size);
                self.set_stack_pointer(pointer);
                Ok(pointer as f64)
            }
            "StackPush" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackPush requires exactly one value argument, got {count}");
                }
                let value = self.arg(index, 0)?;
                let pointer = self.stack_pointer().wrapping_add(1);
                self.set_stack_pointer(pointer);
                self.stack_write(pointer, 0.0, value, "stack push")?;
                Ok(pointer as f64)
            }
            "StackPop" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackPop does not take arguments, got {count}");
                }
                let pointer = self.stack_pointer();
                let value = self.stack_read(pointer, 0.0, "stack pop")?;
                self.set_stack_pointer(pointer.wrapping_sub(1));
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
                self.stack_read(base, offset, "stack offset")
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
                self.stack_write(base, offset, value, "stack offset")?;
                // Official StackSet and StackSetFrame pages: the return value is the assigned value.
                Ok(value)
            }
            "StackGetPointer" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackGetPointer does not take arguments, got {count}");
                }
                Ok(self.stack_pointer() as f64)
            }
            "StackSetPointer" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackSetPointer requires exactly one pointer argument, got {count}");
                }
                let pointer = stack_integer(self.arg(index, 0)?);
                self.set_stack_pointer(pointer);
                Ok(0.0)
            }
            "StackGetFramePointer" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackGetFramePointer does not take arguments, got {count}");
                }
                Ok(self.stack_frame_pointer() as f64)
            }
            "StackSetFramePointer" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!(
                        "StackSetFramePointer requires exactly one pointer argument, got {count}"
                    );
                }
                let pointer = stack_integer(self.arg(index, 0)?);
                self.set_stack_frame_pointer(pointer);
                Ok(0.0)
            }
            "SwitchWithDefault" => {
                let discriminant = self.arg(index, 0)?;
                if count < 2 {
                    bail!("SwitchWithDefault requires a discriminant and default branch");
                }
                if count % 2 != 0 {
                    bail!("SwitchWithDefault requires test/consequent pairs and a default");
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
                if count == 0 || count % 2 == 0 {
                    bail!("Switch requires a discriminant and test/consequent pairs");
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
            "While" => {
                if count != 1 && count != 2 {
                    bail!("While requires a body, or a legacy condition and body; got {count} arguments");
                }
                let (condition, body) = if count == 1 { (None, 0) } else { (Some(0), 1) };
                self.block_depth += 1;
                let loop_depth = self.block_depth;
                let result = (|| -> Result<f64> {
                    loop {
                        if let Some(condition) = condition {
                            if self.arg(index, condition)? == 0.0 {
                                return Ok(0.0);
                            }
                        }
                        self.arg(index, body)?;
                    }
                })();
                self.block_depth -= 1;
                self.finish_execution_block(loop_depth, result)
            }
            "DoWhile" => {
                if count != 2 {
                    bail!("DoWhile requires body and test arguments, got {count}");
                }
                self.block_depth += 1;
                let loop_depth = self.block_depth;
                let result = (|| -> Result<f64> {
                    loop {
                        self.arg(index, 0)?;
                        if self.arg(index, 1)? == 0.0 {
                            return Ok(0.0);
                        }
                    }
                })();
                self.block_depth -= 1;
                self.finish_execution_block(loop_depth, result)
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
                let count = index_of(self.arg(index, 0)?)?;
                let value = self.arg(index, 1)?;
                if self.block_depth == 0 {
                    bail!("Break executed outside a Block");
                }
                if count == 0 || count > self.block_depth {
                    bail!(
                        "Break count {count} is outside the active block depth {}",
                        self.block_depth
                    );
                }
                self.break_signal = Some((self.block_depth - count + 1, value));
                Err(anyhow::Error::new(BreakUnwind))
            }
            "Get" => {
                let block = self.arg(index, 0)?;
                let slot = self.arg(index, 1)?;
                let Ok(block) = integer(block, "block id") else {
                    return Ok(0.0);
                };
                let Ok(slot) = index_of(slot) else {
                    return Ok(0.0);
                };
                let value = self.memory_get(block, slot);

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
                let count = self
                    .nodes
                    .get(index)
                    .with_context(|| format!("Watch node index {index} is out of bounds"))?
                    .args
                    .len();
                if count < 3 {
                    bail!("GetPointed requires at least three arguments");
                }
                let block = self.arg(index, 0)?;
                let pointer_index = self.arg(index, 1)?;
                let (pointed_block, target_index_base) =
                    self.pointed_base_values(block, pointer_index);
                let offset = self.arg(index, 2)?;
                for arg_index in 3..count {
                    self.arg(index, arg_index)?;
                }
                let value = self
                    .pointed_location_from_base(pointed_block, target_index_base, offset, false)?
                    .map(|(block, slot)| self.memory_get(block, slot))
                    .unwrap_or(0.0);
                self.record_diagnostic(|| format!("GetPointed node={index} value={value}"));
                Ok(value)
            }
            "GetShifted" => {
                let block = self.arg(index, 0)?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let Ok(block) = integer(block, "block id") else {
                    return Ok(0.0);
                };
                let Ok(slot) = index_of(shifted_index(x, y, stride)) else {
                    return Ok(0.0);
                };
                let value = self.memory_get(block, slot);
                self.record_diagnostic(|| {
                    format!("GetShifted node={index} block={block} x={x} y={y} stride={stride} index={slot} value={value}")
                });
                Ok(value)
            }
            "Set" | "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod"
            | "SetRem" | "SetPower" => {
                let block = integer(self.arg(index, 0)?, "block id")?;
                let slot = watch_memory_index(block, self.arg(index, 1)?)?;
                // The documented Set* read-modify-write expansions evaluate
                // Get(id,index) before their value expression. Preserve that
                // order when the value argument itself has memory side effects.
                let old = if name == "Set" {
                    None
                } else {
                    Some(slot.map_or(0.0, |slot| self.memory_get(block, slot)))
                };
                let value = self.arg(index, 2)?;
                let old =
                    old.unwrap_or_else(|| slot.map_or(0.0, |slot| self.memory_get(block, slot)));
                let result = match name {
                    "Set" => value,
                    "SetAdd" => old + value,
                    "SetSubtract" => old - value,
                    "SetMultiply" => old * value,
                    "SetDivide" => old / value,
                    "SetMod" => mathematical_modulus(old, value)?,
                    "SetRem" => remainder(old, value),
                    "SetPower" => old.powf(value),
                    _ => unreachable!(),
                };
                if let Some(slot) = slot {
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
                    let slot = slot.map_or_else(|| "invalid".to_owned(), |slot| slot.to_string());
                    format!("{name} node={index} block={block} index={slot} old={old} new={result}")
                });
                Ok(result)
            }
            "SetShifted" | "SetAddShifted" | "SetSubtractShifted" | "SetMultiplyShifted"
            | "SetDivideShifted" | "SetModShifted" | "SetRemShifted" | "SetPowerShifted" => {
                let block = integer(self.arg(index, 0)?, "block id")?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let slot = watch_memory_index(block, shifted_index(x, y, stride))?;
                // The documented Set*Shifted expansions read the old cell
                // before evaluating their side-effecting value expression.
                let old = if name == "SetShifted" {
                    None
                } else {
                    Some(slot.map_or(0.0, |slot| self.memory_get(block, slot)))
                };
                let value = self.arg(index, 4)?;
                let old =
                    old.unwrap_or_else(|| slot.map_or(0.0, |slot| self.memory_get(block, slot)));
                let result = match name {
                    "SetShifted" => value,
                    "SetAddShifted" => old + value,
                    "SetSubtractShifted" => old - value,
                    "SetMultiplyShifted" => old * value,
                    "SetDivideShifted" => old / value,
                    "SetModShifted" => mathematical_modulus(old, value)?,
                    "SetRemShifted" => remainder(old, value),
                    "SetPowerShifted" => old.powf(value),
                    _ => unreachable!(),
                };
                if let Some(slot) = slot {
                    self.memory_set(block, slot, result, index)?;
                }
                self.record_diagnostic(|| {
                    let slot = slot.map_or_else(|| "invalid".to_owned(), |slot| slot.to_string());
                    format!("{name} node={index} block={block} x={x} y={y} stride={stride} index={slot} old={old} new={result}")
                });
                Ok(result)
            }
            "SetPointed" | "SetAddPointed" | "SetSubtractPointed" | "SetMultiplyPointed"
            | "SetDividePointed" | "SetModPointed" | "SetRemPointed" | "SetPowerPointed" => {
                let count = self
                    .nodes
                    .get(index)
                    .with_context(|| format!("Watch node index {index} is out of bounds"))?
                    .args
                    .len();
                if count < 4 {
                    bail!("{name} requires at least four arguments");
                }
                let (address, old, value) = if name == "SetPointed" {
                    let block = self.arg(index, 0)?;
                    let pointer_index = self.arg(index, 1)?;
                    let (pointed_block, target_index_base) =
                        self.pointed_base_values(block, pointer_index);
                    let offset = self.arg(index, 2)?;
                    let address = self.pointed_location_from_base(
                        pointed_block,
                        target_index_base,
                        offset,
                        true,
                    )?;
                    let old = address.map_or(0.0, |(block, slot)| self.memory_get(block, slot));
                    let value = self.arg(index, 3)?;
                    for arg_index in 4..count {
                        self.arg(index, arg_index)?;
                    }
                    (address, old, value)
                } else {
                    let block = self.arg(index, 0)?;
                    let pointer_index = self.arg(index, 1)?;
                    let offset = self.arg(index, 2)?;
                    let address =
                        self.pointed_location_values(block, pointer_index, offset, true)?;
                    // The documented Set*Pointed expansion reads through the
                    // pointer before evaluating its side-effecting value.
                    let old = address.map_or(0.0, |(block, slot)| self.memory_get(block, slot));
                    let value = self.arg(index, 3)?;
                    for arg_index in 4..count {
                        self.arg(index, arg_index)?;
                    }
                    (address, old, value)
                };
                let result = match name {
                    "SetPointed" => value,
                    "SetAddPointed" => old + value,
                    "SetSubtractPointed" => old - value,
                    "SetMultiplyPointed" => old * value,
                    "SetDividePointed" => old / value,
                    "SetModPointed" => mathematical_modulus(old, value)?,
                    "SetRemPointed" => remainder(old, value),
                    "SetPowerPointed" => old.powf(value),
                    _ => unreachable!(),
                };
                if let Some((block, slot)) = address {
                    self.memory_set(block, slot, result, index)?;
                }
                self.record_diagnostic(|| {
                    format!("{name} node={index} target={address:?} old={old} new={result}")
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
                let argument_count = self.nodes[index].args.len();
                if argument_count != required_arguments {
                    bail!(
                        "{name} requires exactly {required_arguments} arguments, got {argument_count}"
                    );
                }
                let address = if pointed {
                    let args = self.all_args(index)?;
                    self.pointed_location_values(args[0], args[1], args[2], true)?
                } else {
                    let block = integer(self.arg(index, 0)?, "block id")?;
                    watch_memory_index(block, self.arg(index, 1)?)?.map(|slot| (block, slot))
                };
                let old = address.map_or(0.0, |(block, slot)| self.memory_get(block, slot));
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
                let argument_count = self.nodes[index].args.len();
                if argument_count != 4 {
                    bail!("{name} requires exactly 4 arguments, got {argument_count}");
                }
                let block = integer(self.arg(index, 0)?, "block id")?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let slot = watch_memory_index(block, shifted_index(x, y, stride))?;
                let old = slot.map_or(0.0, |slot| self.memory_get(block, slot));
                let new = if name.starts_with("Increment") {
                    old + 1.0
                } else {
                    old - 1.0
                };
                if let Some(slot) = slot {
                    self.memory_set(block, slot, new, index)?;
                }
                self.record_diagnostic(|| {
                    let slot = slot.map_or_else(|| "invalid".to_owned(), |slot| slot.to_string());
                    format!("{name} node={index} block={block} x={x} y={y} stride={stride} index={slot} old={old} new={new}")
                });
                Ok(if name.contains("Pre") { old } else { new })
            }
            "DrawCurvedB" | "DrawCurvedBT" | "DrawCurvedL" | "DrawCurvedLR" | "DrawCurvedR"
            | "DrawCurvedT" => {
                let two_edges = matches!(name, "DrawCurvedBT" | "DrawCurvedLR");
                let required = if two_edges { 16 } else { 14 };
                if count != required && count != required + 3 {
                    bail!(
                        "{name} requires {required} or {} arguments, got {}",
                        required + 3,
                        count
                    );
                }
                let args = self.all_args(index)?;
                // Match Draw's exact no-sprite sentinel after eager argument
                // evaluation; other negative IDs still fail normal validation.
                if args[0] == -1.0 {
                    return Ok(0.0);
                }
                let sprite_id = integer(args[0], "sprite id")?;
                let sprite_id =
                    u32::try_from(sprite_id).context("sprite id is outside u32 range")?;
                let segment_count = index_of(args[11])?;
                if !(1..=4096).contains(&segment_count) {
                    bail!("{name} segment count must be in 1..=4096");
                }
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
                let z = if args.len() == required + 3 {
                    [
                        args[9],
                        args[required],
                        args[required + 1],
                        args[required + 2],
                    ]
                } else {
                    [args[9]; 4]
                };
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
                if count != 11 && count != 14 {
                    bail!("Draw requires 11 or 14 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                // A controlled Sonolus v1.1.4 Watch oracle showed that the
                // exact sprite sentinel -1 draws nothing and execution
                // continues. Keep this narrowly scoped; other negative IDs
                // still follow the normal integer/u32 validation below.
                if args[0] == -1.0 {
                    return Ok(0.0);
                }
                let sprite_id = integer(args[0], "sprite id")?;
                let sprite_id =
                    u32::try_from(sprite_id).context("sprite id is outside u32 range")?;
                self.display_list.sprites.push(SpriteDraw {
                    sprite_id,
                    corners: [
                        [args[1], args[2]],
                        [args[3], args[4]],
                        [args[5], args[6]],
                        [args[7], args[8]],
                    ],
                    z: [
                        args[9],
                        *args.get(11).unwrap_or(&args[9]),
                        *args.get(12).unwrap_or(&args[9]),
                        *args.get(13).unwrap_or(&args[9]),
                    ],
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
                let mut args = self.all_args(index)?.into_iter();
                let archetype_id = integer(args.next().unwrap_or_default(), "archetype id")?;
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
                if self.context.lifecycle_stage != Some(0) {
                    bail!("AddLifeScheduled may only be called during Watch preprocessing");
                }
                let value = self.arg(index, 0)?;
                let time = self.arg(index, 1)?;
                self.scheduled_life_changes.push(ScheduledLifeChange {
                    value,
                    time,
                    requested_at: self.context.time,
                });
                Ok(0.0)
            }
            "Play" => {
                if count != 2 {
                    bail!("Play requires 2 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                self.audio_events.push(AudioEffectEvent::Play {
                    clip_id: integer(args[0], "effect clip id")?,
                    minimum_distance: args[1],
                    requested_at: self.context.time,
                });
                Ok(0.0)
            }
            "PlayLooped" => {
                if count != 1 {
                    bail!("PlayLooped requires 1 argument, got {count}");
                }
                let args = self.all_args(index)?;
                let clip_id = integer(args[0], "effect clip id")?;
                let instance_id = self.allocate_looped_effect_id()?;
                self.audio_events.push(AudioEffectEvent::StartLoop {
                    instance_id,
                    clip_id,
                    requested_at: self.context.time,
                });
                Ok(instance_id as f64)
            }
            "StopLooped" => {
                if count != 1 {
                    bail!("StopLooped requires 1 argument, got {count}");
                }
                let args = self.all_args(index)?;
                self.audio_events.push(AudioEffectEvent::StopLoop {
                    instance_id: integer(args[0], "looped effect instance id")?,
                    requested_at: self.context.time,
                });
                Ok(0.0)
            }
            "PlayScheduled" => {
                if count != 3 {
                    bail!("PlayScheduled requires 3 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let clip_id = integer(args[0], "effect clip id")?;
                if clip_id < 0 {
                    bail!("effect clip id must be nonnegative, got {clip_id}");
                }
                let time = args[1];
                let minimum_distance = args[2];
                self.scheduled_effects.push(ScheduledEffect {
                    clip_id,
                    time,
                    minimum_distance,
                    requested_at: self.context.time,
                    has_required_lead_time: time - self.context.time >= 0.5,
                });
                Ok(0.0)
            }
            "PlayLoopedScheduled" => {
                if count != 2 {
                    bail!("PlayLoopedScheduled requires 2 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let clip_id = integer(args[0], "effect clip id")?;
                if clip_id < 0 {
                    bail!("effect clip id must be nonnegative, got {clip_id}");
                }
                let start_time = args[1];
                let instance_id = self.allocate_looped_effect_id()?;
                self.scheduled_looped_effects.push(ScheduledLoopedEffect {
                    instance_id,
                    clip_id,
                    start_time,
                    requested_at: self.context.time,
                    has_required_lead_time: start_time - self.context.time >= 0.5,
                });
                Ok(instance_id as f64)
            }
            "StopLoopedScheduled" => {
                if count != 2 {
                    bail!("StopLoopedScheduled requires 2 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let instance_id = integer(args[0], "looped effect instance id")?;
                let end_time = args[1];
                self.scheduled_looped_effect_stops
                    .push(ScheduledLoopedEffectStop {
                        instance_id,
                        end_time,
                        requested_at: self.context.time,
                        has_required_lead_time: end_time - self.context.time >= 0.5,
                    });
                Ok(0.0)
            }
            "DestroyParticleEffect" => {
                let count = self.nodes[index].args.len();
                if count != 1 {
                    bail!("DestroyParticleEffect requires 1 argument, got {}", count);
                }
                let args = self.all_args(index)?;
                let particle_id = integer(args[0], "particle effect instance id")?;
                self.context
                    .particle_instances
                    .write()
                    .map_err(|_| anyhow::anyhow!("particle instance state lock was poisoned"))?
                    .instances
                    .remove(&particle_id);
                self.destroyed_particle_effects
                    .push(DestroyedParticleEffect { particle_id });
                self.particle_events.push(ParticleEffectEvent::Destroy {
                    instance_id: particle_id,
                });
                Ok(0.0)
            }
            "MoveParticleEffect" => {
                let count = self.nodes[index].args.len();
                if count != 9 {
                    bail!("MoveParticleEffect requires 9 arguments, got {}", count);
                }
                let args = self.all_args(index)?;
                let instance_id = integer(args[0], "particle effect instance id")?;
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
                let count = self.nodes[index].args.len();
                if count != 11 {
                    bail!("SpawnParticleEffect requires 11 arguments, got {}", count);
                }
                let args = self.all_args(index)?;
                let effect_id = integer(args[0], "particle effect id")?;
                if effect_id < 0 {
                    // A missing particle binding is represented by -1 in
                    // WatchData generated by engines. The SDB reference
                    // returns 0 when the requested effect ID is absent; do
                    // not allocate an instance for this sentinel.
                    return Ok(0.0);
                }
                let corners = [
                    [args[1], args[2]],
                    [args[3], args[4]],
                    [args[5], args[6]],
                    [args[7], args[8]],
                ];
                let duration = args[9];
                let is_looped = args[10] != 0.0;

                // The specification requires a unique instance identifier but
                // leaves its numeric origin unspecified. Allocate monotonically
                // from zero so identifiers are unique and deterministic.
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
                    state.instances.insert(instance_id, instance.clone());
                    instance
                };
                self.particle_events
                    .push(ParticleEffectEvent::Spawn(instance.clone()));
                Ok(instance.instance_id as f64)
            }
            "Copy" => {
                if count != 5 {
                    bail!("Copy requires exactly five arguments, got {count}");
                }
                let source_block = integer(self.arg(index, 0)?, "Copy source block")?;
                let source_index = index_of(self.arg(index, 1)?)?;
                let destination_block = integer(self.arg(index, 2)?, "Copy destination block")?;
                let destination_index = index_of(self.arg(index, 3)?)?;
                let count = integer(self.arg(index, 4)?, "Copy count")?;
                let count = usize::try_from(count).context("Copy count must be non-negative")?;
                source_index
                    .checked_add(count)
                    .context("Copy source range overflows address space")?;
                destination_index
                    .checked_add(count)
                    .context("Copy destination range overflows address space")?;

                // Snapshot the source before writing so both overlap directions
                // preserve the original source values as the Sonolus spec requires.
                let mut values = Vec::new();
                values
                    .try_reserve_exact(count)
                    .context("unable to allocate Copy source snapshot")?;
                for offset in 0..count {
                    values.push(self.memory_get(source_block, source_index + offset));
                }
                for (offset, value) in values.into_iter().enumerate() {
                    self.memory_set(destination_block, destination_index + offset, value, index)?;
                }
                Ok(0.0)
            }
            "And" => {
                let argument_count = self.nodes[index].args.len();
                if argument_count == 0 {
                    bail!("And requires at least one argument");
                }
                let mut result = 0.0;
                for argument in 0..argument_count {
                    result = self.arg(index, argument)?;
                    if result == 0.0 {
                        return Ok(0.0);
                    }
                }
                Ok(result)
            }
            "Or" => {
                if count == 0 {
                    bail!("Or requires at least one argument");
                }
                for argument in 0..count {
                    let value = self.arg(index, argument)?;
                    if value != 0.0 {
                        return Ok(value);
                    }
                }
                Ok(0.0)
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
                    lhs.min(rhs)
                } else {
                    lhs.max(rhs)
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
                Ok(y.atan2(x))
            }
            "Abs" | "Arctan" | "Ceil" | "Cos" | "Floor" | "Log" | "Negate" | "Not" | "Round"
            | "Sin" | "Trunc" | "Frac" | "Sign" | "Radian" | "Degree" | "Arcsin" | "Arccos"
            | "Tan" | "Cosh" | "Sinh" | "Tanh" => {
                let value = fixed_unary(self)?;
                Ok(match name {
                    "Abs" => value.abs(),
                    "Arctan" => value.atan(),
                    "Ceil" => ceil(value),
                    "Cos" => value.cos(),
                    "Floor" => floor(value),
                    "Log" => value.ln(),
                    "Negate" => -value,
                    "Not" => truth(value == 0.0),
                    "Round" => round(value),
                    "Sin" => value.sin(),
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
                    "Radian" => value.to_radians(),
                    "Degree" => value.to_degrees(),
                    "Arcsin" => value.asin(),
                    "Arccos" => value.acos(),
                    "Tan" => value.tan(),
                    "Cosh" => value.cosh(),
                    "Sinh" => value.sinh(),
                    "Tanh" => value.tanh(),
                    _ => unreachable!(),
                })
            }
            "Clamp" | "Lerp" | "LerpClamped" | "Unlerp" | "UnlerpClamped" | "Remap"
            | "RemapClamped" => {
                if matches!(
                    name,
                    "Clamp" | "Lerp" | "LerpClamped" | "Unlerp" | "UnlerpClamped"
                ) {
                    let argument_count = self.nodes[index].args.len();
                    if argument_count != 3 {
                        if name == "Clamp" {
                            bail!("Clamp requires exactly three arguments, got {argument_count}");
                        }
                        bail!("{name} requires exactly 3 arguments, got {argument_count}");
                    }
                }
                if matches!(name, "Remap" | "RemapClamped") {
                    let argument_count = self.nodes[index].args.len();
                    if argument_count != 5 {
                        bail!("{name} requires exactly 5 arguments, got {argument_count}");
                    }
                }
                let args = self.all_args(index)?;
                if args.len() < 3 {
                    bail!("{name} requires at least three arguments");
                }
                let (x, a, b) = (args[0], args[1], args[2]);
                let result = match name {
                    "Clamp" => {
                        if x < a {
                            a
                        } else if x > b {
                            b
                        } else {
                            x
                        }
                    }
                    "Lerp" | "LerpClamped" => {
                        let t = if name == "LerpClamped" {
                            b.clamp(0.0, 1.0)
                        } else {
                            b
                        };
                        single_add(x, single_multiply(single_subtract(a, x), t))
                    }
                    // Sonolus orders Unlerp arguments as (minimum, maximum, value),
                    // matching Lerp's endpoint-first convention.
                    "Unlerp" => single_divide(single_subtract(b, x), single_subtract(a, x)),
                    "UnlerpClamped" => {
                        single_divide(single_subtract(b, x), single_subtract(a, x)).clamp(0.0, 1.0)
                    }
                    "Remap" | "RemapClamped" if args.len() == 5 => {
                        let (from_min, from_max, to_min, to_max, value) =
                            (args[0], args[1], args[2], args[3], args[4]);
                        let t = single_divide(
                            single_subtract(value, from_min),
                            single_subtract(from_max, from_min),
                        );
                        let t = if name == "RemapClamped" {
                            t.clamp(0.0, 1.0)
                        } else {
                            t
                        };
                        single_add(to_min, single_multiply(single_subtract(to_max, to_min), t))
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
                Ok(ease_curve(family, direction, value))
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
    fn push_draw(&mut self, vals: &[f64; 14], count: usize, node: usize) -> Result<f64> {
        if vals[0] == -1.0 {
            return Ok(0.0);
        }
        let sprite_id = integer(vals[0], "sprite id")?;
        let sprite_id = u32::try_from(sprite_id).context("sprite id is outside u32 range")?;
        self.display_list.sprites.push(SpriteDraw {
            sprite_id,
            corners: [
                [vals[1], vals[2]],
                [vals[3], vals[4]],
                [vals[5], vals[6]],
                [vals[7], vals[8]],
            ],
            z: if count == 14 {
                [vals[9], vals[11], vals[12], vals[13]]
            } else {
                [vals[9]; 4]
            },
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

    #[cfg(windows)]
    fn execute_sono_gcc_callback(
        &mut self,
        callback: crate::sono_gcc::NativeCallback,
        graph: &CompiledWatchGraph,
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        struct CfgHostState<'vm, 'a, 'r> {
            vm: &'vm mut WatchVm<'a>,
            graph: &'r CompiledWatchGraph,
            refs: FastReadRefs<'r>,
            last_error: Option<anyhow::Error>,
        }
        unsafe extern "C" fn cfg_eval_node(
            ctx: *mut crate::sono_gcc::WatchHostCtx,
            node: usize,
            out: *mut f64,
        ) -> i32 {
            let ctx_ref = &mut *ctx;
            let state = &mut *(ctx_ref.host_ptr as *mut CfgHostState<'_, '_, '_>);
            let prev_block_depth = state.vm.block_depth;
            state.vm.block_depth = ctx_ref.block_depth;
            let res = state.vm.eval_compiled(state.graph, node, state.refs);
            state.vm.block_depth = prev_block_depth;
            match res {
                Ok(v) => {
                    *out = v;
                    0
                }
                Err(err) if err.is::<BreakUnwind>() => {
                    if let Some((target, val)) = state.vm.break_signal.take() {
                        ctx_ref.break_target = target;
                        ctx_ref.break_value = watch_single(val);
                        *out = ctx_ref.break_value;
                        0
                    } else {
                        state.last_error = Some(err);
                        2
                    }
                }
                Err(err) => {
                    state.last_error = Some(err);
                    2
                }
            }
        }
        unsafe extern "C" fn cfg_mem_get(
            host_ptr: *mut core::ffi::c_void,
            block: i64,
            slot: usize,
            out: *mut f64,
        ) -> i32 {
            let state = &mut *(host_ptr as *mut CfgHostState<'_, '_, '_>);
            *out = state.vm.memory_get_fast(block, slot, state.refs);
            0
        }
        unsafe extern "C" fn cfg_mem_set(
            host_ptr: *mut core::ffi::c_void,
            block: i64,
            slot: usize,
            value: f64,
        ) -> i32 {
            let state = &mut *(host_ptr as *mut CfgHostState<'_, '_, '_>);
            match state.vm.memory_set_fast(block, slot, value, 0) {
                Ok(()) => 0,
                Err(err) => {
                    state.last_error = Some(err);
                    2
                }
            }
        }

        let (entity_mem_ptr, entity_mem_len) =
            if watch_block_write_allowed(ENTITY_MEMORY_BLOCK, self.context.lifecycle_stage)
                == Some(false)
            {
                (core::ptr::null_mut(), 0)
            } else {
                self.memory
                    .ensure_entity_mem_mut_view(self.context.entity_memory_length)
            };
        let (entity_data_row_ptr, entity_data_row_len) = {
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            if self.context.has_entity_data {
                if let (Some(id), Some(slice)) = (self.context.entity_id, refs.entity_data_array) {
                    if let Some(start) = id.checked_mul(length) {
                        if start <= slice.len() {
                            let end = start.saturating_add(length).min(slice.len());
                            let row = &slice[start..end];
                            (row.as_ptr(), row.len())
                        } else {
                            (core::ptr::null(), 0)
                        }
                    } else {
                        (core::ptr::null(), 0)
                    }
                } else {
                    (core::ptr::null(), 0)
                }
            } else {
                (core::ptr::null(), 0)
            }
        };
        let (entity_shared_row_ptr, entity_shared_row_len) = {
            let length = self
                .context
                .entity_shared_memory_length
                .unwrap_or(LEGACY_ENTITY_SHARED_MEMORY_LENGTH);
            if self.context.has_entity_shared_memory {
                if let (Some(id), Some(slice)) =
                    (self.context.entity_id, refs.entity_shared_memory_array)
                {
                    if let Some(start) = id.checked_mul(length) {
                        if start <= slice.len() {
                            let end = start.saturating_add(length).min(slice.len());
                            let row = &slice[start..end];
                            (row.as_ptr(), row.len())
                        } else {
                            (core::ptr::null(), 0)
                        }
                    } else {
                        (core::ptr::null(), 0)
                    }
                } else {
                    (core::ptr::null(), 0)
                }
            } else {
                (core::ptr::null(), 0)
            }
        };
        let mem = crate::sono_gcc::WatchMemView {
            temp: if self.temp_fast_enabled {
                self.temp_fast.as_mut_ptr()
            } else {
                core::ptr::null_mut()
            },
            temp_len: if self.temp_fast_enabled {
                self.temp_fast.len()
            } else {
                0
            },
            entity_mem: entity_mem_ptr,
            entity_mem_len,
            entity_mem_block: if entity_mem_ptr.is_null() {
                i64::MIN
            } else {
                ENTITY_MEMORY_BLOCK
            },
            entity_data: refs
                .entity_data_array
                .map_or(core::ptr::null(), |s| s.as_ptr()),
            entity_data_len: refs.entity_data_array.map_or(0, |s| s.len()),
            entity_info: refs
                .entity_info_array
                .map_or(core::ptr::null(), |s| s.as_ptr()),
            entity_info_len: refs.entity_info_array.map_or(0, |s| s.len()),
            entity_shared: refs
                .entity_shared_memory_array
                .map_or(core::ptr::null_mut(), |s| s.as_ptr() as *mut f64),
            entity_shared_len: refs.entity_shared_memory_array.map_or(0, |s| s.len()),
            entity_shared_writable: 0,
            engine_rom: self.context.engine_rom.as_ptr(),
            engine_rom_len: self.context.engine_rom.len(),
            runtime_bg: refs
                .runtime_background
                .map_or(core::ptr::null(), |s| s.as_ptr()),
            runtime_bg_len: refs.runtime_background.map_or(0, |s| s.len()),
            entity_data_row: entity_data_row_ptr,
            entity_data_row_len,
            entity_shared_row: entity_shared_row_ptr,
            entity_shared_row_len,
        };
        let dispatch_started = self.profiling.then(std::time::Instant::now);
        let max_evaluations = self.max_evaluations;
        let initial_evaluations = self.evaluations;
        let initial_block_depth = self.block_depth;
        let mut host_state = CfgHostState {
            vm: self,
            graph,
            refs,
            last_error: None,
        };
        let mut ctx = crate::sono_gcc::WatchHostCtx {
            mem,
            eval_node: cfg_eval_node,
            mem_get: cfg_mem_get,
            mem_set: cfg_mem_set,
            evaluations: initial_evaluations,
            max_evaluations,
            break_target: 0,
            break_value: 0.0,
            block_depth: initial_block_depth,
            host_ptr: (&mut host_state as *mut CfgHostState<'_, '_, '_>).cast(),
        };
        let mut out = 0.0_f64;
        let status = unsafe { callback(&mut ctx, &mut out) };
        let vm = host_state.vm;
        // Compiled code writes Temporary Memory in place without raising the
        // high-water mark, so clear all of it before the next callback.
        if vm.temp_fast_enabled {
            vm.temp_high_water = vm.temp_fast.len();
        }
        if status != 0 {
            if let Some(err) = host_state.last_error {
                return Err(err);
            }
            bail!(
                "Sono-GCC callback execution failed or exceeded evaluation limit (status {status}, evals {}/{})",
                ctx.evaluations,
                ctx.max_evaluations
            );
        }
        vm.evaluations = ctx.evaluations;
        vm.sono_gcc_regions_executed += 1;
        if let Some(started) = dispatch_started {
            let elapsed = started.elapsed();
            vm.sono_gcc_region_dispatch_time += elapsed;
            vm.sono_gcc_native_execution_time += elapsed;
        }
        Ok(watch_single(out))
    }

    fn try_sono_gcc_region_compiled(
        &mut self,
        graph: &CompiledWatchGraph,
        index: usize,
        refs: FastReadRefs<'_>,
    ) -> Option<Result<f64>> {
        let is_outermost = self.sono_gcc_active_depth == 0;
        let dispatch_started = (self.profiling && is_outermost).then(std::time::Instant::now);
        // SAFETY: `self.sono_gcc_program` is never mutated or dropped while evaluating
        // a Watch callback; only `set_sono_gcc_program` writes it outside execution.
        let program_ptr = Arc::as_ptr(self.sono_gcc_program.as_ref()?);
        let region = unsafe { &*program_ptr }.region_ref(index)?;
        if !region.is_profitable_vs_eval_compiled() {
            if self.profiling {
                self.sono_gcc_small_region_bypasses[region.size_bucket()] += 1;
            }
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return None;
        }
        let base_depth = self.depth;
        if self
            .evaluations
            .checked_add(region.metrics.evaluations)
            .is_none_or(|total| total > self.max_evaluations)
            || base_depth.saturating_add(region.metrics.max_depth) >= MAX_CALL_DEPTH
        {
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return None;
        }

        self.sono_gcc_active_depth += 1;
        let mut inline_inputs = [0.0_f64; crate::sono_gcc::INLINE_REGION_INPUTS];
        let mut used_overflow = false;
        let cut_count = region.cut_nodes.len();
        let mut overflow_buf = if cut_count > inline_inputs.len() {
            used_overflow = true;
            self.sono_gcc_overflow_input_regions += 1;
            let mut buf = std::mem::take(&mut self.sono_gcc_overflow_inputs);
            buf.clear();
            buf.resize(cut_count, 0.0);
            Some(buf)
        } else {
            None
        };
        let inputs: &mut [f64] = match overflow_buf.as_mut() {
            Some(buf) => buf.as_mut_slice(),
            None => &mut inline_inputs[..cut_count],
        };
        let cut_started = (self.profiling && is_outermost).then(std::time::Instant::now);
        let mut cut_error = None;
        for ((&node, &relative_depth), value) in region
            .cut_nodes
            .iter()
            .zip(&region.cut_depths)
            .zip(inputs.iter_mut())
        {
            self.sono_gcc_vm_to_native_cut_calls += 1;
            if self.profiling {
                if let Some(operation) = self.nodes.get(node).and_then(|node| node.func.as_deref())
                {
                    *self
                        .sono_gcc_cut_operation_counts
                        .entry(operation)
                        .or_default() += 1;
                }
            }
            self.depth = base_depth + relative_depth;
            let result = self.eval_compiled(graph, node, refs);
            self.depth = base_depth;
            match result {
                Ok(result) => *value = result,
                Err(error) => {
                    cut_error = Some(error);
                    break;
                }
            }
        }
        if let Some(started) = cut_started {
            self.sono_gcc_vm_cut_evaluation_time += started.elapsed();
        }
        if let Some(error) = cut_error {
            if used_overflow {
                if let Some(buf) = overflow_buf {
                    self.sono_gcc_overflow_inputs = buf;
                }
            }
            self.sono_gcc_active_depth -= 1;
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return Some(Err(error));
        }

        self.evaluations += region.metrics.compiled_evaluations;
        if self.profiling {
            self.profile_function_dispatches += region.function_dispatch_count;
        }
        self.sono_gcc_regions_executed += 1;
        if self.profiling {
            let bucket = region.size_bucket();
            self.sono_gcc_region_size_executions[bucket] += 1;
            self.sono_gcc_region_size_cut_calls[bucket] += cut_count as u64;
        }
        let native_started = (self.profiling && is_outermost).then(std::time::Instant::now);
        let result = region.run(inputs);
        if let Some(started) = native_started {
            self.sono_gcc_native_execution_time += started.elapsed();
        }
        if used_overflow {
            if let Some(buf) = overflow_buf {
                self.sono_gcc_overflow_inputs = buf;
            }
        }
        self.sono_gcc_active_depth -= 1;
        if let Some(started) = dispatch_started {
            self.sono_gcc_region_dispatch_time += started.elapsed();
        }
        Some(Ok(result))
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
        if let Some(program) = self.sono_gcc_program.as_deref() {
            if program.has_region(index) {
                if let Some(result) = self.try_sono_gcc_region_compiled(graph, index, refs) {
                    return result.map(watch_single);
                }
            }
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
            return Ok(watch_single(self.memory_get_fast(block, slot, refs)));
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
                if count < 2 || count % 2 != 0 {
                    bail!("SwitchWithDefault requires a discriminant, test/consequent pairs, and default");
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
                if count == 0 || count % 2 == 0 {
                    bail!("Switch requires a discriminant and test/consequent pairs");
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
                self.block_depth += 1;
                let loop_depth = self.block_depth;
                let result = (|| -> Result<f64> {
                    loop {
                        if let Some(cond) = condition {
                            if self.eval_compiled_arg(graph, cond, refs)? == 0.0 {
                                return Ok(0.0);
                            }
                        }
                        self.eval_compiled_arg(graph, body, refs)?;
                    }
                })();
                self.block_depth -= 1;
                self.finish_execution_block(loop_depth, result)
            }
            WatchOp::DoWhile => {
                if count != 2 {
                    bail!("DoWhile requires body and test arguments, got {count}");
                }
                self.block_depth += 1;
                let loop_depth = self.block_depth;
                let result = (|| -> Result<f64> {
                    loop {
                        self.eval_compiled_arg(graph, args[0], refs)?;
                        if self.eval_compiled_arg(graph, args[1], refs)? == 0.0 {
                            return Ok(0.0);
                        }
                    }
                })();
                self.block_depth -= 1;
                self.finish_execution_block(loop_depth, result)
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
                let break_count = index_of(self.eval_compiled_arg(graph, args[0], refs)?)?;
                let value = self.eval_compiled_arg(graph, args[1], refs)?;
                if self.block_depth == 0 {
                    bail!("Break executed outside a Block");
                }
                if break_count == 0 || break_count > self.block_depth {
                    bail!(
                        "Break count {break_count} is outside the active block depth {}",
                        self.block_depth
                    );
                }
                self.break_signal = Some((self.block_depth - break_count + 1, value));
                Err(anyhow::Error::new(BreakUnwind))
            }
            WatchOp::Get => {
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let slot = self.eval_compiled_arg(graph, args[1], refs)?;
                let Ok(block) = integer(block, "block id") else {
                    return Ok(0.0);
                };
                let Ok(slot) = index_of(slot) else {
                    return Ok(0.0);
                };
                Ok(self.memory_get_fast(block, slot, refs))
            }
            WatchOp::GetShifted => {
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                let y = self.eval_compiled_arg(graph, args[2], refs)?;
                let stride = self.eval_compiled_arg(graph, args[3], refs)?;
                let Ok(block) = integer(block, "block id") else {
                    return Ok(0.0);
                };
                let Ok(slot) = index_of(shifted_index(x, y, stride)) else {
                    return Ok(0.0);
                };
                Ok(self.memory_get_fast(block, slot, refs))
            }
            WatchOp::Set
            | WatchOp::SetAdd
            | WatchOp::SetSubtract
            | WatchOp::SetMultiply
            | WatchOp::SetDivide
            | WatchOp::SetMod
            | WatchOp::SetRem
            | WatchOp::SetPower => {
                let block = integer(self.eval_compiled_arg(graph, args[0], refs)?, "block id")?;
                let slot =
                    watch_memory_index(block, self.eval_compiled_arg(graph, args[1], refs)?)?;
                let old = if op == WatchOp::Set {
                    None
                } else {
                    Some(slot.map_or(0.0, |s| self.memory_get_fast(block, s, refs)))
                };
                let value = self.eval_compiled_arg(graph, args[2], refs)?;
                let result = if op == WatchOp::Set {
                    value
                } else {
                    let old = old.unwrap_or(0.0);
                    match op {
                        WatchOp::SetAdd => old + value,
                        WatchOp::SetSubtract => old - value,
                        WatchOp::SetMultiply => old * value,
                        WatchOp::SetDivide => old / value,
                        WatchOp::SetMod => mathematical_modulus(old, value)?,
                        WatchOp::SetRem => remainder(old, value),
                        WatchOp::SetPower => old.powf(value),
                        _ => unreachable!(),
                    }
                };
                if let Some(s) = slot {
                    self.memory_set_fast(block, s, result, index)?;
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
                let block = integer(self.eval_compiled_arg(graph, args[0], refs)?, "block id")?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                let y = self.eval_compiled_arg(graph, args[2], refs)?;
                let stride = self.eval_compiled_arg(graph, args[3], refs)?;
                let slot = watch_memory_index(block, shifted_index(x, y, stride))?;
                let old = if op == WatchOp::SetShifted {
                    None
                } else {
                    Some(slot.map_or(0.0, |s| self.memory_get_fast(block, s, refs)))
                };
                let value = self.eval_compiled_arg(graph, args[4], refs)?;
                let result = if op == WatchOp::SetShifted {
                    value
                } else {
                    let old = old.unwrap_or(0.0);
                    match op {
                        WatchOp::SetAddShifted => old + value,
                        WatchOp::SetSubtractShifted => old - value,
                        WatchOp::SetMultiplyShifted => old * value,
                        WatchOp::SetDivideShifted => old / value,
                        WatchOp::SetModShifted => mathematical_modulus(old, value)?,
                        WatchOp::SetRemShifted => remainder(old, value),
                        WatchOp::SetPowerShifted => old.powf(value),
                        _ => unreachable!(),
                    }
                };
                if let Some(s) = slot {
                    self.memory_set_fast(block, s, result, index)?;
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
                let block = integer(self.eval_compiled_arg(graph, args[0], refs)?, "block id")?;
                let slot =
                    watch_memory_index(block, self.eval_compiled_arg(graph, args[1], refs)?)?;
                let old = slot.map_or(0.0, |s| self.memory_get_fast(block, s, refs));
                let new = if matches!(op, WatchOp::IncrementPre | WatchOp::IncrementPost) {
                    old + 1.0
                } else {
                    old - 1.0
                };
                if let Some(s) = slot {
                    self.memory_set_fast(block, s, new, index)?;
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
                    acc = watch_single(acc.powf(v));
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
                    lhs.min(rhs)
                } else {
                    lhs.max(rhs)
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
                        return Ok(0.0);
                    }
                }
                Ok(result)
            }
            WatchOp::Or => {
                if count == 0 {
                    bail!("Or requires at least one argument");
                }
                for &child in args {
                    let value = self.eval_compiled_arg(graph, child, refs)?;
                    if value != 0.0 {
                        return Ok(value);
                    }
                }
                Ok(0.0)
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
                    WatchOp::Sin => v.sin(),
                    WatchOp::Cos => v.cos(),
                    WatchOp::Tan => v.tan(),
                    WatchOp::Arcsin => v.asin(),
                    WatchOp::Arccos => v.acos(),
                    WatchOp::Arctan => v.atan(),
                    WatchOp::Log => v.ln(),
                    WatchOp::EaseInQuad => ease_curve("Quad", "In", v),
                    WatchOp::EaseOutQuad => ease_curve("Quad", "Out", v),
                    WatchOp::EaseInOutQuad => ease_curve("Quad", "InOut", v),
                    WatchOp::EaseOutInQuad => ease_curve("Quad", "OutIn", v),
                    WatchOp::EaseInCubic => ease_curve("Cubic", "In", v),
                    WatchOp::EaseOutCubic => ease_curve("Cubic", "Out", v),
                    WatchOp::EaseInOutCubic => ease_curve("Cubic", "InOut", v),
                    WatchOp::EaseOutInCubic => ease_curve("Cubic", "OutIn", v),
                    _ => unreachable!(),
                })
            }
            WatchOp::Arctan2 => {
                if count != 2 {
                    bail!("Arctan2 requires exactly two arguments");
                }
                let y = self.eval_compiled_arg(graph, args[0], refs)?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                Ok(y.atan2(x))
            }
            WatchOp::Clamp => {
                if count != 3 {
                    bail!("Clamp requires exactly three arguments, got {count}");
                }
                let x = self.eval_compiled_arg(graph, args[0], refs)?;
                let a = self.eval_compiled_arg(graph, args[1], refs)?;
                let b = self.eval_compiled_arg(graph, args[2], refs)?;
                Ok(if x < a {
                    a
                } else if x > b {
                    b
                } else {
                    x
                })
            }
            WatchOp::Lerp | WatchOp::LerpClamped => {
                if count != 3 {
                    bail!("Lerp requires exactly 3 arguments, got {count}");
                }
                let x = self.eval_compiled_arg(graph, args[0], refs)?;
                let a = self.eval_compiled_arg(graph, args[1], refs)?;
                let b = self.eval_compiled_arg(graph, args[2], refs)?;
                let t = if op == WatchOp::LerpClamped {
                    b.clamp(0.0, 1.0)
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
                    t.clamp(0.0, 1.0)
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
                let t = if op == WatchOp::RemapClamped {
                    t.clamp(0.0, 1.0)
                } else {
                    t
                };
                Ok(single_add(
                    to_min,
                    single_multiply(single_subtract(to_max, to_min), t),
                ))
            }
            WatchOp::HasSkinSprite | WatchOp::HasEffectClip | WatchOp::HasParticleEffect => {
                if count != 1 {
                    bail!("Has* requires exactly one argument, got {count}");
                }
                let resource =
                    integer(self.eval_compiled_arg(graph, args[0], refs)?, "resource id")?;
                let exists = match op {
                    WatchOp::HasSkinSprite => u32::try_from(resource)
                        .is_ok_and(|id| self.context.skin_sprites.contains(&id)),
                    WatchOp::HasEffectClip => u32::try_from(resource)
                        .is_ok_and(|id| self.context.effect_clips.contains(&id)),
                    _ => u32::try_from(resource)
                        .is_ok_and(|id| self.context.particle_effects.contains(&id)),
                };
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
                if count != 11 && count != 14 {
                    bail!("Draw requires 11 or 14 arguments, got {count}");
                }
                let mut vals = [0.0_f64; 14];
                for (i, &child) in args.iter().enumerate() {
                    vals[i] = self.eval_compiled_arg(graph, child, refs)?;
                }
                self.push_draw(&vals, count, index)
            }
            WatchOp::Const | WatchOp::GetConst | WatchOp::SetConst | WatchOp::Generic => {
                self.eval(index)
            }
        }
    }
}

#[cfg(test)]
#[path = "legacy_memory_oracle.rs"]
mod legacy_memory_oracle;

#[cfg(test)]
#[path = "runtime/tests.rs"]
mod tests;
