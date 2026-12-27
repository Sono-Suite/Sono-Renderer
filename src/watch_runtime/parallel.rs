use super::{
    callback_evaluation_limit, LifecycleStage, WatchHostControl, ENTITY_MEMORY, TEMPORARY_MEMORY,
};
use crate::{
    runtime::{Memory, VmContext, WatchVm},
    sono_gcc::SonoGccProgram,
};
use anyhow::{bail, Context, Result};
use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

// Smallest active wave worth classifying, and smallest contiguous batch worth
// scheduling, for a worker limit. With four or more workers, 64 and 32 were 15 to
// 37% faster on measured charts. With two they cost up to 2.8% on one chart, so
// fewer than four keep the higher gates. See docs/PERFORMANCE_LEDGER.md.
pub(super) const fn min_parallel_stage_entities(workers: usize) -> usize {
    if workers >= 4 {
        64
    } else {
        192
    }
}
pub(super) const fn min_parallel_batch_callbacks(workers: usize) -> usize {
    if workers >= 4 {
        32
    } else {
        128
    }
}

pub(super) struct ParallelCallbackTask {
    pub(super) active_index: usize,
    pub(super) entity_id: usize,
    pub(super) archetype_name: String,
    pub(super) node: usize,
    pub(super) has_entity_data: bool,
    pub(super) has_shared_memory: bool,
    pub(super) entity_memory: Memory,
    pub(super) entity_info: Option<[f64; 3]>,
}

pub(super) struct ParallelCallbackBatch {
    pub(super) nodes: Arc<Vec<crate::watch::EngineNode>>,
    pub(super) compiled_graph: Arc<crate::runtime::CompiledWatchGraph>,
    pub(super) temporary_memory_floor: usize,
    pub(super) tasks: Vec<ParallelCallbackTask>,
    pub(super) global_memory: Memory,
    pub(super) context: VmContext,
    pub(super) stage: LifecycleStage,
    pub(super) profiling: bool,
    pub(super) collect_vm_accounting: bool,
    pub(super) level_entity_count: usize,
    pub(super) sono_gcc_program: Option<Arc<SonoGccProgram>>,
    pub(super) runtime_mode: crate::experimental_vm::RuntimeMode,
    pub(super) host_control: Arc<dyn WatchHostControl>,
    pub(super) next_task: AtomicUsize,
    pub(super) stop_after: AtomicUsize,
}

pub(super) struct ParallelCallbackResult {
    pub(super) task_index: usize,
    pub(super) output: crate::runtime::WatchVmCallbackOutput,
    pub(super) vm_construction: Duration,
    pub(super) context_setup: Duration,
    pub(super) memory_setup: Duration,
    pub(super) execution: Duration,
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

pub(super) struct ParallelWorkerPool {
    workers: Vec<ParallelWorker>,
}

impl ParallelWorkerPool {
    pub(super) fn new(count: usize) -> Result<Self> {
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

    pub(super) fn worker_count(&self) -> usize {
        self.workers.len()
    }

    pub(super) fn run(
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
