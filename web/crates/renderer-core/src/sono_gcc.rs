//! Browser build adapter for the desktop-only Sono-GCC native compiler.
//!
//! The Watch interpreter is the production fallback and a consistency reference,
//! not a semantic authority. Compiled native regions are
//! unavailable in this portable crate and are never replaced with simulated
//! results.

use crate::watch::EngineNode;
use anyhow::{bail, Result};
use std::time::Duration;

pub const NATIVE_FUNCTION_COUNT: usize = 80;
pub const REGION_SIZE_BUCKET_COUNT: usize = 8;
pub const INLINE_REGION_INPUTS: usize = 8;
pub const MIN_NATIVE_REGION_NODES: usize = 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WatchExecutionMode {
    #[default]
    Interpreter,
    SonoGcc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum CacheHit {
    None,
    Process,
    Persistent,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompileTimings {
    pub cache_lookup: Duration,
    pub compilation: Duration,
    pub native_load: Duration,
    pub graph_identity: Duration,
    pub disk_validation: Duration,
    pub metadata_reconstruction: Duration,
    pub cache_write: Duration,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RegionMetrics {
    pub evaluations: usize,
    pub compiled_evaluations: usize,
    pub max_depth: usize,
}

pub(crate) type NativeCallback = unsafe extern "C" fn(*mut WatchHostCtx, *mut f64) -> i32;

#[repr(C)]
#[derive(Clone, Copy, Default)]
#[allow(dead_code)]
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
    pub break_target: usize,
    pub break_value: f64,
    pub block_depth: usize,
    pub host_ptr: *mut core::ffi::c_void,
}

pub struct CompiledRegion {
    pub compiled_nodes: Vec<usize>,
    pub cut_nodes: Vec<usize>,
    pub cut_depths: Vec<usize>,
    pub metrics: RegionMetrics,
    pub function_counts: Vec<(u8, u64)>,
    pub function_dispatch_count: u64,
}

impl CompiledRegion {
    pub(crate) fn run(&self, _inputs: &[f64]) -> f64 {
        unreachable!("native Watch regions are disabled in renderer-core")
    }

    pub(crate) fn size_bucket(&self) -> usize {
        0
    }

    pub(crate) fn is_profitable_vs_eval_compiled(&self) -> bool {
        false
    }
}

pub struct SonoGccProgram;

impl SonoGccProgram {
    pub(crate) fn callback_count(&self) -> usize {
        0
    }

    pub(crate) fn region(&self, _node: usize) -> Option<std::sync::Arc<CompiledRegion>> {
        None
    }

    pub(crate) fn region_ref(&self, _node: usize) -> Option<&CompiledRegion> {
        None
    }

    pub(crate) fn has_region(&self, _node: usize) -> bool {
        false
    }

    #[allow(dead_code)]
    pub(crate) fn callback(&self, _node: usize) -> Option<NativeCallback> {
        None
    }

    pub(crate) fn compile_cached_detailed_with_progress<F>(
        _watch: &crate::watch::WatchData,
        _on_compile_start: F,
    ) -> Result<SonoGccCompileResult>
    where
        F: FnOnce() + Send,
    {
        bail!("Sono-GCC native compilation is unsupported in renderer-core")
    }

    pub(crate) fn cache_key(_watch: &crate::watch::WatchData) -> Result<String> {
        bail!("Sono-GCC process cache is unsupported in renderer-core")
    }

    pub(crate) fn compile_if_process_cached(
        _watch: &crate::watch::WatchData,
    ) -> Result<Option<SonoGccCompileResult>> {
        bail!("Sono-GCC process cache is unsupported in renderer-core")
    }
}

/// Nothing is ever pending here: there is no native compiler.
pub(crate) enum PendingProgram {
    Precompiling(String),
}

impl PendingProgram {
    pub(crate) fn start(_watch: &crate::watch::WatchData) -> Result<Self> {
        bail!("Sono-GCC native compilation is unsupported in renderer-core")
    }

    pub(crate) fn poll(&self) -> Option<Result<SonoGccCompileResult, String>> {
        let Self::Precompiling(_) = self;
        None
    }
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

pub(crate) fn native_function_name(_index: usize) -> &'static str {
    ""
}

#[allow(dead_code)]
pub fn inspect_operation_coverage(nodes: &[EngineNode]) -> Vec<bool> {
    vec![false; nodes.len()]
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn precompile_with_progress<F>(
    _watch: &crate::watch::WatchData,
    _on_compile_start: F,
) -> Result<()>
where
    F: FnOnce() + Send,
{
    bail!("Sono-GCC native compilation is unsupported in renderer-core")
}

#[cfg(test)]
mod tests {
    #[test]
    fn browser_core_does_not_claim_native_sono_gcc_support() {
        let watch = serde_json::from_str(r#"{"nodes":[],"archetypes":[]}"#).unwrap();
        let error = super::precompile_with_progress(&watch, || {}).unwrap_err();
        assert!(error.to_string().contains("unsupported in renderer-core"));
    }
}
