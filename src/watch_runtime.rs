//! Generic host for Sonolus WatchData entities.

use crate::{
    formats::LevelData,
    runtime::{
        AudioEffectEvent, DebugEvent, DestroyedParticleEffect, DisplayList, Memory,
        ParticleEffectEvent, ScheduledEffect, ScheduledLifeChange, ScheduledLoopedEffect,
        ScheduledLoopedEffectStop, VmContext, WatchCompatibilityPolicy, WatchVm,
        WatchVmCallbackOutput,
    },
    sono_gcc::{SonoGccProgram, WatchExecutionMode},
    watch::{WatchArchetype, WatchData},
};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    io::Read,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread::{self, JoinHandle},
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
const RUNTIME_UI_CONFIGURATION: i64 = 1007;
const RUNTIME_ENVIRONMENT: i64 = 1000;
const LEVEL_OPTION: i64 = 2002;
// The VM cap is host safety machinery. Keep its old floor, scale callbacks that
// walk level data, and retain a hard ceiling for unusually large inputs.
const MIN_CALLBACK_EVALUATIONS: usize = 5_000_000;
const EVALUATIONS_PER_LEVEL_ENTITY: usize = 4_096;
const MAX_CALLBACK_EVALUATIONS: usize = 50_000_000;
// The largest supplied active wave was 152 entities; classifying it to find
// 107 safe callbacks still lost wall time. Skip scheduler analysis below 192.
const MIN_PARALLEL_STAGE_ENTITIES: usize = 192;
// A/B measurements on the supplied charts showed that batches up to 107
// callbacks cost more to schedule than they saved. Keep these ordered unless
// a contiguous batch exceeds the measured loss range.
const MIN_PARALLEL_BATCH_CALLBACKS: usize = 128;
const MAX_REPLAY_DATA_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
const MAX_REPLAY_STREAM_ENTRIES: usize = 1_000_000;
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

fn checked_replay_entry_total(total: usize, additional: usize) -> Result<usize> {
    let total = total
        .checked_add(additional)
        .context("Replay Data stream entry count overflowed")?;
    if total > MAX_REPLAY_STREAM_ENTRIES {
        bail!("Replay Data contains more than {MAX_REPLAY_STREAM_ENTRIES} stream entries");
    }
    Ok(total)
}

/// Replay-provided Watch streams after decoding the official delta encoding.
/// This is optional host input; normal level renders do not require a replay.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WatchReplayStreams {
    streams: BTreeMap<i64, Vec<(f64, f64)>>,
}

#[derive(Deserialize)]
struct ReplayDataStream {
    id: i64,
    keys: Vec<f64>,
    values: Vec<f64>,
}

#[derive(Deserialize, Default)]
struct ReplayDataStreamSection {
    #[serde(default)]
    streams: Vec<ReplayDataStream>,
}

impl WatchReplayStreams {
    /// Decode the gzip-compressed JSON Replay Data resource's optional streams.
    /// Expansion is bounded because replay files are external input.
    pub fn from_gzip_json(data: &[u8]) -> Result<Self> {
        if !data.starts_with(&[0x1f, 0x8b]) {
            bail!("Replay Data must be gzip-compressed JSON");
        }
        let mut decoder = flate2::read::GzDecoder::new(data);
        let mut json = Vec::new();
        decoder
            .by_ref()
            .take((MAX_REPLAY_DATA_UNCOMPRESSED_BYTES as u64) + 1)
            .read_to_end(&mut json)
            .context("decompressing Replay Data")?;
        if json.len() > MAX_REPLAY_DATA_UNCOMPRESSED_BYTES {
            bail!(
                "decompressed Replay Data exceeds the {MAX_REPLAY_DATA_UNCOMPRESSED_BYTES}-byte limit"
            );
        }
        let section: ReplayDataStreamSection =
            serde_json::from_slice(&json).context("decoding Replay Data streams")?;

        let mut streams = BTreeMap::new();
        let mut total_entries = 0usize;
        for stream in section.streams {
            if stream.keys.len() != stream.values.len() {
                bail!(
                    "Replay Data stream {} has {} keys and {} values",
                    stream.id,
                    stream.keys.len(),
                    stream.values.len()
                );
            }
            total_entries = checked_replay_entry_total(total_entries, stream.keys.len())?;
            let mut key = 0.0;
            let mut value = 0.0;
            let mut previous_key = None;
            let mut events = Vec::with_capacity(stream.keys.len());
            for (key_delta, value_delta) in stream.keys.into_iter().zip(stream.values) {
                if !key_delta.is_finite() || !value_delta.is_finite() {
                    bail!(
                        "Replay Data stream {} contains a non-finite delta",
                        stream.id
                    );
                }
                key += key_delta;
                value += value_delta;
                if !key.is_finite() || !value.is_finite() {
                    bail!(
                        "Replay Data stream {} delta accumulation overflowed",
                        stream.id
                    );
                }
                if previous_key.is_some_and(|previous| key < previous) {
                    bail!("Replay Data stream {} keys are not ordered", stream.id);
                }
                previous_key = Some(key);
                events.push((key, value));
            }
            if streams.insert(stream.id, events).is_some() {
                bail!("Replay Data contains duplicate stream id {}", stream.id);
            }
        }
        Ok(Self { streams })
    }

    fn into_vm_stream_map(self) -> BTreeMap<(i64, i64), Vec<(f64, f64)>> {
        self.streams
            .into_iter()
            .map(|(id, events)| ((id, 0), events))
            .collect()
    }

    pub fn len(&self) -> usize {
        self.streams.len()
    }

    pub fn is_empty(&self) -> bool {
        self.streams.is_empty()
    }
}

fn callback_evaluation_limit(level_entity_count: usize) -> usize {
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

#[derive(Debug, Clone, Default)]
pub struct FrameRuntimeProfile {
    pub frame_count: u64,
    pub frame: std::time::Duration,
    pub preprocess: std::time::Duration,
    pub update_spawn: std::time::Duration,
    pub scheduling: std::time::Duration,
    pub activation: std::time::Duration,
    pub update_sequential: std::time::Duration,
    pub update_parallel: std::time::Duration,
    pub report_materialization: std::time::Duration,
    pub callback_vm_construction: std::time::Duration,
    pub callback_context_setup: std::time::Duration,
    pub callback_memory_setup: std::time::Duration,
    pub callback_execute: std::time::Duration,
    pub callback_commit: std::time::Duration,
    pub callbacks: u64,
    pub evaluations: u64,
    pub function_dispatches: u64,
    pub sono_gcc_regions_executed: u64,
    /// Scalar results evaluated by WatchVm and passed into native regions.
    pub sono_gcc_vm_to_native_cut_calls: u64,
    /// Regions that exceeded stack input storage and needed a heap buffer.
    pub sono_gcc_overflow_input_regions: u64,
    /// Detailed size histogram, collected only when Watch profiling is enabled.
    pub sono_gcc_region_size_executions: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    /// VM cut inputs attributed to each successful native region size bucket.
    pub sono_gcc_region_size_cut_calls: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    /// Singleton regions routed back through WatchVm by the dispatch policy.
    pub sono_gcc_small_region_bypasses: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    /// Dynamic VM operations evaluated as scalar inputs to native regions.
    pub sono_gcc_cut_operation_counts: BTreeMap<String, u64>,
    /// Dynamic region and cut counts by Watch lifecycle stage and archetype.
    pub sono_gcc_callback_hotspots: BTreeMap<String, (u64, u64)>,
    pub sono_gcc_region_dispatch: std::time::Duration,
    pub sono_gcc_vm_cut_evaluation: std::time::Duration,
    pub sono_gcc_native_execution: std::time::Duration,
    pub memory_entries_copied: u64,
    /// UpdateParallel callbacks evaluated by the pool.
    pub parallel_callbacks: u64,
    /// Speculative callbacks discarded before ordered compatibility rerun.
    pub parallel_speculative_callbacks: u64,
    /// Callbacks rerun or kept on the ordered compatibility path.
    pub parallel_ordered_callbacks: u64,
    /// Batches dispatched to persistent Watch workers.
    pub parallel_batches: u64,
    /// Sum of worker counts used by dispatched batches.
    pub parallel_worker_slots: u64,
    /// Approximate active worker time summed across all workers.
    pub parallel_worker_busy: std::time::Duration,
    /// Worker slot time available across all dispatched batches.
    pub parallel_worker_slot_time: std::time::Duration,
    /// Coordinator time spent dispatching, waiting, and collecting batches.
    pub parallel_batch_time: std::time::Duration,
    /// Estimated dispatch/wait time after subtracting the longest worker span.
    pub parallel_scheduler_wait: std::time::Duration,
    pub stepper_event_aggregation: std::time::Duration,
}

#[derive(Default)]
struct SonoGccCallbackMetrics {
    regions: u64,
    cuts: u64,
    region_sizes: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    cut_sizes: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    bypass_sizes: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    cut_operations: BTreeMap<String, u64>,
}

impl SonoGccCallbackMetrics {
    fn from_output(output: &WatchVmCallbackOutput) -> Self {
        Self {
            regions: output.sono_gcc_regions_executed,
            cuts: output.sono_gcc_vm_to_native_cut_calls,
            region_sizes: output.sono_gcc_region_size_executions,
            cut_sizes: output.sono_gcc_region_size_cut_calls,
            bypass_sizes: output.sono_gcc_small_region_bypasses,
            cut_operations: output.sono_gcc_cut_operation_counts.clone(),
        }
    }

    fn from_vm(vm: &WatchVm<'_>) -> Self {
        let (region_sizes, cut_sizes, bypass_sizes) = vm.sono_gcc_region_size_profile();
        Self {
            regions: vm.sono_gcc_regions_executed(),
            cuts: vm.sono_gcc_vm_to_native_cut_calls(),
            region_sizes,
            cut_sizes,
            bypass_sizes,
            cut_operations: vm
                .sono_gcc_cut_operation_counts()
                .iter()
                .map(|(name, count)| ((*name).to_owned(), *count))
                .collect(),
        }
    }
}

impl FrameRuntimeProfile {
    #[allow(dead_code)]
    pub(crate) fn accumulate(&mut self, other: &Self) {
        self.frame_count += other.frame_count;
        self.frame += other.frame;
        self.preprocess += other.preprocess;
        self.update_spawn += other.update_spawn;
        self.scheduling += other.scheduling;
        self.activation += other.activation;
        self.update_sequential += other.update_sequential;
        self.update_parallel += other.update_parallel;
        self.report_materialization += other.report_materialization;
        self.callback_vm_construction += other.callback_vm_construction;
        self.callback_context_setup += other.callback_context_setup;
        self.callback_memory_setup += other.callback_memory_setup;
        self.callback_execute += other.callback_execute;
        self.callback_commit += other.callback_commit;
        self.callbacks += other.callbacks;
        self.evaluations += other.evaluations;
        self.function_dispatches += other.function_dispatches;
        self.sono_gcc_regions_executed += other.sono_gcc_regions_executed;
        self.sono_gcc_vm_to_native_cut_calls += other.sono_gcc_vm_to_native_cut_calls;
        self.sono_gcc_overflow_input_regions += other.sono_gcc_overflow_input_regions;
        for index in 0..crate::sono_gcc::REGION_SIZE_BUCKET_COUNT {
            self.sono_gcc_region_size_executions[index] +=
                other.sono_gcc_region_size_executions[index];
            self.sono_gcc_region_size_cut_calls[index] +=
                other.sono_gcc_region_size_cut_calls[index];
            self.sono_gcc_small_region_bypasses[index] +=
                other.sono_gcc_small_region_bypasses[index];
        }
        for (name, count) in &other.sono_gcc_cut_operation_counts {
            *self
                .sono_gcc_cut_operation_counts
                .entry(name.clone())
                .or_default() += count;
        }
        for (name, (regions, cuts)) in &other.sono_gcc_callback_hotspots {
            let counts = self
                .sono_gcc_callback_hotspots
                .entry(name.clone())
                .or_default();
            counts.0 += regions;
            counts.1 += cuts;
        }
        self.sono_gcc_region_dispatch += other.sono_gcc_region_dispatch;
        self.sono_gcc_vm_cut_evaluation += other.sono_gcc_vm_cut_evaluation;
        self.sono_gcc_native_execution += other.sono_gcc_native_execution;
        self.memory_entries_copied += other.memory_entries_copied;
        self.parallel_callbacks += other.parallel_callbacks;
        self.parallel_speculative_callbacks += other.parallel_speculative_callbacks;
        self.parallel_ordered_callbacks += other.parallel_ordered_callbacks;
        self.parallel_batches += other.parallel_batches;
        self.parallel_worker_slots += other.parallel_worker_slots;
        self.parallel_worker_busy += other.parallel_worker_busy;
        self.parallel_worker_slot_time += other.parallel_worker_slot_time;
        self.parallel_batch_time += other.parallel_batch_time;
        self.parallel_scheduler_wait += other.parallel_scheduler_wait;
        self.stepper_event_aggregation += other.stepper_event_aggregation;
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WatchDiagnosticTarget {
    pub entity_id: usize,
    pub stage: LifecycleStage,
    pub event_capacity: usize,
}

struct ParallelCallbackTask {
    active_index: usize,
    entity_id: usize,
    archetype_name: String,
    node: usize,
    has_entity_data: bool,
    has_shared_memory: bool,
    entity_memory: Memory,
    entity_info: Option<[f64; 3]>,
}

struct ParallelCallbackBatch {
    nodes: Arc<Vec<crate::watch::EngineNode>>,
    compiled_graph: Arc<crate::runtime::CompiledWatchGraph>,
    temporary_memory_floor: usize,
    tasks: Vec<ParallelCallbackTask>,
    global_memory: Memory,
    context: VmContext,
    stage: LifecycleStage,
    profiling: bool,
    collect_vm_accounting: bool,
    level_entity_count: usize,
    sono_gcc_program: Option<Arc<SonoGccProgram>>,
    runtime_mode: crate::experimental_vm::RuntimeMode,
    host_control: Arc<dyn WatchHostControl>,
    next_task: AtomicUsize,
    stop_after: AtomicUsize,
}

struct ParallelCallbackResult {
    task_index: usize,
    output: crate::runtime::WatchVmCallbackOutput,
    vm_construction: Duration,
    context_setup: Duration,
    memory_setup: Duration,
    execution: Duration,
}

struct ParallelWorkerResult {
    worker_index: usize,
    callbacks: Vec<ParallelCallbackResult>,
    busy: Duration,
}

enum ParallelWorkerMessage {
    Run(
        Arc<ParallelCallbackBatch>,
        mpsc::Sender<ParallelWorkerResult>,
    ),
    Shutdown,
}

struct ParallelWorker {
    sender: SyncSender<ParallelWorkerMessage>,
    handle: Option<JoinHandle<()>>,
}

struct ParallelWorkerPool {
    workers: Vec<ParallelWorker>,
}

impl ParallelWorkerPool {
    fn new(count: usize) -> Result<Self> {
        let mut workers: Vec<ParallelWorker> = Vec::with_capacity(count);
        for worker_index in 0..count {
            let (sender, receiver) = mpsc::sync_channel(1);
            let handle = match thread::Builder::new()
                .name(format!("sono-watch-{worker_index}"))
                .spawn(move || parallel_worker_loop(worker_index, receiver))
            {
                Ok(handle) => handle,
                Err(error) => {
                    for worker in &workers {
                        let _ = worker.sender.send(ParallelWorkerMessage::Shutdown);
                    }
                    for worker in &mut workers {
                        if let Some(handle) = worker.handle.take() {
                            let _ = handle.join();
                        }
                    }
                    return Err(error.into());
                }
            };
            workers.push(ParallelWorker {
                sender,
                handle: Some(handle),
            });
        }
        Ok(Self { workers })
    }

    fn worker_count(&self) -> usize {
        self.workers.len()
    }

    fn run(
        &self,
        batch: Arc<ParallelCallbackBatch>,
        active_workers: usize,
    ) -> Result<(Vec<ParallelCallbackResult>, Duration, Duration, Duration)> {
        let wall_start = std::time::Instant::now();
        let (sender, receiver) = mpsc::channel();
        for (worker_index, worker) in self.workers.iter().take(active_workers).enumerate() {
            worker
                .sender
                .send(ParallelWorkerMessage::Run(batch.clone(), sender.clone()))
                .with_context(|| format!("sending Watch work to worker {worker_index}"))?;
        }
        drop(sender);
        let mut results = Vec::new();
        let mut worker_busy = Duration::ZERO;
        let mut longest_worker = Duration::ZERO;
        let mut worker_ids = BTreeSet::new();
        let mut responses = 0;
        for response in receiver {
            responses += 1;
            if !worker_ids.insert(response.worker_index) {
                bail!(
                    "Watch worker {} returned twice for one batch",
                    response.worker_index
                );
            }
            worker_busy += response.busy;
            longest_worker = longest_worker.max(response.busy);
            results.extend(response.callbacks);
        }
        if responses != active_workers {
            bail!("Watch worker pool returned {responses} of {active_workers} batch results");
        }
        results.sort_by_key(|result| result.task_index);
        let wall = wall_start.elapsed();
        Ok((
            results,
            worker_busy,
            wall,
            wall.saturating_sub(longest_worker),
        ))
    }
}

impl Drop for ParallelWorkerPool {
    fn drop(&mut self) {
        for worker in &self.workers {
            let _ = worker.sender.send(ParallelWorkerMessage::Shutdown);
        }
        for worker in &mut self.workers {
            if let Some(handle) = worker.handle.take() {
                let _ = handle.join();
            }
        }
    }
}

fn parallel_worker_loop(worker_index: usize, receiver: Receiver<ParallelWorkerMessage>) {
    while let Ok(message) = receiver.recv() {
        let ParallelWorkerMessage::Run(batch, sender) = message else {
            break;
        };
        let busy_start = std::time::Instant::now();
        let mut callbacks = Vec::new();
        let mut worker_context: Option<VmContext> = None;
        loop {
            if batch.host_control.is_cancelled() {
                break;
            }
            let task_index = batch.next_task.fetch_add(1, Ordering::Relaxed);
            if task_index >= batch.tasks.len()
                || task_index > batch.stop_after.load(Ordering::Acquire)
            {
                break;
            }
            let task = &batch.tasks[task_index];
            let context = worker_context.get_or_insert_with(|| {
                let mut context = batch.context.clone();
                context.entity_data_array_writable = false;
                context.lifecycle_stage = Some(batch.stage as u8);
                context.callback_name = Some(format!("{:?}", batch.stage));
                context
            });
            let result = execute_parallel_callback(&batch, task_index, task, context);
            let unexpected_shared_write = result.output.result.is_ok()
                && result.output.memory.differs_outside_overlay(
                    &task.entity_memory,
                    &[ENTITY_MEMORY, TEMPORARY_MEMORY],
                );
            if result.output.result.is_err() || unexpected_shared_write {
                batch.stop_after.fetch_min(task_index, Ordering::AcqRel);
            }
            callbacks.push(result);
        }
        let busy = busy_start.elapsed();
        if sender
            .send(ParallelWorkerResult {
                worker_index,
                callbacks,
                busy,
            })
            .is_err()
        {
            break;
        }
    }
}

fn execute_parallel_callback(
    batch: &ParallelCallbackBatch,
    task_index: usize,
    task: &ParallelCallbackTask,
    worker_context: &mut VmContext,
) -> ParallelCallbackResult {
    let phase_start = batch.profiling.then(std::time::Instant::now);
    let mut vm =
        WatchVm::new_with_stack_floor(batch.nodes.as_slice(), batch.temporary_memory_floor);
    vm.set_experimental_mode(batch.runtime_mode);
    if batch.runtime_mode == crate::experimental_vm::RuntimeMode::Strict {
        vm.set_compiled_graph(Some(&batch.compiled_graph));
    }
    vm.set_fast_temp_memory(true);
    vm.set_profiling(batch.profiling);
    vm.set_accounting(batch.collect_vm_accounting);
    vm.set_sono_gcc_program(batch.sono_gcc_program.clone());
    if let Some(start) = phase_start {
        let vm_construction = start.elapsed();
        let context_start = batch.profiling.then(std::time::Instant::now);
        vm.set_evaluation_limit(callback_evaluation_limit(batch.level_entity_count));
        std::mem::swap(&mut vm.context, worker_context);
        vm.context.entity_id = Some(task.entity_id);
        if let Some(archetype) = vm.context.entity_archetype.as_mut() {
            archetype.clear();
            archetype.push_str(&task.archetype_name);
        } else {
            vm.context.entity_archetype = Some(task.archetype_name.clone());
        }
        vm.context.callback_node = Some(task.node);
        vm.context.has_entity_data = task.has_entity_data;
        vm.context.has_entity_shared_memory = task.has_shared_memory;
        vm.context.entity_info = task.entity_info;
        let context_setup = context_start.map_or(Duration::ZERO, |start| start.elapsed());
        let memory_start = batch.profiling.then(std::time::Instant::now);
        vm.memory = Memory::callback_view(&batch.global_memory, &task.entity_memory);
        vm.memory.retain_other_than(TEMPORARY_MEMORY);
        let memory_setup = memory_start.map_or(Duration::ZERO, |start| start.elapsed());
        let execute_start = batch.profiling.then(std::time::Instant::now);
        let execution = vm.execute(task.node);
        let execution_time = execute_start.map_or(Duration::ZERO, |start| start.elapsed());
        std::mem::swap(&mut vm.context, worker_context);
        let output = vm.into_callback_output(execution);
        ParallelCallbackResult {
            task_index,
            output,
            vm_construction,
            context_setup,
            memory_setup,
            execution: execution_time,
        }
    } else {
        vm.set_evaluation_limit(callback_evaluation_limit(batch.level_entity_count));
        std::mem::swap(&mut vm.context, worker_context);
        vm.context.entity_id = Some(task.entity_id);
        if let Some(archetype) = vm.context.entity_archetype.as_mut() {
            archetype.clear();
            archetype.push_str(&task.archetype_name);
        } else {
            vm.context.entity_archetype = Some(task.archetype_name.clone());
        }
        vm.context.callback_node = Some(task.node);
        vm.context.has_entity_data = task.has_entity_data;
        vm.context.has_entity_shared_memory = task.has_shared_memory;
        vm.context.entity_info = task.entity_info;
        vm.memory = Memory::callback_view(&batch.global_memory, &task.entity_memory);
        vm.memory.retain_other_than(TEMPORARY_MEMORY);
        let execution = vm.execute(task.node);
        std::mem::swap(&mut vm.context, worker_context);
        ParallelCallbackResult {
            task_index,
            output: vm.into_callback_output(execution),
            vm_construction: Duration::ZERO,
            context_setup: Duration::ZERO,
            memory_setup: Duration::ZERO,
            execution: Duration::ZERO,
        }
    }
}

/// Watch host. Level entities are kept in source order; callback `order` only
/// changes the order within a lifecycle system and ties preserve source order.
pub struct WatchRuntime<'a> {
    host_control: Arc<dyn WatchHostControl>,
    watch: Cow<'a, WatchData>,
    level_entity_count: usize,
    temporary_memory_floor: usize,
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
    sono_gcc_precompile_deferred: bool,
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
}

/// Deterministic snapshot of all mutable Watch runtime state at a frame boundary.
/// Enables exact backward/forward seeking from a cached checkpoint without
/// re-simulating from frame 0.
#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct WatchRuntimeCheckpoint {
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
    next_looped_effect_id: i64,
    streams: BTreeMap<(i64, i64), Vec<(f64, f64)>>,
    stream_entry_count: usize,
    random_state: u64,
    experimental_memory: Option<crate::experimental_vm::ExperimentalSnapshot>,
}

impl WatchRuntime<'static> {
    #[allow(dead_code)]
    pub fn new_owned(watch: WatchData, level: &LevelData) -> Result<Self> {
        Self::new_with_watch(Cow::Owned(watch), level)
    }
}

impl<'a> WatchRuntime<'a> {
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
        Ok(WatchRuntimeCheckpoint {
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
            next_looped_effect_id: self
                .context
                .next_looped_effect_id
                .load(std::sync::atomic::Ordering::SeqCst),
            streams,
            stream_entry_count: self
                .context
                .stream_entry_count
                .load(std::sync::atomic::Ordering::SeqCst),
            random_state: self
                .context
                .random_state
                .load(std::sync::atomic::Ordering::SeqCst),
            experimental_memory: self
                .experimental_memory
                .as_deref()
                .map(|mem| mem.checkpoint()),
        })
    }

    #[allow(dead_code)]
    pub(crate) fn restore_checkpoint(&mut self, cp: &WatchRuntimeCheckpoint) -> Result<()> {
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
        self.context.next_looped_effect_id.store(
            cp.next_looped_effect_id,
            std::sync::atomic::Ordering::SeqCst,
        );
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
        Ok(())
    }

    /// Select whether underspecified operations use the renderer's documented
    /// approximation or fail before evaluating the operation's arguments.
    pub fn set_compatibility_policy(&mut self, policy: WatchCompatibilityPolicy) {
        self.context.compatibility_policy = policy;
    }

    /// Set the deterministic random stream seed before any Watch callback.
    pub fn set_random_seed(&mut self, seed: u64) -> Result<()> {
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
        self.compatibility_callback_evaluation_cap = Some(callback_evaluation_cap.max(1));
        self.compatibility_runtime_entity_cap = Some(runtime_entity_cap.max(self.entities.len()));
    }

    fn callback_evaluation_limit(&self) -> usize {
        self.compatibility_callback_evaluation_cap.map_or_else(
            || callback_evaluation_limit(self.level_entity_count),
            |cap| callback_evaluation_limit(self.level_entity_count).min(cap),
        )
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
        self.set_execution_mode_with_compile_policy(mode, true);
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

    pub(crate) fn set_execution_mode_with_compile_policy(
        &mut self,
        mode: WatchExecutionMode,
        compile_on_demand: bool,
    ) {
        let mode = if self.runtime_mode != crate::experimental_vm::RuntimeMode::Strict {
            WatchExecutionMode::Interpreter
        } else {
            mode
        };
        if self.execution_mode == mode
            && (mode == WatchExecutionMode::Interpreter
                || self.sono_gcc_program.is_some()
                || !compile_on_demand && !self.sono_gcc_precompile_deferred)
        {
            return;
        }
        self.execution_mode = mode;
        self.sono_gcc_program = None;
        self.sono_gcc_compile_error = None;
        self.sono_gcc_precompile_deferred = false;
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
                let result = if compile_on_demand {
                    let control = self.host_control.clone();
                    SonoGccProgram::compile_cached_detailed_with_progress(
                        &self.watch.nodes,
                        move || control.report_phase(WatchHostPhase::Compiling),
                    )
                } else {
                    let cached = SonoGccProgram::compile_if_process_cached(&self.watch.nodes);
                    self.sono_gcc_precompile_deferred = cached.as_ref().is_ok_and(Option::is_none);
                    cached.and_then(|cached| {
                        cached.ok_or_else(|| {
                            anyhow!("background precompilation has not loaded this graph yet")
                        })
                    })
                };
                self.host_control.report_phase(WatchHostPhase::Preparing);
                match result {
                    Ok(result) => {
                        self.sono_gcc_compile_time = result.timings.compilation;
                        self.sono_gcc_native_load_time = result.timings.native_load;
                        self.sono_gcc_cache_lookup_time = result.timings.cache_lookup;
                        self.sono_gcc_graph_identity_time = result.timings.graph_identity;
                        self.sono_gcc_disk_validation_time = result.timings.disk_validation;
                        self.sono_gcc_metadata_reconstruction_time =
                            result.timings.metadata_reconstruction;
                        self.sono_gcc_cache_write_time = result.timings.cache_write;
                        self.sono_gcc_cache_key = Some(result.cache_key);
                        self.sono_gcc_cache_hit = result.cache_hit;
                        self.sono_gcc_cache_write_error = result.cache_write_error;
                        self.sono_gcc_graph_nodes = result.graph_nodes;
                        self.sono_gcc_compiled_operations = result.compiled_operations;
                        self.sono_gcc_eligible_operations = result.eligible_operations;
                        self.sono_gcc_program = Some(result.program);
                    }
                    Err(error) => self.sono_gcc_compile_error = Some(format!("{error:#}")),
                }
            }
            self.host_control.log(self.execution_mode_status());
        }
    }

    pub fn execution_mode_status(&self) -> String {
        match self.execution_mode {
            WatchExecutionMode::Interpreter => "Sono VM / interpreter selected".to_owned(),
            WatchExecutionMode::SonoGcc => match (&self.sono_gcc_program, &self.sono_gcc_compile_error) {
                (Some(program), _) => format!(
                    "Sono-GCC ready ({}): {} regions, {} / {} eligible native operation nodes across {} graph nodes; compile {:.3}s, cache lookup {:.3}s, DLL load {:.3}s, cache write {:.3}s, graph identity {:.3}s, disk validation {:.3}s, metadata reconstruction {:.3}s; WatchVm executes ordered scalar cuts and retains runtime/effect semantics; other graph paths use Sono VM{} (cache key {})",
                    match self.sono_gcc_cache_hit {
                        crate::sono_gcc::CacheHit::None => "compiled".to_owned(),
                        crate::sono_gcc::CacheHit::Process => "process cache hit".to_owned(),
                        crate::sono_gcc::CacheHit::Persistent => "persistent cache hit".to_owned(),
                    },
                    program.region_count(),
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
                (_, Some(error)) if self.sono_gcc_precompile_deferred => format!(
                    "Sono-GCC precompile pending; using Sono VM for this render: {error}"
                ),
                (_, Some(error)) => {
                    format!("Sono-GCC unavailable; falling back to Sono VM: {error}")
                }
                _ => "Sono-GCC selected; native compilation has not completed; using Sono VM".to_owned(),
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
        let temporary_memory_floor = crate::runtime::temporary_memory_floor(&watch.nodes);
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
        let mut runtime = Self {
            host_control: Arc::new(NoopWatchHostControl),
            watch,
            level_entity_count,
            temporary_memory_floor,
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
                random_state: Arc::new(AtomicU64::new(crate::runtime::DEFAULT_WATCH_RANDOM_SEED)),
                ..VmContext::default()
            },
            callback_log: Vec::new(),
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
            sono_gcc_precompile_deferred: false,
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
        self.trace_draws = enabled;
    }

    pub fn set_profiling(&mut self, enabled: bool) {
        self.profiling = enabled;
    }

    pub fn set_vm_accounting(&mut self, enabled: bool) {
        self.collect_vm_accounting = enabled;
    }

    /// Bind only sprites declared by WatchData and present in the selected
    /// skin's SkinData. Engine-local numeric IDs are retained from WatchData.
    pub fn bind_skin_sprite_names(&mut self, present_names: &BTreeSet<String>) -> Result<()> {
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

    /// Override selected Level Option slots after defaults are bound and before
    /// preprocessing. Indices are the EngineConfiguration option positions.
    pub fn bind_engine_option_overrides(
        &mut self,
        configuration: &Value,
        overrides: &[(usize, f64)],
    ) -> Result<()> {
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

    /// Supply the output screen aspect ratio consumed by Runtime Environment.
    pub fn set_screen_aspect_ratio(&mut self, aspect_ratio: f64) -> Result<()> {
        if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            bail!("screen aspect ratio must be finite and positive");
        }
        self.global_memory.set(RUNTIME_ENVIRONMENT, 1, aspect_ratio);
        Ok(())
    }

    /// Initialize the Runtime Background block from BackgroundData. Watch
    /// preprocess/updateSequential callbacks can subsequently modify it.
    pub fn set_runtime_background_quad(&mut self, quad: [[f64; 2]; 4]) -> Result<()> {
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
        self.host_control.check_cancelled()?;
        if !time.is_finite() {
            bail!("Watch frame time must be finite");
        }
        self.frame_profile = FrameRuntimeProfile::default();
        let frame_start = self.profiling.then(std::time::Instant::now);
        let initial_entity_count = self.entities.len();
        self.callback_log.clear();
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
            matches!(block, 4101 | 4102)
        } else {
            matches!(block, 1004 | 4001 | 4002 | 4101 | 4102)
        }
    }

    fn run_parallel_entity_stage(&mut self, active: &[usize], stage: LifecycleStage) -> Result<()> {
        if active.len() < MIN_PARALLEL_STAGE_ENTITIES {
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
            if pending.len() < MIN_PARALLEL_BATCH_CALLBACKS {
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
            temporary_memory_floor: self.temporary_memory_floor,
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
        let mut vm = WatchVm::new_with_stack_floor(&self.watch.nodes, self.temporary_memory_floor);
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
        vm.set_evaluation_limit(self.callback_evaluation_limit());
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
        let mut vm = WatchVm::new_with_stack_floor(&self.watch.nodes, self.temporary_memory_floor);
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
        vm.set_evaluation_limit(self.callback_evaluation_limit());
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

fn bind_named_ids(
    binding_root: &Value,
    collection: &str,
    present_names: &BTreeSet<String>,
    label: &str,
) -> Result<BTreeSet<u32>> {
    let bindings = binding_root
        .get(collection)
        .and_then(Value::as_array)
        .with_context(|| format!("{label} has no {collection} array"))?;
    let mut result = BTreeSet::new();
    for (index, binding) in bindings.iter().enumerate() {
        let name = binding
            .get("name")
            .and_then(Value::as_str)
            .with_context(|| format!("{label} entry {index} has no string name"))?;
        let id = binding
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok())
            .with_context(|| format!("{label} entry {index} has an invalid ID"))?;
        if present_names.contains(name) {
            result.insert(id);
        }
    }
    Ok(result)
}

fn collect_entity_names(
    entities: &[crate::formats::LevelEntity],
) -> Result<BTreeMap<String, usize>> {
    let mut names = BTreeMap::new();
    for (index, entity) in entities.iter().enumerate() {
        if let Some(name) = entity.extra.get("name").and_then(Value::as_str) {
            if names.insert(name.to_owned(), index).is_some() {
                bail!("duplicate level entity name {name:?}");
            }
        }
    }
    Ok(names)
}

fn imported_value(entity: &WatchEntity, archetype: &WatchArchetype, name: &str) -> Result<f64> {
    let index = archetype
        .imports
        .iter()
        .find(|import| import.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|import| import.get("index").and_then(Value::as_u64))
        .with_context(|| format!("{} archetype has no {name} import", archetype.name))?
        as usize;
    entity
        .entity_data
        .get(index)
        .copied()
        .with_context(|| format!("entity {} has no imported {name} value", entity.id))
}

fn map_imports(
    archetype: &WatchArchetype,
    raw_data: &Value,
    names: &BTreeMap<String, usize>,
    entity_index: usize,
    entity_data_length: usize,
) -> Result<Vec<f64>> {
    let data = raw_data
        .as_array()
        .with_context(|| format!("level entity {entity_index} data must be an array"))?;
    enum ImportedValue<'b> {
        Number(f64),
        Reference(&'b str),
    }
    let mut values = BTreeMap::<String, ImportedValue<'_>>::new();
    for item in data {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .context("entity data entry is missing string name")?;
        let value = if let Some(value) = item.get("value").and_then(Value::as_f64) {
            ImportedValue::Number(value)
        } else if let Some(reference) = item.get("ref").and_then(Value::as_str) {
            ImportedValue::Reference(reference)
        } else {
            bail!(
                "entity {entity_index} data field {name:?} has neither numeric value nor reference"
            );
        };
        if values.insert(name.to_owned(), value).is_some() {
            bail!("entity {entity_index} contains duplicate data field {name:?}");
        }
    }
    let mut result = zeroed_watch_values(entity_data_length, "Entity Data imports")?;
    let mut occupied = BTreeSet::new();
    for import in &archetype.imports {
        let name = import
            .get("name")
            .and_then(Value::as_str)
            .context("archetype import is missing name")?;
        let index = usize::try_from(
            import
                .get("index")
                .and_then(Value::as_u64)
                .context("archetype import is missing a nonnegative index")?,
        )
        .context("archetype import index does not fit this platform")?;
        if index >= result.len() {
            bail!(
                "archetype {} import index {index} exceeds Entity Data block",
                archetype.name
            );
        }
        if !occupied.insert(index) {
            bail!(
                "archetype {} maps multiple imports to Entity Data index {index}",
                archetype.name
            );
        }
        if let Some(value) = values.get(name) {
            result[index] = match value {
                ImportedValue::Number(value) => crate::watch_numeric::watch_single(*value),
                ImportedValue::Reference(reference) => crate::watch_numeric::watch_single(
                    *names.get(*reference).ok_or_else(|| {
                        anyhow!("entity {entity_index} imported reference {name:?} -> {reference:?} does not resolve")
                    })? as f64,
                ),
            };
        } else if let Some(default) = import.get("def").and_then(Value::as_f64) {
            result[index] = crate::watch_numeric::watch_single(default);
        }
    }
    Ok(result)
}

fn stage_name(stage: LifecycleStage) -> &'static str {
    match stage {
        LifecycleStage::Preprocess => "Preprocess",
        LifecycleStage::SpawnTime => "SpawnTime",
        LifecycleStage::DespawnTime => "DespawnTime",
        LifecycleStage::UpdateSpawn => "UpdateSpawn",
        LifecycleStage::Initialize => "Initialize",
        LifecycleStage::UpdateSequential => "UpdateSequential",
        LifecycleStage::UpdateParallel => "UpdateParallel",
        LifecycleStage::Terminate => "Terminate",
    }
}

fn record_sono_gcc_callback_profile(
    profiling: bool,
    frame_profile: &mut FrameRuntimeProfile,
    stage: LifecycleStage,
    archetype: &str,
    metrics: SonoGccCallbackMetrics,
) {
    if !profiling {
        return;
    }
    for index in 0..crate::sono_gcc::REGION_SIZE_BUCKET_COUNT {
        frame_profile.sono_gcc_region_size_executions[index] += metrics.region_sizes[index];
        frame_profile.sono_gcc_region_size_cut_calls[index] += metrics.cut_sizes[index];
        frame_profile.sono_gcc_small_region_bypasses[index] += metrics.bypass_sizes[index];
    }
    for (name, count) in metrics.cut_operations {
        *frame_profile
            .sono_gcc_cut_operation_counts
            .entry(name)
            .or_default() += count;
    }
    let identity = format!("{stage:?}/{archetype}");
    let hotspot = frame_profile
        .sono_gcc_callback_hotspots
        .entry(identity)
        .or_default();
    hotspot.0 += metrics.regions;
    hotspot.1 += metrics.cuts;
}

fn callback_ref(archetype: &WatchArchetype, stage: LifecycleStage) -> Option<&Value> {
    match stage {
        LifecycleStage::Preprocess => archetype.preprocess.as_ref(),
        LifecycleStage::SpawnTime => archetype.spawn_time.as_ref(),
        LifecycleStage::DespawnTime => archetype.despawn_time.as_ref(),
        LifecycleStage::Initialize => archetype.initialize.as_ref(),
        LifecycleStage::UpdateSequential => archetype.update_sequential.as_ref(),
        LifecycleStage::UpdateParallel => archetype.update_parallel.as_ref(),
        LifecycleStage::Terminate => archetype.terminate.as_ref(),
        LifecycleStage::UpdateSpawn => None,
    }
}

fn callback_index(value: &Value) -> Result<usize> {
    value
        .get("index")
        .and_then(Value::as_u64)
        .map(|index| index as usize)
        .context("callback has no valid node index")
}

#[derive(Clone, Copy, Debug)]
struct CallbackOrder(f32);

impl PartialEq for CallbackOrder {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for CallbackOrder {}

impl PartialOrd for CallbackOrder {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CallbackOrder {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Match .NET System.Single.CompareTo used by Sonolus v1.1.5 Watch
        // callback comparers (Archetype.Callback.Order is Single).
        if self.0 < other.0 {
            std::cmp::Ordering::Less
        } else if self.0 > other.0 {
            std::cmp::Ordering::Greater
        } else if self.0 == other.0 {
            std::cmp::Ordering::Equal
        } else if self.0.is_nan() {
            if other.0.is_nan() {
                std::cmp::Ordering::Equal
            } else {
                std::cmp::Ordering::Less
            }
        } else {
            std::cmp::Ordering::Greater
        }
    }
}

fn callback_order(callback: Option<&Value>) -> CallbackOrder {
    CallbackOrder(
        callback
            .and_then(|v| v.get("order"))
            .and_then(Value::as_f64)
            .map(|value| value as f32)
            .unwrap_or(0.0),
    )
}

fn in_spawn_range(entity: &WatchEntity, timeline: f64) -> bool {
    entity
        .schedule
        .is_some_and(|(start, end)| timeline >= start && timeline < end)
}

#[cfg(test)]
mod ui_configuration_tests {
    use super::*;

    #[test]
    fn callback_order_uses_single_precision_float_ordering_and_entity_id_ties() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [
                { "name": "Half", "updateSequential": { "index": 0, "order": 0.5 } },
                { "name": "NegQuarter", "updateSequential": { "index": 0, "order": -0.25 } },
                { "name": "NegZero", "updateSequential": { "index": 0, "order": -0.0 } },
                { "name": "PosZero", "updateSequential": { "index": 0, "order": 0.0 } },
                { "name": "Quarter", "updateSequential": { "index": 0, "order": 0.25 } },
                { "name": "IntOne", "updateSequential": { "index": 0, "order": 1 } }
            ],
            "nodes": [{ "value": 0 }]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "bgmOffset": 0,
            "entities": [
                { "archetype": "IntOne", "data": [] },
                { "archetype": "Half", "data": [] },
                { "archetype": "PosZero", "data": [] },
                { "archetype": "NegQuarter", "data": [] },
                { "archetype": "Quarter", "data": [] },
                { "archetype": "NegZero", "data": [] }
            ]
        }))
        .unwrap();

        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        let report = runtime.frame(0.0).unwrap();
        let update_order: Vec<usize> = report
            .callbacks
            .iter()
            .filter(|entry| entry.stage == LifecycleStage::UpdateSequential)
            .filter_map(|entry| entry.entity_id)
            .collect();
        // NegQuarter (-0.25), PosZero (id 2, 0.0), NegZero (id 5, -0.0),
        // Quarter (0.25), Half (0.5), IntOne (1.0).
        assert_eq!(update_order, vec![3, 2, 5, 4, 1, 0]);
        assert!(CallbackOrder(f32::NAN) < CallbackOrder(f32::NEG_INFINITY));
        assert_eq!(CallbackOrder(f32::NAN), CallbackOrder(f32::NAN));
        assert_eq!(CallbackOrder(-0.0), CallbackOrder(0.0));
    }

    #[test]
    fn active_update_orders_track_entity_spawn_and_despawn_boundaries() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[
                {
                    "name":"Early",
                    "spawnTime":{"index":0},
                    "despawnTime":{"index":1},
                    "updateSequential":{"index":2,"order":5},
                    "updateParallel":{"index":2,"order":5}
                },
                {
                    "name":"Later",
                    "spawnTime":{"index":3},
                    "despawnTime":{"index":4},
                    "updateSequential":{"index":2,"order":-1},
                    "updateParallel":{"index":2,"order":-1}
                }
            ],
            "nodes":[{"value":0.0},{"value":2.0},{"value":0.0},{"value":1.0},{"value":3.0}]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Early","data":[]},
                {"archetype":"Later","data":[]},
                {"archetype":"Early","data":[]}
            ]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();

        for (time, expected_active, expected_order) in [
            (0.0, vec![0, 2], vec![0, 2]),
            (1.0, vec![0, 1, 2], vec![1, 0, 2]),
            (2.0, vec![1], vec![1]),
            (1.0, vec![0, 1, 2], vec![1, 0, 2]),
        ] {
            let report = runtime.frame(time).unwrap();
            assert_eq!(report.active_entity_count, expected_active.len());
            assert_eq!(
                runtime
                    .active_entity_ids
                    .iter()
                    .copied()
                    .collect::<Vec<_>>(),
                expected_active
            );
            assert_eq!(runtime.active_update_sequential, expected_order);
            assert_eq!(runtime.active_update_parallel, expected_order);
            assert_eq!(
                runtime
                    .callback_log
                    .iter()
                    .filter(|record| record.stage == LifecycleStage::UpdateSequential)
                    .filter_map(|record| record.entity_id)
                    .collect::<Vec<_>>(),
                expected_order
            );
            let mut direct_seek = WatchRuntime::new(&watch, &level).unwrap();
            let sought = direct_seek.frame(time).unwrap();
            assert_eq!(
                direct_seek.active_entity_ids, runtime.active_entity_ids,
                "direct seek active entities at {time}"
            );
            assert_eq!(
                sought.active_entity_count, report.active_entity_count,
                "direct seek active count at {time}"
            );
            assert_eq!(
                direct_seek.active_update_sequential, runtime.active_update_sequential,
                "direct seek update order at {time}"
            );
        }
    }

    #[test]
    fn scheduled_life_changes_survive_frames_and_backward_seeks() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","preprocess":{"index":2}}],
            "nodes":[
                {"value":25.0}, {"value":4.0},
                {"func":"AddLifeScheduled","args":[0,1]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Worker","data":[]}]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();

        let first = runtime.frame(0.0).unwrap();
        assert_eq!(first.scheduled_life_changes.len(), 1);
        assert_eq!(first.scheduled_life_changes[0].value, 25.0);
        assert_eq!(first.scheduled_life_changes[0].time, 4.0);
        assert_eq!(first.scheduled_life_changes[0].requested_at, 0.0);

        let later = runtime.frame(8.0).unwrap();
        let seek_back = runtime.frame(1.0).unwrap();
        assert_eq!(later.scheduled_life_changes, first.scheduled_life_changes);
        assert_eq!(
            seek_back.scheduled_life_changes,
            first.scheduled_life_changes
        );
    }

    fn replay_gzip(json: &serde_json::Value) -> Vec<u8> {
        use std::io::Write;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder
            .write_all(&serde_json::to_vec(json).unwrap())
            .unwrap();
        encoder.finish().unwrap()
    }

    fn fixture(callback: usize, nodes: Value, entities: usize) -> (WatchData, LevelData) {
        let watch = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","updateParallel":{"index":callback}}],
            "nodes":nodes
        }))
        .unwrap();
        let level = serde_json::from_value(serde_json::json!({
            "entities":(0..entities).map(|_| serde_json::json!({
                "archetype":"Worker","data":[]
            })).collect::<Vec<_>>()
        }))
        .unwrap();
        (watch, level)
    }

    #[test]
    fn watch_memory_lengths_custom_drive_imports_strides_bounds_and_callback_persistence() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "entityMemoryLength": 3,
            "entityDataLength": 40,
            "entitySharedMemoryLength": 40,
            "archetypes":[{
                "name":"Worker",
                "imports":[{"name":"FAR","index":39}],
                "preprocess":{"index":31},
                "initialize":{"index":37}
            }],
            "nodes":[
                {"value":4003}, {"value":0}, {"func":"Get","args":[0,1]},
                {"value":4000}, {"value":2}, {"func":"Set","args":[3,4,2]},
                {"value":3}, {"value":999}, {"func":"Set","args":[3,6,7]},
                {"func":"Get","args":[3,6]},
                {"value":6000}, {"func":"Set","args":[10,2,9]},
                {"value":4001}, {"value":39}, {"func":"Get","args":[12,13]},
                {"value":6001}, {"func":"Set","args":[15,2,14]},
                {"value":4001}, {"value":40},
                {"func":"Set","args":[17,18,7]}, {"func":"Get","args":[17,18]},
                {"value":6002}, {"func":"Set","args":[21,2,20]},
                {"value":4002}, {"value":39}, {"func":"Set","args":[23,24,2]},
                {"value":40}, {"func":"Set","args":[23,26,7]},
                {"func":"Get","args":[23,26]}, {"value":6003},
                {"func":"Set","args":[29,2,28]},
                {"func":"Execute","args":[5,8,11,16,19,22,25,27,30]},
                {"value":4002}, {"value":39}, {"func":"Get","args":[32,33]},
                {"value":4000}, {"value":0}, {"func":"Set","args":[35,36,34]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Worker","data":[{"name":"FAR","value":11}]},
                {"archetype":"Worker","data":[{"name":"FAR","value":22}]}
            ]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        assert_eq!(runtime.context.entity_memory_length, Some(3));
        assert_eq!(runtime.context.entity_data_length, Some(40));
        assert_eq!(runtime.context.entity_shared_memory_length, Some(40));
        assert_eq!(runtime.context.entity_data_array.read().unwrap().len(), 80);
        assert_eq!(
            runtime
                .context
                .entity_shared_memory_array
                .read()
                .unwrap()
                .len(),
            80
        );
        assert_eq!(runtime.context.entity_data_array.read().unwrap()[39], 11.0);
        assert_eq!(runtime.context.entity_data_array.read().unwrap()[79], 22.0);

        runtime.preprocess().unwrap();
        let data = runtime.context.entity_data_array.read().unwrap();
        let shared = runtime.context.entity_shared_memory_array.read().unwrap();
        for entity_id in 0..2 {
            assert_eq!(data[entity_id * 40 + 39], [11.0, 22.0][entity_id]);
            assert_eq!(shared[entity_id * 40 + 39], entity_id as f64);
            assert!(shared[entity_id * 40..entity_id * 40 + 39]
                .iter()
                .all(|value| *value == 0.0));
            assert_eq!(
                runtime.entities[entity_id].memory.get(4000, 2),
                entity_id as f64
            );
            assert_eq!(runtime.entities[entity_id].memory.get(4000, 3), 0.0);
            assert_eq!(runtime.global_memory.get(6000, entity_id), 0.0);
            assert_eq!(runtime.global_memory.get(6002, entity_id), 0.0);
            assert_eq!(runtime.global_memory.get(6003, entity_id), 0.0);
            assert_eq!(
                runtime.global_memory.get(6001, entity_id),
                [11.0, 22.0][entity_id]
            );
        }
        drop(data);
        drop(shared);

        // Initialize reads the Shared Memory value written during preprocess
        // and persists it into Entity Memory across callback invocations.
        runtime.frame(0.0).unwrap();
        for entity_id in 0..2 {
            assert_eq!(
                runtime.entities[entity_id].memory.get(4000, 0),
                entity_id as f64
            );
            assert_eq!(
                runtime.entities[entity_id].memory.get(4000, 2),
                entity_id as f64
            );
        }
    }

    #[test]
    fn watch_memory_lengths_omitted_match_explicit_legacy_storage_sizes() {
        let mut omitted_json = serde_json::json!({
            "archetypes":[{"name":"Worker","imports":[{"name":"A","index":31}]}],
            "nodes":[]
        });
        let mut explicit_json = omitted_json.clone();
        explicit_json["entityMemoryLength"] = serde_json::json!(64);
        explicit_json["entityDataLength"] = serde_json::json!(32);
        explicit_json["entitySharedMemoryLength"] = serde_json::json!(32);
        let omitted: WatchData = serde_json::from_value(omitted_json.take()).unwrap();
        let explicit: WatchData = serde_json::from_value(explicit_json).unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Worker","data":[{"name":"A","value":7}]},
                {"archetype":"Worker","data":[{"name":"A","value":9}]}
            ]
        }))
        .unwrap();
        let omitted_runtime = WatchRuntime::new(&omitted, &level).unwrap();
        let explicit_runtime = WatchRuntime::new(&explicit, &level).unwrap();
        assert_eq!(omitted_runtime.context.entity_memory_length, Some(64));
        assert_eq!(omitted_runtime.context.entity_data_length, Some(32));
        assert_eq!(
            omitted_runtime.context.entity_shared_memory_length,
            Some(32)
        );
        assert_eq!(
            *omitted_runtime.context.entity_data_array.read().unwrap(),
            *explicit_runtime.context.entity_data_array.read().unwrap()
        );
        assert_eq!(
            *omitted_runtime
                .context
                .entity_shared_memory_array
                .read()
                .unwrap(),
            *explicit_runtime
                .context
                .entity_shared_memory_array
                .read()
                .unwrap()
        );
        assert_eq!(
            omitted_runtime.entities[0].entity_data,
            explicit_runtime.entities[0].entity_data
        );
        assert_eq!(
            omitted_runtime.entities[1].entity_data,
            explicit_runtime.entities[1].entity_data
        );
    }

    #[test]
    fn watch_memory_lengths_zero_are_empty_and_all_invalid_accesses_are_safe() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "entityMemoryLength": 0,
            "entityDataLength": 0,
            "entitySharedMemoryLength": 0,
            "archetypes":[{"name":"Worker","preprocess":{"index":19}}],
            "nodes":[
                {"value":4000}, {"value":0}, {"value":13}, {"func":"Set","args":[0,1,2]},
                {"func":"Get","args":[0,1]}, {"value":6000},
                {"value":4003}, {"func":"Get","args":[6,1]}, {"func":"Set","args":[5,7,4]},
                {"value":4001}, {"func":"Set","args":[9,1,2]},
                {"func":"Get","args":[9,1]}, {"value":6001}, {"func":"Set","args":[12,7,11]},
                {"value":4002}, {"func":"Set","args":[14,1,2]},
                {"func":"Get","args":[14,1]}, {"value":6002}, {"func":"Set","args":[17,7,16]},
                {"func":"Execute","args":[3,8,10,13,15,18]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Worker","data":[]}]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        assert!(runtime.context.entity_data_array.read().unwrap().is_empty());
        assert!(runtime
            .context
            .entity_shared_memory_array
            .read()
            .unwrap()
            .is_empty());
        runtime.preprocess().unwrap();
        assert_eq!(runtime.entities[0].memory.get(4000, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6000, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6001, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6002, 0), 0.0);
    }

    #[test]
    fn watch_memory_lengths_negative_indices_read_zero_and_ignore_writes() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "entityMemoryLength": 1,
            "entityDataLength": 1,
            "entitySharedMemoryLength": 1,
            "archetypes":[{"name":"Worker","preprocess":{"index":20}}],
            "nodes":[
                {"value":4000}, {"value":-1}, {"value":77}, {"func":"Set","args":[0,1,2]},
                {"func":"Get","args":[0,1]}, {"value":6000},
                {"value":4003}, {"value":0}, {"func":"Get","args":[6,7]},
                {"func":"Set","args":[5,8,4]},
                {"value":4001}, {"func":"Set","args":[10,1,2]},
                {"func":"Get","args":[10,1]}, {"value":6001}, {"func":"Set","args":[13,8,12]},
                {"value":4002}, {"func":"Set","args":[15,1,2]},
                {"func":"Get","args":[15,1]}, {"value":6002}, {"func":"Set","args":[18,8,17]},
                {"func":"Execute","args":[3,9,11,14,16,19]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Worker","data":[]}]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.preprocess().unwrap();
        assert_eq!(runtime.entities[0].memory.get(4000, 0), 0.0);
        assert_eq!(runtime.context.entity_data_array.read().unwrap()[0], 0.0);
        assert_eq!(
            runtime.context.entity_shared_memory_array.read().unwrap()[0],
            0.0
        );
        assert_eq!(runtime.global_memory.get(6000, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6001, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6002, 0), 0.0);
    }

    #[test]
    fn watch_memory_lengths_reject_bad_imports_and_unsafe_array_sizes() {
        let bad_import: WatchData = serde_json::from_value(serde_json::json!({
            "entityDataLength": 40,
            "archetypes":[{"name":"Worker","imports":[{"name":"TOO_FAR","index":40}]}]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Worker","data":[]}]
        }))
        .unwrap();
        assert!(WatchRuntime::new(&bad_import, &level)
            .err()
            .unwrap()
            .to_string()
            .contains("import index 40"));

        let oversized: WatchData = serde_json::from_value(serde_json::json!({
            "entityDataLength": 2147483647
        }))
        .unwrap();
        assert!(WatchRuntime::new(&oversized, &level)
            .err()
            .unwrap()
            .to_string()
            .contains("renderer's 256 MiB safety limit"));
        assert!(checked_watch_memory_lengths(&bad_import, usize::MAX).is_err());
    }

    #[test]
    fn watch_memory_lengths_spawned_entity_prefix_is_configured() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "entityMemoryLength": 3,
            "entityDataLength": 0,
            "entitySharedMemoryLength": 0,
            "archetypes":[{"name":"Spawned"}],
            "updateSpawn":5,
            "nodes":[
                {"value":0}, {"value":10}, {"value":20}, {"value":30}, {"value":40},
                {"func":"Spawn","args":[0,1,2,3,4]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        let report = runtime.frame(0.0).unwrap();
        assert_eq!(report.spawned, vec![0]);
        assert!(runtime.entities[0].spawned);
        assert!(!runtime.entities[0].has_entity_data);
        assert!(!runtime.entities[0].has_shared_memory);
        assert_eq!(runtime.entities[0].memory.get(4000, 0), 10.0);
        assert_eq!(runtime.entities[0].memory.get(4000, 2), 30.0);
        assert_eq!(runtime.entities[0].memory.get(4000, 3), 0.0);
        assert!(runtime.context.entity_data_array.read().unwrap().is_empty());
        assert!(runtime
            .context
            .entity_shared_memory_array
            .read()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn replay_stream_decoder_accumulates_delta_keys_and_values() {
        let replay = replay_gzip(&serde_json::json!({
            "streams":[{"id":7,"keys":[1,2],"values":[10,20]}]
        }));
        let streams = WatchReplayStreams::from_gzip_json(&replay).unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(streams.streams[&7], vec![(1.0, 10.0), (3.0, 30.0)]);
    }

    #[test]
    fn replay_stream_decoder_rejects_malformed_or_ambiguous_streams() {
        let uncompressed = serde_json::to_vec(&serde_json::json!({"streams":[]})).unwrap();
        assert!(WatchReplayStreams::from_gzip_json(&uncompressed).is_err());

        for json in [
            serde_json::json!({"streams":[{"id":1,"keys":[1,2],"values":[10]}]}),
            serde_json::json!({"streams":[
                {"id":1,"keys":[1],"values":[2]},
                {"id":1,"keys":[1],"values":[3]}
            ]}),
            serde_json::json!({"streams":[{"id":1,"keys":[2,-3],"values":[10,20]}]}),
            serde_json::json!({"streams":[{"id":1,"keys":[1,1],"values":[1e308,1e308]}]}),
        ] {
            assert!(WatchReplayStreams::from_gzip_json(&replay_gzip(&json)).is_err());
        }
        assert!(checked_replay_entry_total(MAX_REPLAY_STREAM_ENTRIES, 1).is_err());
        assert_eq!(checked_replay_entry_total(10, 5).unwrap(), 15);
    }

    #[test]
    fn replay_streams_reach_watch_queries_through_the_runtime_host() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Probe","initialize":{"index":5}}],
            "nodes":[
                {"value":7}, {"value":2}, {"func":"StreamGetValue","args":[0,1]},
                {"value":4000}, {"value":0}, {"func":"Set","args":[3,4,2]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Probe","data":[]}]
        }))
        .unwrap();
        let replay = replay_gzip(&serde_json::json!({
            "streams":[{"id":7,"keys":[1,2],"values":[10,20]}]
        }));
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_replay_data_gzip(&replay).unwrap();
        runtime.frame(0.0).unwrap();
        assert_eq!(runtime.entities[0].memory.get(4000, 0), 20.0);
    }

    #[test]
    fn replay_streams_must_be_attached_before_watch_execution() {
        let watch: WatchData =
            serde_json::from_value(serde_json::json!({"archetypes":[],"nodes":[]})).unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.preprocess().unwrap();
        assert!(runtime
            .set_replay_streams(WatchReplayStreams::default())
            .is_err());
    }

    #[test]
    fn approximate_watch_warnings_are_deduplicated_into_the_job_log() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","preprocess":{"index":9}}],
            "nodes":[
                {"value":7}, {"value":3}, {"value":30},
                {"func":"StreamSet","args":[0,1,2]},
                {"value":88}, {"func":"StackPush","args":[4]},
                {"value":0}, {"value":1}, {"func":"Random","args":[6,7]},
                {"func":"Execute","args":[3,5,8]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Worker","data":[]},
                {"archetype":"Worker","data":[]}
            ]
        }))
        .unwrap();
        struct RecordingHostControl {
            messages: Arc<std::sync::Mutex<Vec<String>>>,
            logged_once: Arc<std::sync::Mutex<BTreeMap<String, String>>>,
        }
        impl WatchHostControl for RecordingHostControl {
            fn check_cancelled(&self) -> anyhow::Result<()> {
                Ok(())
            }
            fn is_cancelled(&self) -> bool {
                false
            }
            fn log(&self, message: String) {
                self.messages.lock().unwrap().push(message);
            }
            fn log_once(&self, key: String, message: String) -> bool {
                let mut logged = self.logged_once.lock().unwrap();
                if logged.contains_key(&key) {
                    return false;
                }
                logged.insert(key, message.clone());
                drop(logged);
                self.log(message);
                true
            }
            fn logged_once_messages(&self) -> Vec<String> {
                self.logged_once.lock().unwrap().values().cloned().collect()
            }
        }
        let messages = Arc::new(std::sync::Mutex::new(Vec::new()));
        let control = Arc::new(RecordingHostControl {
            messages: messages.clone(),
            logged_once: Arc::new(std::sync::Mutex::new(BTreeMap::new())),
        });
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_host_control(control.clone());
        runtime.preprocess().unwrap();
        let messages = messages.lock().unwrap();
        // StreamSet is a proven no-op in Sonolus v1.1.5 Watch mode
        // (LevelWatchContext.txt:8577) and emits no approximation warning.
        assert_eq!(messages.len(), 2);
        assert!(messages
            .iter()
            .any(|message| message.contains("Random/RandomInteger")));
        assert!(messages
            .iter()
            .any(|message| message.contains("stack operations")));
        assert_eq!(control.logged_once_messages(), messages.as_slice());
    }

    #[test]
    fn callback_evaluation_budget_scales_with_level_size_and_has_a_ceiling() {
        assert_eq!(callback_evaluation_limit(0), MIN_CALLBACK_EVALUATIONS);
        assert_eq!(callback_evaluation_limit(1_131), MIN_CALLBACK_EVALUATIONS);
        assert_eq!(callback_evaluation_limit(2_231), 9_138_176);
        assert_eq!(
            callback_evaluation_limit(usize::MAX),
            MAX_CALLBACK_EVALUATIONS
        );
    }

    #[test]
    fn independent_preprocess_callbacks_run_in_parallel_and_commit_in_entity_order() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","preprocess":{"index":5}}],
            "nodes":[
                {"value":4000}, {"value":1}, {"value":4003}, {"value":0},
                {"func":"Get","args":[2,3]},
                {"func":"Set","args":[0,1,4]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":(0..256).map(|_| serde_json::json!({
                "archetype":"Worker","data":[]
            })).collect::<Vec<_>>()
        }))
        .unwrap();

        let mut serial = WatchRuntime::new(&watch, &level).unwrap();
        serial.set_parallel_updates(false, None).unwrap();
        serial.preprocess().unwrap();
        assert!(serial.parallel_workers.is_none());

        let mut parallel = WatchRuntime::new(&watch, &level).unwrap();
        parallel.set_parallel_updates(true, Some(4)).unwrap();
        parallel.set_profiling(true);
        parallel.preprocess().unwrap();

        assert_eq!(parallel.callback_log, serial.callback_log);
        assert_eq!(
            parallel.global_memory.get(4000, 1),
            serial.global_memory.get(4000, 1)
        );
        for id in 0..256 {
            assert_eq!(parallel.entities[id].memory.get(4000, 1), id as f64);
            assert_eq!(
                parallel.entities[id].memory.get(4000, 1),
                serial.entities[id].memory.get(4000, 1)
            );
        }
        assert_eq!(parallel.frame_profile.parallel_callbacks, 256);
        assert_eq!(parallel.frame_profile.parallel_batches, 1);
        assert!(parallel.parallel_workers.is_some());
    }

    #[test]
    fn preprocess_host_array_writes_remain_ordered() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","preprocess":{"index":3}}],
            "nodes":[
                {"value":4001}, {"value":0}, {"value":42},
                {"func":"Set","args":[0,1,2]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Worker","data":[]},
                {"archetype":"Worker","data":[]},
                {"archetype":"Worker","data":[]}
            ]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_profiling(true);
        runtime.preprocess().unwrap();

        assert!(runtime.parallel_workers.is_none());
        assert_eq!(runtime.frame_profile.parallel_callbacks, 0);
        let array = runtime.context.entity_data_array.read().unwrap();
        for entity_id in 0..3 {
            assert_eq!(array[entity_id * 32], 42.0);
            assert!(array[entity_id * 32 + 1..entity_id * 32 + 32]
                .iter()
                .all(|value| *value == 0.0));
        }
    }

    #[test]
    fn parallel_initialize_error_preserves_committed_prefix_and_discards_suffix() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","initialize":{"index":7}}],
            "nodes":[
                {"value":4003}, {"value":0}, {"func":"Get","args":[0,1]},
                {"value":128}, {"func":"Less","args":[2,3]},
                {"value":1}, {"func":"IntentionalTestFailure","args":[]},
                {"func":"If","args":[4,5,6]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":(0..256).map(|_| serde_json::json!({
                "archetype":"Worker","data":[]
            })).collect::<Vec<_>>()
        }))
        .unwrap();

        let mut serial = WatchRuntime::new(&watch, &level).unwrap();
        serial.set_parallel_updates(false, None).unwrap();
        let serial_error = serial.frame(0.0).unwrap_err().to_string();

        let mut parallel = WatchRuntime::new(&watch, &level).unwrap();
        parallel.set_parallel_updates(true, Some(4)).unwrap();
        let parallel_error = parallel.frame(0.0).unwrap_err().to_string();

        assert!(serial_error.contains("entity 128 (Worker) Initialize callback node 7"));
        assert!(parallel_error.contains("entity 128 (Worker) Initialize callback node 7"));
        for id in 0..256 {
            assert_eq!(serial.entities[id].initialized, id < 128);
            assert_eq!(parallel.entities[id].initialized, id < 128);
        }
    }

    #[test]
    fn binds_five_engine_visibility_pairs_to_runtime_ui_block() {
        let watch: WatchData =
            serde_json::from_value(serde_json::json!({"archetypes":[],"nodes":[]})).unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime
            .bind_engine_ui_configuration(&serde_json::json!({"ui":{
                "menuVisibility":{"scale":0.5,"alpha":0.2},
                "judgmentVisibility":{"scale":0.6,"alpha":0.3},
                "comboVisibility":{"scale":0.7,"alpha":0.4},
                "primaryMetricVisibility":{"scale":0.8,"alpha":0.5},
                "secondaryMetricVisibility":{"scale":0.9,"alpha":0.6}
            }}))
            .unwrap();
        assert_eq!(
            (0..10)
                .map(|i| runtime.global_memory.get(RUNTIME_UI_CONFIGURATION, i))
                .collect::<Vec<_>>(),
            [
                f64::from(0.5f32),
                f64::from(0.2f32),
                f64::from(0.6f32),
                f64::from(0.3f32),
                f64::from(0.7f32),
                f64::from(0.4f32),
                f64::from(0.8f32),
                f64::from(0.5f32),
                f64::from(0.9f32),
                f64::from(0.6f32),
            ]
        );
        assert!(runtime
            .bind_engine_ui_configuration(
                &serde_json::json!({"ui":{"menuVisibility":{"scale":"bad","alpha":1}}})
            )
            .is_err());
    }

    #[test]
    fn parallel_update_matches_ordered_results_and_single_thread_opt_out_stays_lazy() {
        let (watch, level) = fixture(
            5,
            serde_json::json!([
                {"value":7},
                {"value":1},
                {"func":"Play","args":[0,1]},
                {"value":3},
                {"func":"DebugLog","args":[3]},
                {"func":"Execute","args":[2,4]}
            ]),
            256,
        );
        let mut serial = WatchRuntime::new(&watch, &level).unwrap();
        serial.set_parallel_updates(false, None).unwrap();
        serial.set_profiling(true);
        let serial_report = serial.frame(0.0).unwrap();
        assert!(serial.parallel_workers.is_none());

        let mut parallel = WatchRuntime::new(&watch, &level).unwrap();
        parallel.set_parallel_updates(true, Some(3)).unwrap();
        parallel.set_profiling(true);
        let parallel_report = parallel.frame(0.0).unwrap();

        assert_eq!(parallel_report.callbacks, serial_report.callbacks);
        assert_eq!(parallel_report.audio_events, serial_report.audio_events);
        assert_eq!(parallel_report.debug_events, serial_report.debug_events);
        assert_eq!(
            parallel_report.function_counts,
            serial_report.function_counts
        );
        assert_eq!(parallel_report.vm_evaluations, serial_report.vm_evaluations);
        assert_eq!(parallel_report.display_list, serial_report.display_list);
        assert_eq!(
            parallel_report.runtime_update_after_callbacks,
            serial_report.runtime_update_after_callbacks
        );
        assert!(parallel_report.runtime_profile.parallel_callbacks >= 8);
        assert!(parallel_report.runtime_profile.parallel_batches > 0);
        assert!(parallel_report.runtime_profile.parallel_worker_busy > Duration::ZERO);
        assert!(parallel_report.runtime_profile.parallel_worker_slots <= 3);
    }

    #[test]
    fn update_parallel_cannot_write_level_memory() {
        let (watch, level) = fixture(
            3,
            serde_json::json!([
                {"value":2000},
                {"value":0},
                {"value":1},
                {"func":"Set","args":[0,1,2]}
            ]),
            1,
        );
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_parallel_updates(true, Some(3)).unwrap();

        // Verified against Sonolus v1.1.5 ARM64 Instructions.Set.Execute (0x2d8a5b8)
        // and LevelWatchContext.GetBlockWritableRange (0x253ab70): a denied write
        // skips BlockWrite without throwing and leaves Level Memory untouched.
        assert!(runtime.frame(0.0).is_ok());
        assert_eq!(runtime.global_memory.get(2000, 0), 0.0);
    }

    #[test]
    fn shared_loop_ids_are_assigned_in_callback_order_without_a_worker_pool() {
        let (watch, level) = fixture(
            1,
            serde_json::json!([
                {"value":7},
                {"func":"PlayLooped","args":[0]}
            ]),
            5,
        );
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_profiling(true);
        let report = runtime.frame(0.0).unwrap();
        let ids: Vec<_> = report
            .audio_events
            .iter()
            .filter_map(|event| match event {
                AudioEffectEvent::StartLoop { instance_id, .. } => Some(*instance_id),
                _ => None,
            })
            .collect();
        assert_eq!(ids, vec![0, 1, 2, 3, 4]);
        assert_eq!(report.runtime_profile.parallel_batches, 0);
        assert!(runtime.parallel_workers.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn deferred_gcc_selection_uses_vm_when_background_program_is_not_ready() {
        let mut watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[],
            "nodes":[{"value":1},{"value":2},{"func":"Add","args":[0,1]},{"func":"Add","args":[2,1]}]
        }))
        .unwrap();
        Arc::make_mut(&mut watch.nodes).push(
            serde_json::from_value(serde_json::json!({
                "value": std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos() as f64
            }))
            .unwrap(),
        );
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_execution_mode_with_compile_policy(WatchExecutionMode::SonoGcc, false);
        if runtime
            .execution_mode_status()
            .contains("unsupported in renderer-core")
        {
            return;
        }
        assert!(runtime.sono_gcc_program.is_none());
        assert!(runtime.sono_gcc_precompile_deferred);
        assert!(runtime
            .execution_mode_status()
            .contains("precompile pending; using Sono VM"));

        crate::sono_gcc::precompile_with_progress(&watch.nodes, || {}).unwrap();
        runtime.set_execution_mode_with_compile_policy(WatchExecutionMode::SonoGcc, false);
        assert!(runtime.sono_gcc_program.is_some());
        assert!(!runtime.sono_gcc_precompile_deferred);
        assert_eq!(
            runtime.sono_gcc_cache_hit,
            crate::sono_gcc::CacheHit::Process
        );
    }
}

#[cfg(test)]
mod watch_single_precision_import_tests {
    use super::{map_imports, LevelData, WatchArchetype, WatchData, WatchRuntime};
    use std::collections::BTreeMap;

    #[test]
    fn entity_imports_defaults_and_runtime_background_use_binary32_values() {
        let archetype: WatchArchetype = serde_json::from_value(serde_json::json!({
            "name": "Worker",
            "imports": [
                {"name": "observed", "index": 0},
                {"name": "defaulted", "index": 1, "def": 1.0000000596046448}
            ]
        }))
        .unwrap();
        let imports = map_imports(
            &archetype,
            &serde_json::json!([{"name": "observed", "value": 16_777_217.0}]),
            &BTreeMap::new(),
            0,
            2,
        )
        .unwrap();
        assert_eq!(imports, [16_777_216.0, f64::from(1.0f32)]);

        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": []
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities": []})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime
            .set_runtime_background_quad([
                [1.0000000596046448, 0.0],
                [0.0, 1.0],
                [1.0, 1.0],
                [1.0, 0.0],
            ])
            .unwrap();
        assert_eq!(
            runtime.context.runtime_background.read().unwrap()[0],
            f64::from(1.0f32)
        );
    }
}

#[cfg(test)]
mod engine_rom_binding_tests {
    use super::*;

    #[test]
    fn engine_rom_binding_decodes_little_endian_f32_values_and_rejects_partial_values() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": []
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities": []})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        let values = [
            f32::from_bits(0x3f80_0001),
            -0.0f32,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ];
        let bytes = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();

        runtime.bind_engine_rom(&bytes).unwrap();
        let bound = runtime.context.engine_rom.clone();
        assert_eq!(bound[0], f64::from(values[0]));
        assert_eq!(bound[1].to_bits(), (-0.0f64).to_bits());
        assert!(bound[2].is_infinite() && bound[2].is_sign_positive());
        assert!(bound[3].is_infinite() && bound[3].is_sign_negative());
        assert!(bound[4].is_nan());

        assert!(runtime.bind_engine_rom(&[1, 2, 3]).is_err());
        assert_eq!(runtime.context.engine_rom.len(), bound.len());
        assert!(
            runtime
                .context
                .engine_rom
                .iter()
                .zip(bound.iter())
                .all(|(actual, expected)| actual == expected
                    || (actual.is_nan() && expected.is_nan()))
        );
    }
}

#[cfg(test)]
mod standard_timescale_level_entity_tests {
    use super::*;

    fn level() -> LevelData {
        serde_json::from_value(serde_json::json!({
            "entities": [
                {"archetype":"#BPM_CHANGE","data":[
                    {"name":"#BEAT","value":0.0},
                    {"name":"#BPM","value":120.0}
                ]},
                {"archetype":"#BPM_CHANGE","data":[
                    {"name":"#BEAT","value":4.0},
                    {"name":"#BPM","value":60.0}
                ]},
                {"archetype":"#TIMESCALE_CHANGE","data":[
                    {"name":"#BEAT","value":-4.0},
                    {"name":"#TIMESCALE","value":0.5}
                ]},
                {"archetype":"#TIMESCALE_CHANGE","data":[
                    {"name":"#BEAT","value":2.0},
                    {"name":"#TIMESCALE","value":2.0}
                ]},
                {"archetype":"#TIMESCALE_CHANGE","data":[
                    {"name":"#BEAT","value":6.0},
                    {"name":"#TIMESCALE","value":0.25}
                ]}
            ]
        }))
        .unwrap()
    }

    fn assert_standard_maps(watch: &WatchData) {
        let level = level();
        let runtime = WatchRuntime::new(watch, &level).unwrap();
        assert_eq!(runtime.context.bpm_map, vec![(0.0, 120.0), (4.0, 60.0)]);
        assert_eq!(
            runtime.context.timescale_map,
            vec![(-2.0, 0.5), (1.0, 2.0), (4.0, 0.25)]
        );
        assert_eq!(
            runtime.context.time_map,
            vec![(-2.0, -1.0), (0.0, 0.0), (1.0, 0.5), (4.0, 6.5)]
        );
        assert_eq!(runtime.context.scaled_time(3.0).unwrap(), 4.5);
        assert_eq!(runtime.context.time_to_timescale(1.0).unwrap(), 2.0);
        assert_eq!(runtime.context.time_to_timescale(4.0).unwrap(), 0.25);
    }

    #[test]
    fn standard_level_entities_build_maps_without_watch_archetype_declarations() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": []
        }))
        .unwrap();
        assert_standard_maps(&watch);
    }

    #[test]
    fn standard_level_entities_resolve_reordered_watch_imports_by_name() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{
                "name":"#TIMESCALE_CHANGE",
                "imports":[
                    {"name":"#TIMESCALE","index":1},
                    {"name":"#BEAT","index":0}
                ]
            }],
            "nodes": []
        }))
        .unwrap();
        assert_standard_maps(&watch);
    }

    #[test]
    fn standard_timing_entities_reject_missing_or_nonnumeric_required_fields() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": []
        }))
        .unwrap();
        for (archetype, data, expected) in [
            (
                "#BPM_CHANGE",
                serde_json::json!([{"name":"#BPM","value":120.0}]),
                "#BEAT",
            ),
            (
                "#TIMESCALE_CHANGE",
                serde_json::json!([{"name":"#BEAT","value":2.0}]),
                "#TIMESCALE",
            ),
            (
                "#TIMESCALE_CHANGE",
                serde_json::json!([
                    {"name":"#BEAT","value":2.0},
                    {"name":"#TIMESCALE","ref":"Target"}
                ]),
                "numeric data field #TIMESCALE",
            ),
        ] {
            let level: LevelData = serde_json::from_value(serde_json::json!({
                "entities":[{"archetype":archetype,"data":data}]
            }))
            .unwrap();
            let error = WatchRuntime::new(&watch, &level).err().unwrap().to_string();
            assert!(error.contains(expected), "{archetype}: {error}");
        }
    }

    #[test]
    fn runtime_mode_activation_matrix_and_compiler_gating() {
        use crate::experimental_vm::RuntimeMode;

        let standard_watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{"func": "Add", "args": []}]
        }))
        .unwrap();
        let extended_watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{"func": "Fma", "args": []}]
        }))
        .unwrap();
        let empty_level: LevelData = serde_json::from_value(serde_json::json!({
            "entities": []
        }))
        .unwrap();

        let cases = [
            (false, false, false, RuntimeMode::Strict),
            (false, false, true, RuntimeMode::Strict),
            (false, true, false, RuntimeMode::Strict),
            (false, true, true, RuntimeMode::Strict),
            (true, false, false, RuntimeMode::Strict),
            (true, false, true, RuntimeMode::Additive),
            (true, true, false, RuntimeMode::FullExperimental),
            (true, true, true, RuntimeMode::FullExperimental),
        ];

        for (gui, env, is_extended, expected) in cases {
            let watch = if is_extended {
                &extended_watch
            } else {
                &standard_watch
            };
            let mut runtime = WatchRuntime::new(watch, &empty_level).unwrap();
            assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);

            runtime.set_experimental_mode_enabled_with_env(gui, env);
            assert_eq!(
                runtime.runtime_mode(),
                expected,
                "matrix mismatch for (gui={gui}, env={env}, ext={is_extended})"
            );

            // Standard engine in Additive toggle stays Strict and retains compiler eligibility.
            if expected == RuntimeMode::Strict {
                assert!(runtime.runtime_mode().allows_sono_gcc());
                runtime.set_execution_mode_with_compile_policy(WatchExecutionMode::SonoGcc, false);
                assert_eq!(runtime.execution_mode, WatchExecutionMode::SonoGcc);
            } else {
                // Extended engine in Additive mode and ANY engine in FullExperimental
                // must force Interpreter and cannot enter SonoGcc.
                assert!(!runtime.runtime_mode().allows_sono_gcc());
                runtime.set_execution_mode(WatchExecutionMode::SonoGcc);
                assert_eq!(runtime.execution_mode, WatchExecutionMode::Interpreter);
                assert!(runtime.sono_gcc_program.is_none());
            }
        }
    }

    #[test]
    fn strict_mode_keeps_experimental_memory_unallocated() {
        use crate::experimental_vm::RuntimeMode;

        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{"func": "Add", "args": []}]
        }))
        .unwrap();
        let empty_level: LevelData = serde_json::from_value(serde_json::json!({
            "entities": []
        }))
        .unwrap();

        let runtime = WatchRuntime::new(&watch, &empty_level).unwrap();
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(runtime.experimental_memory().is_none());

        let checkpoint = runtime.capture_checkpoint().unwrap();
        assert!(checkpoint.experimental_memory.is_none());
    }

    #[test]
    fn experimental_memory_checkpoint_restore_and_session_reset() {
        use crate::experimental_vm::RuntimeMode;

        let extended_watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{"func": "Fma", "args": []}]
        }))
        .unwrap();
        let empty_level: LevelData = serde_json::from_value(serde_json::json!({
            "entities": []
        }))
        .unwrap();

        let mut runtime = WatchRuntime::new(&extended_watch, &empty_level).unwrap();
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(runtime.experimental_memory().is_none());

        // Enter Additive mode (allocates ExperimentalMemory).
        runtime.set_experimental_mode_enabled_with_env(true, false);
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Additive);
        assert!(runtime.experimental_memory().is_some());

        let fp64_val: f64 = 1.0 + f64::EPSILON;
        let i64_val: i64 = -9_007_199_254_740_993; // -(2^53 + 1), loses precision if narrowed
        let u64_val: u64 = u64::MAX - 42;

        {
            let mem = runtime.experimental_memory_mut().unwrap();
            mem.set_f64(1, 0, fp64_val).unwrap();
            mem.set_f64(1, 1, -0.0).unwrap();
            mem.set_i64(2, 3, i64_val).unwrap();
            mem.set_u64(3, 7, u64_val).unwrap();
            mem.consume_fuel(17).unwrap();
        }

        let cp = runtime.capture_checkpoint().unwrap();
        assert!(cp.experimental_memory.is_some());

        // Mutate memory after checkpoint.
        {
            let mem = runtime.experimental_memory_mut().unwrap();
            mem.set_f64(1, 0, 99.5).unwrap();
            mem.set_f64(1, 1, 0.0).unwrap();
            mem.set_i64(2, 3, 123).unwrap();
            mem.set_u64(3, 7, 456).unwrap();
            mem.consume_fuel(100).unwrap();
        }

        // Restore checkpoint and verify exact bit-for-bit restoration.
        runtime.restore_checkpoint(&cp).unwrap();
        {
            let mem = runtime.experimental_memory().unwrap();
            assert_eq!(mem.get_f64(1, 0).to_bits(), fp64_val.to_bits());
            assert_eq!(mem.get_f64(1, 1).to_bits(), (-0.0_f64).to_bits());
            assert_eq!(mem.get_i64(2, 3), i64_val);
            assert_eq!(mem.get_u64(3, 7), u64_val);
            assert_eq!(mem.fuel_used, 17);
        }

        // Verify reset() clears all typed slots and fuel.
        runtime.experimental_memory_mut().unwrap().reset();
        {
            let mem = runtime.experimental_memory().unwrap();
            assert_eq!(mem.total_entries(), 0);
            assert_eq!(mem.get_f64(1, 0).to_bits(), 0.0_f64.to_bits());
            assert_eq!(mem.get_i64(2, 3), 0);
            assert_eq!(mem.get_u64(3, 7), 0);
            assert_eq!(mem.fuel_used, 0);
        }

        // Repopulate, then switch back to Strict and verify deallocation.
        runtime
            .experimental_memory_mut()
            .unwrap()
            .set_u64(0, 0, 777)
            .unwrap();
        runtime.set_experimental_mode_enabled_with_env(false, false);
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(runtime.experimental_memory().is_none());

        // Restoring a Strict checkpoint also clears ExperimentalMemory if present.
        let strict_cp = runtime.capture_checkpoint().unwrap();
        assert!(strict_cp.experimental_memory.is_none());
        runtime.set_experimental_mode_enabled_with_env(true, false);
        assert!(runtime.experimental_memory().is_some());
        assert_eq!(runtime.experimental_memory().unwrap().total_entries(), 0);
        assert_eq!(runtime.experimental_memory().unwrap().get_u64(0, 0), 0);
        runtime.restore_checkpoint(&strict_cp).unwrap();
        assert!(runtime.experimental_memory().is_none());
    }

    #[test]
    fn fp64_memory_opt_in_strict_additive_vs_full_experimental() {
        use crate::experimental_vm::RuntimeMode;
        let precise = 1.0_f64 + 1e-12;
        let narrowed = crate::watch_numeric::watch_single(precise);
        assert_eq!(narrowed, 1.0_f64);
        assert_ne!(precise.to_bits(), narrowed.to_bits());

        // Memory-level verification: Strict/default narrows via watch_single;
        // fp64_mode preserves full f64 across entity_mem, BTreeMap, and COW views.
        let mut strict_mem = Memory::new();
        assert!(!strict_mem.fp64_mode());
        strict_mem.set(ENTITY_MEMORY, 0, precise);
        strict_mem.set(2000, 1, precise);
        assert_eq!(
            strict_mem.get(ENTITY_MEMORY, 0).to_bits(),
            narrowed.to_bits()
        );
        assert_eq!(strict_mem.get(2000, 1).to_bits(), narrowed.to_bits());

        let mut fp64_global = Memory::new();
        fp64_global.set_fp64_mode(true);
        let mut fp64_entity = Memory::new();
        fp64_entity.set_fp64_mode(true);
        let mut view = Memory::callback_view(&fp64_global, &fp64_entity);
        assert!(view.fp64_mode());
        view.set(ENTITY_MEMORY, 0, precise);
        view.set(2000, 1, precise);
        assert_eq!(view.get(ENTITY_MEMORY, 0).to_bits(), precise.to_bits());
        assert_eq!(view.get(2000, 1).to_bits(), precise.to_bits());
        let (out_global, out_entity) = view.into_watch_entity_parts(ENTITY_MEMORY, &[]);
        assert!(out_global.fp64_mode());
        assert!(out_entity.fp64_mode());
        assert_eq!(
            out_entity.get(ENTITY_MEMORY, 0).to_bits(),
            precise.to_bits()
        );
        assert_eq!(out_global.get(2000, 1).to_bits(), precise.to_bits());

        // WatchRuntime mode matrix verification.
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{
                "name": "Test",
                "hasInput": false,
                "preprocess": {"index": 0},
                "spawnTime": {"index": 0},
                "spawnOrder": {"index": 0},
                "shouldSpawn": {"index": 0},
                "initialize": {"index": 0},
                "updateSequential": {"index": 0},
                "updateParallel": {"index": 0},
                "terminate": {"index": 0},
                "exports": []
            }],
            "nodes": [{"value": 0.0}]
        }))
        .unwrap();
        let watch_ext: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{
                "name": "Test",
                "hasInput": false,
                "preprocess": {"index": 0},
                "spawnTime": {"index": 0},
                "spawnOrder": {"index": 0},
                "shouldSpawn": {"index": 0},
                "initialize": {"index": 0},
                "updateSequential": {"index": 0},
                "updateParallel": {"index": 0},
                "terminate": {"index": 0},
                "exports": []
            }],
            "nodes": [{"func": "Fma", "args": []}]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities": [{"archetype": "Test", "data": []}]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();

        // Strict (default) narrows.
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(!runtime.global_memory.fp64_mode());
        runtime.global_memory.set(ENTITY_MEMORY, 0, precise);
        runtime.global_memory.set(2000, 0, precise);
        assert_eq!(runtime.global_memory.get(ENTITY_MEMORY, 0), 1.0);
        assert_eq!(runtime.global_memory.get(2000, 0), 1.0);

        // Additive (gui=true, env=false) stays narrowed.
        let mut runtime_add = WatchRuntime::new(&watch_ext, &level).unwrap();
        runtime_add.set_experimental_mode_enabled_with_env(true, false);
        assert_eq!(runtime_add.runtime_mode(), RuntimeMode::Additive);
        assert!(!runtime_add.global_memory.fp64_mode());
        assert!(!runtime_add.entities[0].memory.fp64_mode());
        runtime_add.entities[0]
            .memory
            .set(ENTITY_MEMORY, 0, precise);
        assert_eq!(runtime_add.entities[0].memory.get(ENTITY_MEMORY, 0), 1.0);

        // FullExperimental (gui=true, env=true) preserves full FP64 precision.
        runtime.set_experimental_mode_enabled_with_env(true, true);
        assert_eq!(runtime.runtime_mode(), RuntimeMode::FullExperimental);
        assert!(runtime.global_memory.fp64_mode());
        assert!(runtime.entities[0].memory.fp64_mode());
        runtime.global_memory.set(2000, 2, precise);
        runtime.entities[0].memory.set(ENTITY_MEMORY, 0, precise);
        assert_eq!(
            runtime.global_memory.get(2000, 2).to_bits(),
            precise.to_bits()
        );
        assert_eq!(
            runtime.entities[0].memory.get(ENTITY_MEMORY, 0).to_bits(),
            precise.to_bits()
        );

        // Precision-sensitive VM arithmetic (Add(1.0, 1e-12)):
        // Strict narrows to 1.0, FullExperimental preserves exact f64.
        let arith_watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [
                {"func": "Add", "args": [1, 2]},
                {"value": 1.0},
                {"value": 1e-12}
            ]
        }))
        .unwrap();
        let mut strict_vm = WatchVm::new(&arith_watch.nodes);
        assert_eq!(strict_vm.execute(0).unwrap(), 1.0);
        let mut fp64_vm = WatchVm::new(&arith_watch.nodes);
        fp64_vm.set_experimental_mode(RuntimeMode::FullExperimental);
        let sum = fp64_vm.execute(0).unwrap();
        assert_eq!(sum.to_bits(), precise.to_bits());
        // Rendering-boundary conversion explicitly narrows to f32 while VM keeps f64.
        assert_eq!((sum as f32), 1.0_f32);

        // Checkpoint capture & restore preserve full FP64 precision and fp64_mode.
        let fp64_cp = runtime.capture_checkpoint().unwrap();
        runtime.global_memory.set(2000, 2, 0.0);
        runtime.entities[0].memory.set(ENTITY_MEMORY, 0, 0.0);
        runtime.restore_checkpoint(&fp64_cp).unwrap();
        assert!(runtime.global_memory.fp64_mode());
        assert!(runtime.entities[0].memory.fp64_mode());
        assert_eq!(
            runtime.global_memory.get(2000, 2).to_bits(),
            precise.to_bits()
        );
        assert_eq!(
            runtime.entities[0].memory.get(ENTITY_MEMORY, 0).to_bits(),
            precise.to_bits()
        );

        // Switching back to Strict disables fp64_mode again.
        runtime.set_experimental_mode_enabled_with_env(false, false);
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(!runtime.global_memory.fp64_mode());
        assert!(!runtime.entities[0].memory.fp64_mode());
        runtime.entities[0].memory.set(ENTITY_MEMORY, 1, precise);
        assert_eq!(runtime.entities[0].memory.get(ENTITY_MEMORY, 1), 1.0);
    }
}
