//! Deterministic, byte- and count-bounded checkpoint store for Watch seeking.
//!
//! A checkpoint is captured only at exact multiples of the current interval
//! and restores only into the runtime instance and configuration epoch that
//! produced it (see `WatchRuntime::checkpoint_identity`). When the store
//! exceeds its entry or byte budget it decimates: the interval doubles and
//! entries that no longer lie on it are dropped. Coverage of the whole
//! timeline is kept within `max_entries`, and every restore is an exact
//! prefix state, never an approximation. Callers keep replay-from-zero as
//! the fallback when no checkpoint applies.

use super::WatchRuntimeCheckpoint;
use std::mem::size_of;

/// Default capture interval for browser seeking: five seconds at 60 FPS.
pub(crate) const DEFAULT_CHECKPOINT_INTERVAL_FRAMES: u32 = 300;
/// Default entry budget, matching the native offline checkpoint cache.
pub(crate) const DEFAULT_CHECKPOINT_MAX_ENTRIES: usize = 12;
/// Default byte budget, sized well inside wasm32 linear memory.
pub(crate) const DEFAULT_CHECKPOINT_MAX_BYTES: usize = 32 * 1024 * 1024;

/// Charged per `Memory` layer, plus the exact sparse overflow entries it holds
/// (see `memory_sparse_bytes`).
const MEMORY_LAYER_OVERHEAD_BYTES: usize = 64;
const BTREE_ENTRY_OVERHEAD_BYTES: usize = 32;
const STRING_OVERHEAD_BYTES: usize = 24;
/// Heap cost of one sparse overflow entry: its `(block, index)` key, its
/// `f64` value, and the B-tree node share.
pub(crate) const SPARSE_ENTRY_BYTES: usize =
    size_of::<(i64, usize)>() + size_of::<f64>() + BTREE_ENTRY_OVERHEAD_BYTES;

pub(crate) struct WatchCheckpointEntry {
    frame_index: u32,
    time_seconds: f64,
    runtime: WatchRuntimeCheckpoint,
    bytes: usize,
}

pub(crate) struct WatchCheckpointStore {
    base_interval_frames: u32,
    interval_frames: u32,
    max_entries: usize,
    max_bytes: usize,
    total_bytes: usize,
    /// Sorted by `frame_index`, strictly increasing.
    entries: Vec<WatchCheckpointEntry>,
}

impl WatchCheckpointStore {
    pub(crate) fn new(interval_frames: u32, max_entries: usize, max_bytes: usize) -> Self {
        let interval_frames = interval_frames.max(1);
        Self {
            base_interval_frames: interval_frames,
            interval_frames,
            max_entries,
            max_bytes,
            total_bytes: 0,
            entries: Vec::new(),
        }
    }

    /// Frame zero is never stored: a fresh runtime already reaches that state.
    pub(crate) fn should_capture(&self, frame_index: u32) -> bool {
        self.max_entries > 0 && frame_index > 0 && frame_index % self.interval_frames == 0
    }

    /// Store a checkpoint for `frame_index`. Returns whether it was retained.
    pub(crate) fn insert(
        &mut self,
        frame_index: u32,
        time_seconds: f64,
        runtime: WatchRuntimeCheckpoint,
    ) -> bool {
        if !self.should_capture(frame_index) {
            return false;
        }
        let bytes = runtime.approx_bytes();
        if bytes > self.max_bytes {
            return false;
        }
        let position = match self
            .entries
            .binary_search_by_key(&frame_index, |entry| entry.frame_index)
        {
            Ok(_) => return false,
            Err(position) => position,
        };
        self.entries.insert(
            position,
            WatchCheckpointEntry {
                frame_index,
                time_seconds,
                runtime,
                bytes,
            },
        );
        self.total_bytes += bytes;
        while self.entries.len() > self.max_entries || self.total_bytes > self.max_bytes {
            self.decimate();
        }
        self.entries
            .binary_search_by_key(&frame_index, |entry| entry.frame_index)
            .is_ok()
    }

    fn decimate(&mut self) {
        self.interval_frames = self.interval_frames.saturating_mul(2);
        let interval = self.interval_frames;
        self.entries
            .retain(|entry| entry.frame_index % interval == 0);
        self.total_bytes = self.entries.iter().map(|entry| entry.bytes).sum();
    }

    /// Latest retained checkpoint strictly before `target_frame`.
    pub(crate) fn nearest_before(&self, target_frame: u32) -> Option<&WatchCheckpointEntry> {
        let count = self
            .entries
            .partition_point(|entry| entry.frame_index < target_frame);
        count.checked_sub(1).map(|index| &self.entries[index])
    }

    /// Drop all checkpoints and restore the base capture interval.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
        self.interval_frames = self.base_interval_frames;
    }

    pub(crate) fn frame_indices(&self) -> Vec<u32> {
        self.entries.iter().map(|entry| entry.frame_index).collect()
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn total_bytes(&self) -> usize {
        self.total_bytes
    }
}

impl WatchCheckpointEntry {
    pub(crate) fn frame_index(&self) -> u32 {
        self.frame_index
    }

    pub(crate) fn time_seconds(&self) -> f64 {
        self.time_seconds
    }

    pub(crate) fn runtime(&self) -> &WatchRuntimeCheckpoint {
        &self.runtime
    }
}

impl WatchRuntimeCheckpoint {
    /// Runtime instance and configuration epoch this checkpoint was captured
    /// under. It restores only into a runtime reporting the same identity.
    pub(crate) fn identity(&self) -> (u64, u64) {
        (self.runtime_instance_id, self.config_epoch)
    }

    /// Estimate of the heap retained by this checkpoint. Each `Memory` is
    /// charged its layer overhead, the declared entity-memory slab, and the
    /// exact count of its sparse overflow entries. Shared `Arc` storage is
    /// counted once per checkpoint, so the total overstates real retention.
    pub(crate) fn approx_bytes(&self) -> usize {
        let memory_layer =
            MEMORY_LAYER_OVERHEAD_BYTES + self.entity_memory_length_hint * size_of::<f64>();
        let entities: usize = self
            .entities
            .iter()
            .map(|entity| {
                size_of::<super::WatchEntity>()
                    + entity.entity_data.len() * size_of::<f64>()
                    + entity.archetype.len()
                    + entity.name.as_ref().map_or(0, String::len)
                    + 2 * memory_layer
                    + memory_sparse_bytes(&entity.memory)
                    + memory_sparse_bytes(&entity.shared_memory)
            })
            .sum();
        let callback_log: usize = self
            .callback_log
            .iter()
            .map(|record| size_of::<super::CallbackRecord>() + record.archetype.len())
            .sum();
        let streams: usize = self
            .streams
            .values()
            .map(|values| BTREE_ENTRY_OVERHEAD_BYTES + values.len() * size_of::<(f64, f64)>())
            .sum();
        let origins: usize = self
            .memory_write_origins
            .values()
            .map(|origin| {
                BTREE_ENTRY_OVERHEAD_BYTES
                    + size_of::<crate::runtime::MemoryWriteOrigin>()
                    + origin.archetype.as_ref().map_or(0, String::len)
                    + origin.callback.as_ref().map_or(0, String::len)
            })
            .sum();
        let strings = self.callback_name.as_ref().map_or(0, String::len)
            + self.entity_archetype.as_ref().map_or(0, String::len);
        memory_layer
            + entities
            + self.global_memory_bytes()
            + self.pending.len() * size_of::<usize>()
            + self.active_entity_ids.len() * (size_of::<usize>() + BTREE_ENTRY_OVERHEAD_BYTES)
            + (self.active_update_sequential.len() + self.active_update_parallel.len())
                * size_of::<usize>()
            + self.scheduled_life_changes.len() * size_of::<crate::runtime::ScheduledLifeChange>()
            + callback_log
            + streams
            + origins
            + (self.entity_data_array.len()
                + self.entity_shared_memory_array.len()
                + self.entity_info_array.len())
                * size_of::<f64>()
            + self.particle_instances_bytes()
            + strings
            + STRING_OVERHEAD_BYTES * 2
            + size_of::<Self>()
    }

    fn global_memory_bytes(&self) -> usize {
        MEMORY_LAYER_OVERHEAD_BYTES + memory_sparse_bytes(&self.global_memory)
    }

    fn particle_instances_bytes(&self) -> usize {
        self.particle_instances.instances().len()
            * (size_of::<crate::runtime::ParticleEffectInstance>() + BTREE_ENTRY_OVERHEAD_BYTES)
    }
}

/// Exact heap cost of a `Memory` layer's sparse overflow map, across its
/// inherited layers.
fn memory_sparse_bytes(memory: &crate::runtime::Memory) -> usize {
    memory.sparse_overflow_entries() * SPARSE_ENTRY_BYTES
}
