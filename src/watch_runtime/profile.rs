use super::LifecycleStage;
use crate::runtime::{WatchVm, WatchVmCallbackOutput};
use std::collections::BTreeMap;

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
pub(super) struct SonoGccCallbackMetrics {
    regions: u64,
    cuts: u64,
    region_sizes: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    cut_sizes: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    bypass_sizes: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    cut_operations: BTreeMap<String, u64>,
}

impl SonoGccCallbackMetrics {
    pub(super) fn from_output(output: &WatchVmCallbackOutput) -> Self {
        Self {
            regions: output.sono_gcc_regions_executed,
            cuts: output.sono_gcc_vm_to_native_cut_calls,
            region_sizes: output.sono_gcc_region_size_executions,
            cut_sizes: output.sono_gcc_region_size_cut_calls,
            bypass_sizes: output.sono_gcc_small_region_bypasses,
            cut_operations: output.sono_gcc_cut_operation_counts.clone(),
        }
    }

    pub(super) fn from_vm(vm: &WatchVm<'_>) -> Self {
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

pub(super) fn record_sono_gcc_callback_profile(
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
