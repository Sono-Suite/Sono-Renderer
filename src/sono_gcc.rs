//! Opt-in native execution for strict Watch scalar regions.
//!
//! WatchVm remains authoritative. Direct native scalar operations are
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
const COMPILER_BACKEND_VERSION: &str = "sono-gcc-codegen-v17-cfg-compact";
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

#[derive(Debug)]
struct CompileUnit {
    root: usize,
    expression: String,
    cut_nodes: Vec<usize>,
    cut_depths: Vec<usize>,
    metrics: RegionMetrics,
    function_counts: Vec<(u8, u64)>,
    function_dispatch_count: u64,
    compiled_nodes: Vec<usize>,
}

fn is_numeric(node: &EngineNode) -> bool {
    node.value
        .as_ref()
        .and_then(serde_json::Value::as_f64)
        .is_some()
}

fn child_indices(node: &EngineNode, owner: usize) -> Result<Vec<usize>> {
    node.args
        .iter()
        .map(|arg| {
            arg.as_u64()
                .map(|value| value as usize)
                .with_context(|| format!("invalid child index in Watch node {owner}"))
        })
        .collect()
}

fn used_children(name: &str, children: &[usize]) -> Result<Vec<usize>> {
    let count = match name {
        "Add" | "Multiply" | "Mod" | "Rem" | "Subtract" | "Divide" | "Power" => {
            if children.is_empty() {
                bail!("{name} requires at least one argument");
            }
            children.len()
        }
        "Equal" | "NotEqual" | "Greater" | "GreaterOr" | "Less" | "LessOr" => {
            if children.len() < 2 {
                bail!("{name} requires at least two arguments");
            }
            2
        }
        "Arctan2" | "Min" | "Max" => {
            if children.len() != 2 {
                bail!("{name} requires exactly two arguments");
            }
            2
        }
        "Clamp" | "Unlerp" | "UnlerpClamped" => {
            if children.len() != 3 {
                bail!("{name} requires exactly three arguments for native compilation");
            }
            3
        }
        "Lerp" | "LerpClamped" => {
            if children.len() != 3 {
                bail!("{name} requires exactly three arguments for native compilation");
            }
            3
        }
        "Remap" | "RemapClamped" => {
            if children.len() != 5 {
                bail!("{name} requires exactly five arguments for native compilation");
            }
            5
        }
        "Abs" | "Arctan" | "Ceil" | "Cos" | "Floor" | "Log" | "Negate" | "Not" | "Round"
        | "Sin" | "Trunc" | "Frac" | "Sign" | "Radian" | "Degree" | "Arcsin" | "Arccos" | "Tan"
        | "Cosh" | "Sinh" | "Tanh" => {
            if children.is_empty() {
                bail!("{name} requires an argument");
            }
            1
        }
        _ if ease_parts(name).is_some() => {
            if children.len() != 1 {
                bail!("{name} requires exactly one argument");
            }
            1
        }
        _ => bail!("{name} is not a Sono-GCC pure scalar operation"),
    };
    Ok(children[..count].to_vec())
}

// These nodes stay in WatchVm. Their scalar results cross the same ordered
// input boundary as Get values, so native parents can use authoritative
// runtime, control-flow, memory, and effect results without reimplementing
// those operations in the generated DLL.
const VM_CUT_FUNCTIONS: &[&str] = &[
    "And",
    "BeatToBPM",
    "BeatToStartingBeat",
    "BeatToStartingTime",
    "BeatToTime",
    "Block",
    "Break",
    "Copy",
    "DebugLog",
    "DebugPause",
    "DecrementPost",
    "DecrementPostPointed",
    "DecrementPostShifted",
    "DecrementPre",
    "DecrementPrePointed",
    "DecrementPreShifted",
    "DestroyParticleEffect",
    "DoWhile",
    "Draw",
    "Execute",
    "Execute0",
    "Get",
    "GetPointed",
    "GetShifted",
    "HasEffectClip",
    "HasParticleEffect",
    "HasSkinSprite",
    "If",
    "IncrementPost",
    "IncrementPostPointed",
    "IncrementPostShifted",
    "IncrementPre",
    "IncrementPrePointed",
    "IncrementPreShifted",
    "JumpLoop",
    "MoveParticleEffect",
    "Or",
    "Play",
    "PlayLooped",
    "PlayLoopedScheduled",
    "PlayScheduled",
    "Set",
    "SetAdd",
    "SetAddPointed",
    "SetAddShifted",
    "SetDivide",
    "SetDividePointed",
    "SetDivideShifted",
    "SetMod",
    "SetModPointed",
    "SetModShifted",
    "SetMultiply",
    "SetMultiplyPointed",
    "SetMultiplyShifted",
    "SetPointed",
    "SetPower",
    "SetPowerPointed",
    "SetPowerShifted",
    "SetRem",
    "SetRemPointed",
    "SetRemShifted",
    "SetShifted",
    "SetSubtract",
    "SetSubtractPointed",
    "SetSubtractShifted",
    "Spawn",
    "SpawnParticleEffect",
    "StopLooped",
    "StopLoopedScheduled",
    "StreamGetNextKey",
    "StreamGetPreviousKey",
    "StreamGetValue",
    "StreamHas",
    "Switch",
    "SwitchInteger",
    "SwitchIntegerWithDefault",
    "SwitchWithDefault",
    "TimeToScaledTime",
    "TimeToStartingScaledTime",
    "TimeToStartingTime",
    "TimeToTimeScale",
    "While",
];

fn is_vm_cut_function(name: &str) -> bool {
    VM_CUT_FUNCTIONS.contains(&name)
}

fn ease_parts(name: &str) -> Option<(&'static str, &'static str)> {
    let suffix = name.strip_prefix("Ease")?;
    let (direction, family) =
        ["InOut", "OutIn", "In", "Out"]
            .into_iter()
            .find_map(|direction| {
                suffix
                    .strip_prefix(direction)
                    .map(|family| (direction, family))
            })?;
    let family = match family {
        "Sine" => "Sine",
        "Quad" => "Quad",
        "Cubic" => "Cubic",
        "Quart" => "Quart",
        "Quint" => "Quint",
        "Expo" => "Expo",
        "Circ" => "Circ",
        "Back" => "Back",
        "Elastic" => "Elastic",
        _ => return None,
    };
    Some((direction, family))
}

fn eligible_operation_count(nodes: &[EngineNode]) -> u64 {
    let mut states = vec![0; nodes.len()];
    nodes
        .iter()
        .enumerate()
        .filter(|(index, node)| {
            !is_numeric(node)
                && node
                    .func
                    .as_deref()
                    .is_some_and(|name| !is_vm_cut_function(name))
                && eligible(nodes, *index, &mut states, 0)
        })
        .count() as u64
}

#[derive(Clone, Copy)]
struct StaticVmMetrics {
    evaluations: usize,
    max_depth: usize,
}

fn static_vm_metrics(
    nodes: &[EngineNode],
    index: usize,
    active: &mut HashSet<usize>,
    depth: usize,
) -> Option<StaticVmMetrics> {
    if depth >= MAX_REGION_DEPTH || !active.insert(index) {
        return None;
    }
    let node = nodes.get(index)?;
    let result = if is_numeric(node) {
        Some(StaticVmMetrics {
            evaluations: 1,
            max_depth: depth,
        })
    } else {
        let name = node.func.as_deref()?;
        let all = child_indices(node, index).ok()?;
        let children = used_children(name, &all)
            .or_else(|_| {
                is_vm_cut_function(name)
                    .then_some(all)
                    .ok_or_else(|| anyhow::anyhow!("not a native node or VM cut"))
            })
            .ok()?;
        let mut evaluations = 1usize;
        let mut max_depth = depth;
        for child in children {
            let metrics = static_vm_metrics(nodes, child, active, depth + 1)?;
            evaluations = evaluations.checked_add(metrics.evaluations)?;
            max_depth = max_depth.max(metrics.max_depth);
            if evaluations > MAX_REGION_EVALUATIONS {
                active.remove(&index);
                return None;
            }
        }
        Some(StaticVmMetrics {
            evaluations,
            max_depth,
        })
    };
    active.remove(&index);
    result
}

fn vm_cut_metrics(
    nodes: &[EngineNode],
    index: usize,
    node: &EngineNode,
) -> Option<StaticVmMetrics> {
    if !node.func.as_deref().is_some_and(is_vm_cut_function) || nodes.get(index).is_none() {
        return None;
    }
    static_vm_metrics(nodes, index, &mut HashSet::new(), 0)
}

fn is_vm_cut(nodes: &[EngineNode], index: usize, node: &EngineNode) -> bool {
    vm_cut_metrics(nodes, index, node).is_some()
}

fn eligible(nodes: &[EngineNode], index: usize, states: &mut [u8], depth: usize) -> bool {
    if depth >= MAX_REGION_DEPTH {
        return false;
    }
    let Some(node) = nodes.get(index) else {
        return false;
    };
    if is_numeric(node) {
        return true;
    }
    if is_vm_cut(nodes, index, node) {
        return true;
    }
    match states[index] {
        1 => return false,
        2 => return true,
        3 => return false,
        _ => {}
    }
    states[index] = 1;
    let result = node
        .func
        .as_deref()
        .and_then(|name| {
            let children = child_indices(node, index).ok()?;
            let used = used_children(name, &children).ok()?;
            Some(
                used.into_iter()
                    .all(|child| eligible(nodes, child, states, depth + 1)),
            )
        })
        .unwrap_or(false);
    states[index] = if result { 2 } else { 3 };
    result
}

struct Codegen<'a> {
    nodes: &'a [EngineNode],
    active: HashSet<usize>,
    cut_nodes: Vec<usize>,
    cut_depths: Vec<usize>,
    evaluations: usize,
    compiled_evaluations: usize,
    max_depth: usize,
    function_counts: BTreeMap<String, u64>,
    compiled_nodes: HashSet<usize>,
}

impl<'a> Codegen<'a> {
    fn expression(&mut self, index: usize, function_depth: usize) -> Result<String> {
        self.evaluations += 1;
        self.max_depth = self.max_depth.max(function_depth);
        if self.evaluations > MAX_REGION_EVALUATIONS {
            bail!("pure region exceeds {MAX_REGION_EVALUATIONS} VM evaluations");
        }
        let node = self
            .nodes
            .get(index)
            .with_context(|| format!("Watch node index {index} is out of bounds"))?;
        if let Some(value) = node.value.as_ref().and_then(serde_json::Value::as_f64) {
            self.compiled_evaluations += 1;
            return Ok(format!(
                "watch_single(f64::from_bits(0x{:016x}))",
                value.to_bits()
            ));
        }
        if is_vm_cut(self.nodes, index, node) {
            // The operation, including any effect or lazy control behavior,
            // remains in WatchVm. Only its scalar result crosses the native
            // boundary, in VM argument-evaluation order.
            let metrics = vm_cut_metrics(self.nodes, index, node)
                .context("safe WatchVm cut lost its static evaluation metrics")?;
            self.evaluations = self
                .evaluations
                .saturating_add(metrics.evaluations.saturating_sub(1));
            if self.evaluations > MAX_REGION_EVALUATIONS {
                bail!("pure region exceeds {MAX_REGION_EVALUATIONS} VM evaluations");
            }
            let cut_depth = function_depth.saturating_add(metrics.max_depth);
            if cut_depth >= MAX_REGION_DEPTH {
                bail!("pure region exceeds the safe native nesting depth");
            }
            self.max_depth = self.max_depth.max(cut_depth);
            let slot = self.cut_nodes.len();
            self.cut_nodes.push(index);
            self.cut_depths.push(function_depth);
            return Ok(format!("watch_single(inputs[{slot}])"));
        }
        if !self.active.insert(index) {
            bail!("cyclic Watch graph at node {index}");
        }
        let result = (|| {
            let name = node
                .func
                .as_deref()
                .with_context(|| format!("Watch node {index} has no numeric value or function"))?;
            if function_depth >= MAX_REGION_DEPTH {
                bail!("pure region exceeds the safe native nesting depth");
            }
            self.max_depth = self.max_depth.max(function_depth);
            self.compiled_evaluations += 1;
            *self.function_counts.entry(name.to_owned()).or_default() += 1;
            self.compiled_nodes.insert(index);
            let children = child_indices(node, index)?;
            let used = used_children(name, &children)?;
            let values = used
                .iter()
                .map(|child| self.expression(*child, function_depth + 1))
                .collect::<Result<Vec<_>>>()?;
            self.apply(name, &values)
                .map(|expression| format!("watch_single({expression})"))
                .with_context(|| format!("compiling Watch function {name} at node {index}"))
        })();
        self.active.remove(&index);
        result
    }

    fn apply(&self, name: &str, args: &[String]) -> Result<String> {
        apply_pure_op(name, args)
    }
}

fn apply_pure_op(name: &str, args: &[String]) -> Result<String> {
    let fold = |initial: Option<&str>, operator: &str| -> Result<String> {
        let first = args
            .first()
            .context("variadic operation requires an argument")?;
        let mut result =
            initial.map_or_else(|| first.clone(), |start| format!("({start} + {first})"));
        for value in &args[1..] {
            result = match operator {
                "+" | "*" | "-" | "/" | "%" => {
                    format!("watch_single({result} {operator} {value})")
                }
                "powf" => format!("watch_single(({result}).powf({value}))"),
                "min" | "max" => {
                    format!("watch_single(({result}).{operator}({value}))")
                }
                _ => unreachable!(),
            };
        }
        Ok(result)
    };
    match name {
            "Add" => fold(None, "+"),
            "Multiply" => {
                let mut result = args
                    .first()
                    .context("variadic operation requires an argument")?
                    .clone();
                for value in &args[1..] {
                    result = format!("watch_single({result} * {value})");
                }
                Ok(result)
            }
            "Min" => Ok(format!("({}).min({})", args[0], args[1])),
            "Max" => Ok(format!("({}).max({})", args[0], args[1])),
            "Mod" => {
                let mut result = format!("watch_single({})", args[0]);
                for value in &args[1..] {
                    result = format!(
                        "{{ let lhs = ({result}) as f32; let rhs = (watch_single({value})) as f32; watch_single(f64::from(((lhs % rhs) + rhs) % rhs)) }}"
                    );
                }
                Ok(result)
            }
            "Rem" => fold(None, "%"),
            "Subtract" => fold(None, "-"),
            "Divide" => fold(None, "/"),
            "Power" => fold(None, "powf"),
            "Equal" | "NotEqual" | "Greater" | "GreaterOr" | "Less" | "LessOr" => {
                let operator = match name {
                    "Equal" => "==",
                    "NotEqual" => "!=",
                    "Greater" => ">",
                    "GreaterOr" => ">=",
                    "Less" => "<",
                    "LessOr" => "<=",
                    _ => unreachable!(),
                };
                Ok(format!(
                    "if {} {operator} {} {{ 1.0_f64 }} else {{ 0.0_f64 }}",
                    args[0], args[1]
                ))
            }
            "Arctan2" => Ok(format!("({}).atan2({})", args[0], args[1])),
            "Abs" => Ok(format!("({}).abs()", args[0])),
            "Arctan" => Ok(format!("({}).atan()", args[0])),
            "Ceil" => Ok(format!("({}).ceil()", args[0])),
            "Cos" => Ok(format!("({}).cos()", args[0])),
            "Floor" => Ok(format!("({}).floor()", args[0])),
            "Log" => Ok(format!("({}).ln()", args[0])),
            "Negate" => Ok(format!("-({})", args[0])),
            "Not" => Ok(format!(
                "if ({}) == 0.0 {{ 1.0_f64 }} else {{ 0.0_f64 }}",
                args[0]
            )),
            "Round" => Ok(format!("({}).round()", args[0])),
            "Sin" => Ok(format!("({}).sin()", args[0])),
            "Trunc" => Ok(format!("({}).trunc()", args[0])),
            "Frac" => Ok(format!(
                "{{ let value = {}; value - value.trunc() }}",
                args[0]
            )),
            "Sign" => Ok(format!("({}).signum()", args[0])),
            "Radian" => Ok(format!("({}).to_radians()", args[0])),
            "Degree" => Ok(format!("({}).to_degrees()", args[0])),
            "Arcsin" => Ok(format!("({}).asin()", args[0])),
            "Arccos" => Ok(format!("({}).acos()", args[0])),
            "Tan" => Ok(format!("({}).tan()", args[0])),
            "Cosh" => Ok(format!("({}).cosh()", args[0])),
            "Sinh" => Ok(format!("({}).sinh()", args[0])),
            "Tanh" => Ok(format!("({}).tanh()", args[0])),
            "Clamp" => Ok(format!(
                "{{ let x = {}; let a = {}; let b = {}; if x < a {{ a }} else if x > b {{ b }} else {{ x }} }}",
                args[0], args[1], args[2]
            )),
            "Lerp" | "LerpClamped" => Ok(format!(
                "{{ let x = {}; let a = {}; let mut t = {}; {} let delta = watch_single(a - x); let scaled = watch_single(delta * t); watch_single(x + scaled) }}",
                args[0],
                args[1],
                args[2],
                if name == "LerpClamped" {
                    "t = t.clamp(0.0, 1.0);"
                } else {
                    ""
                },
            )),
            "Unlerp" | "UnlerpClamped" => Ok(format!(
                "{{ let min = {}; let max = {}; let value = {}; let numerator = watch_single(value - min); let denominator = watch_single(max - min); let t = watch_single(numerator / denominator); {} }}",
                args[0],
                args[1],
                args[2],
                if name == "UnlerpClamped" {
                    "t.clamp(0.0, 1.0)"
                } else {
                    "t"
                }
            )),
            "Remap" | "RemapClamped" => Ok(format!(
                "{{ let from_min = {}; let from_max = {}; let to_min = {}; let to_max = {}; let value = {}; let numerator = watch_single(value - from_min); let denominator = watch_single(from_max - from_min); let t = watch_single(numerator / denominator); let t = {}; let delta = watch_single(to_max - to_min); watch_single(to_min + watch_single(delta * t)) }}",
                args[0],
                args[1],
                args[2],
                args[3],
                args[4],
                if name == "RemapClamped" {
                    "t.clamp(0.0, 1.0)"
                } else {
                    "t"
                }
            )),
            _ if ease_parts(name).is_some() => ease_expression(name, &args[0])
                .context("building native easing expression"),
            _ => bail!("{name} is not a Sono-GCC pure scalar operation"),
        }
}

fn ease_expression(name: &str, value: &str) -> Option<String> {
    let (direction, family) = ease_parts(name)?;
    let input = "x";
    let ease_in = match family {
        "Sine" => format!("1.0 - ({input} * std::f64::consts::FRAC_PI_2).cos()"),
        "Quad" => format!("{input} * {input}"),
        "Cubic" => format!("{input} * {input} * {input}"),
        "Quart" => format!("{input} * {input} * {input} * {input}"),
        "Quint" => format!("{input} * {input} * {input} * {input} * {input}"),
        "Expo" => format!("if {input} == 0.0 {{ 0.0 }} else {{ (10.0 * {input} - 10.0).exp2() }}"),
        "Circ" => format!("1.0 - (1.0 - {input} * {input}).sqrt()"),
        "Back" => format!("{{ const C1: f64 = 1.70158; const C3: f64 = C1 + 1.0; C3 * {input} * {input} * {input} - C1 * {input} * {input} }}"),
        "Elastic" => format!("if {input} == 0.0 {{ 0.0 }} else if {input} == 1.0 {{ 1.0 }} else {{ -(10.0 * {input} - 10.0).exp2() * (({input} * 10.0 - 10.75) * (2.0 * std::f64::consts::PI / 3.0)).sin() }}"),
        _ => return None,
    };
    let ease_out = match family {
        "Sine" => format!("({input} * std::f64::consts::FRAC_PI_2).sin()"),
        "Quad" => format!("1.0 - (1.0 - {input}) * (1.0 - {input})"),
        "Cubic" => format!("{{ let t = 1.0 - {input}; 1.0 - t * t * t }}"),
        "Quart" => format!("{{ let t = 1.0 - {input}; 1.0 - t * t * t * t }}"),
        "Quint" => format!("{{ let t = 1.0 - {input}; 1.0 - t * t * t * t * t }}"),
        "Expo" => format!("if {input} == 1.0 {{ 1.0 }} else {{ -((-10.0 * {input}) * std::f64::consts::LN_2).exp_m1() }}"),
        "Circ" => format!("(1.0 - ({input} - 1.0) * ({input} - 1.0)).sqrt()"),
        "Back" => format!("{{ const C1: f64 = 1.70158; const C3: f64 = C1 + 1.0; let t = {input} - 1.0; 1.0 + C3 * t * t * t + C1 * t * t }}"),
        "Elastic" => format!("if {input} == 0.0 {{ 0.0 }} else if {input} == 1.0 {{ 1.0 }} else {{ (-10.0 * {input}).exp2() * (({input} * 10.0 - 0.75) * (2.0 * std::f64::consts::PI / 3.0)).sin() + 1.0 }}"),
        _ => return None,
    };
    let direction = match direction {
        "In" => "ease_in(value)".to_owned(),
        "Out" => "ease_out(value)".to_owned(),
        "InOut" => match family {
            "Back" => "{ const C1: f64 = 1.70158; let c2 = C1 * 1.525; if value < 0.5 { let doubled = 2.0 * value; doubled * doubled * ((c2 + 1.0) * doubled - c2) / 2.0 } else { let shifted = 2.0 * value - 2.0; (shifted * shifted * ((c2 + 1.0) * shifted + c2) + 2.0) / 2.0 } }".to_owned(),
            "Elastic" => "if value == 0.0 { 0.0 } else if value == 1.0 { 1.0 } else { let c5 = 2.0 * std::f64::consts::PI / 4.5; if value < 0.5 { -((20.0 * value - 10.0).exp2() * ((20.0 * value - 11.125) * c5).sin()) / 2.0 } else { (((-20.0 * value + 10.0).exp2()) * ((20.0 * value - 11.125) * c5).sin()) / 2.0 + 1.0 } }".to_owned(),
            _ => "if value < 0.5 { ease_in(value * 2.0) / 2.0 } else { ease_out(value * 2.0 - 1.0) / 2.0 + 0.5 }".to_owned(),
        },
        "OutIn" => "if value < 0.5 { ease_out(value * 2.0) / 2.0 } else { ease_in(value * 2.0 - 1.0) / 2.0 + 0.5 }".to_owned(),
        _ => return None,
    };
    Some(format!(
        "{{ let value = {value}; let ease_in = |x: f64| -> f64 {{ {ease_in} }}; let ease_out = |x: f64| -> f64 {{ {ease_out} }}; {direction} }}"
    ))
}

fn compile_units(nodes: &[EngineNode]) -> Result<Vec<CompileUnit>> {
    let mut states = vec![0; nodes.len()];
    let candidates = (0..nodes.len())
        .map(|index| eligible(nodes, index, &mut states, 0))
        .collect::<Vec<_>>();
    let mut covered = vec![false; nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        if !candidates[index] || is_numeric(node) || is_vm_cut(nodes, index, node) {
            continue;
        }
        let Some(name) = node.func.as_deref() else {
            continue;
        };
        let children = child_indices(node, index)?;
        for child in used_children(name, &children)? {
            if candidates.get(child).copied().unwrap_or(false)
                && !is_numeric(&nodes[child])
                && !is_vm_cut(nodes, child, &nodes[child])
            {
                covered[child] = true;
            }
        }
    }
    let roots = (0..nodes.len())
        .filter(|&index| {
            candidates[index]
                && !covered[index]
                && !is_numeric(&nodes[index])
                && !is_vm_cut(nodes, index, &nodes[index])
        })
        .collect::<Vec<_>>();
    let units: Vec<CompileUnit> = roots
        .into_iter()
        .filter_map(|root| compile_unit(nodes, root))
        .collect();
    Ok(units)
}

fn dispatchable_units(units: Vec<CompileUnit>) -> Vec<CompileUnit> {
    units
        .into_iter()
        .filter(|unit| unit.compiled_nodes.len() >= MIN_NATIVE_REGION_NODES)
        .collect()
}

fn compile_unit(nodes: &[EngineNode], root: usize) -> Option<CompileUnit> {
    let mut codegen = Codegen {
        nodes,
        active: HashSet::new(),
        cut_nodes: Vec::new(),
        cut_depths: Vec::new(),
        evaluations: 0,
        compiled_evaluations: 0,
        max_depth: 0,
        function_counts: BTreeMap::new(),
        compiled_nodes: HashSet::new(),
    };
    let Ok(expression) = codegen.expression(root, 0) else {
        return None;
    };
    if codegen.evaluations > MAX_REGION_EVALUATIONS || codegen.max_depth >= MAX_REGION_DEPTH {
        return None;
    }
    let mut compiled_nodes = codegen.compiled_nodes.into_iter().collect::<Vec<_>>();
    compiled_nodes.sort_unstable();
    let function_dispatch_count = codegen.function_counts.values().sum();
    let function_counts = compact_function_counts(&codegen.function_counts);
    Some(CompileUnit {
        root,
        expression,
        cut_nodes: codegen.cut_nodes,
        cut_depths: codegen.cut_depths,
        metrics: RegionMetrics {
            evaluations: codegen.evaluations,
            compiled_evaluations: codegen.compiled_evaluations,
            max_depth: codegen.max_depth,
        },
        function_counts,
        function_dispatch_count,
        compiled_nodes,
    })
}

#[cfg(windows)]
struct NativeLibrary {
    handle: usize,
    directory: std::path::PathBuf,
    library_path: std::path::PathBuf,
    remove_directory: bool,
}

#[cfg(windows)]
impl Drop for NativeLibrary {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.handle as *mut std::ffi::c_void) };
        if self.remove_directory {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(filename: *const u16) -> *mut std::ffi::c_void;
    fn GetProcAddress(
        module: *mut std::ffi::c_void,
        name: *const std::ffi::c_char,
    ) -> *mut std::ffi::c_void;
    fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
fn compile_windows(
    nodes: &[EngineNode],
    started: Instant,
) -> Result<(SonoGccProgram, Duration, Duration, Duration)> {
    use std::{
        process::Command,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    let region_codegen_started = Instant::now();
    let (units, source) = compile_source(nodes)?;
    let region_codegen = region_codegen_started.elapsed();

    let directory = std::env::temp_dir().join(format!(
        "sono-renderer-gcc-{}-{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&directory).context("creating Sono-GCC temporary directory")?;
    let source_path = directory.join("compiled_regions.rs");
    let library_path = directory.join("compiled_regions.dll");
    std::fs::write(&source_path, source).context("writing generated Sono-GCC source")?;
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let rustc_started = Instant::now();
    let output = crate::export_control::hide_child_window(&mut Command::new(rustc))
        .arg("--edition=2021")
        .arg("--crate-type=cdylib")
        .arg("-Copt-level=3")
        .arg("-Ccodegen-units=16")
        .arg("-Awarnings")
        .arg(&source_path)
        .arg("-o")
        .arg(&library_path)
        .output()
        .context("starting rustc for Sono-GCC regions")?;
    let rustc_compile = rustc_started.elapsed();
    if !output.status.success() {
        let _ = std::fs::remove_dir_all(&directory);
        bail!(
            "rustc failed to compile Sono-GCC regions: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let (program, _) = load_windows_library(nodes.len(), units, &library_path, &directory, true)?;
    Ok((program, started.elapsed(), region_codegen, rustc_compile))
}

#[cfg(windows)]
fn compile_source(nodes: &[EngineNode]) -> Result<(Vec<CompileUnit>, String)> {
    let units = dispatchable_units(compile_units(nodes)?);
    if units.is_empty() {
        bail!("no compilable Watch regions were found");
    }
    let mut source = String::from(
        "#![allow(unused_variables, unused_parens, dead_code)]\n\
         type NativeRun = unsafe extern \"C\" fn(*const f64, usize) -> f64;\n\
         #[inline(always)]\nfn watch_single(value: f64) -> f64 { f64::from(value as f32) }\n",
    );
    let mut table_entries = String::new();
    for (function_index, unit) in units.iter().enumerate() {
        source.push_str(&format!(
            "unsafe extern \"C\" fn sono_run_{function_index}(input_ptr: *const f64, input_len: usize) -> f64 {{\n\
             if input_len != {} || (input_len != 0 && input_ptr.is_null()) {{ return f64::NAN; }}\n\
             let inputs = std::slice::from_raw_parts(input_ptr, input_len);\n\
             {}\n}}\n",
            unit.cut_nodes.len(), unit.expression
        ));
        if function_index > 0 {
            table_entries.push_str(", ");
        }
        table_entries.push_str(&format!("sono_run_{function_index}"));
        if source.len() > MAX_NATIVE_SOURCE_BYTES {
            bail!(
                "Sono-GCC source size {} bytes exceeds the {} byte safety limit",
                source.len(),
                MAX_NATIVE_SOURCE_BYTES
            );
        }
    }
    source.push_str(&format!(
        "static SONO_RUN_TABLE: [NativeRun; {}] = [{table_entries}];\n\
         #[no_mangle]\n\
         pub unsafe extern \"C\" fn sono_get_table(out_len: *mut usize) -> *const NativeRun {{\n\
         if !out_len.is_null() {{ *out_len = SONO_RUN_TABLE.len(); }}\n\
         SONO_RUN_TABLE.as_ptr()\n}}\n",
        units.len()
    ));

    // Phase 3 / ABI v5: emit whole-callback CFG functions backed by flat WatchMemView slabs.
    let mut referenced = vec![false; nodes.len()];
    for (idx, node) in nodes.iter().enumerate() {
        if let Ok(children) = child_indices(node, idx) {
            for child in children {
                if let Some(flag) = referenced.get_mut(child) {
                    *flag = true;
                }
            }
        }
    }
    fn subtree_at_least(nodes: &[EngineNode], root: usize, target: usize) -> bool {
        let mut stack = vec![root];
        let mut visited = std::collections::HashSet::new();
        while let Some(idx) = stack.pop() {
            if !visited.insert(idx) {
                continue;
            }
            if visited.len() >= target {
                return true;
            }
            if let Some(node) = nodes.get(idx) {
                if let Ok(children) = child_indices(node, idx) {
                    stack.extend(children);
                }
            }
        }
        false
    }
    const MIN_CFG_CALLBACK_NODES: usize = 8;
    let callback_roots: Vec<usize> = (0..nodes.len())
        .filter(|&idx| {
            !referenced[idx]
                && !is_numeric(&nodes[idx])
                && nodes[idx].func.is_some()
                && subtree_at_least(nodes, idx, MIN_CFG_CALLBACK_NODES)
        })
        .collect();
    if !callback_roots.is_empty()
        && source.len() < MAX_NATIVE_SOURCE_BYTES.saturating_sub(64 * 1024)
    {
        source.push_str(CFG_CALLBACK_PREAMBLE);
        let mut cb_entries = String::new();
        let mut cb_count = 0usize;
        for &root in &callback_roots {
            let fn_name = format!("sono_cb_{cb_count}");
            if let Ok(cb_src) = emit_cfg_callback_source(nodes, root, &fn_name) {
                if source.len().saturating_add(cb_src.len())
                    > MAX_NATIVE_SOURCE_BYTES.saturating_sub(16 * 1024)
                {
                    break;
                }
                source.push_str(&cb_src);
                if cb_count > 0 {
                    cb_entries.push_str(", ");
                }
                cb_entries.push_str(&format!(
                    "NativeCallbackEntry {{ node: {root}, run: {fn_name} }}"
                ));
                cb_count += 1;
            }
        }
        if cb_count > 0 {
            source.push_str(&format!(
                "static SONO_CALLBACK_TABLE: [NativeCallbackEntry; {cb_count}] = [{cb_entries}];\n\
                 #[no_mangle]\n\
                 pub unsafe extern \"C\" fn sono_get_callback_table(out_len: *mut usize) -> *const NativeCallbackEntry {{\n\
                 if !out_len.is_null() {{ *out_len = SONO_CALLBACK_TABLE.len(); }}\n\
                 SONO_CALLBACK_TABLE.as_ptr()\n}}\n"
            ));
        }
    }
    Ok((units, source))
}

#[cfg(windows)]
fn load_windows_library(
    graph_nodes: usize,
    units: Vec<CompileUnit>,
    library_path: &std::path::Path,
    directory: &std::path::Path,
    remove_directory: bool,
) -> Result<(SonoGccProgram, Duration)> {
    use std::{ffi::CString, os::windows::ffi::OsStrExt};

    let native_load_started = Instant::now();
    let wide_path = library_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let handle = unsafe { LoadLibraryW(wide_path.as_ptr()) };
    if handle.is_null() {
        if remove_directory {
            let _ = std::fs::remove_dir_all(directory);
        }
        bail!(
            "Windows could not load the Sono-GCC DLL at {}",
            library_path.display()
        );
    }
    type GetTableFn = unsafe extern "C" fn(*mut usize) -> *const NativeRun;
    let table_symbol = CString::new("sono_get_table")?;
    let table_address = unsafe { GetProcAddress(handle, table_symbol.as_ptr()) };
    if table_address.is_null() {
        unsafe { FreeLibrary(handle) };
        if remove_directory {
            let _ = std::fs::remove_dir_all(directory);
        }
        bail!("Sono-GCC DLL is missing {table_symbol:?}");
    }
    let get_table =
        unsafe { std::mem::transmute::<*mut std::ffi::c_void, GetTableFn>(table_address) };
    let mut table_len = 0usize;
    let table_ptr = unsafe { get_table(&mut table_len) };
    if table_ptr.is_null() || table_len != units.len() {
        unsafe { FreeLibrary(handle) };
        if remove_directory {
            let _ = std::fs::remove_dir_all(directory);
        }
        bail!(
            "Sono-GCC function table mismatch: expected {} entries, got {table_len}",
            units.len()
        );
    }
    let table = unsafe { std::slice::from_raw_parts(table_ptr, table_len) };

    let mut region_by_node = vec![u32::MAX; graph_nodes];
    let mut regions = Vec::with_capacity(units.len());
    for (function_index, unit) in units.into_iter().enumerate() {
        let Ok(region_index) = u32::try_from(regions.len()) else {
            unsafe { FreeLibrary(handle) };
            if remove_directory {
                let _ = std::fs::remove_dir_all(directory);
            }
            bail!("Sono-GCC compiled-region index exceeds its 32-bit dispatch table");
        };
        if region_index == u32::MAX || unit.root >= graph_nodes {
            unsafe { FreeLibrary(handle) };
            if remove_directory {
                let _ = std::fs::remove_dir_all(directory);
            }
            bail!("Sono-GCC compiled-region root is outside its dispatch table");
        }
        let run = table[function_index];
        regions.push(std::sync::Arc::new(CompiledRegion {
            root: unit.root,
            run,
            cut_nodes: unit.cut_nodes,
            cut_depths: unit.cut_depths,
            metrics: unit.metrics,
            function_counts: unit.function_counts,
            function_dispatch_count: unit.function_dispatch_count,
            compiled_nodes: unit.compiled_nodes,
        }));
        region_by_node[unit.root] = region_index;
    }
    let mut callback_by_node = vec![u32::MAX; graph_nodes];
    let mut callbacks = Vec::new();
    type GetCallbackTableFn = unsafe extern "C" fn(*mut usize) -> *const NativeCallbackEntry;
    if let Ok(cb_symbol) = CString::new("sono_get_callback_table") {
        let cb_address = unsafe { GetProcAddress(handle, cb_symbol.as_ptr()) };
        if !cb_address.is_null() {
            let get_cb_table = unsafe {
                std::mem::transmute::<*mut std::ffi::c_void, GetCallbackTableFn>(cb_address)
            };
            let mut cb_len = 0usize;
            let cb_ptr = unsafe { get_cb_table(&mut cb_len) };
            if !cb_ptr.is_null() && cb_len > 0 {
                let cb_entries = unsafe { std::slice::from_raw_parts(cb_ptr, cb_len) };
                for entry in cb_entries {
                    if entry.node < graph_nodes {
                        if let Ok(idx) = u32::try_from(callbacks.len()) {
                            if idx != u32::MAX {
                                callbacks.push(entry.run);
                                callback_by_node[entry.node] = idx;
                            }
                        }
                    }
                }
            }
        }
    }
    let load_time = native_load_started.elapsed();
    let program = SonoGccProgram {
        region_by_node,
        regions,
        callback_by_node,
        callbacks,
        operation_counts: std::sync::OnceLock::new(),
        native_load_time: load_time,
        _library: NativeLibrary {
            handle: handle as usize,
            directory: directory.to_path_buf(),
            library_path: library_path.to_path_buf(),
            remove_directory,
        },
        _cache_lease: None,
    };
    Ok((program, load_time))
}

#[cfg(windows)]
#[derive(Debug, Serialize, Deserialize)]
struct CacheManifest {
    format: String,
    schema: u32,
    cache_key: String,
    renderer_version: String,
    created_unix_ms: u128,
    compiler_backend: String,
    runtime_abi: String,
    rustc_identity: String,
    target: String,
    flags: String,
    graph_sha1: String,
    graph_len: usize,
    library_name: String,
    library_sha1: String,
    library_len: u64,
    metadata_name: String,
    metadata_sha1: String,
    metadata_len: usize,
    region_count: u64,
    original_compile_ms: u128,
}

#[cfg(windows)]
#[derive(Serialize, Deserialize)]
struct CachedRegionMetadata {
    root: usize,
    cut_nodes: Vec<usize>,
    cut_depths: Vec<usize>,
    metrics: RegionMetrics,
    function_counts: Vec<(u8, u64)>,
    function_dispatch_count: u64,
    compiled_nodes: Vec<usize>,
}

#[cfg(windows)]
#[derive(Serialize, Deserialize)]
struct CachedProgramMetadata {
    schema: u32,
    graph_sha1: String,
    #[serde(default)]
    compiled_operations: Option<u64>,
    #[serde(default)]
    eligible_operations: Option<u64>,
    regions: Vec<CachedRegionMetadata>,
}

#[cfg(windows)]
struct CacheIdentity {
    graph_bytes: Vec<u8>,
    digest: String,
    graph_sha1: String,
    rustc_identity: String,
    target: String,
    directory: std::path::PathBuf,
    identity_time: Duration,
}

#[cfg(windows)]
const CACHE_ENTRY_FORMAT: &str = "sono-renderer-cache-entry";
#[cfg(windows)]
const CACHE_MANIFEST_SCHEMA: u32 = 4;
#[cfg(windows)]
const MAX_CACHE_MANIFEST_BYTES: u64 = 1024 * 1024;
#[cfg(windows)]
const MAX_CACHE_PAYLOAD_BYTES: u64 = 256 * 1024 * 1024;

fn cache_root() -> std::path::PathBuf {
    #[cfg(all(windows, test))]
    {
        test_cache_base()
            .join("appdata")
            .join("Sono-Renderer")
            .join("cache")
            .join("sono-gcc-v2")
    }
    #[cfg(not(all(windows, test)))]
    {
        crate::store_paths::cache_root().join("sono-gcc-v2")
    }
}

fn fallback_cache_root() -> std::path::PathBuf {
    #[cfg(all(windows, test))]
    {
        test_cache_base()
            .join("temp")
            .join("Sono-Renderer")
            .join("cache")
            .join("sono-gcc-v2")
    }
    #[cfg(not(all(windows, test)))]
    {
        std::env::temp_dir()
            .join("Sono-Renderer")
            .join("cache")
            .join("sono-gcc-v2")
    }
}

#[cfg(all(windows, test))]
static TEST_CACHE_ROOT: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();

#[cfg(all(windows, test))]
fn test_cache_base() -> std::path::PathBuf {
    TEST_CACHE_ROOT
        .get_or_init(|| tempfile::tempdir().expect("creating isolated Sono-GCC test cache"))
        .path()
        .to_path_buf()
}

pub(crate) fn persistent_cache_roots() -> Vec<(String, std::path::PathBuf)> {
    #[cfg(windows)]
    {
        let mut roots = vec![("appdata".to_owned(), cache_root())];
        let fallback = fallback_cache_root();
        if roots.iter().all(|(_, root)| root != &fallback) {
            roots.push(("temp".to_owned(), fallback));
        }
        roots
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
pub(crate) fn load_cached_watch_graph(store: &str, key: &str) -> Result<Vec<EngineNode>> {
    use anyhow::Context;
    crate::cache_manager::validate_key(key)?;
    let root = persistent_cache_roots()
        .into_iter()
        .find_map(|(candidate, root)| (candidate == store).then_some(root))
        .context("persistent cache store is unavailable")?;
    let directory = root.join(key);
    let Some(lease) = crate::cache_manager::entry_lock_if_present(
        &root,
        key,
        crate::cache_manager::EntryLockMode::Shared,
    )?
    else {
        bail!("cache entry {key} was not found");
    };
    let result = (|| {
        match std::fs::symlink_metadata(&directory) {
            Ok(meta) if meta.file_type().is_dir() && !meta.file_type().is_symlink() => {}
            _ => bail!("cache entry directory is missing or unsafe"),
        }
        let manifest_path = directory.join("manifest.json");
        let manifest_info =
            std::fs::symlink_metadata(&manifest_path).context("cache manifest is missing")?;
        if !manifest_info.file_type().is_file()
            || manifest_info.file_type().is_symlink()
            || manifest_info.len() > MAX_CACHE_MANIFEST_BYTES
        {
            bail!("cache manifest is unsafe or too large");
        }
        let manifest: CacheManifest = serde_json::from_slice(&std::fs::read(&manifest_path)?)
            .context("parsing cache manifest")?;
        if manifest.schema != CACHE_MANIFEST_SCHEMA || manifest.cache_key != key {
            bail!("cache graph cannot be rebuilt from an incompatible manifest");
        }
        let graph_path = directory.join("graph.json");
        let graph_info =
            std::fs::symlink_metadata(&graph_path).context("cached graph payload is missing")?;
        if !graph_info.file_type().is_file()
            || graph_info.file_type().is_symlink()
            || graph_info.len() > MAX_CACHE_PAYLOAD_BYTES
            || graph_info.len() != manifest.graph_len as u64
        {
            bail!("cached graph payload is unsafe or has an invalid length");
        }
        let bytes = std::fs::read(&graph_path).context("reading cached Watch graph")?;
        if sha1_hex(&bytes) != manifest.graph_sha1
            || graph_key_from_manifest(&manifest, &bytes) != key
        {
            bail!("cached graph identity or checksum is invalid");
        }
        serde_json::from_slice(&bytes).context("decoding cached Watch graph")
    })();
    lease.unlock()?;
    result
}

#[cfg(not(windows))]
pub(crate) fn load_cached_watch_graph(_store: &str, _key: &str) -> Result<Vec<EngineNode>> {
    bail!("persistent Sono-GCC cache is available only on Windows")
}

/// Remove Sono-GCC's persistent compiled-code cache. The cache is fully
/// reproducible and will be rebuilt on the next precompile/render.
#[cfg(windows)]
pub fn clear_persistent_cache() -> anyhow::Result<bool> {
    let report = crate::cache_manager::clear(false)?;
    if report.skipped_active != 0 {
        bail!(
            "left {} active Sono-GCC cache entr{} untouched",
            report.skipped_active,
            if report.skipped_active == 1 {
                "y"
            } else {
                "ies"
            }
        );
    }
    Ok(report.removed_entries != 0)
}

#[cfg(not(windows))]
pub fn clear_persistent_cache() -> anyhow::Result<bool> {
    anyhow::bail!("Sono-GCC persistent cache is available only on Windows")
}

#[cfg(windows)]
pub(crate) fn inspect_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    let mut entries = Vec::new();
    for (store, root) in persistent_cache_roots() {
        match std::fs::symlink_metadata(&root) {
            Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {
            }
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(error).with_context(|| format!("reading cache root {}", root.display()))
            }
        }
        for item in std::fs::read_dir(&root)
            .with_context(|| format!("scanning cache root {}", root.display()))?
        {
            let item = item?;
            let kind = item.file_type()?;
            let key = item.file_name().to_string_lossy().into_owned();
            if !kind.is_dir()
                || kind.is_symlink()
                || key.len() != 40
                || !key.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                continue;
            }
            if let Some(entry) = inspect_cache_entry(&store, &root, &key, false)? {
                entries.push(entry);
            }
        }
    }
    entries.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(entries)
}

#[cfg(not(windows))]
pub(crate) fn inspect_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    Ok(Vec::new())
}

#[cfg(windows)]
pub(crate) fn validate_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    let mut entries = Vec::new();
    for (store, root) in persistent_cache_roots() {
        let Ok(root_info) = std::fs::symlink_metadata(&root) else {
            continue;
        };
        if !root_info.file_type().is_dir() || root_info.file_type().is_symlink() {
            continue;
        }
        for item in std::fs::read_dir(&root)? {
            let item = item?;
            let kind = item.file_type()?;
            let key = item.file_name().to_string_lossy().into_owned();
            if kind.is_dir()
                && !kind.is_symlink()
                && key.len() == 40
                && key.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                if let Some(entry) = inspect_cache_entry(&store, &root, &key, true)? {
                    entries.push(entry);
                }
            }
        }
    }
    entries.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(entries)
}

#[cfg(windows)]
pub(crate) fn validate_persistent_cache_entry(
    store: &str,
    key: &str,
) -> Result<Option<crate::cache_manager::CacheEntry>> {
    let Some((_, root)) = persistent_cache_roots()
        .into_iter()
        .find(|(candidate, _)| candidate == store)
    else {
        return Ok(None);
    };
    inspect_cache_entry(store, &root, key, true)
}

#[cfg(not(windows))]
pub(crate) fn validate_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    Ok(Vec::new())
}

#[cfg(not(windows))]
pub(crate) fn validate_persistent_cache_entry(
    _store: &str,
    _key: &str,
) -> Result<Option<crate::cache_manager::CacheEntry>> {
    Ok(None)
}

#[cfg(windows)]
fn inspect_cache_entry(
    store: &str,
    root: &std::path::Path,
    key: &str,
    validate: bool,
) -> Result<Option<crate::cache_manager::CacheEntry>> {
    use crate::cache_manager::{CacheEntry, CacheEntryStatus};

    let directory = root.join(key);
    let _lock = crate::cache_manager::try_entry_inspection_lock(root, key)?;
    let dir_info = match std::fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {
            metadata
        }
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error)
                .with_context(|| format!("reading cache entry {}", directory.display()))
        }
    };
    let size_bytes = crate::cache_manager::directory_size(&directory)?;
    let last_used_unix_ms = std::fs::metadata(directory.join("last-used"))
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(system_time_unix_ms);
    let mut status = CacheEntryStatus::Corrupt;
    let mut diagnostic = None;
    let mut schema = None;
    let mut target = None;
    let mut created_unix_ms = dir_info.created().ok().and_then(system_time_unix_ms);

    let validation = if validate {
        inspect_cache_payload(&directory, key)
    } else {
        inspect_cache_manifest(&directory, key).and_then(|manifest| {
            let compatible = cache_manifest_is_compatible(&manifest)?;
            Ok((manifest, compatible))
        })
    };
    match validation {
        Ok((manifest, compatible)) => {
            schema = Some(manifest.schema);
            target = Some(manifest.target.clone());
            created_unix_ms = Some(manifest.created_unix_ms);
            if compatible {
                status = if validate {
                    CacheEntryStatus::Valid
                } else {
                    CacheEntryStatus::Unverified
                };
                if !validate {
                    diagnostic =
                        Some("integrity hashes have not been checked; run `cache validate`".into());
                }
            } else {
                status = CacheEntryStatus::Incompatible;
                diagnostic = Some("entry is valid but targets a different renderer/compiler/runtime/target identity".into());
            }
        }
        Err(error) => {
            diagnostic = Some(format!("{error:#}"));
            if diagnostic
                .as_deref()
                .is_some_and(|message| message.contains("older or unknown schema"))
            {
                status = CacheEntryStatus::Incompatible;
            }
        }
    }
    Ok(Some(CacheEntry {
        id: format!("{store}:{key}"),
        category: "Sono-GCC compiled Watch graph",
        associated_data: format!("Watch graph {}", &key[..12]),
        size_bytes,
        created_unix_ms,
        last_used_unix_ms,
        schema,
        target,
        status,
        diagnostic,
    }))
}

#[cfg(windows)]
fn inspect_cache_payload(directory: &std::path::Path, key: &str) -> Result<(CacheManifest, bool)> {
    use anyhow::Context;
    let manifest = inspect_cache_manifest(directory, key)?;
    let graph_path = directory.join("graph.json");
    let graph_len = std::fs::symlink_metadata(&graph_path).context("graph payload is missing")?;
    if graph_len.len() > MAX_CACHE_PAYLOAD_BYTES || graph_len.len() != manifest.graph_len as u64 {
        bail!("graph payload length does not match manifest");
    }
    let graph_bytes = std::fs::read(&graph_path).context("reading graph payload")?;
    if sha1_hex(&graph_bytes) != manifest.graph_sha1
        || graph_key_from_manifest(&manifest, &graph_bytes) != key
    {
        bail!("graph payload checksum or cache identity does not match");
    }
    let library_path = directory.join(&manifest.library_name);
    let library_info =
        std::fs::symlink_metadata(&library_path).context("compiled library is missing")?;
    if library_info.len() > MAX_CACHE_PAYLOAD_BYTES || library_info.len() != manifest.library_len {
        bail!("compiled library length does not match manifest");
    }
    let library_bytes = std::fs::read(&library_path).context("reading compiled library")?;
    if sha1_hex(&library_bytes) != manifest.library_sha1 {
        bail!("compiled library checksum does not match manifest");
    }
    let metadata_path = directory.join(&manifest.metadata_name);
    let metadata_info =
        std::fs::symlink_metadata(&metadata_path).context("region metadata is missing")?;
    if metadata_info.len() > MAX_CACHE_PAYLOAD_BYTES
        || metadata_info.len() != manifest.metadata_len as u64
    {
        bail!("region metadata length does not match manifest");
    }
    let metadata_bytes = std::fs::read(&metadata_path).context("reading region metadata")?;
    if sha1_hex(&metadata_bytes) != manifest.metadata_sha1 {
        bail!("region metadata checksum does not match manifest");
    }
    let cached_metadata: CachedProgramMetadata =
        serde_json::from_slice(&metadata_bytes).context("parsing region metadata")?;
    let nodes: Vec<EngineNode> =
        serde_json::from_slice(&graph_bytes).context("parsing cached Watch graph")?;
    validate_cached_metadata(&cached_metadata, nodes.len(), &manifest)?;
    let compatible = cache_manifest_is_compatible(&manifest)?;
    Ok((manifest, compatible))
}

#[cfg(windows)]
fn inspect_cache_manifest(directory: &std::path::Path, key: &str) -> Result<CacheManifest> {
    use anyhow::Context;
    let manifest_path = directory.join("manifest.json");
    let manifest_info = std::fs::symlink_metadata(&manifest_path).context("manifest is missing")?;
    if !manifest_info.file_type().is_file()
        || manifest_info.file_type().is_symlink()
        || manifest_info.len() > MAX_CACHE_MANIFEST_BYTES
    {
        bail!("cache manifest is not a regular file within the size limit");
    }
    let bytes = std::fs::read(&manifest_path).context("reading cache manifest")?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).context("parsing manifest JSON")?;
    let schema = value
        .get("schema")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if schema != u64::from(CACHE_MANIFEST_SCHEMA) {
        bail!("cache manifest is from an older or unknown schema ({schema})");
    }
    let manifest: CacheManifest =
        serde_json::from_value(value).context("decoding cache manifest")?;
    if manifest.format != CACHE_ENTRY_FORMAT
        || manifest.cache_key != key
        || !is_single_file_name(&manifest.library_name)
        || !manifest.library_name.ends_with(".dll")
        || !is_single_file_name(&manifest.metadata_name)
        || !manifest.metadata_name.ends_with(".json")
        || manifest.graph_len as u64 > MAX_CACHE_PAYLOAD_BYTES
        || manifest.library_len > MAX_CACHE_PAYLOAD_BYTES
        || manifest.metadata_len as u64 > MAX_CACHE_PAYLOAD_BYTES
    {
        bail!("manifest identity, artifact path, or payload size is invalid");
    }
    let required = [
        ("graph.json", manifest.graph_len as u64),
        (&manifest.library_name, manifest.library_len),
        (&manifest.metadata_name, manifest.metadata_len as u64),
    ];
    for (name, expected_len) in required {
        let info = std::fs::symlink_metadata(directory.join(name))
            .with_context(|| format!("required cache payload {name:?} is missing"))?;
        if !info.file_type().is_file()
            || info.file_type().is_symlink()
            || info.len() != expected_len
        {
            bail!("cache payload {name:?} has an unsafe type or mismatched length");
        }
    }
    Ok(manifest)
}

#[cfg(windows)]
fn cache_manifest_is_compatible(manifest: &CacheManifest) -> Result<bool> {
    let (rustc_identity, target) = current_rustc_identity()?;
    Ok(manifest.compiler_backend == COMPILER_BACKEND_VERSION
        && manifest.runtime_abi == COMPILED_RUNTIME_ABI_VERSION
        && manifest.renderer_version == env!("CARGO_PKG_VERSION")
        && manifest.rustc_identity == rustc_identity
        && manifest.target == target
        && manifest.flags == COMPILER_FLAGS_ID)
}

#[cfg(windows)]
fn is_single_file_name(name: &str) -> bool {
    let path = std::path::Path::new(name);
    path.file_name().is_some_and(|file| file == name)
        && !name.is_empty()
        && !name.contains(['/', '\\', ':'])
}

#[cfg(windows)]
fn graph_key_from_manifest(manifest: &CacheManifest, graph: &[u8]) -> String {
    let header = format!(
        "{}\0{}\0{}\0{}\0{}\0{}\0",
        manifest.compiler_backend,
        manifest.runtime_abi,
        manifest.renderer_version,
        manifest.flags,
        manifest.target,
        manifest.rustc_identity,
    );
    let mut digest = Sha1::new();
    digest.update(header.as_bytes());
    digest.update(graph);
    hex::encode(digest.finalize())
}

#[cfg(windows)]
fn validate_cached_metadata(
    metadata: &CachedProgramMetadata,
    node_count: usize,
    manifest: &CacheManifest,
) -> Result<()> {
    if metadata.schema != 1
        || metadata.graph_sha1 != manifest.graph_sha1
        || metadata.regions.len() != manifest.region_count as usize
        || metadata.regions.is_empty()
        || metadata
            .regions
            .windows(2)
            .any(|pair| pair[0].root >= pair[1].root)
        || metadata.regions.iter().any(|region| {
            region.root >= node_count
                || region.cut_nodes.len() != region.cut_depths.len()
                || region.cut_nodes.iter().any(|&index| index >= node_count)
                || region
                    .cut_depths
                    .iter()
                    .any(|&depth| depth >= MAX_REGION_DEPTH)
                || region.metrics.evaluations == 0
                || region.metrics.evaluations > MAX_REGION_EVALUATIONS
                || region.metrics.compiled_evaluations > region.metrics.evaluations
                || region.metrics.max_depth >= MAX_REGION_DEPTH
                || region.compiled_nodes.is_empty()
                || region
                    .compiled_nodes
                    .iter()
                    .any(|&index| index >= node_count)
                || region.function_counts.iter().any(|(index, count)| {
                    usize::from(*index) >= NATIVE_FUNCTION_COUNT || *count == 0
                })
                || region
                    .function_counts
                    .iter()
                    .map(|(_, count)| count)
                    .sum::<u64>()
                    != region.function_dispatch_count
        })
    {
        bail!("cached region metadata failed structural validation");
    }
    match (metadata.compiled_operations, metadata.eligible_operations) {
        (Some(compiled), Some(eligible))
            if compiled <= eligible && eligible <= node_count as u64 => {}
        (None, None) => {}
        _ => bail!("cached operation summary is invalid"),
    }
    Ok(())
}

#[cfg(windows)]
fn system_time_unix_ms(time: std::time::SystemTime) -> Option<u128> {
    time.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis())
}

#[cfg(windows)]
fn touch_cache_last_used(directory: &std::path::Path) {
    let path = directory.join("last-used");
    if let Ok(file) = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
    {
        let _ =
            file.set_times(std::fs::FileTimes::new().set_modified(std::time::SystemTime::now()));
    }
}

#[cfg(windows)]
fn sha1_hex(bytes: &[u8]) -> String {
    hex::encode(Sha1::digest(bytes))
}

#[cfg(windows)]
fn cache_identity(nodes: &[EngineNode]) -> Result<CacheIdentity> {
    let identity_started = Instant::now();
    let graph_bytes = serde_json::to_vec(nodes).context("serializing Watch graph identity")?;
    let (rustc_identity, target) = current_rustc_identity()?;
    let identity_header = format!(
        "{COMPILER_BACKEND_VERSION}\0{COMPILED_RUNTIME_ABI_VERSION}\0{}\0{COMPILER_FLAGS_ID}\0{target}\0{rustc_identity}\0",
        env!("CARGO_PKG_VERSION")
    );
    let mut identity_hasher = Sha1::new();
    identity_hasher.update(identity_header.as_bytes());
    identity_hasher.update(&graph_bytes);
    let digest = hex::encode(identity_hasher.finalize());
    let graph_sha1 = sha1_hex(&graph_bytes);
    Ok(CacheIdentity {
        graph_bytes,
        directory: cache_root().join(&digest),
        digest,
        graph_sha1,
        rustc_identity,
        target,
        identity_time: identity_started.elapsed(),
    })
}

#[cfg(windows)]
fn current_rustc_identity() -> Result<(String, String)> {
    use std::{process::Command, sync::OnceLock};
    static IDENTITY: OnceLock<std::result::Result<(String, String), String>> = OnceLock::new();
    IDENTITY
        .get_or_init(|| {
            let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
            let output = crate::export_control::hide_child_window(&mut Command::new(rustc))
                .arg("--version")
                .arg("--verbose")
                .output()
                .map_err(|error| format!("reading rustc identity for Sono-GCC cache: {error}"))?;
            if !output.status.success() {
                return Err(
                    "rustc could not report its version for Sono-GCC cache identity".into(),
                );
            }
            let identity = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            let target = identity
                .lines()
                .find_map(|line| line.strip_prefix("host: "))
                .unwrap_or("unknown-target")
                .to_owned();
            Ok((identity, target))
        })
        .clone()
        .map_err(anyhow::Error::msg)
}

#[cfg(windows)]
fn process_cache() -> &'static std::sync::Mutex<HashMap<Vec<u8>, std::sync::Arc<SonoGccProgram>>> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<Vec<u8>, std::sync::Arc<SonoGccProgram>>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(windows)]
type CompilationGateRegistry =
    std::sync::Mutex<HashMap<Vec<u8>, std::sync::Weak<std::sync::Mutex<()>>>>;

#[cfg(windows)]
fn compilation_gate(key: &[u8]) -> Result<std::sync::Arc<std::sync::Mutex<()>>> {
    use std::sync::{Mutex, OnceLock, Weak};
    static GATES: OnceLock<CompilationGateRegistry> = OnceLock::new();

    let mut gates = GATES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC compilation gate map poisoned"))?;
    gates.retain(|_, gate| gate.strong_count() != 0);
    if let Some(gate) = gates.get(key).and_then(Weak::upgrade) {
        return Ok(gate);
    }
    let gate = std::sync::Arc::new(Mutex::new(()));
    gates.insert(key.to_vec(), std::sync::Arc::downgrade(&gate));
    Ok(gate)
}

#[cfg(windows)]
fn hash_json_value(hasher: &mut Sha1, value: &serde_json::Value) {
    if let Some(u) = value.as_u64() {
        hasher.update([3u8]);
        hasher.update(u.to_le_bytes());
    } else if let Some(i) = value.as_i64() {
        hasher.update([4u8]);
        hasher.update(i.to_le_bytes());
    } else if let Some(f) = value.as_f64() {
        hasher.update([5u8]);
        hasher.update(f.to_bits().to_le_bytes());
    } else {
        let s = value.to_string();
        hasher.update([6u8]);
        hasher.update((s.len() as u32).to_le_bytes());
        hasher.update(s.as_bytes());
    }
}

#[cfg(windows)]
fn structural_graph_digest(nodes: &[EngineNode]) -> [u8; 20] {
    let mut hasher = Sha1::new();
    hasher.update(COMPILER_BACKEND_VERSION.as_bytes());
    hasher.update([0u8]);
    hasher.update(COMPILED_RUNTIME_ABI_VERSION.as_bytes());
    hasher.update([0u8]);
    hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
    hasher.update([0u8]);
    hasher.update(COMPILER_FLAGS_ID.as_bytes());
    hasher.update([0u8]);
    hasher.update((nodes.len() as u64).to_le_bytes());
    for node in nodes {
        match node.func.as_deref() {
            Some(func) => {
                hasher.update([1u8]);
                hasher.update((func.len() as u32).to_le_bytes());
                hasher.update(func.as_bytes());
            }
            None => hasher.update([0u8]),
        }
        match node.value.as_ref() {
            Some(value) => {
                hasher.update([2u8]);
                hash_json_value(&mut hasher, value);
            }
            None => hasher.update([0u8]),
        }
        hasher.update((node.args.len() as u32).to_le_bytes());
        for arg in &node.args {
            hash_json_value(&mut hasher, arg);
        }
    }
    hasher.finalize().into()
}

#[cfg(windows)]
fn structural_key_cache() -> &'static std::sync::Mutex<HashMap<[u8; 20], Vec<u8>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<[u8; 20], Vec<u8>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

#[cfg(windows)]
fn remember_structural_key(nodes: &[EngineNode], cache_key: Vec<u8>) {
    let key = structural_graph_digest(nodes);
    if let Ok(mut map) = structural_key_cache().lock() {
        if map.len() >= 16 && !map.contains_key(&key) {
            if let Some(evicted) = map.keys().next().copied() {
                map.remove(&evicted);
            }
        }
        map.insert(key, cache_key);
    }
}

#[cfg(windows)]
fn process_cached_program_by_nodes(
    nodes: &[EngineNode],
) -> Result<Option<(String, std::sync::Arc<SonoGccProgram>)>> {
    let struct_key = structural_graph_digest(nodes);
    let cache_key = {
        let map = structural_key_cache()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sono-GCC structural key cache lock poisoned"))?;
        match map.get(&struct_key) {
            Some(key) => key.clone(),
            None => return Ok(None),
        }
    };
    let program = process_cached_program(&cache_key)?;
    match program {
        Some(program) => {
            let digest = String::from_utf8(cache_key)
                .map_err(|_| anyhow::anyhow!("Sono-GCC cache key was not UTF-8"))?;
            Ok(Some((digest, program)))
        }
        None => {
            if let Ok(mut map) = structural_key_cache().lock() {
                map.remove(&struct_key);
            }
            Ok(None)
        }
    }
}

#[cfg(windows)]
fn process_cached_program(key: &[u8]) -> Result<Option<std::sync::Arc<SonoGccProgram>>> {
    process_cache()
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))
        .map(|entries| entries.get(key).cloned())
}

#[cfg(windows)]
fn insert_process_cache(key: Vec<u8>, program: std::sync::Arc<SonoGccProgram>) -> Result<()> {
    let mut entries = process_cache()
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))?;
    if entries.len() >= 4 && !entries.contains_key(&key) {
        if let Some(evicted) = entries.keys().next().cloned() {
            entries.remove(&evicted);
        }
    }
    entries.insert(key, program);
    Ok(())
}

pub(crate) fn process_cache_info() -> (usize, Option<u64>) {
    #[cfg(windows)]
    {
        let Ok(entries) = process_cache().lock() else {
            return (0, None);
        };
        let bytes = entries.values().fold(0_u64, |total, program| {
            total.saturating_add(
                std::fs::metadata(&program._library.library_path)
                    .map(|metadata| metadata.len())
                    .unwrap_or(0),
            )
        });
        (entries.len(), Some(bytes))
    }
    #[cfg(not(windows))]
    {
        (0, Some(0))
    }
}

pub(crate) fn clear_idle_process_cache() -> usize {
    #[cfg(windows)]
    {
        let Ok(mut entries) = process_cache().lock() else {
            return 0;
        };
        let before = entries.len();
        entries.retain(|_, program| std::sync::Arc::strong_count(program) > 1);
        before - entries.len()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

pub(crate) fn evict_process_cache_entry(key: &str) -> Result<bool> {
    #[cfg(windows)]
    {
        let mut cache = process_cache()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))?;
        let Some(program) = cache.get(key.as_bytes()) else {
            return Ok(false);
        };
        if program._cache_lease.is_some() && std::sync::Arc::strong_count(program) > 1 {
            return Ok(true);
        }
        cache.remove(key.as_bytes());
        Ok(false)
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        Ok(false)
    }
}

#[cfg(windows)]
fn try_disk_cache_lock(
    directory: &std::path::Path,
    key: &str,
) -> Result<crate::cache_manager::EntryLock> {
    let root = directory
        .parent()
        .context("Sono-GCC cache entry has no category directory")?;
    crate::cache_manager::acquire_entry_lock(
        root,
        key,
        crate::cache_manager::EntryLockMode::Exclusive,
    )
    .context("locking Sono-GCC persistent cache entry")
}

#[cfg(windows)]
fn cache_manifest_matches(manifest: &CacheManifest, identity: &CacheIdentity) -> bool {
    manifest.format == CACHE_ENTRY_FORMAT
        && manifest.schema == CACHE_MANIFEST_SCHEMA
        && manifest.cache_key == identity.digest
        && manifest.renderer_version == env!("CARGO_PKG_VERSION")
        && manifest.compiler_backend == COMPILER_BACKEND_VERSION
        && manifest.runtime_abi == COMPILED_RUNTIME_ABI_VERSION
        && manifest.rustc_identity == identity.rustc_identity
        && manifest.target == identity.target
        && manifest.flags == COMPILER_FLAGS_ID
        && manifest.graph_sha1 == identity.graph_sha1
        && manifest.graph_len == identity.graph_bytes.len()
        && manifest.library_len > 0
        && is_single_file_name(&manifest.library_name)
        && manifest.library_name.ends_with(".dll")
        && is_single_file_name(&manifest.metadata_name)
        && manifest.metadata_name.ends_with(".json")
}

#[cfg(windows)]
struct DiskCacheLoad {
    program: SonoGccProgram,
    native_load: Duration,
    disk_validation: Duration,
    metadata_reconstruction: Duration,
}

#[cfg(windows)]
fn load_disk_cache(
    nodes: &[EngineNode],
    identity: &CacheIdentity,
) -> Result<Option<DiskCacheLoad>> {
    let disk_validation_started = Instant::now();
    let root = identity
        .directory
        .parent()
        .context("Sono-GCC cache entry has no category directory")?;
    let Some(cache_lease) = crate::cache_manager::entry_lock_if_present(
        root,
        &identity.digest,
        crate::cache_manager::EntryLockMode::Shared,
    )?
    else {
        return Ok(None);
    };
    let dir_info = match std::fs::symlink_metadata(&identity.directory) {
        Ok(info) if info.file_type().is_dir() && !info.file_type().is_symlink() => info,
        _ => return Ok(None),
    };
    let _ = dir_info;
    let manifest_path = identity.directory.join("manifest.json");
    let graph_path = identity.directory.join("graph.json");
    let manifest_info = match std::fs::symlink_metadata(&manifest_path) {
        Ok(info) if info.file_type().is_file() && !info.file_type().is_symlink() => info,
        _ => return Ok(None),
    };
    if manifest_info.len() > MAX_CACHE_MANIFEST_BYTES {
        return Ok(None);
    }
    let Ok(manifest_bytes) = std::fs::read(&manifest_path) else {
        return Ok(None);
    };
    if manifest_bytes.len() as u64 > MAX_CACHE_MANIFEST_BYTES {
        return Ok(None);
    }
    let Ok(manifest) = serde_json::from_slice::<CacheManifest>(&manifest_bytes) else {
        return Ok(None);
    };
    if !cache_manifest_matches(&manifest, identity) {
        return Ok(None);
    }
    let graph_meta = match std::fs::symlink_metadata(&graph_path) {
        Ok(meta) if meta.file_type().is_file() && !meta.file_type().is_symlink() => meta,
        _ => return Ok(None),
    };
    if graph_meta.len() > MAX_CACHE_PAYLOAD_BYTES
        || graph_meta.len() != identity.graph_bytes.len() as u64
        || std::fs::read(&graph_path).ok().as_deref() != Some(identity.graph_bytes.as_slice())
    {
        return Ok(None);
    }
    let library_path = identity.directory.join(&manifest.library_name);
    let library_meta = match std::fs::symlink_metadata(&library_path) {
        Ok(meta) if meta.file_type().is_file() && !meta.file_type().is_symlink() => meta,
        _ => return Ok(None),
    };
    if library_meta.len() > MAX_CACHE_PAYLOAD_BYTES || library_meta.len() != manifest.library_len {
        return Ok(None);
    }
    let Ok(library_bytes) = std::fs::read(&library_path) else {
        return Ok(None);
    };
    if sha1_hex(&library_bytes) != manifest.library_sha1 {
        return Ok(None);
    }
    let metadata_path = identity.directory.join(&manifest.metadata_name);
    let metadata_meta = match std::fs::symlink_metadata(&metadata_path) {
        Ok(meta) if meta.file_type().is_file() && !meta.file_type().is_symlink() => meta,
        _ => return Ok(None),
    };
    if metadata_meta.len() > MAX_CACHE_PAYLOAD_BYTES
        || metadata_meta.len() != manifest.metadata_len as u64
    {
        return Ok(None);
    }
    let Ok(metadata_bytes) = std::fs::read(&metadata_path) else {
        return Ok(None);
    };
    if metadata_bytes.len() != manifest.metadata_len
        || sha1_hex(&metadata_bytes) != manifest.metadata_sha1
    {
        return Ok(None);
    }
    let disk_validation = disk_validation_started.elapsed();
    let metadata_started = Instant::now();
    let Ok(metadata) = serde_json::from_slice::<CachedProgramMetadata>(&metadata_bytes) else {
        return Ok(None);
    };
    if validate_cached_metadata(&metadata, nodes.len(), &manifest).is_err() {
        return Ok(None);
    }
    let cached_operation_counts = metadata
        .compiled_operations
        .zip(metadata.eligible_operations);
    let units = metadata
        .regions
        .into_iter()
        .map(|region| CompileUnit {
            root: region.root,
            expression: String::new(),
            cut_nodes: region.cut_nodes,
            cut_depths: region.cut_depths,
            metrics: region.metrics,
            function_counts: region.function_counts,
            function_dispatch_count: region.function_dispatch_count,
            compiled_nodes: region.compiled_nodes,
        })
        .collect::<Vec<_>>();
    let metadata_reconstruction = metadata_started.elapsed();
    if units.is_empty() || units.len() != manifest.region_count as usize {
        return Ok(None);
    }
    match load_windows_library(
        nodes.len(),
        units,
        &library_path,
        &identity.directory,
        false,
    ) {
        Ok((mut program, native_load)) => {
            program._cache_lease = Some(cache_lease);
            touch_cache_last_used(&identity.directory);
            if let Some(counts) = cached_operation_counts {
                let _ = program.operation_counts.set(counts);
            }
            Ok(Some(DiskCacheLoad {
                program,
                native_load,
                disk_validation,
                metadata_reconstruction,
            }))
        }
        Err(_) => Ok(None),
    }
}

#[cfg(windows)]
fn persist_disk_cache(
    program: &SonoGccProgram,
    identity: &CacheIdentity,
    compile_time: Duration,
) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    if identity.graph_bytes.len() as u64 > MAX_CACHE_PAYLOAD_BYTES {
        bail!("serialized Watch graph exceeds the persistent cache payload limit");
    }
    let temp_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let source_library = &program._library.library_path;
    let library_info =
        std::fs::symlink_metadata(source_library).context("inspecting generated Sono-GCC DLL")?;
    if !library_info.file_type().is_file()
        || library_info.file_type().is_symlink()
        || library_info.len() > MAX_CACHE_PAYLOAD_BYTES
    {
        bail!("generated Sono-GCC DLL exceeds the persistent cache payload limit or has an unsafe type");
    }
    let library_bytes = std::fs::read(source_library).context("reading generated Sono-GCC DLL")?;
    if library_bytes.len() as u64 != library_info.len() {
        bail!("generated Sono-GCC DLL changed while preparing its cache entry");
    }
    let library_sha1 = sha1_hex(&library_bytes);
    let library_name = format!("program-{library_sha1}.dll");
    std::fs::create_dir_all(&identity.directory).context("creating persistent GCC cache entry")?;
    match std::fs::symlink_metadata(&identity.directory) {
        Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => bail!(
            "refusing to write through non-directory cache entry {}",
            identity.directory.display()
        ),
        Err(error) => return Err(error).context("validating Sono-GCC cache entry directory"),
    }
    // Remove the commit marker first. Every payload is written to a same-volume
    // temporary file and renamed into place; manifest.json is published last.
    // A crash at any earlier point leaves a miss, never a valid half-entry.
    let manifest_path = identity.directory.join("manifest.json");
    match std::fs::remove_file(&manifest_path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("invalidating prior GCC cache manifest"),
    }
    cleanup_known_cache_payloads(&identity.directory)?;

    let region_entries = program.regions.iter().collect::<Vec<_>>();
    let cached_metadata = CachedProgramMetadata {
        schema: 1,
        graph_sha1: identity.graph_sha1.clone(),
        compiled_operations: Some(
            program
                .operation_counts
                .get()
                .context("Sono-GCC operation summary was not computed before cache write")?
                .0,
        ),
        eligible_operations: Some(
            program
                .operation_counts
                .get()
                .context("Sono-GCC operation summary was not computed before cache write")?
                .1,
        ),
        regions: region_entries
            .into_iter()
            .map(|region| CachedRegionMetadata {
                root: region.root,
                cut_nodes: region.cut_nodes.clone(),
                cut_depths: region.cut_depths.clone(),
                metrics: region.metrics,
                function_counts: region.function_counts.clone(),
                function_dispatch_count: region.function_dispatch_count,
                compiled_nodes: region.compiled_nodes.clone(),
            })
            .collect(),
    };
    let metadata_bytes = serde_json::to_vec(&cached_metadata)
        .context("serializing Sono-GCC cached region metadata")?;
    if metadata_bytes.len() as u64 > MAX_CACHE_PAYLOAD_BYTES {
        bail!("Sono-GCC region metadata exceeds the persistent cache payload limit");
    }
    let metadata_sha1 = sha1_hex(&metadata_bytes);
    let metadata_name = "regions.json".to_owned();
    atomic_cache_file(&identity.directory, &library_name, &library_bytes, temp_id)?;
    atomic_cache_file(
        &identity.directory,
        "graph.json",
        &identity.graph_bytes,
        temp_id,
    )?;
    atomic_cache_file(
        &identity.directory,
        &metadata_name,
        &metadata_bytes,
        temp_id,
    )?;

    let manifest = CacheManifest {
        format: CACHE_ENTRY_FORMAT.to_owned(),
        schema: CACHE_MANIFEST_SCHEMA,
        cache_key: identity.digest.clone(),
        renderer_version: env!("CARGO_PKG_VERSION").to_owned(),
        created_unix_ms: crate::cache_manager::now_unix_ms(),
        compiler_backend: COMPILER_BACKEND_VERSION.to_owned(),
        runtime_abi: COMPILED_RUNTIME_ABI_VERSION.to_owned(),
        rustc_identity: identity.rustc_identity.clone(),
        target: identity.target.clone(),
        flags: COMPILER_FLAGS_ID.to_owned(),
        graph_sha1: identity.graph_sha1.clone(),
        graph_len: identity.graph_bytes.len(),
        library_name,
        library_sha1,
        library_len: library_bytes.len() as u64,
        metadata_name,
        metadata_sha1,
        metadata_len: metadata_bytes.len(),
        region_count: program.regions.len() as u64,
        original_compile_ms: compile_time.as_millis(),
    };
    let manifest_bytes = serde_json::to_vec(&manifest).context("serializing GCC cache manifest")?;
    atomic_cache_file(
        &identity.directory,
        "manifest.json",
        &manifest_bytes,
        temp_id,
    )?;
    Ok(())
}

#[cfg(windows)]
fn atomic_cache_file(
    directory: &std::path::Path,
    name: &str,
    bytes: &[u8],
    temp_id: u64,
) -> Result<()> {
    use std::io::Write;
    let temp = directory.join(format!(".{name}.{}-{temp_id}.tmp", std::process::id()));
    let final_path = directory.join(name);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .with_context(|| format!("creating temporary cache artifact {}", temp.display()))?;
    file.write_all(bytes)
        .with_context(|| format!("writing temporary cache artifact {}", temp.display()))?;
    file.sync_all()
        .with_context(|| format!("flushing temporary cache artifact {}", temp.display()))?;
    drop(file);
    std::fs::rename(&temp, &final_path).with_context(|| {
        format!(
            "atomically publishing cache artifact {}",
            final_path.display()
        )
    })
}

#[cfg(windows)]
fn cleanup_known_cache_payloads(directory: &std::path::Path) -> Result<()> {
    for item in std::fs::read_dir(directory)
        .with_context(|| format!("cleaning cache entry {}", directory.display()))?
    {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        let known = name == "graph.json"
            || name == "regions.json"
            || name == "last-used"
            || name == "compile.lock"
            || (name.starts_with("program-") && name.ends_with(".dll"))
            || (name.starts_with('.') && name.ends_with(".tmp"));
        if !known {
            continue;
        }
        let kind = item.file_type()?;
        if kind.is_symlink() {
            bail!(
                "refusing to rewrite cache entry containing a symlink at {}",
                item.path().display()
            );
        } else if kind.is_file() {
            std::fs::remove_file(item.path())
                .with_context(|| format!("removing old cache payload {}", item.path().display()))?;
        } else {
            bail!(
                "refusing to rewrite cache entry with unexpected payload {}",
                item.path().display()
            );
        }
    }
    Ok(())
}

#[cfg(windows)]
fn compile_cached_windows<F>(
    nodes: &[EngineNode],
    on_compile_start: F,
) -> Result<SonoGccCompileResult>
where
    F: FnOnce(),
{
    let lookup_started = Instant::now();
    if let Some((digest, program)) = process_cached_program_by_nodes(nodes)? {
        if program._cache_lease.is_some() {
            touch_cache_last_used(&program._library.directory);
        }
        let timings = CompileTimings {
            cache_lookup: lookup_started.elapsed(),
            graph_identity: lookup_started.elapsed(),
            ..CompileTimings::default()
        };
        return Ok(compile_result(
            program,
            digest,
            CacheHit::Process,
            timings,
            nodes,
        ));
    }
    let mut identity = cache_identity(nodes)?;
    let cache_key = identity.digest.as_bytes().to_vec();

    if let Some(program) = process_cached_program(&cache_key)? {
        remember_structural_key(nodes, cache_key);
        if program._cache_lease.is_some() {
            touch_cache_last_used(&program._library.directory);
        }
        let timings = CompileTimings {
            cache_lookup: lookup_started.elapsed(),
            graph_identity: identity.identity_time,
            ..CompileTimings::default()
        };
        return Ok(compile_result(
            program,
            identity.digest,
            CacheHit::Process,
            timings,
            nodes,
        ));
    }

    // Serialize same-process cold requests even when neither persistent store
    // is writable. The weak registry retains only currently active identities.
    let gate = compilation_gate(&cache_key)?;
    let _gate_guard = gate
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC per-graph compilation gate poisoned"))?;
    if let Some(program) = process_cached_program(&cache_key)? {
        if program._cache_lease.is_some() {
            touch_cache_last_used(&program._library.directory);
        }
        return Ok(compile_result(
            program,
            identity.digest,
            CacheHit::Process,
            CompileTimings {
                cache_lookup: lookup_started.elapsed(),
                graph_identity: identity.identity_time,
                ..CompileTimings::default()
            },
            nodes,
        ));
    }

    if let Some(cache) = load_disk_cache(nodes, &identity)? {
        let DiskCacheLoad {
            program,
            native_load,
            disk_validation,
            metadata_reconstruction,
        } = cache;
        let program = std::sync::Arc::new(program);
        insert_process_cache(cache_key, program.clone())?;
        let timings = CompileTimings {
            cache_lookup: lookup_started.elapsed().saturating_sub(native_load),
            native_load,
            graph_identity: identity.identity_time,
            disk_validation,
            metadata_reconstruction,
            ..CompileTimings::default()
        };
        return Ok(compile_result(
            program,
            identity.digest,
            CacheHit::Persistent,
            timings,
            nodes,
        ));
    }

    let mut disk_lock = match try_disk_cache_lock(&identity.directory, &identity.digest) {
        Ok(lock) => Some(lock),
        Err(primary_error) => {
            identity.directory = fallback_cache_root().join(&identity.digest);
            match try_disk_cache_lock(&identity.directory, &identity.digest) {
                Ok(lock) => Some(lock),
                Err(fallback_error) => {
                    eprintln!(
                        "Sono-GCC persistent cache unavailable ({}; {}); compilation remains process-local",
                        primary_error, fallback_error
                    );
                    None
                }
            }
        }
    };
    // Requests for the same key wait on the per-entry OS lock. After waiting,
    // recheck the process cache and the persistent payload before compiling.
    for _ in 0..3 {
        if let Some(program) = process_cached_program(&cache_key)? {
            if program._cache_lease.is_some() {
                touch_cache_last_used(&program._library.directory);
            }
            return Ok(compile_result(
                program,
                identity.digest,
                CacheHit::Process,
                CompileTimings {
                    cache_lookup: lookup_started.elapsed(),
                    graph_identity: identity.identity_time,
                    ..CompileTimings::default()
                },
                nodes,
            ));
        }
        let persisted_valid = inspect_cache_payload(&identity.directory, &identity.digest)
            .is_ok_and(|(_, compatible)| compatible);
        if !persisted_valid || disk_lock.is_none() {
            break;
        }
        disk_lock.take().unwrap().unlock()?;
        if let Some(cache) = load_disk_cache(nodes, &identity)? {
            let DiskCacheLoad {
                program,
                native_load,
                disk_validation,
                metadata_reconstruction,
            } = cache;
            let program = std::sync::Arc::new(program);
            insert_process_cache(cache_key.clone(), program.clone())?;
            let timings = CompileTimings {
                cache_lookup: lookup_started.elapsed().saturating_sub(native_load),
                native_load,
                graph_identity: identity.identity_time,
                disk_validation,
                metadata_reconstruction,
                ..CompileTimings::default()
            };
            return Ok(compile_result(
                program,
                identity.digest,
                CacheHit::Persistent,
                timings,
                nodes,
            ));
        }
        disk_lock = Some(try_disk_cache_lock(&identity.directory, &identity.digest)?);
    }

    on_compile_start();
    let compile_started = Instant::now();
    let (compiled, total, region_codegen, rustc_compile) = SonoGccProgram::compile(nodes)?;
    let native_load = compiled.native_load_time();
    let compilation = total.saturating_sub(native_load);
    let operation_summary_started = Instant::now();
    let _ = compiled.operation_counts(nodes);
    let operation_summary = operation_summary_started.elapsed();
    let cache_write_started = Instant::now();
    let cache_write_result = if disk_lock.is_some() {
        persist_disk_cache(&compiled, &identity, compilation)
    } else {
        Err(anyhow::anyhow!(
            "persistent cache is not writable; this program remains cached only in process"
        ))
    };
    let cache_write = cache_write_started.elapsed();
    let program = std::sync::Arc::new(compiled);
    insert_process_cache(cache_key, program.clone())?;
    let timings = CompileTimings {
        cache_lookup: lookup_started
            .elapsed()
            .saturating_sub(compile_started.elapsed()),
        compilation,
        region_codegen,
        rustc_compile,
        native_load,
        cache_write,
        graph_identity: identity.identity_time,
        ..CompileTimings::default()
    };
    let mut result = compile_result(program, identity.digest, CacheHit::None, timings, nodes);
    result.timings.operation_summary += operation_summary;
    result.cache_write_error = cache_write_result.err().map(|error| format!("{error:#}"));
    Ok(result)
}

#[cfg(windows)]
fn compile_result(
    program: std::sync::Arc<SonoGccProgram>,
    cache_key: String,
    cache_hit: CacheHit,
    mut timings: CompileTimings,
    nodes: &[EngineNode],
) -> SonoGccCompileResult {
    let summary_started = Instant::now();
    let (compiled_operations, eligible_operations) = program.operation_counts(nodes);
    timings.operation_summary = summary_started.elapsed();
    SonoGccCompileResult {
        program,
        cache_key,
        cache_hit,
        timings,
        graph_nodes: nodes.len(),
        compiled_operations,
        eligible_operations,
        cache_write_error: None,
    }
}

// ---------------------------------------------------------------------------
// Phase 3 (P2 + P3): Flat WatchMemView slabs + structured CFG callback ABI v5
// ---------------------------------------------------------------------------

pub(crate) const WATCH_ENGINE_ROM_BLOCK: i64 = 3000;
pub(crate) const WATCH_ENTITY_DATA_ARRAY_BLOCK: i64 = 4101;
pub(crate) const WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK: i64 = 4102;
pub(crate) const WATCH_ENTITY_INFO_ARRAY_BLOCK: i64 = 4103;
pub(crate) const WATCH_TEMPORARY_MEMORY_BLOCK: i64 = 10000;
#[allow(dead_code)]
pub(crate) const WATCH_TEMPORARY_MEMORY_SLOTS: usize = 4096;

/// C-compatible flat memory slab view passed into compiled Watch callbacks.
///
/// Hot constant-block `Get`/`Set` operations index these slices directly with
/// bounds checks and `watch_single` (`f32`) rounding on writes. Dynamic,
/// uncommon, or out-of-range accesses fall back cleanly to the host callbacks.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WatchMemView {
    pub temp: *mut f64,
    pub temp_len: usize,
    pub entity_mem: *mut f64,
    pub entity_mem_len: usize,
    pub entity_mem_block: i64,
    pub entity_data: *const f64,
    pub entity_data_len: usize,
    pub entity_info: *const f64,
    pub entity_info_len: usize,
    pub entity_shared: *mut f64,
    pub entity_shared_len: usize,
    pub entity_shared_writable: u8,
    pub engine_rom: *const f64,
    pub engine_rom_len: usize,
    pub runtime_bg: *const f64,
    pub runtime_bg_len: usize,
    pub entity_data_row: *const f64,
    pub entity_data_row_len: usize,
    pub entity_shared_row: *const f64,
    pub entity_shared_row_len: usize,
}

impl Default for WatchMemView {
    fn default() -> Self {
        Self {
            temp: core::ptr::null_mut(),
            temp_len: 0,
            entity_mem: core::ptr::null_mut(),
            entity_mem_len: 0,
            entity_mem_block: i64::MIN,
            entity_data: core::ptr::null(),
            entity_data_len: 0,
            entity_info: core::ptr::null(),
            entity_info_len: 0,
            entity_shared: core::ptr::null_mut(),
            entity_shared_len: 0,
            entity_shared_writable: 0,
            engine_rom: core::ptr::null(),
            engine_rom_len: 0,
            runtime_bg: core::ptr::null(),
            runtime_bg_len: 0,
            entity_data_row: core::ptr::null(),
            entity_data_row_len: 0,
            entity_shared_row: core::ptr::null(),
            entity_shared_row_len: 0,
        }
    }
}

impl WatchMemView {
    /// Read a scalar from a flat slab if the block and slot are in bounds.
    /// Returns `None` when the caller should fall back to `WatchVm`.
    #[inline]
    pub(crate) unsafe fn read(&self, block: i64, slot: usize) -> Option<f64> {
        if block == WATCH_TEMPORARY_MEMORY_BLOCK {
            if !self.temp.is_null() && slot < self.temp_len {
                return Some(*self.temp.add(slot));
            }
            return None;
        }
        if block == self.entity_mem_block {
            if !self.entity_mem.is_null() && slot < self.entity_mem_len {
                return Some(*self.entity_mem.add(slot));
            }
            return None;
        }
        if block == WATCH_ENTITY_DATA_ARRAY_BLOCK {
            if !self.entity_data.is_null() && slot < self.entity_data_len {
                return Some(*self.entity_data.add(slot));
            }
            return None;
        }
        if block == WATCH_ENTITY_INFO_ARRAY_BLOCK {
            if !self.entity_info.is_null() && slot < self.entity_info_len {
                return Some(*self.entity_info.add(slot));
            }
            return None;
        }
        if block == WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            if !self.entity_shared.is_null() && slot < self.entity_shared_len {
                return Some(*self.entity_shared.add(slot));
            }
            return None;
        }
        if block == WATCH_ENGINE_ROM_BLOCK {
            if !self.engine_rom.is_null() && slot < self.engine_rom_len {
                return Some(*self.engine_rom.add(slot));
            }
            return None;
        }
        if block == 1004 {
            if !self.runtime_bg.is_null() && slot < self.runtime_bg_len {
                return Some(*self.runtime_bg.add(slot));
            }
            return None;
        }
        if block == 4001 {
            if !self.entity_data_row.is_null() && slot < self.entity_data_row_len {
                return Some(*self.entity_data_row.add(slot));
            }
            return None;
        }
        if block == 4002 {
            if !self.entity_shared_row.is_null() && slot < self.entity_shared_row_len {
                return Some(*self.entity_shared_row.add(slot));
            }
            return None;
        }
        None
    }

    /// Write a `watch_single`-rounded scalar to a writable flat slab if in bounds.
    /// Returns `false` when the caller should fall back to `WatchVm`.
    #[inline]
    pub(crate) unsafe fn write(&mut self, block: i64, slot: usize, value: f64) -> bool {
        let rounded = f64::from(value as f32);
        if block == WATCH_TEMPORARY_MEMORY_BLOCK {
            if !self.temp.is_null() && slot < self.temp_len {
                *self.temp.add(slot) = rounded;
                return true;
            }
            return false;
        }
        if block == self.entity_mem_block {
            if !self.entity_mem.is_null() && slot < self.entity_mem_len {
                *self.entity_mem.add(slot) = rounded;
                return true;
            }
            return false;
        }
        if block == WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK && self.entity_shared_writable != 0 {
            if !self.entity_shared.is_null() && slot < self.entity_shared_len {
                *self.entity_shared.add(slot) = rounded;
                return true;
            }
            return false;
        }
        false
    }
}

/// Host trampoline context passed to compiled whole-callback CFG functions.
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(crate) struct WatchHostCtx {
    pub mem: WatchMemView,
    pub eval_node: unsafe extern "C" fn(*mut WatchHostCtx, usize, *mut f64) -> i32,
    pub mem_get: unsafe extern "C" fn(*mut core::ffi::c_void, i64, usize, *mut f64) -> i32,
    pub mem_set: unsafe extern "C" fn(*mut core::ffi::c_void, i64, usize, f64) -> i32,
    pub evaluations: usize,
    pub max_evaluations: usize,
    /// 0 = normal execution, 1+ = 1-indexed enclosing `Block` unwind depth.
    pub break_target: usize,
    pub break_value: f64,
    pub block_depth: usize,
    pub host_ptr: *mut core::ffi::c_void,
}

const CFG_CALLBACK_PREAMBLE: &str = "\
const WATCH_ENGINE_ROM_BLOCK: i64 = 3000;\n\
const WATCH_ENTITY_DATA_ARRAY_BLOCK: i64 = 4101;\n\
const WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK: i64 = 4102;\n\
const WATCH_ENTITY_INFO_ARRAY_BLOCK: i64 = 4103;\n\
const WATCH_TEMPORARY_MEMORY_BLOCK: i64 = 10000;\n\
#[repr(C)]\n\
#[derive(Clone, Copy)]\n\
pub struct WatchMemView {\n\
    pub temp: *mut f64,\n\
    pub temp_len: usize,\n\
    pub entity_mem: *mut f64,\n\
    pub entity_mem_len: usize,\n\
    pub entity_mem_block: i64,\n\
    pub entity_data: *const f64,\n\
    pub entity_data_len: usize,\n\
    pub entity_info: *const f64,\n\
    pub entity_info_len: usize,\n\
    pub entity_shared: *mut f64,\n\
    pub entity_shared_len: usize,\n\
    pub entity_shared_writable: u8,\n\
    pub engine_rom: *const f64,\n\
    pub engine_rom_len: usize,\n\
    pub runtime_bg: *const f64,\n\
    pub runtime_bg_len: usize,\n\
    pub entity_data_row: *const f64,\n\
    pub entity_data_row_len: usize,\n\
    pub entity_shared_row: *const f64,\n\
    pub entity_shared_row_len: usize,\n\
}\n\
impl WatchMemView {\n\
    #[inline(always)]\n\
    pub unsafe fn read(&self, block: i64, slot: usize) -> Option<f64> {\n\
        if block == WATCH_TEMPORARY_MEMORY_BLOCK {\n\
            if !self.temp.is_null() && slot < self.temp_len { return Some(*self.temp.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == self.entity_mem_block {\n\
            if !self.entity_mem.is_null() && slot < self.entity_mem_len { return Some(*self.entity_mem.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == WATCH_ENTITY_DATA_ARRAY_BLOCK {\n\
            if !self.entity_data.is_null() && slot < self.entity_data_len { return Some(*self.entity_data.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == WATCH_ENTITY_INFO_ARRAY_BLOCK {\n\
            if !self.entity_info.is_null() && slot < self.entity_info_len { return Some(*self.entity_info.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK {\n\
            if !self.entity_shared.is_null() && slot < self.entity_shared_len { return Some(*self.entity_shared.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == WATCH_ENGINE_ROM_BLOCK {\n\
            if !self.engine_rom.is_null() && slot < self.engine_rom_len { return Some(*self.engine_rom.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == 1004 {\n\
            if !self.runtime_bg.is_null() && slot < self.runtime_bg_len { return Some(*self.runtime_bg.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == 4001 {\n\
            if !self.entity_data_row.is_null() && slot < self.entity_data_row_len { return Some(*self.entity_data_row.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == 4002 {\n\
            if !self.entity_shared_row.is_null() && slot < self.entity_shared_row_len { return Some(*self.entity_shared_row.add(slot)); }\n\
            return None;\n\
        }\n\
        None\n\
    }\n\
    #[inline(always)]\n\
    pub unsafe fn write(&mut self, block: i64, slot: usize, value: f64) -> bool {\n\
        let rounded = watch_single(value);\n\
        if block == WATCH_TEMPORARY_MEMORY_BLOCK {\n\
            if !self.temp.is_null() && slot < self.temp_len { *self.temp.add(slot) = rounded; return true; }\n\
            return false;\n\
        }\n\
        if block == self.entity_mem_block {\n\
            if !self.entity_mem.is_null() && slot < self.entity_mem_len { *self.entity_mem.add(slot) = rounded; return true; }\n\
            return false;\n\
        }\n\
        if block == WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK && self.entity_shared_writable != 0 {\n\
            if !self.entity_shared.is_null() && slot < self.entity_shared_len { *self.entity_shared.add(slot) = rounded; return true; }\n\
            return false;\n\
        }\n\
        false\n\
    }\n\
}\n\
#[inline(always)]\n\
fn watch_int(v: f64) -> Result<i64, i32> {\n\
    if !v.is_finite() || v.fract() != 0.0 || v < i64::MIN as f64 || v >= 9_223_372_036_854_775_808.0 { return Err(2); }\n\
    Ok(v as i64)\n\
}\n\
#[inline(always)]\n\
fn watch_idx(v: f64) -> Result<usize, i32> {\n\
    let upper = (usize::MAX as u128 + 1) as f64;\n\
    if !v.is_finite() || v.fract() != 0.0 || v < 0.0 || v >= upper { return Err(2); }\n\
    Ok(v as usize)\n\
}\n\
#[inline(always)]\n\
fn watch_mem_idx(block: i64, v: f64) -> Result<Option<usize>, i32> {\n\
    if matches!(block, 4000..=4002) && v.is_finite() && v < 0.0 { return Ok(None); }\n\
    watch_idx(v).map(Some)\n\
}\n\
#[inline(always)]\n\
unsafe fn watch_read(ctx: &mut WatchHostCtx, b: i64, s: usize) -> Result<f64, i32> {\n\
    if let Some(v) = ctx.mem.read(b, s) { return Ok(watch_single(v)); }\n\
    let mut v = 0.0_f64;\n\
    if (ctx.mem_get)(ctx.host_ptr, b, s, &mut v) != 0 { return Err(2); }\n\
    Ok(watch_single(v))\n\
}\n\
#[inline(always)]\n\
unsafe fn watch_write(ctx: &mut WatchHostCtx, b: i64, s: usize, v: f64) -> Result<(), i32> {\n\
    let r = watch_single(v);\n\
    if !ctx.mem.write(b, s, r) && (ctx.mem_set)(ctx.host_ptr, b, s, r) != 0 { return Err(2); }\n\
    Ok(())\n\
}\n\
#[inline(always)]\n\
unsafe fn watch_pointed_base(ctx: &mut WatchHostCtx, bv: f64, iv: f64) -> Result<(f64, f64), i32> {\n\
    let b = watch_int(bv).ok();\n\
    let pb = match (b, watch_idx(iv).ok()) { (Some(b), Some(s)) => watch_read(ctx, b, s)?, _ => 0.0 };\n\
    let pi = match (b, watch_idx(iv + 1.0).ok()) { (Some(b), Some(s)) => watch_read(ctx, b, s)?, _ => 0.0 };\n\
    Ok((pb, pi))\n\
}\n\
#[inline(always)]\n\
fn watch_pointed_addr(pb: f64, base: f64, off: f64, writing: bool) -> Result<Option<(i64, usize)>, i32> {\n\
    let ti = base + off;\n\
    if writing {\n\
        let tb = watch_int(pb)?;\n\
        Ok(watch_mem_idx(tb, ti)?.map(|s| (tb, s)))\n\
    } else {\n\
        Ok(watch_int(pb).ok().zip(watch_idx(ti).ok()))\n\
    }\n\
}\n\
#[repr(C)]\n\
#[derive(Clone, Copy)]\n\
pub struct WatchHostCtx {\n\
    pub mem: WatchMemView,\n\
    pub eval_node: unsafe extern \"C\" fn(*mut WatchHostCtx, usize, *mut f64) -> i32,\n\
    pub mem_get: unsafe extern \"C\" fn(*mut core::ffi::c_void, i64, usize, *mut f64) -> i32,\n\
    pub mem_set: unsafe extern \"C\" fn(*mut core::ffi::c_void, i64, usize, f64) -> i32,\n\
    pub evaluations: usize,\n\
    pub max_evaluations: usize,\n\
    pub break_target: usize,\n\
    pub break_value: f64,\n\
    pub block_depth: usize,\n\
    pub host_ptr: *mut core::ffi::c_void,\n\
}\n\
type NativeCallback = unsafe extern \"C\" fn(*mut WatchHostCtx, *mut f64) -> i32;\n\
#[repr(C)]\n\
#[derive(Clone, Copy)]\n\
struct NativeCallbackEntry {\n\
    node: usize,\n\
    run: NativeCallback,\n\
}\n";

/// Structured CFG callback source emitter (ABI v5).
///
/// Lowers `Execute`, `Execute0`, `If`, `And`, `Or`, `Block`, `Break`, `While`,
/// `DoWhile`, `JumpLoop`, `Switch*`, `Get`/`Set` (via `WatchMemView`), all 80
/// pure scalar/math/easing ops, and delegates remaining runtime/effect ops to
/// `ctx.eval_node`.
#[cfg(windows)]
pub(crate) fn emit_cfg_callback_source(
    nodes: &[EngineNode],
    root: usize,
    fn_name: &str,
) -> Result<String> {
    let mut body = String::new();
    let mut emitter = CfgEmitter {
        nodes,
        block_depth: 0,
        next_tmp: 0,
    };
    let mut pending_evals = 0usize;
    let val = emitter.emit_stmt_expr(root, 0, &mut body, &mut pending_evals)?;
    CfgEmitter::flush_evals(&mut body, &mut pending_evals);
    Ok(format!(
        "pub unsafe extern \"C\" fn {fn_name}(ctx: *mut WatchHostCtx, out: *mut f64) -> i32 {{\n\
         if ctx.is_null() || out.is_null() {{ return 2; }}\n\
         let ctx = &mut *ctx;\n\
         {body}\n\
         *out = watch_single({val});\n\
         0\n}}\n"
    ))
}

#[cfg(windows)]
struct CfgEmitter<'a> {
    nodes: &'a [EngineNode],
    block_depth: usize,
    next_tmp: usize,
}

#[cfg(windows)]
impl<'a> CfgEmitter<'a> {
    fn tmp(&mut self, prefix: &str) -> String {
        let id = self.next_tmp;
        self.next_tmp += 1;
        format!("_{prefix}_{id}")
    }

    #[inline]
    fn flush_evals(out: &mut String, pending_evals: &mut usize) {
        if *pending_evals > 0 {
            let k = *pending_evals;
            out.push_str(&format!(
                "ctx.evaluations += {k}; if ctx.evaluations > ctx.max_evaluations {{ return 2; }}\n"
            ));
            *pending_evals = 0;
        }
    }

    fn const_read_expr(b: i64, slot: &str) -> Option<String> {
        match b {
            10000 => Some(format!(
                "if !ctx.mem.temp.is_null() && {slot} < ctx.mem.temp_len {{ watch_single(*ctx.mem.temp.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4000 => Some(format!(
                "if ctx.mem.entity_mem_block == 4000 && !ctx.mem.entity_mem.is_null() && {slot} < ctx.mem.entity_mem_len {{ watch_single(*ctx.mem.entity_mem.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4001 => Some(format!(
                "if !ctx.mem.entity_data_row.is_null() && {slot} < ctx.mem.entity_data_row_len {{ watch_single(*ctx.mem.entity_data_row.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4002 => Some(format!(
                "if !ctx.mem.entity_shared_row.is_null() && {slot} < ctx.mem.entity_shared_row_len {{ watch_single(*ctx.mem.entity_shared_row.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4101 => Some(format!(
                "if !ctx.mem.entity_data.is_null() && {slot} < ctx.mem.entity_data_len {{ watch_single(*ctx.mem.entity_data.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4102 => Some(format!(
                "if !ctx.mem.entity_shared.is_null() && {slot} < ctx.mem.entity_shared_len {{ watch_single(*ctx.mem.entity_shared.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4103 => Some(format!(
                "if !ctx.mem.entity_info.is_null() && {slot} < ctx.mem.entity_info_len {{ watch_single(*ctx.mem.entity_info.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            3000 => Some(format!(
                "if !ctx.mem.engine_rom.is_null() && {slot} < ctx.mem.engine_rom_len {{ watch_single(*ctx.mem.engine_rom.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            1004 => Some(format!(
                "if !ctx.mem.runtime_bg.is_null() && {slot} < ctx.mem.runtime_bg_len {{ watch_single(*ctx.mem.runtime_bg.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            _ => None,
        }
    }

    fn const_write_stmt(b: i64, slot: &str, val: &str) -> String {
        match b {
            10000 => format!(
                "if !ctx.mem.temp.is_null() && {slot} < ctx.mem.temp_len {{ *ctx.mem.temp.add({slot}) = {val}; }} else if watch_write(ctx, {b}, {slot}, {val}).is_err() {{ return 2; }}\n"
            ),
            4000 => format!(
                "if ctx.mem.entity_mem_block == 4000 && !ctx.mem.entity_mem.is_null() && {slot} < ctx.mem.entity_mem_len {{ *ctx.mem.entity_mem.add({slot}) = {val}; }} else if watch_write(ctx, {b}, {slot}, {val}).is_err() {{ return 2; }}\n"
            ),
            4102 => format!(
                "if ctx.mem.entity_shared_writable != 0 && !ctx.mem.entity_shared.is_null() && {slot} < ctx.mem.entity_shared_len {{ *ctx.mem.entity_shared.add({slot}) = {val}; }} else if watch_write(ctx, {b}, {slot}, {val}).is_err() {{ return 2; }}\n"
            ),
            _ => format!("if watch_write(ctx, {b}, {slot}, {val}).is_err() {{ return 2; }}\n"),
        }
    }

    fn const_mem_idx_expr(b: i64, idx_expr: &str) -> String {
        if matches!(b, 4000..=4002) {
            format!("match watch_mem_idx({b}, {idx_expr}) {{ Ok(v) => v, Err(_) => return 2 }}")
        } else {
            format!("match watch_idx({idx_expr}) {{ Ok(v) => Some(v), Err(_) => return 2 }}")
        }
    }

    fn emit_stmt_expr(
        &mut self,
        index: usize,
        depth: usize,
        out: &mut String,
        pending_evals: &mut usize,
    ) -> Result<String> {
        if depth >= MAX_REGION_DEPTH {
            bail!("CFG callback exceeded max lowering depth at node {index}");
        }
        let node = self
            .nodes
            .get(index)
            .with_context(|| format!("missing Watch node {index}"))?;
        if is_numeric(node) {
            let value = node
                .value
                .as_ref()
                .and_then(|v| v.as_f64())
                .map(|v| f64::from(v as f32))
                .with_context(|| format!("invalid numeric Watch node {index}"))?;
            *pending_evals += 1;
            return Ok(format!("f64::from_bits({:#x})", value.to_bits()));
        }
        let Some(name) = node.func.as_deref() else {
            Self::flush_evals(out, pending_evals);
            let t = self.tmp("ev");
            out.push_str(&format!(
                "let mut {t} = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut {t}) != 0 {{ return 2; }} let {t} = watch_single({t});\n"
            ));
            return Ok(t);
        };
        let args = child_indices(node, index)?;
        match name {
            "Execute0" => {
                *pending_evals += 1;
                Ok("0.0_f64".to_owned())
            }
            "Execute" => {
                *pending_evals += 1;
                let last = self.tmp("ex");
                out.push_str(&format!("let mut {last} = 0.0_f64;\n"));
                let label = self.tmp("exl");
                out.push_str(&format!("'{label}: loop {{\n"));
                for child in args {
                    let cv = self.emit_stmt_expr(child, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str(&format!(
                        "{last} = {cv}; if ctx.break_target != 0 {{ break '{label}; }}\n"
                    ));
                }
                Self::flush_evals(out, pending_evals);
                out.push_str(&format!("break '{label}; }}\n"));
                Ok(last)
            }
            "If" if args.len() == 3 => {
                *pending_evals += 1;
                let cond = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let mut then_buf = String::new();
                let mut then_evals = 0usize;
                let then_v =
                    self.emit_stmt_expr(args[1], depth + 1, &mut then_buf, &mut then_evals)?;
                Self::flush_evals(&mut then_buf, &mut then_evals);
                let mut else_buf = String::new();
                let mut else_evals = 0usize;
                let else_v =
                    self.emit_stmt_expr(args[2], depth + 1, &mut else_buf, &mut else_evals)?;
                Self::flush_evals(&mut else_buf, &mut else_evals);
                let res = self.tmp("ifv");
                out.push_str(&format!(
                    "let {res} = if {cond} != 0.0 {{\n{then_buf}{then_v}\n}} else {{\n{else_buf}{else_v}\n}};\n"
                ));
                Ok(res)
            }
            "And" => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                let res = self.tmp("andv");
                let label = self.tmp("and");
                out.push_str(&format!("let mut {res} = 1.0_f64;\n'{label}: loop {{\n"));
                for child in args {
                    let cv = self.emit_stmt_expr(child, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str(&format!(
                        "{res} = {cv}; if ctx.break_target != 0 || {res} == 0.0 {{ if ctx.break_target == 0 {{ {res} = 0.0_f64; }} break '{label}; }}\n"
                    ));
                }
                out.push_str("break; }\n");
                Ok(res)
            }
            "Or" => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                let res = self.tmp("orv");
                let label = self.tmp("or");
                out.push_str(&format!("let mut {res} = 0.0_f64;\n'{label}: loop {{\n"));
                for child in args {
                    let cv = self.emit_stmt_expr(child, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str(&format!(
                        "{res} = {cv}; if ctx.break_target != 0 || {res} != 0.0 {{ break '{label}; }}\n"
                    ));
                }
                out.push_str("break; }\n");
                Ok(res)
            }
            "Block" if args.len() == 1 => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                self.block_depth += 1;
                let my_depth = self.block_depth;
                out.push_str("ctx.block_depth += 1;\n");
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                self.block_depth -= 1;
                let res = self.tmp("blk");
                out.push_str(&format!(
                    "ctx.block_depth -= 1;\nlet {res} = if ctx.break_target == {my_depth} {{ ctx.break_target = 0; ctx.break_value }} else {{ {bv} }};\n"
                ));
                Ok(res)
            }
            "Break" if args.len() == 2 => {
                *pending_evals += 1;
                let count_v = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let val_v = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let cur = self.block_depth;
                out.push_str(&format!(
                    "let _levels = (({count_v}) as isize).max(1) as usize; let _cur: usize = {cur}; ctx.break_target = _cur.saturating_sub(_levels.saturating_sub(1)).max(1); ctx.break_value = watch_single({val_v});\n"
                ));
                Ok("ctx.break_value".to_owned())
            }
            "While" if args.len() == 2 => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                out.push_str("loop {\n");
                let cv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                out.push_str(&format!("if {cv} == 0.0 {{ break; }}\n"));
                let _ = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                out.push_str("if ctx.break_target != 0 { break; }\n}\n");
                Ok("0.0_f64".to_owned())
            }
            "DoWhile" if args.len() == 2 => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                out.push_str("loop {\n");
                let _ = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                out.push_str("if ctx.break_target != 0 { break; }\n");
                let cv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                out.push_str(&format!("if {cv} == 0.0 {{ break; }}\n}}\n"));
                Ok("0.0_f64".to_owned())
            }
            "Get" if args.len() == 2 => {
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    if let Some(expr) = Self::const_read_expr(b, &s.to_string()) {
                        *pending_evals += 3;
                        let t = self.tmp("g");
                        out.push_str(&format!("let {t} = {expr};\n"));
                        return Ok(t);
                    }
                }
                *pending_evals += 1;
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let sv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let t = self.tmp("g");
                out.push_str(&format!(
                    "let {t} = match (watch_int({bv}).ok(), watch_idx({sv}).ok()) {{ (Some(_b), Some(_s)) => match watch_read(ctx, _b, _s) {{ Ok(v) => v, Err(_) => return 2 }}, _ => 0.0_f64 }};\n"
                ));
                Ok(t)
            }
            "GetShifted" if args.len() == 4 => {
                *pending_evals += 1;
                let const_b = self.const_int(args[0]);
                let bv = if const_b.is_some() {
                    *pending_evals += 1;
                    String::new()
                } else {
                    self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?
                };
                let x = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let y = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                let st = self.emit_stmt_expr(args[3], depth + 1, out, pending_evals)?;
                let t = self.tmp("gs");
                if let Some(b) = const_b {
                    if let Some(rd) = Self::const_read_expr(b, "_s") {
                        out.push_str(&format!(
                            "let {t} = match watch_idx({x} + {y} * {st}).ok() {{ Some(_s) => {rd}, None => 0.0_f64 }};\n"
                        ));
                        return Ok(t);
                    }
                }
                out.push_str(&format!(
                    "let {t} = match (watch_int({bv}).ok(), watch_idx({x} + {y} * {st}).ok()) {{ (Some(_b), Some(_s)) => match watch_read(ctx, _b, _s) {{ Ok(v) => v, Err(_) => return 2 }}, _ => 0.0_f64 }};\n"
                ));
                Ok(t)
            }
            "Set" if args.len() == 3 => {
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    *pending_evals += 3;
                    let val_v = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    let t = self.tmp("sv");
                    out.push_str(&format!("let {t} = watch_single({val_v});\n"));
                    out.push_str(&Self::const_write_stmt(b, &s.to_string(), &t));
                    return Ok(t);
                }
                *pending_evals += 1;
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let sv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let val_v = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let t = self.tmp("sv");
                out.push_str(&format!(
                    "let _b = match watch_int({bv}) {{ Ok(v) => v, Err(_) => return 2 }}; let _si = match watch_mem_idx(_b, {sv}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t} = watch_single({val_v}); if let Some(_s) = _si {{ if watch_write(ctx, _b, _s, {t}).is_err() {{ return 2; }} }}\n"
                ));
                Ok(t)
            }
            "SetShifted" if args.len() == 5 => {
                *pending_evals += 1;
                let const_b = self.const_int(args[0]);
                let bv = if const_b.is_some() {
                    *pending_evals += 1;
                    String::new()
                } else {
                    self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?
                };
                let x = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let y = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                let st = self.emit_stmt_expr(args[3], depth + 1, out, pending_evals)?;
                let val_v = self.emit_stmt_expr(args[4], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let t = self.tmp("ssv");
                if let Some(b) = const_b {
                    let idx_m = Self::const_mem_idx_expr(b, &format!("{x} + {y} * {st}"));
                    let ws = Self::const_write_stmt(b, "_s", &t);
                    out.push_str(&format!(
                        "let _si = {idx_m}; let {t} = watch_single({val_v}); if let Some(_s) = _si {{ {ws} }}\n"
                    ));
                    return Ok(t);
                }
                out.push_str(&format!(
                    "let _b = match watch_int({bv}) {{ Ok(v) => v, Err(_) => return 2 }}; let _si = match watch_mem_idx(_b, {x} + {y} * {st}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t} = watch_single({val_v}); if let Some(_s) = _si {{ if watch_write(ctx, _b, _s, {t}).is_err() {{ return 2; }} }}\n"
                ));
                Ok(t)
            }
            "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod" | "SetRem"
            | "SetPower"
                if args.len() == 3 =>
            {
                let op_expr = compound_op_expr(name);
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    if let Some(rd) = Self::const_read_expr(b, &s.to_string()) {
                        *pending_evals += 3;
                        let t_old = self.tmp("old");
                        out.push_str(&format!("let {t_old} = {rd};\n"));
                        let val_v = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                        Self::flush_evals(out, pending_evals);
                        let t_res = self.tmp("cres");
                        let op_r = op_expr.replace("_old", &t_old).replace("_val", &val_v);
                        out.push_str(&format!("let {t_res} = watch_single({op_r});\n"));
                        out.push_str(&Self::const_write_stmt(b, &s.to_string(), &t_res));
                        return Ok(t_res);
                    }
                }
                *pending_evals += 1;
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let sv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let t_old = self.tmp("old");
                let t_b = self.tmp("cb");
                let t_si = self.tmp("csi");
                out.push_str(&format!(
                    "let {t_b} = match watch_int({bv}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t_si} = match watch_mem_idx({t_b}, {sv}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t_old} = match {t_si} {{ Some(_s) => match watch_read(ctx, {t_b}, _s) {{ Ok(v) => v, Err(_) => return 2 }}, None => 0.0_f64 }};\n"
                ));
                let val_v = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let t_res = self.tmp("cres");
                let op_r = op_expr.replace("_old", &t_old).replace("_val", &val_v);
                out.push_str(&format!(
                    "let {t_res} = watch_single({op_r}); if let Some(_s) = {t_si} {{ if watch_write(ctx, {t_b}, _s, {t_res}).is_err() {{ return 2; }} }}\n"
                ));
                Ok(t_res)
            }
            "IncrementPre" | "IncrementPost" | "DecrementPre" | "DecrementPost"
                if args.len() == 2 =>
            {
                let is_inc = name.starts_with("Increment");
                let is_pre = name.contains("Pre");
                let delta = if is_inc { "+ 1.0_f64" } else { "- 1.0_f64" };
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    if let Some(rd) = Self::const_read_expr(b, &s.to_string()) {
                        *pending_evals += 3;
                        Self::flush_evals(out, pending_evals);
                        let t_old = self.tmp("old");
                        let t_new = self.tmp("new");
                        out.push_str(&format!(
                            "let {t_old} = {rd}; let {t_new} = watch_single({t_old} {delta});\n"
                        ));
                        out.push_str(&Self::const_write_stmt(b, &s.to_string(), &t_new));
                        return Ok(if is_pre { t_old } else { t_new });
                    }
                }
                *pending_evals += 1;
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let sv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let t_old = self.tmp("old");
                let t_new = self.tmp("new");
                out.push_str(&format!(
                    "let _b = match watch_int({bv}) {{ Ok(v) => v, Err(_) => return 2 }}; let _si = match watch_mem_idx(_b, {sv}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t_old} = match _si {{ Some(_s) => match watch_read(ctx, _b, _s) {{ Ok(v) => v, Err(_) => return 2 }}, None => 0.0_f64 }}; let {t_new} = watch_single({t_old} {delta}); if let Some(_s) = _si {{ if watch_write(ctx, _b, _s, {t_new}).is_err() {{ return 2; }} }}\n"
                ));
                Ok(if is_pre { t_old } else { t_new })
            }
            "Switch" | "SwitchWithDefault" | "SwitchInteger" | "SwitchIntegerWithDefault"
                if !args.is_empty() =>
            {
                *pending_evals += 1;
                let has_default = matches!(name, "SwitchWithDefault" | "SwitchIntegerWithDefault");
                let is_int = matches!(name, "SwitchInteger" | "SwitchIntegerWithDefault");
                let disc_v = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let mut rest = &args[1..];
                let default_node = if has_default {
                    let last = *rest.last().unwrap();
                    rest = &rest[..rest.len() - 1];
                    Some(last)
                } else {
                    None
                };
                if rest.len() % 2 != 0 {
                    Self::flush_evals(out, pending_evals);
                    let t = self.tmp("swfb");
                    out.push_str(&format!(
                        "let mut {t} = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut {t}) != 0 {{ return 2; }} let {t} = watch_single({t});\n"
                    ));
                    return Ok(t);
                }
                Self::flush_evals(out, pending_evals);
                let disc_var = self.tmp("sw");
                let label = self.tmp("swl");
                out.push_str(&format!(
                    "let {disc_var} = watch_single({disc_v}){};\nlet {disc_var}_out = '{label}: loop {{\n",
                    if is_int { ".trunc()" } else { "" }
                ));
                for pair in rest.chunks_exact(2) {
                    let mut case_buf = String::new();
                    let mut case_evals = 0usize;
                    let cv =
                        self.emit_stmt_expr(pair[0], depth + 1, &mut case_buf, &mut case_evals)?;
                    Self::flush_evals(&mut case_buf, &mut case_evals);
                    let mut body_buf = String::new();
                    let mut body_evals = 0usize;
                    let bv =
                        self.emit_stmt_expr(pair[1], depth + 1, &mut body_buf, &mut body_evals)?;
                    Self::flush_evals(&mut body_buf, &mut body_evals);
                    let cmp_rhs = if is_int {
                        format!("watch_single({cv}).trunc()")
                    } else {
                        format!("watch_single({cv})")
                    };
                    out.push_str(&format!(
                        "{case_buf}if {disc_var} == {cmp_rhs} {{ {body_buf}break '{label} {bv}; }}\n"
                    ));
                }
                if let Some(def) = default_node {
                    let mut def_buf = String::new();
                    let mut def_evals = 0usize;
                    let dv = self.emit_stmt_expr(def, depth + 1, &mut def_buf, &mut def_evals)?;
                    Self::flush_evals(&mut def_buf, &mut def_evals);
                    out.push_str(&format!("{def_buf}break '{label} {dv};\n}};\n"));
                } else {
                    out.push_str(&format!("break '{label} 0.0_f64;\n}};\n"));
                }
                Ok(format!("{disc_var}_out"))
            }
            _ => {
                if !is_vm_cut_function(name) && NATIVE_FUNCTION_NAMES.binary_search(&name).is_ok() {
                    if let Ok(used) = used_children(name, &args) {
                        *pending_evals += 1;
                        let mut var_names = Vec::with_capacity(used.len());
                        for child in used {
                            let v = self.emit_stmt_expr(child, depth + 1, out, pending_evals)?;
                            var_names.push(v);
                        }
                        if let Ok(pure_expr) = apply_pure_op(name, &var_names) {
                            let t = self.tmp("p");
                            out.push_str(&format!("let {t} = watch_single({pure_expr});\n"));
                            return Ok(t);
                        }
                    }
                }
                Self::flush_evals(out, pending_evals);
                let t = self.tmp("fb");
                out.push_str(&format!(
                    "let mut {t} = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut {t}) != 0 {{ return 2; }} let {t} = watch_single({t});\n"
                ));
                Ok(t)
            }
        }
    }

    fn const_int(&self, index: usize) -> Option<i64> {
        let node = self.nodes.get(index)?;
        let v = node.value.as_ref().and_then(|v| v.as_f64())?;
        if !v.is_finite()
            || v.fract() != 0.0
            || v < i64::MIN as f64
            || v >= 9_223_372_036_854_775_808.0
        {
            return None;
        }
        Some(v as i64)
    }

    fn const_slot(&self, index: usize) -> Option<usize> {
        let v = self.const_int(index)?;
        usize::try_from(v).ok()
    }

    #[allow(dead_code)]
    fn eval_tick() -> &'static str {
        "ctx.evaluations += 1; if ctx.evaluations > ctx.max_evaluations { return Err(2); }"
    }

    #[allow(dead_code)]
    fn emit_node(&mut self, index: usize, depth: usize) -> Result<String> {
        if depth >= MAX_REGION_DEPTH {
            bail!("CFG callback exceeded max lowering depth at node {index}");
        }
        let node = self
            .nodes
            .get(index)
            .with_context(|| format!("missing Watch node {index}"))?;
        if is_numeric(node) {
            let value = node
                .value
                .as_ref()
                .and_then(|v| v.as_f64())
                .map(|v| f64::from(v as f32))
                .with_context(|| format!("invalid numeric Watch node {index}"))?;
            return Ok(format!(
                "{{ {} Ok::<f64, i32>(f64::from_bits({:#x})) }}",
                Self::eval_tick(),
                value.to_bits()
            ));
        }
        let Some(name) = node.func.as_deref() else {
            return Ok(format!(
                "{{ let mut v = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut v) != 0 {{ return Err(2); }} Ok::<f64, i32>(watch_single(v)) }}"
            ));
        };
        let args = child_indices(node, index)?;
        match name {
            "Execute0" => Ok(format!(
                "{{ {} Ok::<f64, i32>(0.0_f64) }}",
                Self::eval_tick()
            )),
            "Execute" => {
                let mut body = format!("{{ {} let mut _last = 0.0_f64;\n", Self::eval_tick());
                for child in args {
                    let c_expr = self.emit_node(child, depth + 1)?;
                    body.push_str(&format!(
                        "_last = ({c_expr})?;\n if ctx.break_target != 0 {{ break; }}\n"
                    ));
                }
                // Wrap in a single-iteration loop so `break` exits cleanly.
                Ok(format!(
                    "{{ {} let mut _last = 0.0_f64; loop {{\n{} break;\n}} Ok::<f64, i32>(_last) }}",
                    Self::eval_tick(),
                    body.lines()
                        .skip(1)
                        .collect::<Vec<_>>()
                        .join("\n")
                ))
            }
            "If" if args.len() == 3 => {
                let cond = self.emit_node(args[0], depth + 1)?;
                let then_b = self.emit_node(args[1], depth + 1)?;
                let else_b = self.emit_node(args[2], depth + 1)?;
                Ok(format!(
                    "{{ {} let _c = ({cond})?; if _c != 0.0 {{ {then_b} }} else {{ {else_b} }} }}",
                    Self::eval_tick()
                ))
            }
            "And" => {
                let label = self.tmp("and");
                let mut safe = format!(
                    "{{ {} let mut _res = 1.0_f64; '{label}: loop {{\n",
                    Self::eval_tick()
                );
                for child in args {
                    let c_expr = self.emit_node(child, depth + 1)?;
                    safe.push_str(&format!(
                        "_res = ({c_expr})?; if ctx.break_target != 0 || _res == 0.0 {{ if ctx.break_target == 0 {{ _res = 0.0_f64; }} break '{label}; }}\n"
                    ));
                }
                safe.push_str("break; } Ok::<f64, i32>(_res) }");
                Ok(safe)
            }
            "Or" => {
                let label = self.tmp("or");
                let mut safe = format!(
                    "{{ {} let mut _res = 0.0_f64; '{label}: loop {{\n",
                    Self::eval_tick()
                );
                for child in args {
                    let c_expr = self.emit_node(child, depth + 1)?;
                    safe.push_str(&format!(
                        "_res = ({c_expr})?; if ctx.break_target != 0 || _res != 0.0 {{ break '{label}; }}\n"
                    ));
                }
                safe.push_str(
                    "break; } Ok::<f64, i32>(if _res == 0.0 { 0.0_f64 } else { _res }) }",
                );
                Ok(safe)
            }
            "Block" if args.len() == 1 => {
                self.block_depth += 1;
                let my_depth = self.block_depth;
                let body = self.emit_node(args[0], depth + 1)?;
                self.block_depth -= 1;
                Ok(format!(
                    "{{ {} ctx.block_depth += 1; let _v = ({body})?; ctx.block_depth -= 1; if ctx.break_target == {my_depth} {{ ctx.break_target = 0; Ok::<f64, i32>(ctx.break_value) }} else {{ Ok::<f64, i32>(_v) }} }}",
                    Self::eval_tick()
                ))
            }
            "Break" if args.len() == 2 => {
                let count_expr = self.emit_node(args[0], depth + 1)?;
                let value_expr = self.emit_node(args[1], depth + 1)?;
                Ok(format!(
                    "{{ {} let _levels = (({count_expr})? as isize).max(1) as usize; let _val = ({value_expr})?; let _cur: usize = {}; ctx.break_target = _cur.saturating_sub(_levels.saturating_sub(1)).max(1); ctx.break_value = watch_single(_val); Ok::<f64, i32>(ctx.break_value) }}",
                    Self::eval_tick(),
                    self.block_depth
                ))
            }
            "While" if args.len() == 2 => {
                let cond = self.emit_node(args[0], depth + 1)?;
                let body = self.emit_node(args[1], depth + 1)?;
                Ok(format!(
                    "{{ {} loop {{ let _c = ({cond})?; if _c == 0.0 {{ break; }} let _ = ({body})?; if ctx.break_target != 0 {{ break; }} }} Ok::<f64, i32>(0.0_f64) }}",
                    Self::eval_tick()
                ))
            }
            "DoWhile" if args.len() == 2 => {
                let body = self.emit_node(args[0], depth + 1)?;
                let cond = self.emit_node(args[1], depth + 1)?;
                Ok(format!(
                    "{{ {} loop {{ let _ = ({body})?; if ctx.break_target != 0 {{ break; }} let _c = ({cond})?; if _c == 0.0 {{ break; }} }} Ok::<f64, i32>(0.0_f64) }}",
                    Self::eval_tick()
                ))
            }
            "Get" if args.len() == 2 => {
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    let fast_read = match b {
                        10000 => Some(format!(
                            "if !ctx.mem.temp.is_null() && {s} < ctx.mem.temp_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.temp.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4000 => Some(format!(
                            "if ctx.mem.entity_mem_block == 4000 && !ctx.mem.entity_mem.is_null() && {s} < ctx.mem.entity_mem_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_mem.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4001 => Some(format!(
                            "if !ctx.mem.entity_data_row.is_null() && {s} < ctx.mem.entity_data_row_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_data_row.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4002 => Some(format!(
                            "if !ctx.mem.entity_shared_row.is_null() && {s} < ctx.mem.entity_shared_row_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_shared_row.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4101 => Some(format!(
                            "if !ctx.mem.entity_data.is_null() && {s} < ctx.mem.entity_data_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_data.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4102 => Some(format!(
                            "if !ctx.mem.entity_shared.is_null() && {s} < ctx.mem.entity_shared_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_shared.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4103 => Some(format!(
                            "if !ctx.mem.entity_info.is_null() && {s} < ctx.mem.entity_info_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_info.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        3000 => Some(format!(
                            "if !ctx.mem.engine_rom.is_null() && {s} < ctx.mem.engine_rom_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.engine_rom.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        1004 => Some(format!(
                            "if !ctx.mem.runtime_bg.is_null() && {s} < ctx.mem.runtime_bg_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.runtime_bg.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        _ => None,
                    };
                    if let Some(expr) = fast_read {
                        return Ok(format!(
                            "{{ ctx.evaluations += 3; if ctx.evaluations > ctx.max_evaluations {{ return Err(2); }} {expr} }}"
                        ));
                    }
                }
                let block_expr = self.emit_node(args[0], depth + 1)?;
                let slot_expr = self.emit_node(args[1], depth + 1)?;
                Ok(format!(
                    "{{ {} let _bv = ({block_expr})?; let _sv = ({slot_expr})?; match (watch_int(_bv).ok(), watch_idx(_sv).ok()) {{ (Some(_b), Some(_s)) => watch_read(ctx, _b, _s), _ => Ok::<f64, i32>(0.0_f64) }} }}",
                    Self::eval_tick()
                ))
            }
            "GetShifted" if args.len() == 4 => {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _x = ({e1})?; let _y = ({e2})?; let _st = ({e3})?; match (watch_int(_bv).ok(), watch_idx(_x + _y * _st).ok()) {{ (Some(_b), Some(_s)) => watch_read(ctx, _b, _s), _ => Ok::<f64, i32>(0.0_f64) }} }}",
                    Self::eval_tick()
                ))
            }
            "GetPointed" if args.len() >= 3 => {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let mut extras = String::new();
                for &extra in &args[3..] {
                    let ex = self.emit_node(extra, depth + 1)?;
                    extras.push_str(&format!("let _ = ({ex})?; "));
                }
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _pi = ({e1})?; let (_pb, _base) = watch_pointed_base(ctx, _bv, _pi)?; let _off = ({e2})?; {extras}match watch_pointed_addr(_pb, _base, _off, false)? {{ Some((_b, _s)) => watch_read(ctx, _b, _s), None => Ok::<f64, i32>(0.0_f64) }} }}",
                    Self::eval_tick()
                ))
            }
            "Set" if args.len() == 3 => {
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    let val_expr = self.emit_node(args[2], depth + 1)?;
                    let fast_write = match b {
                        10000 => Some(format!(
                            "if !ctx.mem.temp.is_null() && {s} < ctx.mem.temp_len {{ *ctx.mem.temp.add({s}) = _v; }} else {{ watch_write(ctx, {b}, {s}, _v)?; }}"
                        )),
                        4000 => Some(format!(
                            "if ctx.mem.entity_mem_block == 4000 && !ctx.mem.entity_mem.is_null() && {s} < ctx.mem.entity_mem_len {{ *ctx.mem.entity_mem.add({s}) = _v; }} else {{ watch_write(ctx, {b}, {s}, _v)?; }}"
                        )),
                        _ => None,
                    };
                    if let Some(write_stmt) = fast_write {
                        return Ok(format!(
                            "{{ ctx.evaluations += 3; if ctx.evaluations > ctx.max_evaluations {{ return Err(2); }} let _v = watch_single(({val_expr})?); {write_stmt} Ok::<f64, i32>(_v) }}"
                        ));
                    }
                }
                let block_expr = self.emit_node(args[0], depth + 1)?;
                let slot_expr = self.emit_node(args[1], depth + 1)?;
                let val_expr = self.emit_node(args[2], depth + 1)?;
                Ok(format!(
                    "{{ {} let _b = watch_int(({block_expr})?)?; let _si = watch_mem_idx(_b, ({slot_expr})?)?; let _v = watch_single(({val_expr})?); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _v)?; }} Ok::<f64, i32>(_v) }}",
                    Self::eval_tick()
                ))
            }
            "SetShifted" if args.len() == 5 => {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let e4 = self.emit_node(args[4], depth + 1)?;
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _x = ({e1})?; let _y = ({e2})?; let _st = ({e3})?; let _si = watch_mem_idx(_b, _x + _y * _st)?; let _v = watch_single(({e4})?); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _v)?; }} Ok::<f64, i32>(_v) }}",
                    Self::eval_tick()
                ))
            }
            "SetPointed" if args.len() >= 4 => {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let mut extras = String::new();
                for &extra in &args[4..] {
                    let ex = self.emit_node(extra, depth + 1)?;
                    extras.push_str(&format!("let _ = ({ex})?; "));
                }
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _pi = ({e1})?; let (_pb, _base) = watch_pointed_base(ctx, _bv, _pi)?; let _off = ({e2})?; let _addr = watch_pointed_addr(_pb, _base, _off, true)?; let _old = match _addr {{ Some((_b, _s)) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _ = _old; let _v = watch_single(({e3})?); {extras}if let Some((_b, _s)) = _addr {{ watch_write(ctx, _b, _s, _v)?; }} Ok::<f64, i32>(_v) }}",
                    Self::eval_tick()
                ))
            }
            "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod" | "SetRem"
            | "SetPower"
                if args.len() == 3 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let op_expr = compound_op_expr(name);
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _si = watch_mem_idx(_b, ({e1})?)?; let _old = match _si {{ Some(_s) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _val = ({e2})?; let _res = watch_single({op_expr}); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _res)?; }} Ok::<f64, i32>(_res) }}",
                    Self::eval_tick()
                ))
            }
            "SetAddShifted" | "SetSubtractShifted" | "SetMultiplyShifted" | "SetDivideShifted"
            | "SetModShifted" | "SetRemShifted" | "SetPowerShifted"
                if args.len() == 5 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let e4 = self.emit_node(args[4], depth + 1)?;
                let base_name = &name[..name.len() - "Shifted".len()];
                let op_expr = compound_op_expr(base_name);
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _x = ({e1})?; let _y = ({e2})?; let _st = ({e3})?; let _si = watch_mem_idx(_b, _x + _y * _st)?; let _old = match _si {{ Some(_s) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _val = ({e4})?; let _res = watch_single({op_expr}); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _res)?; }} Ok::<f64, i32>(_res) }}",
                    Self::eval_tick()
                ))
            }
            "SetAddPointed" | "SetSubtractPointed" | "SetMultiplyPointed" | "SetDividePointed"
            | "SetModPointed" | "SetRemPointed" | "SetPowerPointed"
                if args.len() >= 4 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let mut extras = String::new();
                for &extra in &args[4..] {
                    let ex = self.emit_node(extra, depth + 1)?;
                    extras.push_str(&format!("let _ = ({ex})?; "));
                }
                let base_name = &name[..name.len() - "Pointed".len()];
                let op_expr = compound_op_expr(base_name);
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _pi = ({e1})?; let _off = ({e2})?; let (_pb, _base) = watch_pointed_base(ctx, _bv, _pi)?; let _addr = watch_pointed_addr(_pb, _base, _off, true)?; let _old = match _addr {{ Some((_b, _s)) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _val = ({e3})?; {extras}let _res = watch_single({op_expr}); if let Some((_b, _s)) = _addr {{ watch_write(ctx, _b, _s, _res)?; }} Ok::<f64, i32>(_res) }}",
                    Self::eval_tick()
                ))
            }
            "IncrementPre" | "IncrementPost" | "DecrementPre" | "DecrementPost"
                if args.len() == 2 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let is_inc = name.starts_with("Increment");
                let is_pre = name.contains("Pre");
                let delta = if is_inc { "+ 1.0_f64" } else { "- 1.0_f64" };
                let ret = if is_pre { "_old" } else { "_new" };
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _si = watch_mem_idx(_b, ({e1})?)?; let _old = match _si {{ Some(_s) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _new = watch_single(_old {delta}); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _new)?; }} Ok::<f64, i32>({ret}) }}",
                    Self::eval_tick()
                ))
            }
            "IncrementPreShifted"
            | "IncrementPostShifted"
            | "DecrementPreShifted"
            | "DecrementPostShifted"
                if args.len() == 4 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let is_inc = name.starts_with("Increment");
                let is_pre = name.contains("Pre");
                let delta = if is_inc { "+ 1.0_f64" } else { "- 1.0_f64" };
                let ret = if is_pre { "_old" } else { "_new" };
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _x = ({e1})?; let _y = ({e2})?; let _st = ({e3})?; let _si = watch_mem_idx(_b, _x + _y * _st)?; let _old = match _si {{ Some(_s) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _new = watch_single(_old {delta}); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _new)?; }} Ok::<f64, i32>({ret}) }}",
                    Self::eval_tick()
                ))
            }
            "IncrementPrePointed"
            | "IncrementPostPointed"
            | "DecrementPrePointed"
            | "DecrementPostPointed"
                if args.len() == 3 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let is_inc = name.starts_with("Increment");
                let is_pre = name.contains("Pre");
                let delta = if is_inc { "+ 1.0_f64" } else { "- 1.0_f64" };
                let ret = if is_pre { "_old" } else { "_new" };
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _pi = ({e1})?; let _off = ({e2})?; let (_pb, _base) = watch_pointed_base(ctx, _bv, _pi)?; let _addr = watch_pointed_addr(_pb, _base, _off, true)?; let _old = match _addr {{ Some((_b, _s)) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _new = watch_single(_old {delta}); if let Some((_b, _s)) = _addr {{ watch_write(ctx, _b, _s, _new)?; }} Ok::<f64, i32>({ret}) }}",
                    Self::eval_tick()
                ))
            }
            "Switch" | "SwitchWithDefault" | "SwitchInteger" | "SwitchIntegerWithDefault"
                if !args.is_empty() =>
            {
                let has_default = matches!(name, "SwitchWithDefault" | "SwitchIntegerWithDefault");
                let is_int = matches!(name, "SwitchInteger" | "SwitchIntegerWithDefault");
                let disc_expr = self.emit_node(args[0], depth + 1)?;
                let mut rest = &args[1..];
                let default_node = if has_default {
                    let last = *rest.last().unwrap();
                    rest = &rest[..rest.len() - 1];
                    Some(last)
                } else {
                    None
                };
                if rest.len() % 2 != 0 {
                    return Ok(format!(
                        "{{ let mut _v = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut _v) != 0 {{ return Err(2); }} Ok::<f64, i32>(watch_single(_v)) }}"
                    ));
                }
                let disc_var = self.tmp("sw");
                let label = self.tmp("swl");
                let mut code = format!(
                    "{{ {} let {disc_var} = watch_single(({disc_expr})?); ",
                    Self::eval_tick()
                );
                if is_int {
                    code.push_str(&format!("let {disc_var} = {disc_var}.trunc(); "));
                }
                code.push_str(&format!("'{label}: loop {{ "));
                for pair in rest.chunks_exact(2) {
                    let case_expr = self.emit_node(pair[0], depth + 1)?;
                    let body_expr = self.emit_node(pair[1], depth + 1)?;
                    if is_int {
                        code.push_str(&format!(
                            "if {disc_var} == (watch_single(({case_expr})?)).trunc() {{ break '{label} {body_expr}; }} "
                        ));
                    } else {
                        code.push_str(&format!(
                            "if {disc_var} == watch_single(({case_expr})?) {{ break '{label} {body_expr}; }} "
                        ));
                    }
                }
                if let Some(def) = default_node {
                    let def_expr = self.emit_node(def, depth + 1)?;
                    code.push_str(&format!("break '{label} {def_expr}; }} }}"));
                } else {
                    code.push_str(&format!("break '{label} Ok::<f64, i32>(0.0_f64); }} }}"));
                }
                Ok(code)
            }
            _ => {
                if !is_vm_cut_function(name) && NATIVE_FUNCTION_NAMES.binary_search(&name).is_ok() {
                    if let Ok(used) = used_children(name, &args) {
                        let mut arg_exprs = Vec::with_capacity(used.len());
                        for child in used {
                            let var = self.tmp("a");
                            let expr = self.emit_node(child, depth + 1)?;
                            arg_exprs.push((var, expr));
                        }
                        let var_names: Vec<String> =
                            arg_exprs.iter().map(|(v, _)| v.clone()).collect();
                        if let Ok(pure_expr) = apply_pure_op(name, &var_names) {
                            let mut code = format!("{{ {} ", Self::eval_tick());
                            for (var, expr) in arg_exprs {
                                code.push_str(&format!("let {var} = ({expr})?; "));
                            }
                            code.push_str(&format!("Ok::<f64, i32>(watch_single({pure_expr})) }}"));
                            return Ok(code);
                        }
                    }
                }
                Ok(format!(
                    "{{ let mut _v = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut _v) != 0 {{ return Err(2); }} Ok::<f64, i32>(watch_single(_v)) }}"
                ))
            }
        }
    }
}

#[cfg(windows)]
fn compound_op_expr(base_name: &str) -> &'static str {
    match base_name {
        "SetAdd" => "_old + _val",
        "SetSubtract" => "_old - _val",
        "SetMultiply" => "_old * _val",
        "SetDivide" => "_old / _val",
        "SetMod" => "f64::from((((_old as f32) % (_val as f32)) + (_val as f32)) % (_val as f32))",
        "SetRem" => "_old % _val",
        "SetPower" => "_old.powf(_val)",
        _ => unreachable!(),
    }
}

#[cfg(windows)]
/// Identify constant-slot `ENGINE_ROM_BLOCK` (`3000`) `Get` nodes eligible
/// for hoisting out of per-entity batch loops (P7).
/// Returns `(node_index, rom_slot)` pairs in node order.
pub(crate) fn hoist_engine_rom_reads(nodes: &[EngineNode]) -> Vec<(usize, usize)> {
    let mut hoisted = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        if node.func.as_deref() != Some("Get") || node.args.len() != 2 {
            continue;
        }
        let (Some(block_idx), Some(slot_idx)) = (node.args[0].as_u64(), node.args[1].as_u64())
        else {
            continue;
        };
        let (Some(block_node), Some(slot_node)) =
            (nodes.get(block_idx as usize), nodes.get(slot_idx as usize))
        else {
            continue;
        };
        if !is_numeric(block_node) || !is_numeric(slot_node) {
            continue;
        }
        let block = block_node.value.as_ref().and_then(|v| v.as_f64());
        let slot = slot_node.value.as_ref().and_then(|v| v.as_f64());
        if let (Some(b), Some(s)) = (block, slot) {
            if b == WATCH_ENGINE_ROM_BLOCK as f64 && s.is_finite() && s >= 0.0 && s.fract() == 0.0 {
                hoisted.push((index, s as usize));
            }
        }
    }
    hoisted
}

/// Emit a deterministic batch entry point (`sono_run_batch`) that executes a
/// compiled callback sequentially across an entity slice sharing an archetype,
/// preserving exact per-entity order and stopping cleanly on the first error (P5).
#[cfg(windows)]
pub(crate) fn emit_batch_callback_source(
    nodes: &[EngineNode],
    root: usize,
    item_fn_name: &str,
    batch_fn_name: &str,
) -> Result<String> {
    let mut src = emit_cfg_callback_source(nodes, root, item_fn_name)?;
    src.push_str(&format!(
        "#[no_mangle]\n\
         pub unsafe extern \"C\" fn {batch_fn_name}(ctxs: *mut WatchHostCtx, outs: *mut f64, count: usize) -> i32 {{\n\
         if count == 0 {{ return 0; }}\n\
         if ctxs.is_null() || outs.is_null() {{ return 2; }}\n\
         for idx in 0..count {{\n\
         let status = {item_fn_name}(ctxs.add(idx), outs.add(idx));\n\
         if status != 0 {{ return status; }}\n\
         }}\n\
         0\n}}\n"
    ));
    Ok(src)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::sync::Arc;

    #[test]
    fn min_max_native_compilation_requires_exactly_two_operands() {
        for name in ["Min", "Max"] {
            assert_eq!(used_children(name, &[1, 2]).unwrap(), [1, 2]);
            for children in [&[][..], &[1][..], &[1, 2, 3][..]] {
                let error = used_children(name, children).unwrap_err();
                assert!(
                    format!("{error:#}")
                        .contains(&format!("{name} requires exactly two arguments")),
                    "{name} must reject {} operands",
                    children.len()
                );
            }
        }
    }

    #[test]
    fn region_size_buckets_cover_boundaries_without_overlap() {
        let cases = [
            (1, 0),
            (2, 1),
            (3, 2),
            (4, 2),
            (5, 3),
            (8, 3),
            (9, 4),
            (16, 4),
            (17, 5),
            (32, 5),
            (33, 6),
            (64, 6),
            (65, 7),
        ];
        for (size, expected_bucket) in cases {
            assert_eq!(region_size_bucket(size), expected_bucket, "size {size}");
        }
    }

    #[test]
    fn dispatch_policy_leaves_single_operation_regions_to_watch_vm() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 2.0}, {"func": "Add", "args": [0, 1]},
            {"value": 3.0}, {"value": 4.0}, {"func": "Add", "args": [3, 4]},
            {"value": 5.0}, {"func": "Multiply", "args": [5, 6]}
        ]))
        .unwrap();
        let units = compile_units(&nodes).unwrap();
        assert_eq!(
            units
                .iter()
                .map(|unit| unit.compiled_nodes.len())
                .collect::<Vec<_>>(),
            [1, 2]
        );

        let selected = dispatchable_units(units);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].root, 7);
        assert_eq!(selected[0].compiled_nodes.len(), 2);
    }

    fn append_node(nodes: &mut Vec<EngineNode>, node: Value) -> usize {
        let index = nodes.len();
        nodes.push(serde_json::from_value(node).unwrap());
        index
    }

    #[test]
    fn operation_classifier_keeps_runtime_ops_in_vm_cuts() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]},
            {"func":"Draw", "args":[2]}, {"func":"Set", "args":[0,1,2]},
            {"func":"If", "args":[0,1,2]}, {"func":"JumpLoop", "args":[0]}
        ]))
        .unwrap();
        let mut states = vec![0; nodes.len()];
        assert!(eligible(&nodes, 2, &mut states, 0));
        for root in [3, 4, 5, 6] {
            let mut states = vec![0; nodes.len()];
            assert!(eligible(&nodes, root, &mut states, 0));
            assert!(is_vm_cut(&nodes, root, &nodes[root]));
        }
        let units = compile_units(&nodes).unwrap();
        assert!(units.iter().any(|unit| unit.root == 2));
        assert!([3, 4, 5, 6]
            .into_iter()
            .all(|root| units.iter().all(|unit| unit.root != root)));
    }

    #[test]
    fn vm_cut_inventory_covers_runtime_operations_and_all_easings() {
        let names = VM_CUT_FUNCTIONS.iter().copied().collect::<HashSet<_>>();
        assert_eq!(VM_CUT_FUNCTIONS.len(), 82);
        assert_eq!(names.len(), VM_CUT_FUNCTIONS.len());
        let easing_names = ["In", "Out", "InOut", "OutIn"]
            .into_iter()
            .flat_map(|direction| {
                [
                    "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
                ]
                .into_iter()
                .map(move |family| format!("Ease{direction}{family}"))
            })
            .collect::<HashSet<_>>();
        assert_eq!(easing_names.len(), 36);
        assert!(easing_names.iter().all(|name| !is_vm_cut_function(name)));
        assert!(is_vm_cut_function("Execute0"));
        assert_eq!(NATIVE_FUNCTION_COUNT + names.len(), 162);
        assert!(NATIVE_FUNCTION_NAMES
            .iter()
            .all(|name| !names.contains(name) && !is_vm_cut_function(name)));
    }

    #[test]
    fn watch_memory_operations_stay_on_the_shared_vm_path_for_sono_gcc() {
        for name in [
            "Get",
            "GetPointed",
            "GetShifted",
            "Set",
            "SetPointed",
            "SetShifted",
            "SetAdd",
            "SetDivide",
            "SetMultiply",
            "SetPower",
            "SetRem",
            "SetMod",
            "SetSubtract",
            "SetAddPointed",
            "SetAddShifted",
        ] {
            assert!(
                is_vm_cut_function(name),
                "{name} must use WatchVm memory handling"
            );
        }
    }

    #[test]
    fn native_function_slots_are_unique_and_cover_direct_operations() {
        let names = NATIVE_FUNCTION_NAMES
            .iter()
            .copied()
            .collect::<HashSet<_>>();
        assert_eq!(NATIVE_FUNCTION_NAMES.len(), NATIVE_FUNCTION_COUNT);
        assert_eq!(names.len(), NATIVE_FUNCTION_COUNT);
        for (index, name) in NATIVE_FUNCTION_NAMES.iter().enumerate() {
            assert_eq!(native_function_name(index), *name);
            assert!(!is_vm_cut_function(name));
        }
    }

    #[cfg(windows)]
    #[test]
    fn process_cache_probe_misses_without_compiling() {
        let mut nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]}
        ]))
        .unwrap();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as f64;
        append_node(&mut nodes, json!({"value":nonce}));
        assert!(SonoGccProgram::compile_if_process_cached(&nodes)
            .unwrap()
            .is_none());
    }

    #[cfg(windows)]
    #[test]
    fn compiler_tests_use_an_isolated_temporary_cache_root() {
        let test_root = test_cache_base();
        assert!(cache_root().starts_with(&test_root));
        assert!(fallback_cache_root().starts_with(test_root));
    }

    #[test]
    fn easing_classifier_keeps_every_easing_path_on_watch_vm() {
        for direction in ["In", "Out", "InOut", "OutIn"] {
            for family in [
                "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
            ] {
                let name = format!("Ease{direction}{family}");
                assert!(ease_parts(&name).is_some());
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value":0.5}, {"func":name, "args":[0]}
                ]))
                .unwrap();
                assert!(
                    !is_vm_cut(&nodes, 1, &nodes[1]),
                    "{name} should compile natively in Phase 2"
                );
            }
        }
        assert!(ease_parts("EaseInElasticExtra").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn elastic_nan_uses_watch_vm_even_when_a_native_program_is_loaded() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":7777}, {"value":0}, {"func":"Get", "args":[0,1]},
            {"func":"EaseInElastic", "args":[2]},
            {"value":1}, {"value":2}, {"func":"Add", "args":[4,5]},
            {"value":3}, {"func":"Add", "args":[6,7]}
        ]))
        .unwrap();
        let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
        assert!(
            program.region(8).is_some(),
            "the test must load native code"
        );
        assert!(
            program.region(3).is_none(),
            "single-node region stays on WatchVm"
        );

        let payload_nan = f64::from_bits(0x7ff8_0000_0000_0042);
        let mut vm = crate::runtime::WatchVm::new(&nodes);
        vm.memory.set(7777, 0, payload_nan);
        let expected = vm.execute(3).unwrap();
        assert!(expected.is_nan());

        let mut gcc = crate::runtime::WatchVm::new(&nodes);
        gcc.memory = vm.memory.clone();
        gcc.set_sono_gcc_program(Some(Arc::new(program)));
        let actual = gcc.execute(3).unwrap();
        assert_eq!(actual.to_bits(), expected.to_bits());
        assert_eq!(gcc.sono_gcc_regions_executed(), 0);
        assert_eq!(gcc.sono_gcc_vm_to_native_cut_calls(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn exact_graph_cache_identity_changes_when_watch_values_change() {
        let first: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]}
        ]))
        .unwrap();
        let second: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":1}, {"value":3}, {"func":"Add", "args":[0,1]}
        ]))
        .unwrap();
        let identity = cache_identity(&first).unwrap();
        let header = format!(
            "{COMPILER_BACKEND_VERSION}\0{COMPILED_RUNTIME_ABI_VERSION}\0{}\0{COMPILER_FLAGS_ID}\0{}\0{}\0",
            env!("CARGO_PKG_VERSION"),
            identity.target,
            identity.rustc_identity
        );
        let mut legacy_identity_bytes = header.into_bytes();
        legacy_identity_bytes.extend_from_slice(&identity.graph_bytes);
        assert_eq!(identity.digest, sha1_hex(&legacy_identity_bytes));
        assert_ne!(identity.digest, cache_identity(&second).unwrap().digest);
    }

    #[cfg(windows)]
    #[test]
    fn persistent_manifest_rejects_backend_runtime_abi_compiler_and_flag_changes() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]}
        ]))
        .unwrap();
        let identity = cache_identity(&nodes).unwrap();
        let manifest = CacheManifest {
            format: CACHE_ENTRY_FORMAT.to_owned(),
            schema: CACHE_MANIFEST_SCHEMA,
            cache_key: identity.digest.clone(),
            renderer_version: env!("CARGO_PKG_VERSION").to_owned(),
            created_unix_ms: crate::cache_manager::now_unix_ms(),
            compiler_backend: COMPILER_BACKEND_VERSION.to_owned(),
            runtime_abi: COMPILED_RUNTIME_ABI_VERSION.to_owned(),
            rustc_identity: identity.rustc_identity.clone(),
            target: identity.target.clone(),
            flags: COMPILER_FLAGS_ID.to_owned(),
            graph_sha1: identity.graph_sha1.clone(),
            graph_len: identity.graph_bytes.len(),
            library_name: "program-test.dll".to_owned(),
            library_sha1: "checksum".to_owned(),
            library_len: 1,
            metadata_name: "regions.json".to_owned(),
            metadata_sha1: "metadata-checksum".to_owned(),
            metadata_len: 42,
            region_count: 1,
            original_compile_ms: 0,
        };
        assert!(cache_manifest_matches(&manifest, &identity));
        let mut stale = manifest;
        stale.compiler_backend.push_str("-old");
        assert!(!cache_manifest_matches(&stale, &identity));
        stale.compiler_backend = COMPILER_BACKEND_VERSION.to_owned();
        stale.runtime_abi.push_str("-old");
        assert!(!cache_manifest_matches(&stale, &identity));
        stale.runtime_abi = COMPILED_RUNTIME_ABI_VERSION.to_owned();
        stale.flags.push_str("-old");
        assert!(!cache_manifest_matches(&stale, &identity));
        stale.flags = COMPILER_FLAGS_ID.to_owned();
        stale.rustc_identity.push_str("-old");
        assert!(!cache_manifest_matches(&stale, &identity));
        stale.rustc_identity = identity.rustc_identity.clone();
        stale.library_name = "..\\outside.dll".to_owned();
        assert!(!cache_manifest_matches(&stale, &identity));
        stale.library_name = "program-test.dll".to_owned();
        stale.metadata_name = "..\\outside.json".to_owned();
        assert!(!cache_manifest_matches(&stale, &identity));
        assert!(!is_single_file_name("../outside.dll"));
        assert!(!is_single_file_name("C:\\outside.dll"));
        assert!(is_single_file_name("program-cache.dll"));
    }

    #[cfg(windows)]
    #[test]
    fn cache_payload_write_uses_atomic_same_directory_publication() {
        let directory = tempfile::tempdir().unwrap();
        atomic_cache_file(directory.path(), "graph.json", b"graph-payload", 99).unwrap();
        assert_eq!(
            std::fs::read(directory.path().join("graph.json")).unwrap(),
            b"graph-payload"
        );
        let leftovers = std::fs::read_dir(directory.path())
            .unwrap()
            .map(|item| item.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(leftovers, [std::ffi::OsString::from("graph.json")]);
        cleanup_known_cache_payloads(directory.path()).unwrap();
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn unknown_manifest_schema_is_rejected_before_payload_deserialization() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("manifest.json"),
            br#"{"schema":3,"target":"old-target"}"#,
        )
        .unwrap();
        let error =
            inspect_cache_manifest(directory.path(), "0123456789abcdef0123456789abcdef01234567")
                .unwrap_err();
        assert!(error.to_string().contains("older or unknown schema"));
    }

    #[cfg(windows)]
    #[test]
    fn oversized_cache_manifest_is_rejected_before_payload_access() {
        let directory = tempfile::tempdir().unwrap();
        let key = "0123456789abcdef0123456789abcdef01234567";
        let value = serde_json::json!({
            "format": CACHE_ENTRY_FORMAT,
            "schema": CACHE_MANIFEST_SCHEMA,
            "cache_key": key,
            "renderer_version": env!("CARGO_PKG_VERSION"),
            "created_unix_ms": 0,
            "compiler_backend": COMPILER_BACKEND_VERSION,
            "runtime_abi": COMPILED_RUNTIME_ABI_VERSION,
            "rustc_identity": "test rustc",
            "target": "x86_64-pc-windows-msvc",
            "flags": COMPILER_FLAGS_ID,
            "graph_sha1": "0".repeat(40),
            "graph_len": 1,
            "library_name": "program.dll",
            "library_sha1": "0".repeat(40),
            "library_len": MAX_CACHE_PAYLOAD_BYTES + 1,
            "metadata_name": "regions.json",
            "metadata_sha1": "0".repeat(40),
            "metadata_len": 1,
            "region_count": 0,
            "original_compile_ms": 0
        });
        std::fs::write(
            directory.path().join("manifest.json"),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();

        let error = inspect_cache_manifest(directory.path(), key).unwrap_err();
        assert!(error.to_string().contains("payload size is invalid"));
    }

    #[cfg(windows)]
    #[test]
    fn structurally_invalid_region_metadata_is_never_accepted() {
        let manifest = CacheManifest {
            format: CACHE_ENTRY_FORMAT.to_owned(),
            schema: CACHE_MANIFEST_SCHEMA,
            cache_key: "0".repeat(40),
            renderer_version: env!("CARGO_PKG_VERSION").to_owned(),
            created_unix_ms: 0,
            compiler_backend: COMPILER_BACKEND_VERSION.to_owned(),
            runtime_abi: COMPILED_RUNTIME_ABI_VERSION.to_owned(),
            rustc_identity: "test".into(),
            target: "test".into(),
            flags: COMPILER_FLAGS_ID.to_owned(),
            graph_sha1: "graph".into(),
            graph_len: 1,
            library_name: "program.dll".into(),
            library_sha1: "library".into(),
            library_len: 1,
            metadata_name: "regions.json".into(),
            metadata_sha1: "metadata".into(),
            metadata_len: 1,
            region_count: 0,
            original_compile_ms: 0,
        };
        let metadata = CachedProgramMetadata {
            schema: 1,
            graph_sha1: "graph".into(),
            compiled_operations: None,
            eligible_operations: None,
            regions: Vec::new(),
        };
        assert!(validate_cached_metadata(&metadata, 1, &manifest).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn persistent_region_metadata_accepts_legacy_entries_without_summary_counts() {
        let metadata = CachedProgramMetadata {
            schema: 1,
            graph_sha1: "graph".to_owned(),
            compiled_operations: None,
            eligible_operations: None,
            regions: Vec::new(),
        };
        let mut value = serde_json::to_value(metadata).unwrap();
        value.as_object_mut().unwrap().remove("compiled_operations");
        value.as_object_mut().unwrap().remove("eligible_operations");
        let legacy: CachedProgramMetadata = serde_json::from_value(value).unwrap();
        assert_eq!(legacy.compiled_operations, None);
        assert_eq!(legacy.eligible_operations, None);
    }

    #[cfg(windows)]
    #[test]
    fn cold_compilation_gates_share_same_key_and_allow_unrelated_keys() {
        let first = compilation_gate(b"graph-a").unwrap();
        let same = compilation_gate(b"graph-a").unwrap();
        let other = compilation_gate(b"graph-b").unwrap();
        assert!(Arc::ptr_eq(&first, &same));
        assert!(!Arc::ptr_eq(&first, &other));

        let held = first.lock().unwrap();
        assert!(same.try_lock().is_err());
        assert!(other.try_lock().is_ok());
        drop(held);
        assert!(same.try_lock().is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn concurrent_precompile_requests_share_one_safe_exact_graph_compile() {
        use std::{
            sync::atomic::{AtomicBool, Ordering},
            sync::mpsc,
            time::{SystemTime, UNIX_EPOCH},
        };

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64
            ^ u64::from(std::process::id());
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":nonce}, {"value":1}, {"func":"Add", "args":[0,1]},
            {"func":"Add", "args":[2,1]}
        ]))
        .unwrap();
        let worker_nodes = nodes.clone();
        let (started_tx, started_rx) = mpsc::sync_channel(1);
        let (release_tx, release_rx) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            precompile_with_progress(&worker_nodes, move || {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            })
        });
        started_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the cache miss should reach the compile stage");
        let duplicate_started = Arc::new(AtomicBool::new(false));
        let duplicate_started_in_thread = Arc::clone(&duplicate_started);
        let duplicate_nodes = nodes.clone();
        let duplicate = std::thread::spawn(move || {
            precompile_with_progress(&duplicate_nodes, move || {
                duplicate_started_in_thread.store(true, Ordering::SeqCst);
            })
        });
        std::thread::sleep(Duration::from_millis(50));
        assert!(!duplicate_started.load(Ordering::SeqCst));
        release_tx.send(()).unwrap();
        let first = worker.join().unwrap().unwrap();
        let second = duplicate.join().unwrap().unwrap();
        assert!(
            !duplicate_started.load(Ordering::SeqCst),
            "the waiting request should reuse the completed compilation"
        );
        assert_eq!(second.cache_hit, CacheHit::Process);
        assert_eq!(first.cache_key, second.cache_key);
        assert_eq!(first.compiled_operations, second.compiled_operations);
        assert_eq!(first.eligible_operations, second.eligible_operations);
        let cached = SonoGccProgram::compile_if_process_cached(&nodes)
            .unwrap()
            .unwrap();
        let cached_again = SonoGccProgram::compile_if_process_cached(&nodes)
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&cached.program, &cached_again.program));
        assert_eq!(
            cached.program.operation_counts.get(),
            cached_again.program.operation_counts.get()
        );
    }

    #[test]
    fn constants_are_encoded_by_exact_float_bits() {
        let value = -0.0_f64;
        let source = format!("f64::from_bits(0x{:016x})", value.to_bits());
        assert!(source.contains("8000000000000000"));
    }

    #[cfg(windows)]
    #[test]
    fn native_regions_and_vm_cuts_match_watch_vm_over_adversarial_numbers() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let mut operations = [
            "Add",
            "Multiply",
            "Min",
            "Max",
            "Rem",
            "Subtract",
            "Divide",
            "Power",
            "Clamp",
            "Lerp",
            "LerpClamped",
            "Unlerp",
            "UnlerpClamped",
            "Remap",
            "RemapClamped",
            "Equal",
            "NotEqual",
            "Greater",
            "GreaterOr",
            "Less",
            "LessOr",
            "Arctan2",
            "Abs",
            "Arctan",
            "Ceil",
            "Cos",
            "Floor",
            "Log",
            "Negate",
            "Not",
            "Round",
            "Sin",
            "Trunc",
            "Frac",
            "Sign",
            "Radian",
            "Degree",
            "Arcsin",
            "Arccos",
            "Tan",
            "Cosh",
            "Sinh",
            "Tanh",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        for direction in ["In", "Out", "InOut", "OutIn"] {
            for family in [
                "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back",
            ] {
                operations.push(format!("Ease{direction}{family}"));
            }
        }
        let variadic = ["Add", "Multiply", "Rem", "Subtract", "Divide", "Power"];
        let binary = [
            "Min",
            "Max",
            "Equal",
            "NotEqual",
            "Greater",
            "GreaterOr",
            "Less",
            "LessOr",
            "Arctan2",
        ];
        let ternary = ["Clamp", "Lerp", "LerpClamped", "Unlerp", "UnlerpClamped"];
        let remap = ["Remap", "RemapClamped"];
        let mut nodes = Vec::new();
        let mut inputs = Vec::new();
        for slot in 0..5 {
            let block = append_node(&mut nodes, json!({"value": 7777}));
            let index = append_node(&mut nodes, json!({"value": slot}));
            inputs.push(append_node(
                &mut nodes,
                json!({"func":"Get", "args":[block,index]}),
            ));
        }
        let mut roots = Vec::new();
        for operation in &operations {
            let count = if variadic.contains(&operation.as_str()) {
                4
            } else if remap.contains(&operation.as_str()) {
                5
            } else if ternary.contains(&operation.as_str()) {
                3
            } else if binary.contains(&operation.as_str()) {
                2
            } else {
                1
            };
            let args = inputs.iter().take(count).copied().collect::<Vec<_>>();
            let operation_node = append_node(&mut nodes, json!({"func":operation, "args":args}));
            let mut root = operation_node;
            for _ in 0..4 {
                root = append_node(&mut nodes, json!({"func":"Negate", "args":[root]}));
            }
            roots.push((operation.clone(), operation_node, root));
        }
        // Keep this differential run independent of a previous DLL cached for
        // the same synthetic graph, so it always exercises fresh compilation.
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos() as f64;
        append_node(&mut nodes, json!({"value":nonce}));

        let (program, compile_time, cache_hit) = SonoGccProgram::compile_cached(&nodes).unwrap();
        assert!(compile_time > Duration::ZERO);
        assert!(!cache_hit);
        let (cached, _, cache_hit) = SonoGccProgram::compile_cached(&nodes).unwrap();
        assert!(cache_hit);
        assert!(Arc::ptr_eq(&program, &cached));
        assert_eq!(program.region_count(), roots.len());
        for (operation, operation_node, root) in &roots {
            let region = program
                .region(*root)
                .expect("the final Negates form a native region");
            let direct_native = !is_vm_cut(&nodes, *operation_node, &nodes[*operation_node]);
            assert_eq!(
                region.compiled_nodes.contains(operation_node),
                direct_native,
                "{operation} must use its declared native or WatchVm path"
            );
        }
        let mut cases = vec![
            [0.0, -0.0, 1.5, -2.25, 0.0],
            [1.0, 0.5, -1.0, 2.0, -0.0],
            [f64::MIN_POSITIVE, f64::MAX / 2.0, 1.0, 3.0, f64::MIN],
            [f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0, f64::MAX],
            [
                f64::from_bits(0x7ff8_0000_0000_0042),
                f64::from_bits(0x7ff8_0000_0000_0001),
                0.0,
                -0.0,
                f64::NEG_INFINITY,
            ],
            [
                f64::from_bits(0xfff8_0000_0000_1234),
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::from_bits(0x7ff8_0000_0000_00a5),
                -3.0,
            ],
            [9.75, -3.5, 2.0, 0.5, f64::EPSILON],
            [2.0, 4.0, -8.0, 3.0, f64::MAX],
            [
                f64::from_bits(1),
                f64::from_bits(0x8000_0000_0000_0001),
                -1.0,
                1.0,
                0.0,
            ],
        ];
        // Reproducibly spread finite inputs across signs and exponents without
        // depending on a random-number crate or host seed.
        let mut state = 0x6a09_e667_f3bc_c909_u64;
        for _ in 0..128 {
            let mut case = [0.0; 5];
            for value in &mut case {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let sign = if state & 1 == 0 { 1.0 } else { -1.0 };
                let exponent = ((state >> 1) % 120) as i32 - 60;
                let mantissa = ((state >> 17) as u32 as f64) / (u32::MAX as f64);
                *value = sign * (0.25 + mantissa) * 2.0_f64.powi(exponent);
            }
            cases.push(case);
        }
        for case in cases {
            let mut memory = crate::runtime::Memory::new();
            for (slot, value) in case.into_iter().enumerate() {
                memory.set(7777, slot, value);
            }
            for (operation, _, root) in &roots {
                let mut vm = crate::runtime::WatchVm::new(&nodes);
                vm.memory = memory.clone();
                let expected = vm.execute(*root);
                let expected_evaluations = vm.evaluation_count();
                let expected_counts = vm.function_counts.clone();

                let mut gcc = crate::runtime::WatchVm::new(&nodes);
                gcc.memory = memory.clone();
                gcc.set_sono_gcc_program(Some(program.clone()));
                let actual = gcc.execute(*root);
                // Sonolus exposes numeric behavior, not NaN payload encodings.
                // Different native math libraries may retain or canonicalize
                // a NaN's payload/sign, so compare NaNs by class while keeping
                // exact-bit checks for every other result (including signed 0).
                let values_match = match (&expected, &actual) {
                    (Ok(actual), Ok(expected)) => {
                        (actual.is_nan() && expected.is_nan())
                            || actual.to_bits() == expected.to_bits()
                    }
                    (Err(expected), Err(actual)) => {
                        expected.root_cause().to_string() == actual.root_cause().to_string()
                    }
                    _ => false,
                };
                assert!(
                    values_match,
                    "{operation} mismatch for inputs {case:?}: VM={expected:?}, GCC={actual:?}"
                );
                assert_eq!(
                    gcc.sono_gcc_regions_executed(),
                    1,
                    "{operation} must execute its compiled Sono-GCC region for {case:?}"
                );
                if expected.is_ok() {
                    assert_eq!(
                        gcc.evaluation_count(),
                        expected_evaluations,
                        "{operation} evaluation accounting for {case:?}"
                    );
                    assert_eq!(
                        gcc.function_counts, expected_counts,
                        "{operation} function accounting for {case:?}"
                    );
                }
                for slot in 0..5 {
                    assert_eq!(
                        gcc.memory.get(7777, slot).to_bits(),
                        memory.get(7777, slot).to_bits()
                    );
                }
                assert_eq!(
                    gcc.display_list.sprites.len(),
                    vm.display_list.sprites.len()
                );
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn runtime_cuts_preserve_order_lazy_effects_memory_and_display_state() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":7777}, {"value":0}, {"value":4},
            {"func":"Set", "args":[0,1,2]},
            {"func":"Get", "args":[0,1]},
            {"value":7}, {"value":12.5}, {"func":"Play", "args":[5,6]},
            {"value":1}, {"value":2}, {"value":99}, {"value":0.5},
            {"func":"Play", "args":[10,11]}, {"func":"If", "args":[8,9,12]},
            {"value":1}, {"value":0}, {"value":0}, {"value":1},
            {"value":1}, {"value":1}, {"value":0}, {"value":1},
            {"value":0}, {"value":0}, {"value":1}, {"value":0},
            {"func":"Draw", "args":[14,15,16,17,18,19,20,21,22,23,24]},
            {"value":3}, {"value":8}, {"func":"Spawn", "args":[27,28]},
            {"func":"Add", "args":[3,4,7,13,26,29]},
            {"value":0}, {"func":"Add", "args":[30,31]}
        ]))
        .unwrap();
        let root = nodes.len() - 1;
        let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
        let region = program.region(root).expect("mixed native root is compiled");
        assert_eq!(region.cut_nodes, [3, 4, 7, 13, 26, 29]);

        let mut vm = crate::runtime::WatchVm::new(&nodes);
        vm.context.time = 42.0;
        let expected = vm.execute(root).unwrap();

        let mut gcc = crate::runtime::WatchVm::new(&nodes);
        gcc.context.time = 42.0;
        gcc.set_sono_gcc_program(Some(Arc::new(program)));
        let actual = gcc.execute(root).unwrap();

        assert_eq!(actual.to_bits(), expected.to_bits());
        assert_eq!(gcc.evaluation_count(), vm.evaluation_count());
        assert_eq!(gcc.function_counts, vm.function_counts);
        assert_eq!(
            gcc.memory.get(7777, 0).to_bits(),
            vm.memory.get(7777, 0).to_bits()
        );
        assert_eq!(gcc.audio_events, vm.audio_events);
        assert_eq!(gcc.spawn_queue, vm.spawn_queue);
        assert_eq!(gcc.display_list, vm.display_list);
        assert_eq!(
            gcc.audio_events.len(),
            1,
            "the inactive If branch must stay lazy"
        );
        assert_eq!(gcc.sono_gcc_regions_executed(), 1);
        assert_eq!(gcc.sono_gcc_vm_to_native_cut_calls(), 6);
        assert_eq!(gcc.sono_gcc_overflow_input_regions(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn native_region_overflow_inputs_match_watch_vm() {
        let mut nodes = Vec::new();
        let mut cuts = Vec::new();
        for slot in 0..10 {
            let block = append_node(&mut nodes, json!({"value":7777}));
            let index = append_node(&mut nodes, json!({"value":slot}));
            cuts.push(append_node(
                &mut nodes,
                json!({"func":"Get", "args":[block,index]}),
            ));
        }
        let sum = append_node(&mut nodes, json!({"func":"Add", "args":cuts}));
        let zero = append_node(&mut nodes, json!({"value":0}));
        let root = append_node(&mut nodes, json!({"func":"Add", "args":[sum,zero]}));
        let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
        assert_eq!(
            program.region(root).unwrap().cut_nodes.len(),
            INLINE_REGION_INPUTS + 2
        );

        let mut expected = crate::runtime::WatchVm::new(&nodes);
        let mut actual = crate::runtime::WatchVm::new(&nodes);
        for slot in 0..10 {
            let value = slot as f64 * 1.25 - 3.0;
            expected.memory.set(7777, slot, value);
            actual.memory.set(7777, slot, value);
        }
        let expected_result = expected.execute(root).unwrap();
        actual.set_sono_gcc_program(Some(Arc::new(program)));
        let actual_result = actual.execute(root).unwrap();
        assert_eq!(actual_result.to_bits(), expected_result.to_bits());
        assert_eq!(actual.evaluation_count(), expected.evaluation_count());
        assert_eq!(actual.function_counts, expected.function_counts);
        assert_eq!(actual.sono_gcc_overflow_input_regions(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn and_negative_zero_stays_on_the_interpreter_path() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":7777}, {"value":0}, {"func":"Get", "args":[0,1]},
            {"value":1}, {"func":"Get", "args":[0,3]},
            {"func":"Add", "args":[1,3]}, {"func":"Negate", "args":[5]},
            {"func":"Negate", "args":[6]}, {"func":"Negate", "args":[7]},
            {"func":"Negate", "args":[8]}, {"func":"And", "args":[2,4]}
        ]))
        .unwrap();
        let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
        assert!(program.region(9).is_some());
        assert!(program.region(10).is_none());
        let mut vm = crate::runtime::WatchVm::new(&nodes);
        vm.memory.set(7777, 0, -0.0);
        vm.memory.set(7777, 1, 1.0);
        let expected = vm.execute(10).unwrap();
        let mut gcc_mode = crate::runtime::WatchVm::new(&nodes);
        gcc_mode.memory = vm.memory.clone();
        gcc_mode.set_sono_gcc_program(Some(Arc::new(program)));
        assert_eq!(gcc_mode.execute(10).unwrap().to_bits(), expected.to_bits());
    }

    #[cfg(windows)]
    #[test]
    fn native_regions_read_special_and_out_of_range_memory_through_watch_vm() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":3000}, {"value":0}, {"func":"Get", "args":[0,1]},
            {"value":1000000}, {"func":"Get", "args":[0,3]},
            {"value":7777}, {"value":1000000}, {"func":"Get", "args":[5,6]},
            {"value":1004}, {"value":0}, {"func":"Get", "args":[8,9]},
            {"func":"Add", "args":[2,4,7,10]},
            {"func":"Negate", "args":[11]}, {"func":"Negate", "args":[12]},
            {"func":"Negate", "args":[13]}, {"func":"Negate", "args":[14]}
        ]))
        .unwrap();
        let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
        assert!(program.region(15).is_some());

        let mut vm = crate::runtime::WatchVm::new(&nodes);
        vm.context.engine_rom = Arc::new(vec![12.5]);
        *vm.context.runtime_background.write().unwrap() = [-0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let expected = vm.execute(15).unwrap();
        let expected_counts = vm.function_counts.clone();
        let expected_evaluations = vm.evaluation_count();

        let mut gcc_mode = crate::runtime::WatchVm::new(&nodes);
        gcc_mode.context.engine_rom = vm.context.engine_rom.clone();
        gcc_mode.context.runtime_background = vm.context.runtime_background.clone();
        gcc_mode.set_sono_gcc_program(Some(Arc::new(program)));
        let actual = gcc_mode.execute(15).unwrap();
        assert_eq!(actual.to_bits(), expected.to_bits());
        assert_eq!(gcc_mode.function_counts, expected_counts);
        assert_eq!(gcc_mode.evaluation_count(), expected_evaluations);
        assert_eq!(gcc_mode.sono_gcc_regions_executed(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn native_regions_use_watch_vm_for_dynamic_get_addresses() {
        let mut nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":7777}, {"value":0}, {"value":1},
            {"func":"Add", "args":[0,1]},
            {"func":"Add", "args":[1,2]},
            {"func":"Get", "args":[3,4]},
            {"value":2}, {"func":"Add", "args":[5,6]}
        ]))
        .unwrap();
        let root = append_node(&mut nodes, json!({"func":"Add", "args":[7,2]}));
        let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
        assert!(program.region(root).is_some());

        let mut vm = crate::runtime::WatchVm::new(&nodes);
        vm.memory.set(7777, 1, 4.25);
        let expected = vm.execute(root).unwrap();
        let expected_counts = vm.function_counts.clone();
        let expected_evaluations = vm.evaluation_count();

        let mut gcc = crate::runtime::WatchVm::new(&nodes);
        gcc.memory = vm.memory.clone();
        gcc.set_sono_gcc_program(Some(Arc::new(program)));
        let actual = gcc.execute(root).unwrap();
        assert_eq!(actual.to_bits(), expected.to_bits());
        assert_eq!(gcc.function_counts, expected_counts);
        assert_eq!(gcc.evaluation_count(), expected_evaluations);
        assert_eq!(gcc.sono_gcc_regions_executed(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn phase2_math_and_all_36_easings_match_authoritative_interpreter() {
        let mut nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":7777}, {"value":0}, {"func":"Get", "args":[0,1]}, // 2: x
            {"value":1}, {"func":"Get", "args":[0,3]},                  // 4: a
            {"value":2}, {"func":"Get", "args":[0,5]}                   // 6: b
        ]))
        .unwrap();
        // Build multi-node regions (each >= MIN_NATIVE_REGION_NODES) for every Phase 2 op
        // by feeding each result through Add(result, 0.0).
        let zero = append_node(&mut nodes, json!({"value":0.0}));
        let mut checks: Vec<(String, usize)> = Vec::new();
        let mut add_check = |label: String, expr_json: serde_json::Value| {
            let expr = append_node(&mut nodes, expr_json);
            let root = append_node(&mut nodes, json!({"func":"Add", "args":[expr, zero]}));
            checks.push((label, root));
        };

        add_check("Mod".into(), json!({"func":"Mod", "args":[2, 4]}));
        add_check("Clamp".into(), json!({"func":"Clamp", "args":[2, 4, 6]}));
        add_check("Lerp".into(), json!({"func":"Lerp", "args":[2, 4, 6]}));
        add_check(
            "LerpClamped".into(),
            json!({"func":"LerpClamped", "args":[2, 4, 6]}),
        );

        for direction in ["In", "Out", "InOut", "OutIn"] {
            for family in [
                "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
            ] {
                let name = format!("Ease{direction}{family}");
                add_check(name.clone(), json!({"func":name, "args":[2]}));
            }
        }
        assert_eq!(checks.len(), 40);

        let (program, _, _, _) = SonoGccProgram::compile(&nodes).unwrap();
        let program = Arc::new(program);
        for (label, root) in &checks {
            assert!(
                program.region(*root).is_some(),
                "expected native region for Phase 2 op {label}"
            );
        }

        let vectors: &[(f64, f64, f64)] = &[
            (0.0, 1.0, 0.5),
            (-0.0, 3.0, 0.25),
            (0.25, 2.0, -0.25),
            (0.5, 10.0, 1.25),
            (0.75, 10.0, 0.0),
            (1.0, 5.0, 1.0),
            (-0.25, 3.0, 0.5),
            (1.25, 3.0, 0.5),
            (-5.0, 3.0, 0.5),
            (5.0, 10.0, 0.0), // inverted Clamp bounds (a > b)
            (1.0, 0.0, 0.5),  // Mod div-by-zero -> NaN
            (f64::NAN, 1.0, 0.5),
            (f64::INFINITY, 2.0, 0.5),
            (f64::NEG_INFINITY, 2.0, 0.5),
            (f64::MIN_POSITIVE, 2.0, 0.5),
        ];

        for (label, root) in checks {
            for &(x, a, b) in vectors {
                let mut ref_vm = crate::runtime::WatchVm::new(&nodes);
                ref_vm.memory.set(7777, 0, x);
                ref_vm.memory.set(7777, 1, a);
                ref_vm.memory.set(7777, 2, b);
                let expected = ref_vm.execute(root).unwrap();

                let mut gcc_vm = crate::runtime::WatchVm::new(&nodes);
                gcc_vm.memory = ref_vm.memory.clone();
                gcc_vm.set_sono_gcc_program(Some(Arc::clone(&program)));
                let actual = gcc_vm.execute(root).unwrap();

                assert_eq!(
                    gcc_vm.evaluation_count(),
                    ref_vm.evaluation_count(),
                    "{label}({x}, {a}, {b}): eval count mismatch"
                );
                if expected.is_nan() {
                    assert!(
                        actual.is_nan(),
                        "{label}({x}, {a}, {b}): expected NaN, got {actual}"
                    );
                } else {
                    assert_eq!(
                        actual.to_bits(),
                        expected.to_bits(),
                        "{label}({x}, {a}, {b}): bit mismatch expected={expected} ({:#x}) actual={actual} ({:#x})",
                        expected.to_bits(),
                        actual.to_bits()
                    );
                }
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn watch_mem_view_flat_slabs_bounds_and_watch_single_rounding() {
        let mut temp = vec![0.0_f64; 8];
        let mut entity_mem = vec![0.0_f64; 4];
        let entity_data = vec![1.5_f64, 2.5_f64];
        let entity_info = vec![7.0_f64];
        let mut entity_shared = vec![0.0_f64; 2];
        let engine_rom = vec![42.0_f64];
        let mut view = WatchMemView {
            temp: temp.as_mut_ptr(),
            temp_len: temp.len(),
            entity_mem: entity_mem.as_mut_ptr(),
            entity_mem_len: entity_mem.len(),
            entity_mem_block: 4000,
            entity_data: entity_data.as_ptr(),
            entity_data_len: entity_data.len(),
            entity_info: entity_info.as_ptr(),
            entity_info_len: entity_info.len(),
            entity_shared: entity_shared.as_mut_ptr(),
            entity_shared_len: entity_shared.len(),
            entity_shared_writable: 1,
            engine_rom: engine_rom.as_ptr(),
            engine_rom_len: engine_rom.len(),
            ..Default::default()
        };
        unsafe {
            assert!(view.write(WATCH_TEMPORARY_MEMORY_BLOCK, 3, 1.0_f64 / 3.0));
            let expected = f64::from((1.0_f64 / 3.0) as f32);
            assert_eq!(
                view.read(WATCH_TEMPORARY_MEMORY_BLOCK, 3)
                    .unwrap()
                    .to_bits(),
                expected.to_bits()
            );
            assert_eq!(view.read(WATCH_TEMPORARY_MEMORY_BLOCK, 8), None);
            assert!(!view.write(WATCH_TEMPORARY_MEMORY_BLOCK, 8, 1.0));
            assert!(view.write(4000, 1, -0.0));
            assert_eq!(view.read(4000, 1).unwrap().to_bits(), (-0.0_f64).to_bits());
            assert_eq!(view.read(WATCH_ENTITY_DATA_ARRAY_BLOCK, 1), Some(2.5));
            assert!(!view.write(WATCH_ENTITY_DATA_ARRAY_BLOCK, 0, 9.0));
            assert_eq!(view.read(WATCH_ENTITY_INFO_ARRAY_BLOCK, 0), Some(7.0));
            assert_eq!(view.read(WATCH_ENGINE_ROM_BLOCK, 0), Some(42.0));
            assert!(view.write(WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK, 0, 12.25));
            assert_eq!(
                view.read(WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK, 0),
                Some(12.25)
            );
            view.entity_shared_writable = 0;
            assert!(!view.write(WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK, 0, 99.0));
            assert_eq!(view.read(9999, 0), None);
        }
    }

    #[cfg(windows)]
    #[test]
    fn single_table_export_and_cfg_lowering_emit_valid_abi_v5() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"value": 1.0},
            {"func": "Set", "args": [0, 1, 2]},
            {"func": "Get", "args": [0, 1]},
            {"value": 3.0},
            {"func": "Less", "args": [4, 5]},
            {"func": "While", "args": [6, 3]},
            {"func": "Block", "args": [7]},
            {"func": "Execute", "args": [8, 4]}
        ]))
        .unwrap();
        let src = emit_cfg_callback_source(&nodes, 9, "sono_cb_test").unwrap();
        assert!(src.contains("pub unsafe extern \"C\" fn sono_cb_test"));
        assert!(src.contains("watch_read(ctx, "));
        assert!(src.contains("watch_write(ctx, "));
        assert!(src.contains("ctx.evaluations += "));
        assert!(src.contains("ctx.break_target"));

        // Verify compile_source emits both #[no_mangle] table accessors.
        let multi: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 2.0}, {"func": "Add", "args": [0, 1]},
            {"value": 3.0}, {"func": "Add", "args": [2, 3]},
            {"value": 4.0}, {"value": 5.0}, {"func": "Multiply", "args": [5, 6]},
            {"value": 6.0}, {"func": "Multiply", "args": [7, 8]},
            {"func": "Add", "args": [4, 9]},
            {"value": 7.0}, {"value": 8.0}, {"func": "Add", "args": [11, 12]},
            {"value": 9.0}, {"func": "Multiply", "args": [13, 14]}
        ]))
        .unwrap();
        let (units, dll_src) = compile_source(&multi).unwrap();
        assert!(units.len() >= 2);
        assert_eq!(dll_src.matches("#[no_mangle]").count(), 2);
        assert!(dll_src.contains("pub unsafe extern \"C\" fn sono_get_table"));
        assert!(dll_src.contains("pub unsafe extern \"C\" fn sono_get_callback_table"));
        assert!(dll_src.contains("#[inline(always)]\nfn watch_single"));
    }

    #[cfg(windows)]
    #[test]
    fn engine_rom_hoisting_and_batch_callback_source_preserve_order() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 3000.0},           // 0: ENGINE_ROM_BLOCK
            {"value": 4.0},              // 1: const slot 4
            {"func": "Get", "args": [0, 1]}, // 2: hoistable
            {"value": 10000.0},          // 3: temp block
            {"value": 0.0},              // 4: dynamic slot source
            {"func": "Get", "args": [3, 4]}, // 5: temp read (not hoisted)
            {"func": "Get", "args": [0, 5]}, // 6: dynamic ROM slot (not hoisted)
            {"func": "Execute", "args": [2, 6]}
        ]))
        .unwrap();
        let hoisted = hoist_engine_rom_reads(&nodes);
        assert_eq!(hoisted, vec![(2, 4)]);

        let batch_src =
            emit_batch_callback_source(&nodes, 7, "sono_cb_item", "sono_run_batch").unwrap();
        assert!(batch_src.contains("pub unsafe extern \"C\" fn sono_run_batch"));
        assert!(batch_src.contains("for idx in 0..count"));
        assert!(batch_src.contains("sono_cb_item(ctxs.add(idx), outs.add(idx))"));
        assert!(batch_src.contains("if status != 0 { return status; }"));
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_compilation_reports_safe_interpreter_fallback() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":1}, {"value":2}, {"func":"Add", "args":[0,1]}
        ]))
        .unwrap();
        assert!(SonoGccProgram::compile(&nodes)
            .err()
            .is_some_and(|error| error.to_string().contains("only on Windows")));
    }
}
