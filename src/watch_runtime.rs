//! Generic host for Sonolus WatchData entities.

#[path = "watch_runtime/bindings.rs"]
mod bindings;
// Native offline seeking keeps its own cache; only the browser renderer uses this store.
#[allow(dead_code)]
#[path = "watch_runtime/checkpoint.rs"]
pub(crate) mod checkpoint;
#[cfg(test)]
#[path = "watch_runtime/checkpoint_tests.rs"]
mod checkpoint_tests;
#[path = "watch_runtime/parallel.rs"]
mod parallel;
#[path = "watch_runtime/profile.rs"]
mod profile;
#[path = "watch_runtime/replay.rs"]
mod replay;
#[cfg(test)]
#[path = "watch_runtime/tests.rs"]
mod tests;

use bindings::*;
use parallel::*;
pub use profile::FrameRuntimeProfile;
use profile::{record_sono_gcc_callback_profile, SonoGccCallbackMetrics};
pub use replay::WatchReplayStreams;
#[cfg(test)]
use replay::{checked_replay_entry_total, MAX_REPLAY_STREAM_ENTRIES};

use crate::{
    formats::LevelData,
    runtime::{
        AudioEffectEvent, DebugEvent, DestroyedParticleEffect, DisplayList, Memory,
        ParticleEffectEvent, ScheduledEffect, ScheduledLifeChange, ScheduledLoopedEffect,
        ScheduledLoopedEffectStop, VmContext, WatchCompatibilityPolicy, WatchVm,
    },
    sono_gcc::{PendingProgram, SonoGccCompileResult, SonoGccProgram, WatchExecutionMode},
    watch::{WatchArchetype, WatchData},
};
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchHostPhase {
    Preparing,
    Compiling,
}

pub trait WatchHostControl: Send + Sync {
    fn check_cancelled(&self) -> anyhow::Result<()>;
    fn is_cancelled(&self) -> bool;
    fn report_phase(&self, _phase: WatchHostPhase) {}
    fn log(&self, _message: String) {}
    fn log_once(&self, _key: String, _message: String) -> bool {
        false
    }
    fn logged_once_messages(&self) -> Vec<String> {
        Vec::new()
    }
}

#[derive(Default)]
pub struct NoopWatchHostControl;

impl WatchHostControl for NoopWatchHostControl {
    fn check_cancelled(&self) -> anyhow::Result<()> {
        Ok(())
    }

    fn is_cancelled(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Default)]
pub struct WatchCompileMetrics {
    pub cache_state: String,
    pub cache_lookup_ms: f64,
    pub compilation_ms: f64,
    pub native_load_ms: f64,
    pub graph_identity_ms: f64,
    pub disk_validation_ms: f64,
    pub metadata_reconstruction_ms: f64,
    pub cache_write_ms: f64,
}

const ENTITY_MEMORY: i64 = 4000;
const ENTITY_DATA: i64 = 4001;
const ENTITY_SHARED_MEMORY: i64 = 4002;
const LEGACY_ENTITY_MEMORY_LENGTH: usize = crate::watch::DEFAULT_ENTITY_MEMORY_LENGTH as usize;
const LEGACY_ENTITY_DATA_LENGTH: usize = crate::watch::DEFAULT_ENTITY_DATA_LENGTH as usize;
const TEMPORARY_MEMORY: i64 = 10000;
const RUNTIME_UPDATE: i64 = 1001;
const RUNTIME_SKIN_TRANSFORM: i64 = 1002;
const RUNTIME_PARTICLE_TRANSFORM: i64 = 1003;
// Official Runtime UI Configuration block (wiki: `RuntimeUIConfigurationId = 1006`).
const RUNTIME_UI_CONFIGURATION: i64 = 1006;
const RUNTIME_ENVIRONMENT: i64 = 1000;
// Runtime Environment indices for the safe area (Sonolus watch-blocks spec).
/// Runtime Environment index 4: "Replay: 1 = Yes, 0 = No" (official wiki). Written
/// only when Replay Data is attached; without replay the index is left untouched.
const RUNTIME_ENVIRONMENT_REPLAY: usize = 4;
const SAFE_AREA_X_MIN: usize = 5;
const SAFE_AREA_X_MAX: usize = 6;
const SAFE_AREA_Y_MIN: usize = 7;
const SAFE_AREA_Y_MAX: usize = 8;
const LEVEL_OPTION: i64 = 2002;
// The VM cap is host safety machinery. Keep its old floor, scale callbacks that
// walk level data, and retain a hard ceiling for unusually large inputs.
const MIN_CALLBACK_EVALUATIONS: usize = 5_000_000;
const EVALUATIONS_PER_LEVEL_ENTITY: usize = 4_096;
const MAX_CALLBACK_EVALUATIONS: usize = 50_000_000;
/// Renderer safeguard for the dense entity-data/shared-memory tables (and the
/// retained entity-data row copies). This is not a Sonolus protocol limit.
const MAX_WATCH_ENTITY_STORAGE_BYTES: usize = 256 * 1024 * 1024;

fn checked_watch_memory_lengths(
    watch: &WatchData,
    level_entity_count: usize,
) -> Result<(usize, usize, usize, usize, usize)> {
    let entity_memory = usize::try_from(watch.entity_memory_length)
        .context("EngineWatchData entityMemoryLength must be nonnegative")?;
    let entity_data = usize::try_from(watch.entity_data_length)
        .context("EngineWatchData entityDataLength must be nonnegative")?;
    let entity_shared_memory = usize::try_from(watch.entity_shared_memory_length)
        .context("EngineWatchData entitySharedMemoryLength must be nonnegative")?;
    let entity_data_slots = level_entity_count
        .checked_mul(entity_data)
        .context("EngineWatchData entityDataLength allocation size overflowed")?;
    let entity_shared_memory_slots = level_entity_count
        .checked_mul(entity_shared_memory)
        .context("EngineWatchData entitySharedMemoryLength allocation size overflowed")?;
    let total_slots = entity_data_slots
        .checked_mul(2)
        .and_then(|slots| slots.checked_add(entity_shared_memory_slots))
        .context("EngineWatchData entity memory allocation size overflowed")?;
    let total_bytes = total_slots
        .checked_mul(std::mem::size_of::<f64>())
        .context("EngineWatchData entity memory byte size overflowed")?;
    if total_bytes > MAX_WATCH_ENTITY_STORAGE_BYTES {
        bail!(
            "EngineWatchData entity memory requires {total_bytes} bytes, exceeding the renderer's {} MiB safety limit",
            MAX_WATCH_ENTITY_STORAGE_BYTES / (1024 * 1024)
        );
    }
    Ok((
        entity_memory,
        entity_data,
        entity_shared_memory,
        entity_data_slots,
        entity_shared_memory_slots,
    ))
}

fn zeroed_watch_values(length: usize, label: &str) -> Result<Vec<f64>> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(length)
        .with_context(|| format!("allocating {length} values for {label}"))?;
    values.resize(length, 0.0);
    Ok(values)
}

fn watch_graph_uses_extended(nodes: &[crate::watch::EngineNode]) -> bool {
    crate::experimental_vm::graph_uses_implemented_experimental(
        nodes.iter().filter_map(|node| node.func.as_deref()),
    )
}

fn callback_evaluation_limit(level_entity_count: usize, stage: LifecycleStage) -> usize {
    // Setup runs once and may sort or link the whole level, so its work grows
    // faster than the entity count.
    if stage == LifecycleStage::Preprocess {
        return crate::runtime::MAX_PREPROCESS_EVALUATIONS;
    }
    MIN_CALLBACK_EVALUATIONS
        .max(level_entity_count.saturating_mul(EVALUATIONS_PER_LEVEL_ENTITY))
        .min(MAX_CALLBACK_EVALUATIONS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LifecycleStage {
    Preprocess,
    SpawnTime,
    DespawnTime,
    UpdateSpawn,
    Initialize,
    UpdateSequential,
    UpdateParallel,
    Terminate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallbackRecord {
    pub entity_id: Option<usize>,
    pub archetype: String,
    pub stage: LifecycleStage,
    pub node: usize,
}

#[derive(Debug, Clone)]
pub struct WatchEntity {
    pub id: usize,
    pub archetype_index: usize,
    pub archetype: String,
    pub level_entity_index: Option<usize>,
    pub name: Option<String>,
    pub spawned: bool,
    pub has_entity_data: bool,
    pub has_shared_memory: bool,
    pub entity_data: Vec<f64>,
    pub memory: Memory,
    pub shared_memory: Memory,
    pub schedule: Option<(f64, f64)>,
    pub active: bool,
    pub initialized: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FrameReport {
    pub timeline: Option<f64>,
    /// Runtime Update block values: current time, delta time, scaled time, reserved slot.
    pub runtime_update: [f64; 4],
    /// Runtime Update block after callbacks have completed for this frame.
    pub runtime_update_after_callbacks: [f64; 4],
    pub timescale: f64,
    pub runtime_entity_count: usize,
    pub active_entity_count: usize,
    pub callbacks: Vec<CallbackRecord>,
    /// Total callback invocations (zero-alloc count even when `callback_log` is omitted).
    pub callback_invocations: usize,
    pub spawned: Vec<usize>,
    pub display_list: DisplayList,
    /// All life changes scheduled during preprocessing, retained across frame
    /// evaluation and backward/forward seeks.
    pub scheduled_life_changes: Vec<ScheduledLifeChange>,
    pub scheduled_effects: Vec<ScheduledEffect>,
    pub scheduled_looped_effects: Vec<ScheduledLoopedEffect>,
    pub scheduled_looped_effect_stops: Vec<ScheduledLoopedEffectStop>,
    pub audio_events: Vec<AudioEffectEvent>,
    pub destroyed_particle_effects: Vec<DestroyedParticleEffect>,
    pub particle_events: Vec<ParticleEffectEvent>,
    pub debug_events: Vec<DebugEvent>,
    pub function_counts: BTreeMap<String, u64>,
    pub skin_checks: Vec<(i64, bool)>,
    pub vm_evaluations: u64,
    pub spawn_requests_produced: u64,
    pub runtime_background_quad: [f64; 8],
    /// Runtime Skin Transform matrix as seen after this frame's callbacks.
    pub runtime_skin_transform: [f64; 16],
    /// Runtime Particle Transform matrix as seen after this frame's callbacks.
    pub runtime_particle_transform: [f64; 16],
    #[serde(skip)]
    pub runtime_profile: FrameRuntimeProfile,
}

#[derive(Debug, Clone, Copy)]
pub struct WatchDiagnosticTarget {
    pub entity_id: usize,
    pub stage: LifecycleStage,
    pub event_capacity: usize,
}

/// Status and timings of the last Sono-GCC program a session received, for a
/// caller that created the session before the program was ready.
pub(crate) type CompileReport = std::sync::Mutex<Option<(String, Option<WatchCompileMetrics>)>>;

/// When a Sono-GCC program is compiled, relative to the frames that use it.
#[derive(Clone, Copy)]
enum CompilePolicy {
    /// Before returning.
    Blocking,
    /// On another thread, switching between frames.
    Background,
    /// By someone else; switch between frames once it is cached.
    Precompiled,
}

/// Watch host. Level entities are kept in source order; callback `order` only
/// changes the order within a lifecycle system and ties preserve source order.
pub struct WatchRuntime<'a> {
    host_control: Arc<dyn WatchHostControl>,
    watch: Cow<'a, WatchData>,
    level_entity_count: usize,
    compiled_graph: Arc<crate::runtime::CompiledWatchGraph>,
    temp_scratch: (Vec<f64>, usize),
    compatibility_callback_evaluation_cap: Option<usize>,
    compatibility_runtime_entity_cap: Option<usize>,
    archetype_defs: Vec<WatchArchetype>,
    archetypes: BTreeMap<String, usize>,
    pub entities: Vec<WatchEntity>,
    pub global_memory: Memory,
    pending: Vec<usize>,
    schedules_dirty: bool,
    active_entity_ids: BTreeSet<usize>,
    active_update_sequential: Vec<usize>,
    active_update_parallel: Vec<usize>,
    preprocessed: bool,
    pub context: VmContext,
    pub callback_log: Vec<CallbackRecord>,
    callback_invocations: usize,
    frame_display_list: DisplayList,
    scheduled_life_changes: Vec<ScheduledLifeChange>,
    frame_scheduled_effects: Vec<ScheduledEffect>,
    frame_scheduled_looped_effects: Vec<ScheduledLoopedEffect>,
    frame_scheduled_looped_effect_stops: Vec<ScheduledLoopedEffectStop>,
    frame_audio_events: Vec<AudioEffectEvent>,
    frame_destroyed_particle_effects: Vec<DestroyedParticleEffect>,
    frame_particle_events: Vec<ParticleEffectEvent>,
    frame_debug_events: Vec<DebugEvent>,
    frame_function_counts: BTreeMap<String, u64>,
    frame_skin_checks: Vec<(i64, bool)>,
    last_frame_time: Option<f64>,
    frame_vm_evaluations: u64,
    frame_spawn_requests: u64,
    diagnostic_target: Option<WatchDiagnosticTarget>,
    trace_draws: bool,
    profiling: bool,
    collect_vm_accounting: bool,
    execution_mode: WatchExecutionMode,
    runtime_mode: crate::experimental_vm::RuntimeMode,
    experimental_gui_enabled: bool,
    experimental_memory: Option<Box<crate::experimental_vm::ExperimentalMemory>>,
    parallel_updates_enabled: bool,
    parallel_worker_count: Option<usize>,
    parallel_workers: Option<ParallelWorkerPool>,
    ordered_parallel_callbacks: BTreeMap<(LifecycleStage, usize), bool>,
    sono_gcc_program: Option<Arc<SonoGccProgram>>,
    sono_gcc_compile_error: Option<String>,
    sono_gcc_pending: Option<PendingProgram>,
    sono_gcc_report: Arc<CompileReport>,
    sono_gcc_compile_time: Duration,
    sono_gcc_native_load_time: Duration,
    sono_gcc_cache_lookup_time: Duration,
    sono_gcc_graph_identity_time: Duration,
    sono_gcc_disk_validation_time: Duration,
    sono_gcc_metadata_reconstruction_time: Duration,
    sono_gcc_cache_write_time: Duration,
    sono_gcc_cache_key: Option<String>,
    sono_gcc_cache_hit: crate::sono_gcc::CacheHit,
    sono_gcc_cache_write_error: Option<String>,
    sono_gcc_graph_nodes: usize,
    sono_gcc_compiled_operations: u64,
    sono_gcc_eligible_operations: u64,
    sono_gcc_execution_reported: bool,
    frame_profile: FrameRuntimeProfile,
    /// Unique per runtime instance; checkpoints restore only into their origin.
    runtime_instance_id: u64,
    /// Bumped by every runtime-affecting configuration or resource change.
    config_epoch: u64,
}

/// Source of unique [`WatchRuntime`] instance identities.
static NEXT_RUNTIME_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

/// Deterministic snapshot of all mutable Watch runtime state at a frame boundary.
/// Enables exact backward/forward seeking from a cached checkpoint without
/// re-simulating from frame 0.
#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct WatchRuntimeCheckpoint {
    runtime_instance_id: u64,
    config_epoch: u64,
    /// Byte-accounting hint only: declared entity memory length.
    entity_memory_length_hint: usize,
    entities: Vec<WatchEntity>,
    global_memory: Memory,
    pending: Vec<usize>,
    schedules_dirty: bool,
    active_entity_ids: BTreeSet<usize>,
    active_update_sequential: Vec<usize>,
    active_update_parallel: Vec<usize>,
    preprocessed: bool,
    scheduled_life_changes: Vec<ScheduledLifeChange>,
    last_frame_time: Option<f64>,
    callback_log: Vec<CallbackRecord>,
    ctx_time: f64,
    ctx_beat: f64,
    ctx_timescale: f64,
    ctx_starting_time: f64,
    ctx_starting_beat: f64,
    runtime_background: [f64; 8],
    particle_instances: crate::runtime::ParticleEffectState,
    streams: BTreeMap<(i64, i64), Vec<(f64, f64)>>,
    stream_entry_count: usize,
    random_state: u64,
    entity_data_array: Vec<f64>,
    entity_shared_memory_array: Vec<f64>,
    entity_info_array: Vec<f64>,
    memory_write_origins: BTreeMap<(Option<usize>, i64, usize), crate::runtime::MemoryWriteOrigin>,
    /// Per-callback context scalars. They are idle at frame boundaries, but
    /// are captured so restore reproduces the exact context object.
    callback_name: Option<String>,
    entity_archetype: Option<String>,
    callback_node: Option<usize>,
    lifecycle_stage: Option<u8>,
    entity_id: Option<usize>,
    entity_info: Option<[f64; 3]>,
    has_entity_data: bool,
    has_entity_shared_memory: bool,
    entity_data_array_writable: bool,
    experimental_memory: Option<crate::experimental_vm::ExperimentalSnapshot>,
}

impl WatchRuntime<'static> {
    #[allow(dead_code)]
    pub fn new_owned(watch: WatchData, level: &LevelData) -> Result<Self> {
        Self::new_with_watch(Cow::Owned(watch), level)
    }
}

impl<'a> WatchRuntime<'a> {
    /// Identity of this runtime instance and its current configuration epoch.
    /// Checkpoints restore only when both still match.
    #[allow(dead_code)]
    pub(crate) fn checkpoint_identity(&self) -> (u64, u64) {
        (self.runtime_instance_id, self.config_epoch)
    }

    /// Mark every runtime-affecting configuration or resource change so that
    /// checkpoints captured earlier can no longer be restored.
    fn bump_config_epoch(&mut self) {
        self.config_epoch = self.config_epoch.wrapping_add(1);
    }

    #[allow(dead_code)]
    pub(crate) fn capture_checkpoint(&self) -> Result<WatchRuntimeCheckpoint> {
        let runtime_background = *self
            .context
            .runtime_background
            .read()
            .map_err(|_| anyhow::anyhow!("runtime background lock was poisoned"))?;
        let particle_instances = self
            .context
            .particle_instances
            .read()
            .map_err(|_| anyhow::anyhow!("particle instance lock was poisoned"))?
            .clone();
        let streams = self
            .context
            .streams
            .read()
            .map_err(|_| anyhow::anyhow!("stream store lock was poisoned"))?
            .clone();
        let entity_data_array = self
            .context
            .entity_data_array
            .read()
            .map_err(|_| anyhow::anyhow!("Entity Data Array lock was poisoned"))?
            .clone();
        let entity_shared_memory_array = self
            .context
            .entity_shared_memory_array
            .read()
            .map_err(|_| anyhow::anyhow!("Entity Shared Memory Array lock was poisoned"))?
            .clone();
        let entity_info_array = self
            .context
            .entity_info_array
            .read()
            .map_err(|_| anyhow::anyhow!("Entity Info Array lock was poisoned"))?
            .clone();
        let memory_write_origins = self
            .context
            .memory_write_origins
            .read()
            .map_err(|_| anyhow::anyhow!("memory write origin lock was poisoned"))?
            .clone();
        Ok(WatchRuntimeCheckpoint {
            runtime_instance_id: self.runtime_instance_id,
            config_epoch: self.config_epoch,
            entity_memory_length_hint: self.context.entity_memory_length.unwrap_or(0),
            entities: self.entities.clone(),
            global_memory: self.global_memory.clone(),
            pending: self.pending.clone(),
            schedules_dirty: self.schedules_dirty,
            active_entity_ids: self.active_entity_ids.clone(),
            active_update_sequential: self.active_update_sequential.clone(),
            active_update_parallel: self.active_update_parallel.clone(),
            preprocessed: self.preprocessed,
            scheduled_life_changes: self.scheduled_life_changes.clone(),
            last_frame_time: self.last_frame_time,
            callback_log: self.callback_log.clone(),
            ctx_time: self.context.time,
            ctx_beat: self.context.beat,
            ctx_timescale: self.context.timescale,
            ctx_starting_time: self.context.starting_time,
            ctx_starting_beat: self.context.starting_beat,
            runtime_background,
            particle_instances,
            streams,
            stream_entry_count: self
                .context
                .stream_entry_count
                .load(std::sync::atomic::Ordering::SeqCst),
            random_state: self
                .context
                .random_state
                .load(std::sync::atomic::Ordering::SeqCst),
            entity_data_array,
            entity_shared_memory_array,
            entity_info_array,
            memory_write_origins,
            callback_name: self.context.callback_name.clone(),
            entity_archetype: self.context.entity_archetype.clone(),
            callback_node: self.context.callback_node,
            lifecycle_stage: self.context.lifecycle_stage,
            entity_id: self.context.entity_id,
            entity_info: self.context.entity_info,
            has_entity_data: self.context.has_entity_data,
            has_entity_shared_memory: self.context.has_entity_shared_memory,
            entity_data_array_writable: self.context.entity_data_array_writable,
            experimental_memory: self
                .experimental_memory
                .as_deref()
                .map(|mem| mem.checkpoint()),
        })
    }

    /// Restore a checkpoint captured by this runtime instance. Seeking must use
    /// [`Self::restore_seek_checkpoint`], which also enforces the epoch.
    /// Restore for playback seeking. Refuses checkpoints captured before any
    /// runtime-affecting configuration or resource change.
    #[allow(dead_code)]
    pub(crate) fn restore_seek_checkpoint(&mut self, cp: &WatchRuntimeCheckpoint) -> Result<()> {
        if cp.config_epoch != self.config_epoch {
            bail!("Watch checkpoint was captured before a runtime configuration change");
        }
        self.restore_checkpoint(cp)
    }

    #[allow(dead_code)]
    pub(crate) fn restore_checkpoint(&mut self, cp: &WatchRuntimeCheckpoint) -> Result<()> {
        if cp.runtime_instance_id != self.runtime_instance_id {
            bail!("Watch checkpoint belongs to a different runtime instance");
        }
        self.entities = cp.entities.clone();
        self.global_memory = cp.global_memory.clone();
        self.pending = cp.pending.clone();
        self.schedules_dirty = cp.schedules_dirty;
        self.active_entity_ids = cp.active_entity_ids.clone();
        self.active_update_sequential = cp.active_update_sequential.clone();
        self.active_update_parallel = cp.active_update_parallel.clone();
        self.preprocessed = cp.preprocessed;
        self.scheduled_life_changes = cp.scheduled_life_changes.clone();
        self.last_frame_time = cp.last_frame_time;
        self.callback_log = cp.callback_log.clone();
        self.context.time = cp.ctx_time;
        self.context.beat = cp.ctx_beat;
        self.context.timescale = cp.ctx_timescale;
        self.context.starting_time = cp.ctx_starting_time;
        self.context.starting_beat = cp.ctx_starting_beat;
        *self
            .context
            .runtime_background
            .write()
            .map_err(|_| anyhow::anyhow!("runtime background lock was poisoned"))? =
            cp.runtime_background;
        *self
            .context
            .particle_instances
            .write()
            .map_err(|_| anyhow::anyhow!("particle instance lock was poisoned"))? =
            cp.particle_instances.clone();
        *self
            .context
            .streams
            .write()
            .map_err(|_| anyhow::anyhow!("stream store lock was poisoned"))? = cp.streams.clone();
        self.context
            .stream_entry_count
            .store(cp.stream_entry_count, std::sync::atomic::Ordering::SeqCst);
        self.context
            .random_state
            .store(cp.random_state, std::sync::atomic::Ordering::SeqCst);
        *self
            .context
            .entity_data_array
            .write()
            .map_err(|_| anyhow::anyhow!("Entity Data Array lock was poisoned"))? =
            cp.entity_data_array.clone();
        *self
            .context
            .entity_shared_memory_array
            .write()
            .map_err(|_| anyhow::anyhow!("Entity Shared Memory Array lock was poisoned"))? =
            cp.entity_shared_memory_array.clone();
        *self
            .context
            .entity_info_array
            .write()
            .map_err(|_| anyhow::anyhow!("Entity Info Array lock was poisoned"))? =
            cp.entity_info_array.clone();
        *self
            .context
            .memory_write_origins
            .write()
            .map_err(|_| anyhow::anyhow!("memory write origin lock was poisoned"))? =
            cp.memory_write_origins.clone();
        self.context.callback_name = cp.callback_name.clone();
        self.context.entity_archetype = cp.entity_archetype.clone();
        self.context.callback_node = cp.callback_node;
        self.context.lifecycle_stage = cp.lifecycle_stage;
        self.context.entity_id = cp.entity_id;
        self.context.entity_info = cp.entity_info;
        self.context.has_entity_data = cp.has_entity_data;
        self.context.has_entity_shared_memory = cp.has_entity_shared_memory;
        self.context.entity_data_array_writable = cp.entity_data_array_writable;
        match &cp.experimental_memory {
            Some(snapshot) => {
                let mem = self.experimental_memory.get_or_insert_with(|| {
                    Box::new(crate::experimental_vm::ExperimentalMemory::default())
                });
                mem.restore(snapshot.clone());
            }
            None => {
                self.experimental_memory = None;
            }
        }
        Ok(())
    }

    /// Attach optional replay streams before preprocessing or executing any
    /// callback. The replay payload only supplies immutable stream input;
    /// replay absence leaves the normal Watch context unchanged.
    pub fn set_replay_streams(&mut self, streams: WatchReplayStreams) -> Result<()> {
        self.bump_config_epoch();
        if self.preprocessed || self.last_frame_time.is_some() {
            bail!("Replay Data must be attached before Watch preprocessing or execution");
        }
        let streams = streams.into_vm_stream_map();
        let entry_count = streams.values().map(Vec::len).sum::<usize>();
        if entry_count > crate::runtime::MAX_RUNTIME_STREAM_ENTRIES {
            bail!(
                "Replay Data exceeds the {}-entry Watch stream limit",
                crate::runtime::MAX_RUNTIME_STREAM_ENTRIES
            );
        }
        self.context
            .stream_entry_count
            .store(entry_count, Ordering::Relaxed);
        self.context.streams = Arc::new(std::sync::RwLock::new(streams));
        // A Replay Data resource makes this a replay session for the engine.
        self.global_memory
            .set(RUNTIME_ENVIRONMENT, RUNTIME_ENVIRONMENT_REPLAY, 1.0);
        Ok(())
    }

    /// Select whether underspecified operations use the renderer's documented
    /// approximation or fail before evaluating the operation's arguments.
    pub fn set_compatibility_policy(&mut self, policy: WatchCompatibilityPolicy) {
        self.bump_config_epoch();
        self.context.compatibility_policy = policy;
    }

    /// Set the deterministic random stream seed before any Watch callback.
    pub fn set_random_seed(&mut self, seed: u64) -> Result<()> {
        self.bump_config_epoch();
        if self.preprocessed || self.last_frame_time.is_some() {
            bail!("Watch random seed must be set before preprocessing or execution");
        }
        self.context.random_state = Arc::new(AtomicU64::new(seed));
        Ok(())
    }

    /// Decode and attach an official gzip-compressed Replay Data JSON resource.
    pub fn set_replay_data_gzip(&mut self, data: &[u8]) -> Result<()> {
        self.set_replay_streams(WatchReplayStreams::from_gzip_json(data)?)
    }

    /// Apply extra work/entity caps for the opt-in compatibility probe. Normal
    /// rendering keeps its existing limits and behavior.
    #[allow(dead_code)]
    pub(crate) fn set_compatibility_safety_limits(
        &mut self,
        callback_evaluation_cap: usize,
        runtime_entity_cap: usize,
    ) {
        self.bump_config_epoch();
        self.compatibility_callback_evaluation_cap = Some(callback_evaluation_cap.max(1));
        self.compatibility_runtime_entity_cap = Some(runtime_entity_cap.max(self.entities.len()));
    }

    fn callback_evaluation_limit(&self, stage: LifecycleStage) -> usize {
        let limit = callback_evaluation_limit(self.level_entity_count, stage);
        self.compatibility_callback_evaluation_cap
            .map_or(limit, |cap| limit.min(cap))
    }

    #[allow(dead_code)]
    pub fn set_host_control(&mut self, control: Arc<dyn WatchHostControl>) {
        self.host_control = control;
        if self.execution_mode == WatchExecutionMode::SonoGcc {
            self.host_control.log(self.execution_mode_status());
        }
    }

    fn report_compatibility_warnings(&self, warnings: BTreeMap<String, String>) {
        for (family, warning) in warnings {
            self.host_control
                .log_once(format!("watch-compatibility-{family}"), warning);
        }
    }

    pub fn compatibility_warnings(&self) -> Vec<String> {
        self.host_control.logged_once_messages()
    }

    pub fn set_execution_mode(&mut self, mode: WatchExecutionMode) {
        self.bump_config_epoch();
        self.apply_execution_mode(mode, CompilePolicy::Blocking);
    }

    pub fn runtime_mode(&self) -> crate::experimental_vm::RuntimeMode {
        self.runtime_mode
    }

    pub fn experimental_memory(&self) -> Option<&crate::experimental_vm::ExperimentalMemory> {
        self.experimental_memory.as_deref()
    }

    pub fn experimental_memory_mut(
        &mut self,
    ) -> Option<&mut crate::experimental_vm::ExperimentalMemory> {
        self.experimental_memory.as_deref_mut()
    }

    /// Enables or disables experimental VM mode (GUI toggle). When disabled,
    /// the runtime always stays in [`crate::experimental_vm::RuntimeMode::Strict`].
    pub fn set_experimental_mode_enabled(&mut self, gui_enabled: bool) {
        self.bump_config_epoch();
        self.set_experimental_mode_enabled_with_env(
            gui_enabled,
            crate::experimental_vm::env_overrides_enabled(),
        );
    }

    pub(crate) fn set_experimental_mode_enabled_with_env(
        &mut self,
        gui_enabled: bool,
        env_overrides_enabled: bool,
    ) {
        self.bump_config_epoch();
        self.experimental_gui_enabled = gui_enabled;
        let graph_uses_extended = if gui_enabled && !env_overrides_enabled {
            watch_graph_uses_extended(&self.watch.nodes)
        } else {
            false
        };
        self.runtime_mode = crate::experimental_vm::resolve_runtime_mode(
            gui_enabled,
            env_overrides_enabled,
            graph_uses_extended,
        );
        let fp64 = self.runtime_mode.uses_fp64_memory();
        self.global_memory.set_fp64_mode(fp64);
        for entity in &mut self.entities {
            entity.memory.set_fp64_mode(fp64);
        }
        if self.runtime_mode != crate::experimental_vm::RuntimeMode::Strict {
            if self.experimental_memory.is_none() {
                self.experimental_memory = Some(Box::new(
                    crate::experimental_vm::ExperimentalMemory::default(),
                ));
            }
            if self.execution_mode != WatchExecutionMode::Interpreter {
                self.set_execution_mode_with_compile_policy(WatchExecutionMode::Interpreter, false);
            }
        } else {
            self.experimental_memory = None;
        }
    }

    /// Configure UpdateParallel execution. `worker_count = None` uses the
    /// machine's available parallelism. Disabling it keeps the legacy ordered
    /// callback path and never creates a worker pool.
    pub fn set_parallel_updates(
        &mut self,
        enabled: bool,
        worker_count: Option<usize>,
    ) -> Result<()> {
        self.bump_config_epoch();
        if worker_count.is_some_and(|count| !(1..=256).contains(&count)) {
            bail!("Watch worker count must be in 1..=256");
        }
        if self.parallel_updates_enabled != enabled || self.parallel_worker_count != worker_count {
            self.parallel_workers = None;
        }
        self.parallel_updates_enabled = enabled;
        self.parallel_worker_count = worker_count;
        Ok(())
    }

    pub fn parallel_updates_status(&self) -> String {
        if !self.parallel_updates_enabled {
            "ordered single-threaded Watch execution selected".to_owned()
        } else {
            let workers = self.parallel_worker_count.map_or_else(
                || "automatic worker count".to_owned(),
                |count| format!("{count} Watch workers"),
            );
            format!("parallel Watch UpdateParallel enabled ({workers})")
        }
    }

    /// `compile_on_demand`: compile on another thread and switch to the program
    /// between frames. Otherwise only use one that is precompiled elsewhere.
    pub(crate) fn set_execution_mode_with_compile_policy(
        &mut self,
        mode: WatchExecutionMode,
        compile_on_demand: bool,
    ) {
        let policy = if compile_on_demand {
            CompilePolicy::Background
        } else {
            CompilePolicy::Precompiled
        };
        self.apply_execution_mode(mode, policy);
    }

    fn apply_execution_mode(&mut self, mode: WatchExecutionMode, policy: CompilePolicy) {
        self.bump_config_epoch();
        let mode = if self.runtime_mode != crate::experimental_vm::RuntimeMode::Strict {
            WatchExecutionMode::Interpreter
        } else {
            mode
        };
        let settled = match policy {
            CompilePolicy::Blocking => self.sono_gcc_program.is_some(),
            CompilePolicy::Background => {
                self.sono_gcc_program.is_some() || self.sono_gcc_pending.is_some()
            }
            CompilePolicy::Precompiled => self.sono_gcc_pending.is_none(),
        };
        if self.execution_mode == mode && (mode == WatchExecutionMode::Interpreter || settled) {
            return;
        }
        self.execution_mode = mode;
        self.sono_gcc_program = None;
        self.sono_gcc_compile_error = None;
        self.sono_gcc_pending = None;
        self.sono_gcc_compile_time = Duration::ZERO;
        self.sono_gcc_native_load_time = Duration::ZERO;
        self.sono_gcc_cache_lookup_time = Duration::ZERO;
        self.sono_gcc_graph_identity_time = Duration::ZERO;
        self.sono_gcc_disk_validation_time = Duration::ZERO;
        self.sono_gcc_metadata_reconstruction_time = Duration::ZERO;
        self.sono_gcc_cache_write_time = Duration::ZERO;
        self.sono_gcc_cache_key = None;
        self.sono_gcc_cache_hit = crate::sono_gcc::CacheHit::None;
        self.sono_gcc_cache_write_error = None;
        self.sono_gcc_graph_nodes = 0;
        self.sono_gcc_compiled_operations = 0;
        self.sono_gcc_eligible_operations = 0;
        if mode == WatchExecutionMode::SonoGcc {
            if self.context.execution_trace.is_some() || self.trace_draws {
                self.sono_gcc_compile_error = Some(
                    "Watch tracing requires interpreter execution to preserve node diagnostics"
                        .to_owned(),
                );
            } else {
                match policy {
                    CompilePolicy::Blocking => {
                        let control = self.host_control.clone();
                        let result = SonoGccProgram::compile_cached_detailed_with_progress(
                            &self.watch,
                            move || control.report_phase(WatchHostPhase::Compiling),
                        );
                        self.host_control.report_phase(WatchHostPhase::Preparing);
                        self.install_compiled(result.map_err(|error| format!("{error:#}")));
                    }
                    CompilePolicy::Background => match PendingProgram::start(&self.watch) {
                        Ok(pending) => {
                            self.sono_gcc_pending = Some(pending);
                            self.adopt_compiled_program();
                        }
                        Err(error) => self.sono_gcc_compile_error = Some(format!("{error:#}")),
                    },
                    CompilePolicy::Precompiled => {
                        match SonoGccProgram::compile_if_process_cached(&self.watch) {
                            Ok(Some(result)) => self.install_compiled(Ok(result)),
                            Ok(None) => match SonoGccProgram::cache_key(&self.watch) {
                                Ok(key) => {
                                    self.sono_gcc_pending = Some(PendingProgram::Precompiling(key))
                                }
                                Err(error) => {
                                    self.sono_gcc_compile_error = Some(format!("{error:#}"))
                                }
                            },
                            Err(error) => self.sono_gcc_compile_error = Some(format!("{error:#}")),
                        }
                    }
                }
            }
            self.host_control.log(self.execution_mode_status());
        }
    }

    /// Switch to a program that has become ready. Callbacks produce the same
    /// results either way, so this may happen between any two frames.
    fn adopt_compiled_program(&mut self) {
        let Some(outcome) = self
            .sono_gcc_pending
            .as_ref()
            .and_then(PendingProgram::poll)
        else {
            return;
        };
        self.sono_gcc_pending = None;
        self.install_compiled(outcome);
        self.host_control.log(self.execution_mode_status());
    }

    fn install_compiled(&mut self, outcome: Result<SonoGccCompileResult, String>) {
        match outcome {
            Ok(result) => {
                self.sono_gcc_compile_time = result.timings.compilation;
                self.sono_gcc_native_load_time = result.timings.native_load;
                self.sono_gcc_cache_lookup_time = result.timings.cache_lookup;
                self.sono_gcc_graph_identity_time = result.timings.graph_identity;
                self.sono_gcc_disk_validation_time = result.timings.disk_validation;
                self.sono_gcc_metadata_reconstruction_time = result.timings.metadata_reconstruction;
                self.sono_gcc_cache_write_time = result.timings.cache_write;
                self.sono_gcc_cache_key = Some(result.cache_key);
                self.sono_gcc_cache_hit = result.cache_hit;
                self.sono_gcc_cache_write_error = result.cache_write_error;
                self.sono_gcc_graph_nodes = result.graph_nodes;
                self.sono_gcc_compiled_operations = result.compiled_operations;
                self.sono_gcc_eligible_operations = result.eligible_operations;
                self.sono_gcc_program = Some(result.program);
            }
            Err(error) => self.sono_gcc_compile_error = Some(error),
        }
        if let Ok(mut report) = self.sono_gcc_report.lock() {
            *report = Some((
                self.execution_mode_status(),
                self.performance_compile_metrics(),
            ));
        }
    }

    /// Select Sono-GCC with a program the test delivers when it chooses.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn await_program(&mut self, pending: PendingProgram) {
        self.execution_mode = WatchExecutionMode::SonoGcc;
        self.sono_gcc_pending = Some(pending);
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn has_compiled_program(&self) -> bool {
        self.sono_gcc_program.is_some()
    }

    #[allow(dead_code)]
    pub(crate) fn compile_report(&self) -> Arc<CompileReport> {
        Arc::clone(&self.sono_gcc_report)
    }

    pub fn execution_mode_status(&self) -> String {
        match self.execution_mode {
            WatchExecutionMode::Interpreter => "Sono VM / interpreter selected".to_owned(),
            WatchExecutionMode::SonoGcc => match (&self.sono_gcc_program, &self.sono_gcc_compile_error) {
                (Some(program), _) => format!(
                    "Sono-GCC ready ({}): {} callbacks, {} / {} operation nodes compiled across {} graph nodes; compile {:.3}s, cache lookup {:.3}s, native load {:.3}s, cache write {:.3}s, graph identity {:.3}s, disk validation {:.3}s, metadata reconstruction {:.3}s; other operations run in Sono VM{} (cache key {})",
                    match self.sono_gcc_cache_hit {
                        crate::sono_gcc::CacheHit::None => "compiled".to_owned(),
                        crate::sono_gcc::CacheHit::Process => "process cache hit".to_owned(),
                        crate::sono_gcc::CacheHit::Persistent => "persistent cache hit".to_owned(),
                    },
                    program.callback_count(),
                    self.sono_gcc_compiled_operations,
                    self.sono_gcc_eligible_operations,
                    self.sono_gcc_graph_nodes,
                    self.sono_gcc_compile_time.as_secs_f64(),
                    self.sono_gcc_cache_lookup_time.as_secs_f64(),
                    self.sono_gcc_native_load_time.as_secs_f64(),
                    self.sono_gcc_cache_write_time.as_secs_f64(),
                    self.sono_gcc_graph_identity_time.as_secs_f64(),
                    self.sono_gcc_disk_validation_time.as_secs_f64(),
                    self.sono_gcc_metadata_reconstruction_time.as_secs_f64(),
                    self.sono_gcc_cache_write_error.as_ref().map_or_else(String::new, |error| format!("; cache persistence unavailable: {error}")),
                    self.sono_gcc_cache_key.as_deref().unwrap_or("unknown")
                ),
                (_, Some(error)) => {
                    format!("Sono-GCC unavailable; falling back to Sono VM: {error}")
                }
                _ => "Sono-GCC is compiling; using Sono VM until it is ready".to_owned(),
            },
        }
    }

    #[allow(dead_code)]
    pub(crate) fn performance_compile_metrics(&self) -> Option<WatchCompileMetrics> {
        (self.execution_mode == WatchExecutionMode::SonoGcc && self.sono_gcc_program.is_some())
            .then(|| WatchCompileMetrics {
                cache_state: match self.sono_gcc_cache_hit {
                    crate::sono_gcc::CacheHit::None => "miss_compiled",
                    crate::sono_gcc::CacheHit::Process => "process_hit",
                    crate::sono_gcc::CacheHit::Persistent => "persistent_hit",
                }
                .into(),
                cache_lookup_ms: self.sono_gcc_cache_lookup_time.as_secs_f64() * 1000.0,
                compilation_ms: self.sono_gcc_compile_time.as_secs_f64() * 1000.0,
                native_load_ms: self.sono_gcc_native_load_time.as_secs_f64() * 1000.0,
                graph_identity_ms: self.sono_gcc_graph_identity_time.as_secs_f64() * 1000.0,
                disk_validation_ms: self.sono_gcc_disk_validation_time.as_secs_f64() * 1000.0,
                metadata_reconstruction_ms: self
                    .sono_gcc_metadata_reconstruction_time
                    .as_secs_f64()
                    * 1000.0,
                cache_write_ms: self.sono_gcc_cache_write_time.as_secs_f64() * 1000.0,
            })
    }

    #[allow(dead_code)]
    pub fn new(watch: &'a WatchData, level: &LevelData) -> Result<Self> {
        Self::new_with_watch(Cow::Borrowed(watch), level)
    }

    fn new_with_watch(watch: Cow<'a, WatchData>, level: &LevelData) -> Result<Self> {
        let mut archetype_defs = watch.archetypes.clone();
        let mut archetypes = BTreeMap::new();
        for (index, archetype) in archetype_defs.iter().enumerate() {
            if archetype.name.is_empty() {
                bail!("Watch archetype at index {index} has an empty name");
            }
            if archetypes.insert(archetype.name.clone(), index).is_some() {
                bail!("duplicate Watch archetype name {:?}", archetype.name);
            }
        }

        // These two Sonolus archetypes are host-defined events. Engines may
        // omit them from EngineWatchData; their named LevelData fields still
        // participate in the automatic timeline maps.
        for (name, fields) in [
            ("#BPM_CHANGE", &["#BEAT", "#BPM"][..]),
            ("#TIMESCALE_CHANGE", &["#BEAT", "#TIMESCALE"][..]),
        ] {
            if !archetypes.contains_key(name) {
                let index = archetype_defs.len();
                archetype_defs.push(WatchArchetype {
                    name: name.to_owned(),
                    imports: fields
                        .iter()
                        .enumerate()
                        .map(|(index, name)| serde_json::json!({"name": name, "index": index}))
                        .collect(),
                    has_input: false,
                    preprocess: None,
                    spawn_time: None,
                    despawn_time: None,
                    initialize: None,
                    update_sequential: None,
                    update_parallel: None,
                    terminate: None,
                    callbacks: BTreeMap::new(),
                });
                archetypes.insert(name.to_owned(), index);
            }
        }

        let level_entity_count = level.entities.len();
        let (
            entity_memory_length,
            entity_data_length,
            entity_shared_memory_length,
            entity_data_slots,
            entity_shared_memory_slots,
        ) = checked_watch_memory_lengths(&watch, level_entity_count)?;
        // The Watch graph is immutable for this runtime. Stack reservation is
        // a graph-wide analysis, so cache it once instead of repeating an
        // O(node-count) scan for every lifecycle callback VM.
        let compiled_graph = Arc::new(crate::runtime::CompiledWatchGraph::compile(&watch.nodes));
        let names = collect_entity_names(&level.entities)?;
        let experimental_gui_enabled = false;
        let runtime_mode = if experimental_gui_enabled {
            crate::experimental_vm::resolve_runtime_mode(
                true,
                crate::experimental_vm::env_overrides_enabled(),
                watch_graph_uses_extended(&watch.nodes),
            )
        } else {
            crate::experimental_vm::RuntimeMode::Strict
        };
        let archetype_count = watch.archetypes.len();
        let mut runtime = Self {
            host_control: Arc::new(NoopWatchHostControl),
            watch,
            level_entity_count,
            compiled_graph,
            temp_scratch: (Vec::new(), 0),
            compatibility_callback_evaluation_cap: None,
            compatibility_runtime_entity_cap: None,
            archetype_defs,
            archetypes,
            entities: Vec::with_capacity(level.entities.len()),
            global_memory: Memory::new(),
            pending: Vec::with_capacity(level.entities.len()),
            schedules_dirty: true,
            active_entity_ids: BTreeSet::new(),
            active_update_sequential: Vec::with_capacity(level.entities.len()),
            active_update_parallel: Vec::with_capacity(level.entities.len()),
            preprocessed: false,
            context: VmContext {
                timescale: 1.0,
                entity_memory_length: Some(entity_memory_length),
                entity_data_length: Some(entity_data_length),
                entity_shared_memory_length: Some(entity_shared_memory_length),
                archetype_count: Some(archetype_count),
                random_state: Arc::new(AtomicU64::new(crate::runtime::DEFAULT_WATCH_RANDOM_SEED)),
                ..VmContext::default()
            },
            callback_log: Vec::new(),
            callback_invocations: 0,
            frame_display_list: DisplayList::default(),
            scheduled_life_changes: Vec::new(),
            frame_scheduled_effects: Vec::new(),
            frame_scheduled_looped_effects: Vec::new(),
            frame_scheduled_looped_effect_stops: Vec::new(),
            frame_audio_events: Vec::new(),
            frame_destroyed_particle_effects: Vec::new(),
            frame_particle_events: Vec::new(),
            frame_debug_events: Vec::new(),
            frame_function_counts: BTreeMap::new(),
            frame_skin_checks: Vec::new(),
            last_frame_time: None,
            frame_vm_evaluations: 0,
            frame_spawn_requests: 0,
            diagnostic_target: None,
            trace_draws: false,
            profiling: false,
            collect_vm_accounting: true,
            execution_mode: WatchExecutionMode::Interpreter,
            runtime_mode,
            experimental_gui_enabled,
            experimental_memory: None,
            parallel_updates_enabled: true,
            parallel_worker_count: None,
            parallel_workers: None,
            ordered_parallel_callbacks: BTreeMap::new(),
            sono_gcc_program: None,
            sono_gcc_compile_error: None,
            sono_gcc_pending: None,
            sono_gcc_report: Arc::default(),
            sono_gcc_compile_time: Duration::ZERO,
            sono_gcc_native_load_time: Duration::ZERO,
            sono_gcc_cache_lookup_time: Duration::ZERO,
            sono_gcc_graph_identity_time: Duration::ZERO,
            sono_gcc_disk_validation_time: Duration::ZERO,
            sono_gcc_metadata_reconstruction_time: Duration::ZERO,
            sono_gcc_cache_write_time: Duration::ZERO,
            sono_gcc_cache_key: None,
            sono_gcc_cache_hit: crate::sono_gcc::CacheHit::None,
            sono_gcc_cache_write_error: None,
            sono_gcc_graph_nodes: 0,
            sono_gcc_compiled_operations: 0,
            sono_gcc_eligible_operations: 0,
            sono_gcc_execution_reported: false,
            frame_profile: FrameRuntimeProfile::default(),
            runtime_instance_id: NEXT_RUNTIME_INSTANCE_ID.fetch_add(1, Ordering::Relaxed),
            config_epoch: 0,
        };
        for index in 0..16 {
            runtime.global_memory.set(
                RUNTIME_SKIN_TRANSFORM,
                index,
                if index % 5 == 0 { 1.0 } else { 0.0 },
            );
            runtime.global_memory.set(
                RUNTIME_PARTICLE_TRANSFORM,
                index,
                if index % 5 == 0 { 1.0 } else { 0.0 },
            );
        }

        for (index, source) in level.entities.iter().enumerate() {
            let archetype_name = source
                .archetype
                .as_str()
                .with_context(|| format!("level entity {index} archetype must be a string"))?;
            crate::runtime::validate_standard_timing_entity_data(
                archetype_name,
                &source.data,
                index,
            )?;
            let archetype_index = *runtime.archetypes.get(archetype_name).ok_or_else(|| {
                anyhow!(
                    "level entity {index} references unknown Watch archetype {archetype_name:?}"
                )
            })?;
            let archetype = &runtime.archetype_defs[archetype_index];
            let entity_data =
                map_imports(archetype, &source.data, &names, index, entity_data_length)?;
            let name = source
                .extra
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned);
            runtime.entities.push(WatchEntity {
                id: index,
                archetype_index,
                archetype: archetype_name.to_owned(),
                level_entity_index: Some(index),
                name,
                spawned: false,
                has_entity_data: true,
                has_shared_memory: true,
                entity_data,
                memory: Memory::new(),
                shared_memory: Memory::new(),
                schedule: None,
                active: false,
                initialized: false,
            });
            runtime.pending.push(index);
        }
        let mut initial_array = zeroed_watch_values(entity_data_slots, "Entity Data Array")?;
        for entity in &runtime.entities {
            let start = entity
                .id
                .checked_mul(entity_data_length)
                .context("Entity Data row start overflowed")?;
            let end = start
                .checked_add(entity_data_length)
                .context("Entity Data row end overflowed")?;
            initial_array[start..end].copy_from_slice(&entity.entity_data);
        }
        runtime.context.entity_data_array =
            std::sync::Arc::new(std::sync::RwLock::new(initial_array));
        runtime.context.entity_shared_memory_array = std::sync::Arc::new(std::sync::RwLock::new(
            zeroed_watch_values(entity_shared_memory_slots, "Entity Shared Memory Array")?,
        ));
        runtime.context.entity_info_array = std::sync::Arc::new(std::sync::RwLock::new(
            runtime
                .entities
                .iter()
                .flat_map(|entity| [entity.id as f64, entity.archetype_index as f64, 0.0])
                .collect(),
        ));
        runtime.context.bpm_map = runtime.build_bpm_map()?;
        let (time_map, timescale_map) = runtime.build_timescale_maps()?;
        runtime.context.time_map = time_map;
        runtime.context.timescale_map = timescale_map;
        Ok(runtime)
    }

    fn build_bpm_map(&self) -> Result<Vec<(f64, f64)>> {
        let mut changes = Vec::new();
        for entity in &self.entities {
            if entity.archetype != "#BPM_CHANGE" {
                continue;
            }
            let archetype = &self.archetype_defs[entity.archetype_index];
            let beat = imported_value(entity, archetype, "#BEAT")?;
            let bpm = imported_value(entity, archetype, "#BPM")?;
            changes.push((beat, bpm, entity.id));
        }
        crate::runtime::build_bpm_map(changes)
    }

    fn build_timescale_maps(&self) -> Result<(Vec<(f64, f64)>, Vec<(f64, f64)>)> {
        let mut changes = Vec::new();
        for entity in &self.entities {
            if entity.archetype != "#TIMESCALE_CHANGE" {
                continue;
            }
            let archetype = &self.archetype_defs[entity.archetype_index];
            let beat = imported_value(entity, archetype, "#BEAT")?;
            let scale = imported_value(entity, archetype, "#TIMESCALE")?;
            changes.push((beat, scale, entity.id));
        }
        self.context.build_timescale_maps_from_beats(changes)
    }

    pub fn resolved_level_entity_count(&self) -> usize {
        self.entities
            .iter()
            .filter(|entity| entity.level_entity_index.is_some())
            .count()
    }

    /// Enable a bounded VM trace for exactly one entity callback invocation.
    pub fn set_diagnostic_target(&mut self, target: Option<WatchDiagnosticTarget>) -> Result<()> {
        self.bump_config_epoch();
        if let Some(target) = target {
            if !(1..=4096).contains(&target.event_capacity) {
                bail!("diagnostic event capacity must be in 1..=4096");
            }
            if let Some(entity) = self.entities.get(target.entity_id) {
                if callback_ref(&self.archetype_defs[entity.archetype_index], target.stage)
                    .is_none()
                {
                    bail!(
                        "diagnostic entity {} has no {:?} callback",
                        target.entity_id,
                        target.stage
                    );
                }
            }
        }
        self.diagnostic_target = target;
        Ok(())
    }

    /// Capture the evaluated WatchData argument graphs for each executed Draw.
    pub fn set_draw_tracing(&mut self, enabled: bool) {
        self.bump_config_epoch();
        self.trace_draws = enabled;
    }

    pub fn set_profiling(&mut self, enabled: bool) {
        self.bump_config_epoch();
        self.profiling = enabled;
    }

    pub fn set_vm_accounting(&mut self, enabled: bool) {
        // Callers set this before every frame, so only a real change may retire checkpoints.
        if self.collect_vm_accounting == enabled {
            return;
        }
        self.bump_config_epoch();
        self.collect_vm_accounting = enabled;
    }

    /// Bind only sprites declared by WatchData and present in the selected
    /// skin's SkinData. Engine-local numeric IDs are retained from WatchData.
    pub fn bind_skin_sprite_names(&mut self, present_names: &BTreeSet<String>) -> Result<()> {
        self.bump_config_epoch();
        let bindings = self
            .watch
            .skin
            .get("sprites")
            .and_then(Value::as_array)
            .context("EngineWatchData skin binding has no sprites array")?;
        self.context.skin_sprites.clear();
        for binding in bindings {
            let name = binding
                .get("name")
                .and_then(Value::as_str)
                .context("EngineWatchData skin binding has no string name")?;
            let id = binding
                .get("id")
                .and_then(Value::as_u64)
                .context("EngineWatchData skin binding has no nonnegative ID")?;
            if present_names.contains(name) {
                let id = u32::try_from(id).context("skin sprite ID exceeds u32")?;
                self.context.skin_sprites.insert(id);
            }
        }
        Ok(())
    }

    /// Bind only effect clips declared by EngineWatchData and present in the
    /// selected effect resource. Missing individual clips remain unavailable
    /// to `HasEffectClip` instead of invalidating the resource package.
    pub fn bind_effect_clip_names(&mut self, present_names: &BTreeSet<String>) -> Result<()> {
        self.bump_config_epoch();
        self.context.effect_clips = bind_named_ids(
            &self.watch.effect,
            "clips",
            present_names,
            "EngineWatchData effect binding",
        )?;
        Ok(())
    }

    /// Bind only particle effects declared by EngineWatchData and present in
    /// the selected particle resource. Missing individual effects remain
    /// unavailable to `HasParticleEffect`.
    pub fn bind_particle_effect_names(&mut self, present_names: &BTreeSet<String>) -> Result<()> {
        self.bump_config_epoch();
        self.context.particle_effects = bind_named_ids(
            &self.watch.particle,
            "effects",
            present_names,
            "EngineWatchData particle binding",
        )?;
        Ok(())
    }

    /// Load the engine's read-only ROM block, encoded as little-endian f32s.
    pub fn bind_engine_rom(&mut self, bytes: &[u8]) -> Result<()> {
        self.bump_config_epoch();
        if bytes.len() % std::mem::size_of::<f32>() != 0 {
            bail!(
                "Engine Rom length {} is not a whole number of 32-bit values",
                bytes.len()
            );
        }
        let values = bytes
            .chunks_exact(4)
            .map(|chunk| f64::from(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])))
            .collect();
        self.context.engine_rom = std::sync::Arc::new(values);
        Ok(())
    }

    /// Populate Level Option using EngineConfiguration defaults. Callers may
    /// override individual slots afterward when a project supplies selections.
    pub fn bind_engine_option_defaults(&mut self, configuration: &Value) -> Result<()> {
        self.bump_config_epoch();
        let options = configuration
            .get("options")
            .and_then(Value::as_array)
            .context("EngineConfiguration has no options array")?;
        for (index, option) in options.iter().enumerate() {
            let value = option.get("def").and_then(Value::as_f64).with_context(|| {
                format!("EngineConfiguration option {index} has no numeric def")
            })?;
            self.global_memory.set(LEVEL_OPTION, index, value);
        }
        Ok(())
    }

    /// Bind EngineConfiguration UI visibility pairs into Runtime UI Configuration.
    pub fn bind_engine_ui_configuration(&mut self, configuration: &Value) -> Result<()> {
        self.bump_config_epoch();
        let Some(ui) = configuration.get("ui") else {
            return Ok(());
        };
        for (field, index) in [
            ("menuVisibility", 0),
            ("judgmentVisibility", 2),
            ("comboVisibility", 4),
            ("primaryMetricVisibility", 6),
            ("secondaryMetricVisibility", 8),
        ] {
            let visibility = ui
                .get(field)
                .with_context(|| format!("EngineConfiguration ui has no {field}"))?;
            let scale = visibility
                .get("scale")
                .and_then(Value::as_f64)
                .with_context(|| format!("EngineConfiguration ui.{field}.scale is invalid"))?;
            let alpha = visibility
                .get("alpha")
                .and_then(Value::as_f64)
                .with_context(|| format!("EngineConfiguration ui.{field}.alpha is invalid"))?;
            if !scale.is_finite() || !alpha.is_finite() {
                bail!("EngineConfiguration ui.{field} values must be finite");
            }
            self.global_memory
                .set(RUNTIME_UI_CONFIGURATION, index, scale);
            self.global_memory
                .set(RUNTIME_UI_CONFIGURATION, index + 1, alpha);
        }
        Ok(())
    }

    /// Report every configured UI element as hidden (scale and alpha zero), for a
    /// host that draws its own HUD. Call after
    /// [`Self::bind_engine_ui_configuration`]. Engines that draw a custom HUD size
    /// it from these values and would otherwise draw it underneath the host's HUD.
    /// Alpha alone is not enough: some engines read only the scale.
    pub fn hide_engine_drawn_ui(&mut self) {
        self.bump_config_epoch();
        for index in 0..10 {
            self.global_memory.set(RUNTIME_UI_CONFIGURATION, index, 0.0);
        }
    }

    /// Override selected Level Option slots after defaults are bound and before
    /// preprocessing. Indices are the EngineConfiguration option positions.
    pub fn bind_engine_option_overrides(
        &mut self,
        configuration: &Value,
        overrides: &[(usize, f64)],
    ) -> Result<()> {
        self.bump_config_epoch();
        let options = configuration
            .get("options")
            .and_then(Value::as_array)
            .context("EngineConfiguration has no options array")?;
        for &(index, value) in overrides {
            if index >= options.len() {
                bail!(
                    "Level Option override index {index} is outside EngineConfiguration options ({} entries)",
                    options.len()
                );
            }
            if !value.is_finite() {
                bail!("Level Option override at index {index} must be finite");
            }
            self.global_memory.set(LEVEL_OPTION, index, value);
        }
        Ok(())
    }

    /// Supply the output screen aspect ratio consumed by Runtime Environment,
    /// together with the safe area. The host models no display cutout, so the
    /// safe area is the whole screen in Sonolus screen coordinates: X spans
    /// `[-aspect, aspect]` and Y spans `[-1, 1]`. Indices 5-8 hold X min, X max,
    /// Y min and Y max; shipped engines read them as bounds and inset them by a
    /// padding, which only lays out correctly for this symmetric range.
    pub fn set_screen_aspect_ratio(&mut self, aspect_ratio: f64) -> Result<()> {
        self.bump_config_epoch();
        if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            bail!("screen aspect ratio must be finite and positive");
        }
        self.global_memory.set(RUNTIME_ENVIRONMENT, 1, aspect_ratio);
        self.global_memory
            .set(RUNTIME_ENVIRONMENT, SAFE_AREA_X_MIN, -aspect_ratio);
        self.global_memory
            .set(RUNTIME_ENVIRONMENT, SAFE_AREA_X_MAX, aspect_ratio);
        self.global_memory
            .set(RUNTIME_ENVIRONMENT, SAFE_AREA_Y_MIN, -1.0);
        self.global_memory
            .set(RUNTIME_ENVIRONMENT, SAFE_AREA_Y_MAX, 1.0);
        Ok(())
    }

    /// Initialize the Runtime Background block from BackgroundData. Watch
    /// preprocess/updateSequential callbacks can subsequently modify it.
    pub fn set_runtime_background_quad(&mut self, quad: [[f64; 2]; 4]) -> Result<()> {
        self.bump_config_epoch();
        if !quad.iter().flatten().all(|value| value.is_finite()) {
            bail!("Runtime Background quad must contain finite coordinates");
        }
        let mut values = self
            .context
            .runtime_background
            .write()
            .map_err(|_| anyhow!("Runtime Background lock was poisoned"))?;
        for (index, value) in quad.iter().flatten().enumerate() {
            values[index] = crate::watch_numeric::watch_single(*value);
        }
        Ok(())
    }

    /// Execute the one-time preprocessing system in callback order.
    pub fn preprocess(&mut self) -> Result<()> {
        if self.preprocessed {
            return Ok(());
        }
        let mut order: Vec<usize> = (0..self.entities.len()).collect();
        order.sort_by_key(|&id| {
            callback_order(
                self.archetype_defs[self.entities[id].archetype_index]
                    .preprocess
                    .as_ref(),
            )
        });
        if self.parallel_scheduling_available() {
            self.run_parallel_entity_stage(&order, LifecycleStage::Preprocess)?;
        } else {
            for id in order {
                self.invoke_entity(id, LifecycleStage::Preprocess)?;
            }
        }
        for entity in &mut self.entities {
            if !entity.has_entity_data {
                continue;
            }
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            let Some(start) = entity.id.checked_mul(length) else {
                continue;
            };
            let Some(end) = start.checked_add(length) else {
                continue;
            };
            if let Ok(values) = self.context.entity_data_array.read() {
                if let Some(row) = values.get(start..end) {
                    entity.entity_data.copy_from_slice(row);
                }
            }
        }
        self.preprocessed = true;
        Ok(())
    }

    /// Export-boundary evidence only: one-time preprocessing and cached schedules.
    /// This is not a playback frame and never runs initialize/update/terminate.
    pub(crate) fn export_schedule_evidence(&mut self) -> Result<FrameReport> {
        self.preprocess()?;
        // Match frame(0)'s post-preprocess runtime inputs. updateSpawn itself
        // is skipped only after the exporter proves a pure affine clock.
        self.context.time = 0.0;
        self.global_memory.set(RUNTIME_UPDATE, 0, 0.0);
        self.global_memory.set(RUNTIME_UPDATE, 1, 0.0);
        self.global_memory
            .set(RUNTIME_UPDATE, 2, self.context.scaled_time(0.0)?);
        self.global_memory.set(RUNTIME_UPDATE, 3, 0.0);
        self.context.timescale = self.context.time_to_timescale(0.0)?;
        self.compute_schedules()?;
        Ok(FrameReport {
            runtime_entity_count: self.entities.len(),
            callbacks: self.callback_log.clone(),
            callback_invocations: self.callback_invocations,
            scheduled_life_changes: self.scheduled_life_changes.clone(),
            scheduled_effects: self.frame_scheduled_effects.clone(),
            scheduled_looped_effects: self.frame_scheduled_looped_effects.clone(),
            scheduled_looped_effect_stops: self.frame_scheduled_looped_effect_stops.clone(),
            audio_events: self.frame_audio_events.clone(),
            ..FrameReport::default()
        })
    }

    /// Advance one deterministic Watch frame at a caller-supplied time.
    pub fn frame(&mut self, time: f64) -> Result<FrameReport> {
        self.adopt_compiled_program();
        self.host_control.check_cancelled()?;
        if !time.is_finite() {
            bail!("Watch frame time must be finite");
        }
        self.frame_profile = FrameRuntimeProfile::default();
        let frame_start = self.profiling.then(std::time::Instant::now);
        let initial_entity_count = self.entities.len();
        self.callback_log.clear();
        self.callback_invocations = 0;
        self.frame_display_list = DisplayList::default();
        self.frame_scheduled_effects.clear();
        self.frame_scheduled_looped_effects.clear();
        self.frame_scheduled_looped_effect_stops.clear();
        self.frame_audio_events.clear();
        self.frame_destroyed_particle_effects.clear();
        self.frame_particle_events.clear();
        self.frame_debug_events.clear();
        self.frame_function_counts.clear();
        self.frame_skin_checks.clear();
        self.frame_vm_evaluations = 0;
        self.frame_spawn_requests = 0;
        // Watch timestamps may move backwards during a seek. Keep the runtime
        // delta nonnegative; the requested absolute time remains authoritative.
        let delta_time = self
            .last_frame_time
            .filter(|previous| time >= *previous)
            .map(|previous| time - previous)
            .unwrap_or(0.0);
        // Preprocess is the one-time setup pass at the initial runtime state,
        // before advancing the requested playback frame.
        let phase_start = self.profiling.then(std::time::Instant::now);
        self.preprocess()?;
        if let Some(start) = phase_start {
            self.frame_profile.preprocess += start.elapsed();
        }
        self.context.time = time;
        let scaled_time = self.context.scaled_time(time)?;
        self.global_memory.set(RUNTIME_UPDATE, 0, time);
        self.global_memory.set(RUNTIME_UPDATE, 1, delta_time);
        self.global_memory.set(RUNTIME_UPDATE, 2, scaled_time);
        self.global_memory.set(RUNTIME_UPDATE, 3, 0.0);
        self.context.timescale = self.context.time_to_timescale(time)?;
        let phase_start = self.profiling.then(std::time::Instant::now);
        let timeline = if let Some(node) = self.watch.update_spawn {
            self.invoke_global(LifecycleStage::UpdateSpawn, node)?
        } else {
            time
        };
        if let Some(start) = phase_start {
            self.frame_profile.update_spawn += start.elapsed();
        }

        let phase_start = self.profiling.then(std::time::Instant::now);
        self.compute_schedules()?;
        if let Some(start) = phase_start {
            self.frame_profile.scheduling += start.elapsed();
        }

        let phase_start = self.profiling.then(std::time::Instant::now);
        let mut leaving = Vec::new();
        for &id in &self.active_entity_ids {
            if !in_spawn_range(&self.entities[id], timeline) {
                leaving.push(id);
            }
        }
        for id in &leaving {
            self.invoke_entity(*id, LifecycleStage::Terminate)?;
            self.set_entity_active_flag(*id, false);
            self.set_entity_info_active(*id, false);
            self.entities[*id].initialized = false;
            self.pending.push(*id);
        }
        if !leaving.is_empty() {
            self.remove_from_active_caches(&leaving);
        }

        let mut entering = Vec::new();
        let mut keep = 0usize;
        for read in 0..self.pending.len() {
            let id = self.pending[read];
            if in_spawn_range(&self.entities[id], timeline) {
                entering.push(id);
            } else {
                self.pending[keep] = id;
                keep += 1;
            }
        }
        self.pending.truncate(keep);
        for &id in &entering {
            self.set_entity_active(id, true);
            self.set_entity_info_active(id, true);
        }
        if self.parallel_scheduling_available() {
            self.run_parallel_entity_stage(&entering, LifecycleStage::Initialize)?;
            for &id in &entering {
                self.entities[id].initialized = true;
            }
        } else {
            for &id in &entering {
                self.invoke_entity(id, LifecycleStage::Initialize)?;
                self.entities[id].initialized = true;
            }
        }
        self.cache_initialized_active_entities(&entering);
        if let Some(start) = phase_start {
            self.frame_profile.activation += start.elapsed();
        }

        let phase_start = self.profiling.then(std::time::Instant::now);
        self.run_active_stage(LifecycleStage::UpdateSequential)?;
        if let Some(start) = phase_start {
            self.frame_profile.update_sequential += start.elapsed();
        }
        let phase_start = self.profiling.then(std::time::Instant::now);
        self.run_active_stage(LifecycleStage::UpdateParallel)?;
        if let Some(start) = phase_start {
            self.frame_profile.update_parallel += start.elapsed();
        }
        self.last_frame_time = Some(time);

        let materialization_start = self.profiling.then(std::time::Instant::now);
        let mut report = FrameReport {
            timeline: Some(timeline),
            runtime_update: [time, delta_time, scaled_time, 0.0],
            runtime_update_after_callbacks: [
                self.global_memory.get(RUNTIME_UPDATE, 0),
                self.global_memory.get(RUNTIME_UPDATE, 1),
                self.global_memory.get(RUNTIME_UPDATE, 2),
                self.global_memory.get(RUNTIME_UPDATE, 3),
            ],
            timescale: self.context.timescale,
            runtime_entity_count: self.entities.len(),
            active_entity_count: self.active_entity_ids.len(),
            callbacks: self.callback_log.clone(),
            callback_invocations: self.callback_invocations,
            spawned: (initial_entity_count..self.entities.len()).collect(),
            display_list: std::mem::take(&mut self.frame_display_list),
            scheduled_life_changes: self.scheduled_life_changes.clone(),
            scheduled_effects: std::mem::take(&mut self.frame_scheduled_effects),
            scheduled_looped_effects: std::mem::take(&mut self.frame_scheduled_looped_effects),
            scheduled_looped_effect_stops: std::mem::take(
                &mut self.frame_scheduled_looped_effect_stops,
            ),
            audio_events: std::mem::take(&mut self.frame_audio_events),
            destroyed_particle_effects: std::mem::take(&mut self.frame_destroyed_particle_effects),
            particle_events: std::mem::take(&mut self.frame_particle_events),
            debug_events: std::mem::take(&mut self.frame_debug_events),
            function_counts: std::mem::take(&mut self.frame_function_counts),
            skin_checks: std::mem::take(&mut self.frame_skin_checks),
            vm_evaluations: self.frame_vm_evaluations,
            spawn_requests_produced: self.frame_spawn_requests,
            runtime_background_quad: self
                .context
                .runtime_background
                .read()
                .map(|values| *values)
                .unwrap_or_default(),
            runtime_skin_transform: std::array::from_fn(|index| {
                self.global_memory.get(RUNTIME_SKIN_TRANSFORM, index)
            }),
            runtime_particle_transform: std::array::from_fn(|index| {
                self.global_memory.get(RUNTIME_PARTICLE_TRANSFORM, index)
            }),
            runtime_profile: self.frame_profile.clone(),
        };
        if let Some(start) = materialization_start {
            report.runtime_profile.report_materialization += start.elapsed();
        }
        if let Some(start) = frame_start {
            report.runtime_profile.frame += start.elapsed();
            report.runtime_profile.frame_count = 1;
        }
        if self.execution_mode == WatchExecutionMode::SonoGcc && !self.sono_gcc_execution_reported {
            self.host_control.log(format!(
                "Sono-GCC first-frame execution: {} compiled scalar regions ran; all other paths stayed on Sono VM",
                report.runtime_profile.sono_gcc_regions_executed
            ));
            self.sono_gcc_execution_reported = true;
        }
        Ok(report)
    }

    fn compute_schedules(&mut self) -> Result<()> {
        if !self.schedules_dirty {
            return Ok(());
        }
        let unscheduled: Vec<usize> = self
            .pending
            .iter()
            .copied()
            .filter(|&id| self.entities[id].schedule.is_none())
            .collect();
        if unscheduled.is_empty() {
            self.schedules_dirty = false;
            return Ok(());
        }
        let mut spawn_order = unscheduled.clone();
        spawn_order.sort_by_key(|&id| {
            callback_order(
                self.archetype_defs[self.entities[id].archetype_index]
                    .spawn_time
                    .as_ref(),
            )
        });
        let mut spawn_times = BTreeMap::new();
        for id in spawn_order {
            let archetype = &self.archetype_defs[self.entities[id].archetype_index];
            if archetype.spawn_time.is_some() {
                spawn_times.insert(id, self.invoke_entity(id, LifecycleStage::SpawnTime)?);
            }
        }

        let mut despawn_order = unscheduled.clone();
        despawn_order.sort_by_key(|&id| {
            callback_order(
                self.archetype_defs[self.entities[id].archetype_index]
                    .despawn_time
                    .as_ref(),
            )
        });
        let mut despawn_times = BTreeMap::new();
        for id in despawn_order {
            let archetype = &self.archetype_defs[self.entities[id].archetype_index];
            if archetype.despawn_time.is_some() {
                despawn_times.insert(id, self.invoke_entity(id, LifecycleStage::DespawnTime)?);
            }
        }

        for id in unscheduled {
            let start = spawn_times.get(&id).copied().unwrap_or(f64::NEG_INFINITY);
            let end = despawn_times.get(&id).copied().unwrap_or(f64::INFINITY);
            if start.is_nan() || end.is_nan() {
                bail!("entity {id} has NaN spawn/despawn time");
            }
            self.entities[id].schedule = Some((start, end));
        }
        self.schedules_dirty = false;
        Ok(())
    }

    fn run_active_stage(&mut self, stage: LifecycleStage) -> Result<()> {
        let active = match stage {
            LifecycleStage::UpdateSequential => &mut self.active_update_sequential,
            LifecycleStage::UpdateParallel => &mut self.active_update_parallel,
            _ => bail!("cannot run {stage:?} through the active update cache"),
        };
        // Entity membership and callback order change only at spawn-window
        // boundaries. Keep each stable order between boundaries, avoiding a
        // full active-entity scan, allocation, and sort on every preview frame.
        let active = std::mem::take(active);
        let result =
            if stage != LifecycleStage::UpdateSequential && self.parallel_scheduling_available() {
                self.run_parallel_entity_stage(&active, stage)
            } else {
                let mut result = Ok(());
                for &id in &active {
                    if let Err(error) = self.invoke_entity(id, stage) {
                        result = Err(error);
                        break;
                    }
                }
                result
            };
        match stage {
            LifecycleStage::UpdateSequential => self.active_update_sequential = active,
            LifecycleStage::UpdateParallel => self.active_update_parallel = active,
            _ => unreachable!("stage was validated above"),
        }
        result
    }

    fn set_entity_active_flag(&mut self, id: usize, active: bool) {
        self.entities[id].active = active;
        if active {
            self.active_entity_ids.insert(id);
        } else {
            self.active_entity_ids.remove(&id);
        }
    }

    fn remove_from_active_caches(&mut self, ids: &[usize]) {
        if ids.len() == 1 {
            let removed = ids[0];
            self.active_update_sequential
                .retain(|&active_id| active_id != removed);
            self.active_update_parallel
                .retain(|&active_id| active_id != removed);
            return;
        }
        let removed: BTreeSet<usize> = ids.iter().copied().collect();
        self.active_update_sequential
            .retain(|active_id| !removed.contains(active_id));
        self.active_update_parallel
            .retain(|active_id| !removed.contains(active_id));
    }

    fn set_entity_active(&mut self, id: usize, active: bool) {
        self.set_entity_active_flag(id, active);
        if !active {
            self.active_update_sequential
                .retain(|&active_id| active_id != id);
            self.active_update_parallel
                .retain(|&active_id| active_id != id);
        }
    }

    fn cache_initialized_active_entities(&mut self, ids: &[usize]) {
        let active_ids: Vec<usize> = ids
            .iter()
            .copied()
            .filter(|&id| self.entities[id].active && self.entities[id].initialized)
            .collect();
        if active_ids.is_empty() {
            return;
        }
        let entities = &self.entities;
        let archetypes = &self.archetype_defs;
        for (stage, ordered) in [
            (
                LifecycleStage::UpdateSequential,
                &mut self.active_update_sequential,
            ),
            (
                LifecycleStage::UpdateParallel,
                &mut self.active_update_parallel,
            ),
        ] {
            ordered.extend_from_slice(&active_ids);
            ordered.sort_by_key(|&id| {
                (
                    callback_order(callback_ref(
                        &archetypes[entities[id].archetype_index],
                        stage,
                    )),
                    id,
                )
            });
        }
    }

    fn parallel_worker_limit(&self) -> usize {
        self.parallel_worker_count.unwrap_or_else(|| {
            thread::available_parallelism()
                .map(usize::from)
                .unwrap_or(1)
        })
    }

    fn parallel_scheduling_available(&self) -> bool {
        self.parallel_updates_enabled
            && self.parallel_worker_limit() > 1
            && self.context.execution_trace.is_none()
            && !self.trace_draws
            && self.diagnostic_target.is_none()
    }

    fn entity_callback_node(&self, id: usize, stage: LifecycleStage) -> Result<Option<usize>> {
        let entity = self.entities.get(id).context("entity id out of range")?;
        let archetype = self
            .archetype_defs
            .get(entity.archetype_index)
            .context("entity archetype index out of range")?;
        let Some(callback) = callback_ref(archetype, stage) else {
            return Ok(None);
        };
        callback_index(callback)
            .with_context(|| format!("invalid {stage:?} callback for {}", archetype.name))
            .map(Some)
    }

    /// Reject callbacks with shared host state that cannot be isolated safely.
    /// Preprocess additionally permits only per-entity row access; direct array
    /// access and indirect block addresses remain ordered because they may
    /// observe another callback's writes.
    fn callback_requires_ordered_parallel_execution(
        &mut self,
        root: usize,
        stage: LifecycleStage,
    ) -> bool {
        if let Some(&requires_order) = self.ordered_parallel_callbacks.get(&(stage, root)) {
            return requires_order;
        }
        const ORDERED_FUNCTIONS: &[&str] = &[
            "AddLifeScheduled",
            "PlayLooped",
            "PlayLoopedScheduled",
            "SpawnParticleEffect",
            "MoveParticleEffect",
            "DestroyParticleEffect",
            "Random",
            "RandomInteger",
            "StreamSet",
            "StreamHas",
            "StreamGetValue",
            "StreamGetPreviousKey",
            "StreamGetNextKey",
            "StackInit",
            "StackEnter",
            "StackLeave",
            "StackGrow",
            "StackPush",
            "StackPop",
            "StackGet",
            "StackSet",
            "StackGetFrame",
            "StackSetFrame",
            "StackGetPointer",
            "StackSetPointer",
            "StackGetFramePointer",
            "StackSetFramePointer",
        ];
        let mut pending = vec![root];
        let mut seen = BTreeSet::new();
        let mut requires_order = false;
        while let Some(node_index) = pending.pop() {
            if !seen.insert(node_index) {
                continue;
            }
            let Some(node) = self.watch.nodes.get(node_index) else {
                requires_order = true;
                break;
            };
            if node
                .func
                .as_deref()
                .is_some_and(|name| ORDERED_FUNCTIONS.contains(&name))
            {
                requires_order = true;
                break;
            }
            if stage == LifecycleStage::Preprocess
                && self.preprocess_node_requires_ordered_execution(node)
            {
                requires_order = true;
                break;
            }
            for argument in &node.args {
                match argument.as_u64() {
                    Some(child) => pending.push(child as usize),
                    None => {
                        requires_order = true;
                        break;
                    }
                }
            }
            if requires_order {
                break;
            }
        }
        self.ordered_parallel_callbacks
            .insert((stage, root), requires_order);
        requires_order
    }

    fn preprocess_node_requires_ordered_execution(&self, node: &crate::watch::EngineNode) -> bool {
        let Some(name) = node.func.as_deref() else {
            return false;
        };
        let reads_address = matches!(name, "Get" | "GetShifted" | "GetPointed");
        let writes_address = matches!(
            name,
            "Set"
                | "SetAdd"
                | "SetSubtract"
                | "SetMultiply"
                | "SetDivide"
                | "SetMod"
                | "SetRem"
                | "SetPower"
                | "SetShifted"
                | "SetAddShifted"
                | "SetSubtractShifted"
                | "SetMultiplyShifted"
                | "SetDivideShifted"
                | "SetModShifted"
                | "SetRemShifted"
                | "SetPowerShifted"
                | "IncrementPre"
                | "IncrementPost"
                | "DecrementPre"
                | "DecrementPost"
                | "IncrementPreShifted"
                | "IncrementPostShifted"
                | "DecrementPreShifted"
                | "DecrementPostShifted"
        );
        if matches!(name, "GetPointed") || name.ends_with("Pointed") || name == "Copy" {
            return true;
        }
        if !reads_address && !writes_address {
            return false;
        }
        let Some(block_node) = node
            .args
            .first()
            .and_then(serde_json::Value::as_u64)
            .and_then(|index| self.watch.nodes.get(index as usize))
        else {
            return true;
        };
        let Some(block_value) = block_node
            .value
            .as_ref()
            .and_then(serde_json::Value::as_f64)
        else {
            return true;
        };
        let Some(block) = block_value
            .is_finite()
            .then_some(block_value)
            .filter(|value| value.fract() == 0.0)
            .map(|value| value as i64)
        else {
            return true;
        };
        if reads_address {
            matches!(block, 4101 | 4102 | 4105 | 4106)
        } else {
            matches!(
                block,
                1004 | 4001 | 4002 | 4005 | 4006 | 4101 | 4102 | 4105 | 4106
            )
        }
    }

    fn run_parallel_entity_stage(&mut self, active: &[usize], stage: LifecycleStage) -> Result<()> {
        if active.len() < min_parallel_stage_entities(self.parallel_worker_limit()) {
            for &id in active {
                self.invoke_entity(id, stage)?;
            }
            return Ok(());
        }
        let mut position = 0;
        while position < active.len() {
            let mut pending = Vec::new();
            while position < active.len() {
                let id = active[position];
                let Some(node) = self.entity_callback_node(id, stage)? else {
                    if stage == LifecycleStage::Initialize {
                        self.entities[id].initialized = true;
                    }
                    position += 1;
                    break;
                };
                if self.callback_requires_ordered_parallel_execution(node, stage) {
                    if pending.is_empty() {
                        if self.profiling {
                            self.frame_profile.parallel_ordered_callbacks += 1;
                        }
                        self.invoke_entity(id, stage)?;
                        position += 1;
                    }
                    break;
                }
                pending.push((position, id, node));
                position += 1;
            }

            if pending.is_empty() {
                continue;
            }
            if pending.len() == 1 {
                if self.profiling {
                    self.frame_profile.parallel_ordered_callbacks += 1;
                }
                self.invoke_entity(pending[0].1, stage)?;
                continue;
            }
            if pending.len() < min_parallel_batch_callbacks(self.parallel_worker_limit()) {
                if self.profiling {
                    self.frame_profile.parallel_ordered_callbacks += pending.len() as u64;
                }
                for (_, entity_id, _) in pending {
                    self.invoke_entity(entity_id, stage)?;
                }
                continue;
            }
            if self.execute_parallel_callback_batch(pending, active, stage)? {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Run one contiguous pure callback range concurrently, then commit in
    /// source order. Returns true when a dynamic shared-memory write requires
    /// the remainder of the stage to use the ordered compatibility executor.
    fn execute_parallel_callback_batch(
        &mut self,
        pending: Vec<(usize, usize, usize)>,
        active: &[usize],
        stage: LifecycleStage,
    ) -> Result<bool> {
        let requested_workers = self.parallel_worker_limit();
        let target_workers = pending.len().min(requested_workers);
        if self
            .parallel_workers
            .as_ref()
            .is_none_or(|pool| pool.worker_count() < target_workers)
        {
            self.parallel_workers = None;
            self.parallel_workers = Some(
                ParallelWorkerPool::new(target_workers)
                    .context("starting persistent Watch worker pool")?,
            );
        }
        let active_workers = pending.len().min(
            self.parallel_workers
                .as_ref()
                .map(ParallelWorkerPool::worker_count)
                .unwrap_or(0),
        );
        if active_workers <= 1 {
            for (_, entity_id, _) in pending {
                if self.profiling {
                    self.frame_profile.parallel_ordered_callbacks += 1;
                }
                self.invoke_entity(entity_id, stage)?;
            }
            return Ok(false);
        }

        let mut tasks = Vec::with_capacity(pending.len());
        for (active_index, entity_id, node) in pending {
            let entity = &self.entities[entity_id];
            tasks.push(ParallelCallbackTask {
                active_index,
                entity_id,
                archetype_name: entity.archetype.clone(),
                node,
                has_entity_data: entity.has_entity_data,
                has_shared_memory: entity.has_shared_memory,
                entity_memory: entity.memory.clone(),
                entity_info: (!entity.spawned).then_some([
                    entity_id as f64,
                    entity.archetype_index as f64,
                    if entity.active { 1.0 } else { 0.0 },
                ]),
            });
        }

        let batch = Arc::new(ParallelCallbackBatch {
            nodes: self.watch.nodes.clone(),
            compiled_graph: self.compiled_graph.clone(),
            tasks,
            global_memory: self.global_memory.clone(),
            context: self.context.clone(),
            stage,
            profiling: self.profiling,
            collect_vm_accounting: self.collect_vm_accounting,
            level_entity_count: self.level_entity_count,
            sono_gcc_program: self.sono_gcc_program.clone(),
            runtime_mode: self.runtime_mode,
            host_control: self.host_control.clone(),
            next_task: AtomicUsize::new(0),
            stop_after: AtomicUsize::new(usize::MAX),
        });
        let (mut results, worker_busy, batch_wall, scheduler_wait) = self
            .parallel_workers
            .as_ref()
            .context("Watch worker pool disappeared")?
            .run(batch.clone(), active_workers)?;
        if self.profiling {
            self.frame_profile.parallel_batches += 1;
            self.frame_profile.parallel_worker_slots += active_workers as u64;
            self.frame_profile.parallel_worker_busy += worker_busy;
            self.frame_profile.parallel_worker_slot_time +=
                batch_wall.saturating_mul(active_workers as u32);
            self.frame_profile.parallel_batch_time += batch_wall;
            self.frame_profile.parallel_scheduler_wait += scheduler_wait;
        }
        self.host_control.check_cancelled()?;

        for result in results.drain(..) {
            let task = &batch.tasks[result.task_index];
            let unexpected_global_write = result.output.result.is_ok()
                && result.output.memory.differs_outside_overlay(
                    &task.entity_memory,
                    &[ENTITY_MEMORY, TEMPORARY_MEMORY],
                );
            if unexpected_global_write {
                self.accumulate_parallel_callback_profile(task, &result, true, stage);
                let active_index = task.active_index;
                if self.profiling {
                    self.frame_profile.parallel_ordered_callbacks +=
                        (active.len() - active_index) as u64;
                }
                self.invoke_entity(task.entity_id, stage)?;
                for &id in &active[active_index + 1..] {
                    self.invoke_entity(id, stage)?;
                }
                return Ok(true);
            }
            self.commit_parallel_callback(task, result, stage)?;
        }
        Ok(false)
    }

    fn accumulate_parallel_callback_profile(
        &mut self,
        task: &ParallelCallbackTask,
        callback: &ParallelCallbackResult,
        speculative: bool,
        stage: LifecycleStage,
    ) {
        let output = &callback.output;
        self.frame_profile.sono_gcc_regions_executed += output.sono_gcc_regions_executed;
        self.frame_profile.sono_gcc_vm_to_native_cut_calls +=
            output.sono_gcc_vm_to_native_cut_calls;
        self.frame_profile.sono_gcc_overflow_input_regions +=
            output.sono_gcc_overflow_input_regions;
        self.frame_profile.sono_gcc_region_dispatch += output.sono_gcc_profile_times.0;
        self.frame_profile.sono_gcc_vm_cut_evaluation += output.sono_gcc_profile_times.1;
        self.frame_profile.sono_gcc_native_execution += output.sono_gcc_profile_times.2;
        record_sono_gcc_callback_profile(
            self.profiling,
            &mut self.frame_profile,
            stage,
            &task.archetype_name,
            SonoGccCallbackMetrics::from_output(output),
        );
        if self.profiling {
            self.frame_profile.callbacks += 1;
            self.frame_profile.callback_vm_construction += callback.vm_construction;
            self.frame_profile.callback_context_setup += callback.context_setup;
            self.frame_profile.callback_memory_setup += callback.memory_setup;
            self.frame_profile.callback_execute += callback.execution;
            self.frame_profile.evaluations += output.evaluations as u64;
            self.frame_profile.function_dispatches += output.function_dispatches;
            self.frame_profile.memory_entries_copied += output.memory.copied_entries();
            self.frame_profile.parallel_callbacks += 1;
            if speculative {
                self.frame_profile.parallel_speculative_callbacks += 1;
            }
        }
    }

    fn commit_parallel_callback(
        &mut self,
        task: &ParallelCallbackTask,
        callback: ParallelCallbackResult,
        stage: LifecycleStage,
    ) -> Result<f64> {
        self.accumulate_parallel_callback_profile(task, &callback, false, stage);
        let mut output = callback.output;
        self.report_compatibility_warnings(std::mem::take(&mut output.compatibility_warnings));
        let result = match output.result {
            Ok(value) => value,
            Err(error) => {
                let callback_error = error.context(format!(
                    "entity {} ({}) {stage:?} callback node {}",
                    task.entity_id, task.archetype_name, task.node
                ));
                self.frame_vm_evaluations += output.evaluations as u64;
                self.frame_spawn_requests += output.spawn_queue.len() as u64;
                for (name, count) in output.function_counts {
                    *self.frame_function_counts.entry(name).or_default() += count;
                }
                return Err(callback_error);
            }
        };

        let commit_start = self.profiling.then(std::time::Instant::now);
        let requests = output.spawn_queue;
        self.frame_vm_evaluations += output.evaluations as u64;
        self.frame_spawn_requests += requests.len() as u64;
        if self.entities[task.entity_id].has_entity_data && stage == LifecycleStage::Preprocess {
            self.entities[task.entity_id].entity_data = self.entity_data_row(task.entity_id)?;
        }
        let (global_memory, entity_memory) = output.memory.into_watch_entity_parts(
            ENTITY_MEMORY,
            &[ENTITY_DATA, ENTITY_SHARED_MEMORY, TEMPORARY_MEMORY],
        );
        self.global_memory = global_memory;
        self.entities[task.entity_id].memory = entity_memory;
        self.callback_log.push(CallbackRecord {
            entity_id: Some(task.entity_id),
            archetype: task.archetype_name.clone(),
            stage,
            node: task.node,
        });
        self.frame_display_list
            .sprites
            .extend(output.display_list.sprites);
        self.frame_scheduled_effects
            .extend(output.scheduled_effects);
        self.scheduled_life_changes
            .extend(output.scheduled_life_changes);
        self.frame_scheduled_looped_effects
            .extend(output.scheduled_looped_effects);
        self.frame_scheduled_looped_effect_stops
            .extend(output.scheduled_looped_effect_stops);
        self.frame_audio_events.extend(output.audio_events);
        self.frame_destroyed_particle_effects
            .extend(output.destroyed_particle_effects);
        self.frame_particle_events.extend(output.particle_events);
        self.frame_debug_events.extend(output.debug_events);
        for (name, count) in output.function_counts {
            *self.frame_function_counts.entry(name).or_default() += count;
        }
        self.frame_skin_checks.extend(output.skin_checks);
        for request in requests {
            self.enqueue_spawn(request.archetype_id, request.data)?;
        }
        if stage == LifecycleStage::Initialize {
            self.entities[task.entity_id].initialized = true;
        }
        if let Some(start) = commit_start {
            self.frame_profile.callback_commit += start.elapsed();
        }
        Ok(result)
    }

    fn invoke_entity(&mut self, id: usize, stage: LifecycleStage) -> Result<f64> {
        self.host_control.check_cancelled()?;
        let archetype_index = self
            .entities
            .get(id)
            .context("entity id out of range")?
            .archetype_index;
        let archetype = &self.archetype_defs[archetype_index];
        let Some(value) = callback_ref(archetype, stage) else {
            if stage == LifecycleStage::Initialize {
                self.entities[id].initialized = true;
            }
            return Ok(0.0);
        };
        let node = callback_index(value)
            .with_context(|| format!("invalid {stage:?} callback for {}", archetype.name))?;
        let track_callback = self.collect_vm_accounting || self.profiling;
        self.callback_invocations += 1;
        let record = track_callback.then(|| CallbackRecord {
            entity_id: Some(id),
            archetype: archetype.name.clone(),
            stage,
            node,
        });
        let archetype_name = archetype.name.as_str();
        if self.profiling {
            self.frame_profile.callbacks += 1;
        }
        let phase_start = self.profiling.then(std::time::Instant::now);
        let mut vm = WatchVm::new(&self.watch.nodes);
        vm.set_experimental_mode(self.runtime_mode);
        if self.runtime_mode == crate::experimental_vm::RuntimeMode::Strict {
            vm.set_compiled_graph(Some(&self.compiled_graph));
        } else {
            vm.set_experimental_memory(self.experimental_memory.take());
        }
        vm.set_fast_temp_memory(true);
        let (temp_buf, temp_hw) = std::mem::take(&mut self.temp_scratch);
        vm.set_temp_scratch(temp_buf, temp_hw);
        vm.set_profiling(self.profiling);
        vm.set_accounting(self.collect_vm_accounting);
        vm.set_sono_gcc_program(self.sono_gcc_program.clone());
        if let Some(start) = phase_start {
            self.frame_profile.callback_vm_construction += start.elapsed();
        }
        vm.set_evaluation_limit(self.callback_evaluation_limit(stage));
        if let Some(target) = self
            .diagnostic_target
            .filter(|target| target.entity_id == id && target.stage == stage)
        {
            vm.enable_limit_diagnostics(target.event_capacity)?;
        }
        let phase_start = self.profiling.then(std::time::Instant::now);
        std::mem::swap(&mut vm.context, &mut self.context);
        vm.context.entity_data_array_writable = stage == LifecycleStage::Preprocess;
        vm.context.lifecycle_stage = Some(stage as u8);
        vm.context.entity_id = Some(id);
        match &mut vm.context.entity_archetype {
            Some(existing) => {
                existing.clear();
                existing.push_str(archetype_name);
            }
            None => vm.context.entity_archetype = Some(archetype_name.to_owned()),
        }
        let stage_str = stage_name(stage);
        match &mut vm.context.callback_name {
            Some(existing) => {
                existing.clear();
                existing.push_str(stage_str);
            }
            None => vm.context.callback_name = Some(stage_str.to_owned()),
        }
        vm.context.callback_node = Some(node);
        vm.set_draw_tracing(self.trace_draws);
        vm.context.has_entity_data = self.entities[id].has_entity_data;
        vm.context.has_entity_shared_memory = self.entities[id].has_shared_memory;
        vm.context.entity_info = (!self.entities[id].spawned).then_some([
            id as f64,
            archetype_index as f64,
            if self.entities[id].active { 1.0 } else { 0.0 },
        ]);
        if let Some(start) = phase_start {
            self.frame_profile.callback_context_setup += start.elapsed();
        }
        let phase_start = self.profiling.then(std::time::Instant::now);
        let owned_entity_mem = std::mem::take(&mut self.entities[id].memory);
        vm.memory = Memory::callback_view_owned(&self.global_memory, owned_entity_mem);
        vm.memory.retain_other_than(TEMPORARY_MEMORY);
        if let Some(start) = phase_start {
            self.frame_profile.callback_memory_setup += start.elapsed();
        }
        let phase_start = self.profiling.then(std::time::Instant::now);
        let execution = vm.execute(node);
        if self.runtime_mode != crate::experimental_vm::RuntimeMode::Strict {
            self.experimental_memory = vm.take_experimental_memory();
        }
        std::mem::swap(&mut vm.context, &mut self.context);
        self.context.entity_data_array_writable = false;
        self.context.lifecycle_stage = None;
        self.context.entity_id = None;
        self.context.callback_node = None;
        self.context.has_entity_data = false;
        self.context.has_entity_shared_memory = false;
        self.context.entity_info = None;
        self.temp_scratch = vm.take_temp_scratch();
        self.report_compatibility_warnings(vm.take_compatibility_warnings());
        if self.profiling {
            self.frame_profile.memory_entries_copied += vm.memory.copied_entries();
        }
        self.frame_profile.sono_gcc_regions_executed += vm.sono_gcc_regions_executed();
        self.frame_profile.sono_gcc_vm_to_native_cut_calls += vm.sono_gcc_vm_to_native_cut_calls();
        self.frame_profile.sono_gcc_overflow_input_regions += vm.sono_gcc_overflow_input_regions();
        let (dispatch, cuts, native) = vm.sono_gcc_profile_times();
        self.frame_profile.sono_gcc_region_dispatch += dispatch;
        self.frame_profile.sono_gcc_vm_cut_evaluation += cuts;
        self.frame_profile.sono_gcc_native_execution += native;
        record_sono_gcc_callback_profile(
            self.profiling,
            &mut self.frame_profile,
            stage,
            archetype_name,
            SonoGccCallbackMetrics::from_vm(&vm),
        );
        if self.profiling {
            if let Some(start) = phase_start {
                self.frame_profile.callback_execute += start.elapsed();
            }
            self.frame_profile.evaluations += vm.evaluation_count() as u64;
            self.frame_profile.function_dispatches += vm.profile_function_dispatches;
        }
        let result = match execution {
            Ok(result) => result,
            Err(error) => {
                let callback_error = error.context(format!(
                    "entity {id} ({archetype_name}) {stage:?} callback node {node}"
                ));
                self.frame_vm_evaluations += vm.evaluation_count() as u64;
                self.frame_spawn_requests += vm.spawn_queue.len() as u64;
                for (name, count) in &vm.function_counts {
                    *self.frame_function_counts.entry(name.clone()).or_default() += count;
                }
                if let Some(trace) = vm.diagnostic_report() {
                    let partial_summary = format!(
                        "Partial frame counters: callbacks_completed={}, vm_evaluations={}, spawn_requests_produced={}, spawned_entities={}, draw_operations={}",
                        self.callback_log.len(),
                        self.frame_vm_evaluations,
                        self.frame_spawn_requests,
                        self.entities.iter().filter(|entity| entity.spawned).count(),
                        self.frame_function_counts.get("Draw").copied().unwrap_or(0)
                    );
                    return Err(anyhow!(
                        "{:#}\n{}\n{}",
                        callback_error,
                        partial_summary,
                        trace
                    ));
                }
                return Err(callback_error);
            }
        };
        let commit_start = self.profiling.then(std::time::Instant::now);
        let requests = std::mem::take(&mut vm.spawn_queue);
        self.frame_vm_evaluations += vm.evaluation_count() as u64;
        self.frame_spawn_requests += requests.len() as u64;
        if self.entities[id].has_entity_data && stage == LifecycleStage::Preprocess {
            self.entities[id].entity_data = self.entity_data_row(id)?;
        }
        let (global_memory, entity_memory) = vm.memory.into_watch_entity_parts(
            ENTITY_MEMORY,
            &[ENTITY_DATA, ENTITY_SHARED_MEMORY, TEMPORARY_MEMORY],
        );
        self.global_memory = global_memory;
        // Entity Memory is the only per-entity persistent block. The split
        // keeps the next callback from reapplying this entity's global snapshot.
        self.entities[id].memory = entity_memory;
        if let Some(record) = record {
            self.callback_log.push(record);
        }
        self.frame_display_list
            .sprites
            .extend(vm.display_list.sprites);
        self.frame_scheduled_effects.extend(vm.scheduled_effects);
        self.scheduled_life_changes
            .extend(vm.scheduled_life_changes);
        self.frame_scheduled_looped_effects
            .extend(vm.scheduled_looped_effects);
        self.frame_scheduled_looped_effect_stops
            .extend(vm.scheduled_looped_effect_stops);
        self.frame_audio_events.extend(vm.audio_events);
        self.frame_destroyed_particle_effects
            .extend(vm.destroyed_particle_effects);
        self.frame_particle_events.extend(vm.particle_events);
        self.frame_debug_events.extend(vm.debug_events);
        for (name, count) in vm.function_counts {
            *self.frame_function_counts.entry(name).or_default() += count;
        }
        self.frame_skin_checks.extend(vm.skin_checks);
        for request in requests {
            self.enqueue_spawn(request.archetype_id, request.data)?;
        }
        if stage == LifecycleStage::Initialize {
            self.entities[id].initialized = true;
        }
        if let Some(start) = commit_start {
            self.frame_profile.callback_commit += start.elapsed();
        }
        Ok(result)
    }

    fn invoke_global(&mut self, stage: LifecycleStage, node: usize) -> Result<f64> {
        self.host_control.check_cancelled()?;
        if self.profiling {
            self.frame_profile.callbacks += 1;
        }
        let phase_start = self.profiling.then(std::time::Instant::now);
        let mut vm = WatchVm::new(&self.watch.nodes);
        vm.set_experimental_mode(self.runtime_mode);
        if self.runtime_mode == crate::experimental_vm::RuntimeMode::Strict {
            vm.set_compiled_graph(Some(&self.compiled_graph));
        } else {
            vm.set_experimental_memory(self.experimental_memory.take());
        }
        vm.set_fast_temp_memory(true);
        let (temp_buf, temp_hw) = std::mem::take(&mut self.temp_scratch);
        vm.set_temp_scratch(temp_buf, temp_hw);
        vm.set_profiling(self.profiling);
        vm.set_accounting(self.collect_vm_accounting);
        vm.set_sono_gcc_program(self.sono_gcc_program.clone());
        if let Some(start) = phase_start {
            self.frame_profile.callback_vm_construction += start.elapsed();
        }
        vm.set_evaluation_limit(self.callback_evaluation_limit(stage));
        let phase_start = self.profiling.then(std::time::Instant::now);
        std::mem::swap(&mut vm.context, &mut self.context);
        let stage_str = stage_name(stage);
        match &mut vm.context.callback_name {
            Some(existing) => {
                existing.clear();
                existing.push_str(stage_str);
            }
            None => vm.context.callback_name = Some(stage_str.to_owned()),
        }
        vm.context.callback_node = Some(node);
        vm.set_draw_tracing(self.trace_draws);
        if let Some(start) = phase_start {
            self.frame_profile.callback_context_setup += start.elapsed();
        }
        let phase_start = self.profiling.then(std::time::Instant::now);
        vm.memory = Memory::fork(&self.global_memory);
        vm.memory.retain_other_than(TEMPORARY_MEMORY);
        if let Some(start) = phase_start {
            self.frame_profile.callback_memory_setup += start.elapsed();
        }
        let phase_start = self.profiling.then(std::time::Instant::now);
        let execution = vm.execute(node);
        if self.runtime_mode != crate::experimental_vm::RuntimeMode::Strict {
            self.experimental_memory = vm.take_experimental_memory();
        }
        std::mem::swap(&mut vm.context, &mut self.context);
        self.context.callback_node = None;
        self.temp_scratch = vm.take_temp_scratch();
        self.report_compatibility_warnings(vm.take_compatibility_warnings());
        if self.profiling {
            self.frame_profile.memory_entries_copied += vm.memory.copied_entries();
        }
        self.frame_profile.sono_gcc_regions_executed += vm.sono_gcc_regions_executed();
        self.frame_profile.sono_gcc_vm_to_native_cut_calls += vm.sono_gcc_vm_to_native_cut_calls();
        self.frame_profile.sono_gcc_overflow_input_regions += vm.sono_gcc_overflow_input_regions();
        let (dispatch, cuts, native) = vm.sono_gcc_profile_times();
        self.frame_profile.sono_gcc_region_dispatch += dispatch;
        self.frame_profile.sono_gcc_vm_cut_evaluation += cuts;
        self.frame_profile.sono_gcc_native_execution += native;
        record_sono_gcc_callback_profile(
            self.profiling,
            &mut self.frame_profile,
            stage,
            "<global>",
            SonoGccCallbackMetrics::from_vm(&vm),
        );
        if self.profiling {
            if let Some(start) = phase_start {
                self.frame_profile.callback_execute += start.elapsed();
            }
            self.frame_profile.evaluations += vm.evaluation_count() as u64;
            self.frame_profile.function_dispatches += vm.profile_function_dispatches;
        }
        let result = execution.with_context(|| format!("global {stage:?} callback node {node}"))?;
        let commit_start = self.profiling.then(std::time::Instant::now);
        let requests = std::mem::take(&mut vm.spawn_queue);
        self.frame_vm_evaluations += vm.evaluation_count() as u64;
        self.frame_spawn_requests += requests.len() as u64;
        self.global_memory = vm.memory.into_global_memory(&[TEMPORARY_MEMORY]);
        self.callback_log.push(CallbackRecord {
            entity_id: None,
            archetype: "<global>".into(),
            stage,
            node,
        });
        self.frame_display_list
            .sprites
            .extend(vm.display_list.sprites);
        self.frame_scheduled_effects.extend(vm.scheduled_effects);
        self.scheduled_life_changes
            .extend(vm.scheduled_life_changes);
        self.frame_scheduled_looped_effects
            .extend(vm.scheduled_looped_effects);
        self.frame_scheduled_looped_effect_stops
            .extend(vm.scheduled_looped_effect_stops);
        self.frame_audio_events.extend(vm.audio_events);
        self.frame_destroyed_particle_effects
            .extend(vm.destroyed_particle_effects);
        self.frame_particle_events.extend(vm.particle_events);
        self.frame_debug_events.extend(vm.debug_events);
        for (name, count) in vm.function_counts {
            *self.frame_function_counts.entry(name).or_default() += count;
        }
        self.frame_skin_checks.extend(vm.skin_checks);
        for request in requests {
            self.enqueue_spawn(request.archetype_id, request.data)?;
        }
        if let Some(start) = commit_start {
            self.frame_profile.callback_commit += start.elapsed();
        }
        Ok(result)
    }

    fn enqueue_spawn(&mut self, archetype_id: i64, data: Vec<f64>) -> Result<usize> {
        if self
            .compatibility_runtime_entity_cap
            .is_some_and(|cap| self.entities.len() >= cap)
        {
            bail!("bounded compatibility Watch run reached its runtime entity limit");
        }
        let archetype_index = usize::try_from(archetype_id)
            .ok()
            .filter(|&index| index < self.watch.archetypes.len())
            .ok_or_else(|| anyhow!("Spawn references unknown archetype id {archetype_id}"))?;
        let id = self.entities.len();
        let mut memory = Memory::new();
        memory.set_fp64_mode(self.runtime_mode.uses_fp64_memory());
        let memory_length = self
            .context
            .entity_memory_length
            .unwrap_or(LEGACY_ENTITY_MEMORY_LENGTH);
        for (slot, value) in data.into_iter().take(memory_length).enumerate() {
            memory.set(ENTITY_MEMORY, slot, value);
        }
        self.entities.push(WatchEntity {
            id,
            archetype_index,
            archetype: self.archetype_defs[archetype_index].name.clone(),
            level_entity_index: None,
            name: None,
            spawned: true,
            has_entity_data: false,
            has_shared_memory: false,
            entity_data: Vec::new(),
            memory,
            shared_memory: Memory::new(),
            schedule: None,
            active: false,
            initialized: false,
        });
        self.pending.push(id);
        self.schedules_dirty = true;
        Ok(id)
    }

    fn entity_data_row(&self, id: usize) -> Result<Vec<f64>> {
        let length = self
            .context
            .entity_data_length
            .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
        let mut row = zeroed_watch_values(length, "Entity Data entity row")?;
        let Some(start) = id.checked_mul(length) else {
            return Ok(row);
        };
        let Some(end) = start.checked_add(length) else {
            return Ok(row);
        };
        if let Ok(values) = self.context.entity_data_array.read() {
            if let Some(source) = values.get(start..end) {
                row.copy_from_slice(source);
            }
        }
        Ok(row)
    }

    fn set_entity_info_active(&mut self, id: usize, active: bool) {
        if let Ok(mut values) = self.context.entity_info_array.write() {
            let active_slot = id.saturating_mul(3).saturating_add(2);
            if let Some(value) = values.get_mut(active_slot) {
                *value = if active { 1.0 } else { 0.0 };
            }
        }
    }
}
