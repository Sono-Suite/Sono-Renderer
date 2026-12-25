//! Browser build adapter for the desktop-only Sono-GCC native compiler.
//!
//! The Watch interpreter remains authoritative. Compiled native regions are
//! unavailable in this portable crate and are never replaced with simulated
//! results.

use crate::watch::EngineNode;
use anyhow::{bail, Result};
use std::time::Duration;

pub const NATIVE_FUNCTION_COUNT: usize = 41;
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
}

pub struct SonoGccProgram;

impl SonoGccProgram {
    pub(crate) fn region_count(&self) -> usize {
        0
    }

    pub(crate) fn region(&self, _node: usize) -> Option<std::sync::Arc<CompiledRegion>> {
        None
    }

    pub(crate) fn region_ref(&self, _node: usize) -> Option<&CompiledRegion> {
        None
    }

    pub(crate) fn compile_cached_detailed_with_progress<F>(
        _nodes: &[EngineNode],
        _on_compile_start: F,
    ) -> Result<SonoGccCompileResult>
    where
        F: FnOnce() + Send,
    {
        bail!("Sono-GCC native compilation is unsupported in renderer-core")
    }

    pub(crate) fn compile_if_process_cached(
        _nodes: &[EngineNode],
    ) -> Result<Option<SonoGccCompileResult>> {
        bail!("Sono-GCC process cache is unsupported in renderer-core")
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
pub fn precompile_with_progress<F>(_nodes: &[EngineNode], _on_compile_start: F) -> Result<()>
where
    F: FnOnce() + Send,
{
    bail!("Sono-GCC native compilation is unsupported in renderer-core")
}

#[cfg(test)]
mod tests {
    #[test]
    fn browser_core_does_not_claim_native_sono_gcc_support() {
        let error = super::precompile_with_progress(&[], || {}).unwrap_err();
        assert!(error.to_string().contains("unsupported in renderer-core"));
    }
}
