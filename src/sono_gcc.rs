//! Opt-in native execution for strict Watch scalar regions.
//!
//! WatchVm::eval is the production fallback and a consistency reference, not a
//! semantic authority. Direct native scalar operations are
//! surrounded by ordered VM-evaluated scalar cuts for runtime, memory, control,
//! and effectful nodes; the resulting `f64` values cross into native parents.
//! Those cuts do not reimplement the VM operation or call back from native code.

use crate::watch::EngineNode;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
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

const MAX_REGION_EVALUATIONS: usize = 16_384;
const MAX_REGION_DEPTH: usize = 256;
const MAX_NATIVE_SOURCE_BYTES: usize = 64 * 1024 * 1024;
const COMPILER_BACKEND_VERSION: &str = "sono-gcc-codegen-v18-module-per-fn";
const COMPILED_RUNTIME_ABI_VERSION: &str = "watchvm-callback-abi-v5";
const COMPILER_FLAGS_ID: &str = "rust-2021;cdylib;opt-level=3;cgu=16;strict-fp-defaults";

pub fn compiler_identity() -> (&'static str, &'static str) {
    (COMPILER_BACKEND_VERSION, COMPILED_RUNTIME_ABI_VERSION)
}

type NativeRun = unsafe extern "C" fn(*const f64, usize) -> f64;
pub(crate) type NativeCallback = unsafe extern "C" fn(*mut WatchHostCtx, *mut f64) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct NativeCallbackEntry {
    node: usize,
    run: NativeCallback,
}

pub(crate) const NATIVE_FUNCTION_COUNT: usize = 80;
pub(crate) const INLINE_REGION_INPUTS: usize = 8;
pub(crate) const REGION_SIZE_BUCKET_COUNT: usize = 8;
/// Avoid the FFI/input-marshalling path for singleton scalar regions. Such a
/// subtree remains available through WatchVm; the policy is based on the
/// measured dynamic size profile and can be set to 1 to reproduce legacy
/// all-region dispatch.
pub(crate) const MIN_NATIVE_REGION_NODES: usize = 2;

/// Bucket compiled-region sizes by the number of direct native operation
/// nodes. Used only by the opt-in detailed Watch profiler.
pub(crate) fn region_size_bucket(native_nodes: usize) -> usize {
    match native_nodes {
        0..=1 => 0,
        2 => 1,
        3..=4 => 2,
        5..=8 => 3,
        9..=16 => 4,
        17..=32 => 5,
        33..=64 => 6,
        _ => 7,
    }
}

const NATIVE_FUNCTION_NAMES: [&str; NATIVE_FUNCTION_COUNT] = [
    "Abs",
    "Add",
    "Arccos",
    "Arcsin",
    "Arctan",
    "Arctan2",
    "Ceil",
    "Clamp",
    "Cos",
    "Cosh",
    "Degree",
    "Divide",
    "EaseInBack",
    "EaseInCirc",
    "EaseInCubic",
    "EaseInElastic",
    "EaseInExpo",
    "EaseInOutBack",
    "EaseInOutCirc",
    "EaseInOutCubic",
    "EaseInOutElastic",
    "EaseInOutExpo",
    "EaseInOutQuad",
    "EaseInOutQuart",
    "EaseInOutQuint",
    "EaseInOutSine",
    "EaseInQuad",
    "EaseInQuart",
    "EaseInQuint",
    "EaseInSine",
    "EaseOutBack",
    "EaseOutCirc",
    "EaseOutCubic",
    "EaseOutElastic",
    "EaseOutExpo",
    "EaseOutInBack",
    "EaseOutInCirc",
    "EaseOutInCubic",
    "EaseOutInElastic",
    "EaseOutInExpo",
    "EaseOutInQuad",
    "EaseOutInQuart",
    "EaseOutInQuint",
    "EaseOutInSine",
    "EaseOutQuad",
    "EaseOutQuart",
    "EaseOutQuint",
    "EaseOutSine",
    "Equal",
    "Floor",
    "Frac",
    "Greater",
    "GreaterOr",
    "Lerp",
    "LerpClamped",
    "Less",
    "LessOr",
    "Log",
    "Max",
    "Min",
    "Mod",
    "Multiply",
    "Negate",
    "Not",
    "NotEqual",
    "Power",
    "Radian",
    "Rem",
    "Remap",
    "RemapClamped",
    "Round",
    "Sign",
    "Sin",
    "Sinh",
    "Subtract",
    "Tan",
    "Tanh",
    "Trunc",
    "Unlerp",
    "UnlerpClamped",
];

pub(crate) fn native_function_name(index: usize) -> &'static str {
    NATIVE_FUNCTION_NAMES[index]
}

fn compact_function_counts(counts: &BTreeMap<String, u64>) -> Vec<(u8, u64)> {
    counts
        .iter()
        .map(|(name, count)| {
            let index = NATIVE_FUNCTION_NAMES
                .iter()
                .position(|candidate| *candidate == name)
                .expect("codegen counted an operation without a native function slot");
            (index as u8, *count)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct RegionMetrics {
    pub evaluations: usize,
    pub compiled_evaluations: usize,
    pub max_depth: usize,
}

#[derive(Clone)]
pub(crate) struct CompiledRegion {
    root: usize,
    run: NativeRun,
    pub cut_nodes: Vec<usize>,
    pub cut_depths: Vec<usize>,
    pub metrics: RegionMetrics,
    pub function_counts: Vec<(u8, u64)>,
    pub function_dispatch_count: u64,
    pub compiled_nodes: Vec<usize>,
}

impl CompiledRegion {
    pub(crate) fn run(&self, inputs: &[f64]) -> f64 {
        unsafe { (self.run)(inputs.as_ptr(), inputs.len()) }
    }

    pub(crate) fn size_bucket(&self) -> usize {
        region_size_bucket(self.compiled_nodes.len())
    }

    #[inline]
    pub(crate) fn is_profitable_vs_eval_compiled(&self) -> bool {
        let ops = self.compiled_nodes.len();
        let cuts = self.cut_nodes.len();
        ops >= MIN_NATIVE_REGION_NODES && (cuts == 0 || ops > cuts.saturating_mul(2))
    }
}

pub(crate) struct SonoGccProgram {
    region_by_node: Vec<u32>,
    regions: Vec<std::sync::Arc<CompiledRegion>>,
    callback_by_node: Vec<u32>,
    callbacks: Vec<NativeCallback>,
    operation_counts: std::sync::OnceLock<(u64, u64)>,
    native_load_time: Duration,
    #[cfg(windows)]
    _library: NativeLibrary,
    #[cfg(windows)]
    _cache_lease: Option<crate::cache_manager::EntryLock>,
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
    Persistent,
}

pub(crate) struct SonoGccCompileResult {
    pub program: std::sync::Arc<SonoGccProgram>,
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

/// Compile an engine Watch graph and populate the shared process/disk cache.
/// The temporary loaded program is retained by the process cache on success.
pub fn precompile(nodes: &[EngineNode]) -> Result<SonoGccPrecompileReport> {
    precompile_with_progress(nodes, || {})
}

/// Compile through the shared cache and notify the caller only after both
/// process and persistent cache lookups miss.
pub fn precompile_with_progress<F>(
    nodes: &[EngineNode],
    on_compile_start: F,
) -> Result<SonoGccPrecompileReport>
where
    F: FnOnce() + Send,
{
    // Defense-in-depth: sono_gcc is restricted strictly to RuntimeMode::Strict.
    if crate::experimental_vm::graph_uses_implemented_experimental(
        nodes.iter().filter_map(|node| node.func.as_deref()),
    ) {
        bail!("sono_gcc compilation is restricted to Strict mode (experimental instruction found)");
    }
    let result = SonoGccProgram::compile_cached_detailed_with_progress(nodes, on_compile_start)?;
    Ok(SonoGccPrecompileReport {
        cache_key: result.cache_key,
        cache_hit: result.cache_hit,
        timings: result.timings,
        graph_nodes: result.graph_nodes,
        compiled_regions: result.program.region_count(),
        compiled_operations: result.compiled_operations,
        eligible_operations: result.eligible_operations,
        cache_write_error: result.cache_write_error,
    })
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SonoGccCoverage {
    pub graph_nodes: usize,
    pub eligible_operations: u64,
}

/// Return a cheap, static estimate for GUI progress without invoking rustc.
pub fn inspect_coverage(nodes: &[EngineNode]) -> SonoGccCoverage {
    SonoGccCoverage {
        graph_nodes: nodes.len(),
        eligible_operations: eligible_operation_count(nodes),
    }
}

/// Per-node static Sono-GCC coverage using the same eligibility classifier
/// consumed by graph compilation. A false result means the node itself is not
/// a native scalar operation; VM-cut children may still feed an eligible
/// parent region.
pub fn inspect_operation_coverage(nodes: &[EngineNode]) -> Vec<bool> {
    let mut states = vec![0; nodes.len()];
    nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            !is_numeric(node)
                && node
                    .func
                    .as_deref()
                    .is_some_and(|name| !is_vm_cut_function(name))
                && eligible(nodes, index, &mut states, 0)
        })
        .collect()
}

impl SonoGccProgram {
    #[inline]
    pub(crate) fn callback(&self, node: usize) -> Option<NativeCallback> {
        let index = *self.callback_by_node.get(node)?;
        if index == u32::MAX {
            None
        } else {
            self.callbacks.get(index as usize).copied()
        }
    }

    #[inline]
    pub(crate) fn has_callback(&self, node: usize) -> bool {
        self.callback_by_node
            .get(node)
            .is_some_and(|&index| index != u32::MAX)
    }

    #[inline]
    pub(crate) fn has_region(&self, node: usize) -> bool {
        self.region_by_node
            .get(node)
            .is_some_and(|&index| index != u32::MAX)
    }

    #[inline]
    pub(crate) fn region_ref(&self, node: usize) -> Option<&CompiledRegion> {
        let index = *self.region_by_node.get(node)?;
        if index == u32::MAX {
            None
        } else {
            self.regions.get(index as usize).map(std::sync::Arc::as_ref)
        }
    }

    pub(crate) fn region(&self, node: usize) -> Option<std::sync::Arc<CompiledRegion>> {
        let index = *self.region_by_node.get(node)?;
        if index == u32::MAX {
            None
        } else {
            self.regions.get(index as usize).cloned()
        }
    }

    pub(crate) fn region_count(&self) -> usize {
        self.regions.len()
    }

    fn compiled_operation_count(&self) -> u64 {
        self.regions
            .iter()
            .flat_map(|region| region.compiled_nodes.iter().copied())
            .collect::<HashSet<_>>()
            .len() as u64
    }

    fn operation_counts(&self, nodes: &[EngineNode]) -> (u64, u64) {
        *self.operation_counts.get_or_init(|| {
            (
                self.compiled_operation_count(),
                eligible_operation_count(nodes),
            )
        })
    }

    pub(crate) fn native_load_time(&self) -> Duration {
        self.native_load_time
    }

    pub(crate) fn compile(nodes: &[EngineNode]) -> Result<(Self, Duration, Duration, Duration)> {
        let started = Instant::now();
        // Defense-in-depth: sono_gcc is restricted strictly to RuntimeMode::Strict.
        if crate::experimental_vm::graph_uses_implemented_experimental(
            nodes.iter().filter_map(|node| node.func.as_deref()),
        ) {
            bail!(
                "sono_gcc compilation is restricted to Strict mode (experimental instruction found)"
            );
        }
        #[cfg(not(windows))]
        {
            let _ = nodes;
            bail!("native DLL compilation is currently available only on Windows");
        }
        #[cfg(windows)]
        {
            compile_windows(nodes, started)
        }
    }

    #[cfg(test)]
    pub(crate) fn compile_cached(
        nodes: &[EngineNode],
    ) -> Result<(std::sync::Arc<Self>, Duration, bool)> {
        let result = Self::compile_cached_detailed(nodes)?;
        let elapsed = result
            .timings
            .compilation
            .saturating_add(result.timings.native_load);
        Ok((result.program, elapsed, result.cache_hit != CacheHit::None))
    }

    #[cfg(test)]
    pub(crate) fn compile_cached_detailed(nodes: &[EngineNode]) -> Result<SonoGccCompileResult> {
        Self::compile_cached_detailed_with_progress(nodes, || {})
    }

    /// Return a program only when this process already has the exact graph in
    /// memory. GUI exports use this non-blocking probe while background
    /// precompilation is still warming the graph.
    pub(crate) fn compile_if_process_cached(
        nodes: &[EngineNode],
    ) -> Result<Option<SonoGccCompileResult>> {
        #[cfg(not(windows))]
        {
            let _ = nodes;
            bail!("native DLL compilation is currently available only on Windows")
        }
        #[cfg(windows)]
        {
            let lookup_started = Instant::now();
            if let Some((digest, program)) = process_cached_program_by_nodes(nodes)? {
                return Ok(Some(compile_result(
                    program,
                    digest,
                    CacheHit::Process,
                    CompileTimings {
                        cache_lookup: lookup_started.elapsed(),
                        graph_identity: lookup_started.elapsed(),
                        ..CompileTimings::default()
                    },
                    nodes,
                )));
            }
            let identity = cache_identity(nodes)?;
            let cache_key = identity.digest.as_bytes().to_vec();
            let program = process_cache()
                .lock()
                .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))?
                .get(&cache_key)
                .cloned();
            if program.is_some() {
                remember_structural_key(nodes, cache_key);
            }
            Ok(program.map(|program| {
                compile_result(
                    program,
                    identity.digest,
                    CacheHit::Process,
                    CompileTimings {
                        cache_lookup: lookup_started.elapsed(),
                        graph_identity: identity.identity_time,
                        ..CompileTimings::default()
                    },
                    nodes,
                )
            }))
        }
    }

    pub(crate) fn compile_cached_detailed_with_progress<F>(
        nodes: &[EngineNode],
        on_compile_start: F,
    ) -> Result<SonoGccCompileResult>
    where
        F: FnOnce() + Send,
    {
        #[cfg(not(windows))]
        {
            let _ = nodes;
            let _ = on_compile_start;
            bail!("native DLL compilation is currently available only on Windows");
        }
        #[cfg(windows)]
        {
            compile_cached_windows(nodes, on_compile_start)
        }
    }
}

#[path = "sono_gcc/abi.rs"]
mod abi;
#[path = "sono_gcc/cache.rs"]
mod cache;
#[path = "sono_gcc/cfg_emitter.rs"]
mod cfg_emitter;
#[path = "sono_gcc/codegen.rs"]
mod codegen;
#[cfg(test)]
#[path = "sono_gcc/tests.rs"]
mod tests;

#[cfg(windows)]
use abi::CFG_CALLBACK_PREAMBLE;
#[allow(unused_imports)]
pub(crate) use abi::{
    WatchHostCtx, WatchMemView, WATCH_ENGINE_ROM_BLOCK, WATCH_ENTITY_DATA_ARRAY_BLOCK,
    WATCH_ENTITY_INFO_ARRAY_BLOCK, WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK,
    WATCH_TEMPORARY_MEMORY_BLOCK, WATCH_TEMPORARY_MEMORY_SLOTS,
};
#[cfg(all(windows, test))]
use cache::{
    atomic_cache_file, cache_manifest_matches, cache_root, cleanup_known_cache_payloads,
    compilation_gate, fallback_cache_root, inspect_cache_manifest, is_single_file_name, sha1_hex,
    test_cache_base, validate_cached_metadata, CacheManifest, CachedProgramMetadata,
    CACHE_ENTRY_FORMAT, CACHE_MANIFEST_SCHEMA, MAX_CACHE_PAYLOAD_BYTES,
};
#[cfg(windows)]
use cache::{
    cache_identity, compile_cached_windows, compile_result, process_cache,
    process_cached_program_by_nodes, remember_structural_key,
};
pub use cache::{clear_idle_process_cache, clear_persistent_cache};
#[allow(unused_imports)]
pub(crate) use cache::{
    evict_process_cache_entry, inspect_persistent_cache, load_cached_watch_graph,
    persistent_cache_roots, process_cache_info, validate_persistent_cache,
    validate_persistent_cache_entry,
};
#[cfg(windows)]
#[allow(unused_imports)]
pub(crate) use cfg_emitter::{
    emit_batch_callback_source, emit_cfg_callback_source, hoist_engine_rom_reads,
};
#[cfg(all(windows, test))]
use codegen::compile_source;
use codegen::{
    apply_pure_op, child_indices, eligible, eligible_operation_count, is_numeric,
    is_vm_cut_function, used_children, CompileUnit,
};
#[cfg(test)]
use codegen::{compile_units, dispatchable_units, ease_parts, is_vm_cut, VM_CUT_FUNCTIONS};
#[cfg(windows)]
use codegen::{compile_windows, load_windows_library, NativeLibrary};
