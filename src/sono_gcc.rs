//! Sono-GCC: opt-in native execution of strict Watch callbacks.
//!
//! The Watch-to-WebAssembly compiler's output is compiled to machine code with
//! Cranelift (`runtime/native_jit.rs`), inside this process: no toolchain,
//! compiler or library file is needed on the user's machine. Operations with no
//! compiled form are evaluated by `WatchVm`, which is the production fallback
//! and a consistency reference, not a semantic authority.
//!
//! Earlier releases generated Rust and built it with the user's `rustc`. The
//! names here (the mode, precompile reports and cache commands) are unchanged.

pub mod recovery;

use crate::runtime::NativeProgram;
use crate::watch::{EngineNode, WatchData};
use crate::watch_wasm_jit::{self, CompileMode, CompiledWasmModule};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::{
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

/// Renderer execution mode shared by CLI, GUI, and the Watch runtime.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum WatchExecutionMode {
    #[default]
    Interpreter,
    SonoGcc,
}

pub fn compiler_identity() -> (&'static str, &'static str) {
    ("sono-gcc-cranelift-v1", "watch-jit-bridge-v1")
}

pub(crate) const REGION_SIZE_BUCKET_COUNT: usize = 8;

/// Programs kept for reuse by later renders in this process.
const PROCESS_CACHE_ENTRIES: usize = 4;

pub(crate) struct SonoGccProgram {
    pub(crate) native: NativeProgram,
    callbacks: usize,
    compiled_operations: u64,
    eligible_operations: u64,
    graph_nodes: usize,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompileTimings {
    pub cache_lookup: Duration,
    pub compilation: Duration,
    pub region_codegen: Duration,
    pub rustc_compile: Duration,
    pub native_load: Duration,
    pub cache_write: Duration,
    pub graph_identity: Duration,
    pub disk_validation: Duration,
    pub metadata_reconstruction: Duration,
    pub operation_summary: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheHit {
    None,
    Process,
    /// Not produced any more: compiled programs are no longer stored on disk.
    Persistent,
}

#[derive(Clone)]
pub(crate) struct SonoGccCompileResult {
    pub program: Arc<SonoGccProgram>,
    pub cache_key: String,
    pub cache_hit: CacheHit,
    pub timings: CompileTimings,
    pub graph_nodes: usize,
    pub compiled_operations: u64,
    pub eligible_operations: u64,
    pub cache_write_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SonoGccPrecompileReport {
    pub cache_key: String,
    pub cache_hit: CacheHit,
    pub timings: CompileTimings,
    pub graph_nodes: usize,
    pub compiled_regions: usize,
    pub compiled_operations: u64,
    pub eligible_operations: u64,
    pub cache_write_error: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SonoGccCoverage {
    pub graph_nodes: usize,
    pub eligible_operations: u64,
}

/// Compile an engine's Watch callbacks and keep them for this process.
pub fn precompile(watch: &WatchData) -> Result<SonoGccPrecompileReport> {
    precompile_with_progress(watch, || {})
}

/// As [`precompile`], notifying the caller only if compilation is needed.
pub fn precompile_with_progress<F>(
    watch: &WatchData,
    on_compile_start: F,
) -> Result<SonoGccPrecompileReport>
where
    F: FnOnce() + Send,
{
    let result = SonoGccProgram::compile_cached_detailed_with_progress(watch, on_compile_start)?;
    Ok(SonoGccPrecompileReport {
        cache_key: result.cache_key,
        cache_hit: result.cache_hit,
        timings: result.timings,
        graph_nodes: result.graph_nodes,
        compiled_regions: result.program.callback_count(),
        compiled_operations: result.compiled_operations,
        eligible_operations: result.eligible_operations,
        cache_write_error: result.cache_write_error,
    })
}

/// A cheap, static estimate for progress reporting; compiles nothing.
pub fn inspect_coverage(nodes: &[EngineNode]) -> SonoGccCoverage {
    SonoGccCoverage {
        graph_nodes: nodes.len(),
        eligible_operations: inspect_operation_coverage(nodes)
            .into_iter()
            .filter(|&compiled| compiled)
            .count() as u64,
    }
}

/// Which nodes have a compiled form of their own. The others are evaluated by
/// `WatchVm` when compiled code reaches them.
pub fn inspect_operation_coverage(nodes: &[EngineNode]) -> Vec<bool> {
    watch_wasm_jit::nodes_with_compiled_form(nodes)
}

/// Callback entry nodes, as the runtime will ask for them.
fn callback_roots(watch: &WatchData) -> Vec<usize> {
    watch_wasm_jit::callback_targets(watch)
        .into_iter()
        .map(|(_, node)| node)
        .collect()
}

#[cfg(test)]
thread_local! {
    /// Makes the next compilation on this thread panic.
    static PANIC_IN_COMPILER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A compiler defect must not end the render: turn a panic while compiling into
/// an error, on which the caller stays on the interpreter.
fn guard_panics<T>(compile: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        #[cfg(test)]
        if PANIC_IN_COMPILER.take() {
            panic!("forced compiler panic");
        }
        compile()
    }))
    .unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<&str>()
            .map(|message| (*message).to_owned())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        Err(anyhow::anyhow!("the compiler panicked: {message}"))
    })
}

fn graph_key(nodes: &[EngineNode], roots: &[usize]) -> Result<String> {
    let mut hasher = Sha1::new();
    hasher.update(compiler_identity().0);
    hasher.update(serde_json::to_vec(&(nodes, roots))?);
    Ok(hex::encode(hasher.finalize()))
}

type ProcessCache = Mutex<Vec<(String, Arc<SonoGccProgram>)>>;

/// Oldest first. The lock is held while compiling, so one graph is not compiled
/// twice at once.
fn process_cache() -> &'static ProcessCache {
    static CACHE: ProcessCache = Mutex::new(Vec::new());
    &CACHE
}

/// A program a running session is still waiting for. It is picked up between
/// frames, so a render starts on the interpreter instead of waiting.
pub(crate) enum PendingProgram {
    /// Compiled elsewhere (background precompilation): look it up by key.
    Precompiling(String),
    /// Compiled by a thread this session started.
    Compiling(Arc<OnceLock<Result<SonoGccCompileResult, String>>>),
}

impl PendingProgram {
    /// Compile `watch` on a new thread, unless the program is already cached.
    pub(crate) fn start(watch: &WatchData) -> Result<Self> {
        let slot = Arc::new(OnceLock::new());
        if let Some(result) = SonoGccProgram::compile_if_process_cached(watch)? {
            let _ = slot.set(Ok(result));
            return Ok(Self::Compiling(slot));
        }
        let watch = watch.clone();
        let filled = Arc::clone(&slot);
        std::thread::Builder::new()
            .name("sono-gcc-compile".to_owned())
            .spawn(move || {
                let result = SonoGccProgram::compile_cached_detailed_with_progress(&watch, || {});
                let _ = filled.set(result.map_err(|error| format!("{error:#}")));
            })?;
        Ok(Self::Compiling(slot))
    }

    /// The outcome, once there is one. Never waits.
    pub(crate) fn poll(&self) -> Option<Result<SonoGccCompileResult, String>> {
        match self {
            Self::Precompiling(key) => {
                let started = Instant::now();
                let cache = process_cache().try_lock().ok()?;
                let (_, program) = cache.iter().find(|(candidate, _)| candidate == key)?;
                let timings = CompileTimings {
                    cache_lookup: started.elapsed(),
                    ..CompileTimings::default()
                };
                let nodes = program.graph_nodes;
                Some(Ok(SonoGccProgram::result(
                    Arc::clone(program),
                    key.clone(),
                    CacheHit::Process,
                    timings,
                    nodes,
                )))
            }
            Self::Compiling(slot) => slot.get().cloned(),
        }
    }
}

impl SonoGccProgram {
    pub(crate) fn callback_count(&self) -> usize {
        self.callbacks
    }

    /// Compile the callbacks starting at `roots`.
    pub(crate) fn compile_roots(nodes: &[EngineNode], roots: &[usize]) -> Result<Self> {
        // Compiled execution is restricted to Strict mode.
        if crate::experimental_vm::graph_uses_implemented_experimental(
            nodes.iter().filter_map(|node| node.func.as_deref()),
        ) {
            bail!(
                "sono_gcc compilation is restricted to Strict mode (experimental instruction found)"
            );
        }
        let targets: Vec<(String, usize)> = roots
            .iter()
            .map(|&root| (format!("node_{root}"), root))
            .collect();
        let module: CompiledWasmModule =
            watch_wasm_jit::compile_targets(nodes, &targets, CompileMode::WithHostImports);
        let coverage = inspect_operation_coverage(nodes);
        let reachable = watch_wasm_jit::reachable_nodes(nodes, roots);
        let operations = reachable
            .iter()
            .filter(|&&node| nodes[node].func.is_some())
            .count() as u64;
        let compiled_operations = reachable.iter().filter(|&&node| coverage[node]).count() as u64;
        Ok(Self {
            native: NativeProgram::compile(&module)?,
            callbacks: module.report.compiled_callbacks,
            compiled_operations,
            eligible_operations: operations,
            graph_nodes: nodes.len(),
        })
    }

    fn result(
        program: Arc<Self>,
        cache_key: String,
        cache_hit: CacheHit,
        timings: CompileTimings,
        graph_nodes: usize,
    ) -> SonoGccCompileResult {
        SonoGccCompileResult {
            cache_key,
            cache_hit,
            timings,
            graph_nodes,
            compiled_operations: program.compiled_operations,
            eligible_operations: program.eligible_operations,
            cache_write_error: None,
            program,
        }
    }

    /// The key `compile_if_process_cached` and the cache use for this graph.
    pub(crate) fn cache_key(watch: &WatchData) -> Result<String> {
        graph_key(&watch.nodes, &callback_roots(watch))
    }

    /// Return a program only when this process already has the exact graph.
    /// Exports use this non-blocking probe while background precompilation is
    /// still running.
    pub(crate) fn compile_if_process_cached(
        watch: &WatchData,
    ) -> Result<Option<SonoGccCompileResult>> {
        let started = Instant::now();
        let key = graph_key(&watch.nodes, &callback_roots(watch))?;
        let graph_identity = started.elapsed();
        // A compilation in progress holds the lock: do not wait for it.
        let program = process_cache().try_lock().ok().and_then(|cache| {
            cache
                .iter()
                .find(|(candidate, _)| *candidate == key)
                .map(|(_, program)| Arc::clone(program))
        });
        Ok(program.map(|program| {
            let timings = CompileTimings {
                cache_lookup: started.elapsed(),
                graph_identity,
                ..CompileTimings::default()
            };
            Self::result(program, key, CacheHit::Process, timings, watch.nodes.len())
        }))
    }

    pub(crate) fn compile_cached_detailed_with_progress<F>(
        watch: &WatchData,
        on_compile_start: F,
    ) -> Result<SonoGccCompileResult>
    where
        F: FnOnce() + Send,
    {
        let started = Instant::now();
        let roots = callback_roots(watch);
        let key = graph_key(&watch.nodes, &roots)?;
        let mut timings = CompileTimings {
            graph_identity: started.elapsed(),
            ..CompileTimings::default()
        };
        let mut cache = process_cache()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))?;
        timings.cache_lookup = started.elapsed();
        if let Some((_, program)) = cache.iter().find(|(candidate, _)| *candidate == key) {
            let program = Arc::clone(program);
            let nodes = watch.nodes.len();
            return Ok(Self::result(
                program,
                key,
                CacheHit::Process,
                timings,
                nodes,
            ));
        }
        on_compile_start();
        let compiling = Instant::now();
        // Caught here, inside the lock, so a panic cannot poison the cache.
        let program = Arc::new(guard_panics(|| Self::compile_roots(&watch.nodes, &roots))?);
        timings.compilation = compiling.elapsed();
        if cache.len() >= PROCESS_CACHE_ENTRIES {
            cache.remove(0);
        }
        cache.push((key.clone(), Arc::clone(&program)));
        let nodes = watch.nodes.len();
        Ok(Self::result(program, key, CacheHit::None, timings, nodes))
    }
}

/// Number of programs held, and their total size where known.
pub(crate) fn process_cache_info() -> (usize, Option<u64>) {
    process_cache().try_lock().map_or((0, None), |cache| {
        let bytes = cache
            .iter()
            .map(|(_, program)| program.native.code_bytes())
            .sum();
        (cache.len(), Some(bytes))
    })
}

/// Drop cached programs that nothing else holds.
pub fn clear_idle_process_cache() -> usize {
    process_cache().lock().map_or(0, |mut cache| {
        let before = cache.len();
        cache.retain(|(_, program)| Arc::strong_count(program) > 1);
        before - cache.len()
    })
}

/// Drop one program. `true` means it is in use and was kept.
pub(crate) fn evict_process_cache_entry(key: &str) -> Result<bool> {
    let mut cache = process_cache()
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))?;
    let Some(index) = cache.iter().position(|(candidate, _)| candidate == key) else {
        return Ok(false);
    };
    if Arc::strong_count(&cache[index].1) > 1 {
        return Ok(true);
    }
    cache.remove(index);
    Ok(false)
}

/// Where earlier releases stored compiled libraries.
pub(crate) fn persistent_cache_roots() -> Vec<(String, std::path::PathBuf)> {
    if cfg!(test) || !cfg!(windows) {
        return Vec::new();
    }
    let mut roots = vec![(
        "appdata".to_owned(),
        crate::store_paths::cache_root().join("sono-gcc-v2"),
    )];
    let fallback = std::env::temp_dir()
        .join("Sono-Renderer")
        .join("cache")
        .join("sono-gcc-v2");
    if roots.iter().all(|(_, root)| *root != fallback) {
        roots.push(("temp".to_owned(), fallback));
    }
    roots
}

/// Delete the libraries earlier releases stored. Returns whether any existed.
pub fn clear_persistent_cache() -> Result<bool> {
    let mut removed = false;
    for (_, root) in persistent_cache_roots() {
        // A link is left alone: only a directory this program made is removed.
        if std::fs::symlink_metadata(&root).is_ok_and(|metadata| metadata.file_type().is_dir()) {
            std::fs::remove_dir_all(&root)?;
            removed = true;
        }
    }
    Ok(removed)
}

pub(crate) fn inspect_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    Ok(Vec::new())
}

pub(crate) fn validate_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    Ok(Vec::new())
}

pub(crate) fn validate_persistent_cache_entry(
    _store: &str,
    _key: &str,
) -> Result<Option<crate::cache_manager::CacheEntry>> {
    Ok(None)
}

#[cfg(test)]
#[path = "sono_gcc/tests.rs"]
mod tests;
