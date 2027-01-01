//! Phase 2 browser-native Watch-to-WASM JIT compiler.
//!
//! Compiles eligible `EngineNode` subtrees and callbacks directly into a single
//! self-contained WebAssembly MVP binary (`f32` semantics matching
//! `watch_numeric.rs`). Zero external crates are used.

use crate::watch::{EngineNode, WatchData};
use serde::Serialize;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

const WASM_HEADER: [u8; 8] = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

const SEC_TYPE: u8 = 1;
const SEC_IMPORT: u8 = 2;
const SEC_FUNCTION: u8 = 3;
const SEC_GLOBAL: u8 = 6;
const SEC_EXPORT: u8 = 7;
const SEC_CODE: u8 = 10;

const VAL_I32: u8 = 0x7f;
const VAL_F32: u8 = 0x7d;

const FUNC_TYPE: u8 = 0x60;
const EXPORT_FUNC: u8 = 0x00;
const EXPORT_GLOBAL: u8 = 0x03;

const BLOCK_VOID: u8 = 0x40;
const BLOCK_F32: u8 = 0x7d;

// Watch memory block IDs (matching src/runtime.rs)
const BLOCK_ENGINE_ROM: i64 = 3000;
const BLOCK_ENTITY_MEMORY: i64 = 4000;
const BLOCK_ENTITY_DATA: i64 = 4001;
const BLOCK_ENTITY_SHARED_MEMORY: i64 = 4002;
const BLOCK_ENTITY_DATA_ARRAY: i64 = 4101;
const BLOCK_ENTITY_SHARED_MEMORY_ARRAY: i64 = 4102;
const BLOCK_TEMPORARY_MEMORY: i64 = 10000;

// Host function import indices (all under module "env", plus env.memory)
// Type 0: (f32) -> f32
// Type 1: (f32, f32) -> f32
// Type 2: (f32, f32, f32) -> f32
// Type 3: () -> i32
// Type 4: (f32, f32, f32, f32) -> f32
// Type 5: (f32, f32, f32, f32, f32) -> f32
const IMP_POW: u32 = 0; // (f32, f32) -> f32
const IMP_MEM_GET: u32 = 1; // (f32, f32) -> f32
const IMP_MEM_SET: u32 = 2; // (f32, f32, f32) -> f32
const IMP_MEM_GET_SHIFTED: u32 = 3; // (block, x, y, stride) -> f32
const IMP_MEM_SET_SHIFTED: u32 = 4; // (block, x, y, stride, value) -> f32
const IMP_SIN: u32 = 5; // (f32) -> f32
const IMP_COS: u32 = 6; // (f32) -> f32
const IMP_TAN: u32 = 7; // (f32) -> f32
const IMP_LOG: u32 = 8; // (f32) -> f32
const IMP_HOST_EVAL: u32 = 9; // (node_idx) -> f32  (host evaluates the whole node, arguments included)
const IMP_REM: u32 = 10; // (f32, f32) -> f32  (exact truncating remainder, sign follows lhs)

const IMP_HOST_DRAW: u32 = 11; // (node_idx, arg_count) -> f32  (argument values at draw_args_base)

const NUM_IMPORTS: u32 = 12;

// Global indices
// Global 0 is unused: results are returned through the context in memory.
const GLOBAL_EVALS: u32 = 1; // mut i32
const GLOBAL_EVAL_LIMIT: u32 = 2; // mut i32
const GLOBAL_STATUS: u32 = 3; // mut i32 (0 = ok, 2 = eval limit)

// Linear memory slab globals (mut i32: byte base offset, element count). The
// cells are f64, as the runtime stores them; compiled code works in f32.
// Defaults are 0 (disabled -> falls back cleanly to host_mem_get / host_mem_set).
const GLOBAL_SLAB_TEMP_BASE: u32 = 4;
const GLOBAL_SLAB_TEMP_LEN: u32 = 5;
const GLOBAL_SLAB_ENTITY_MEM_BASE: u32 = 6;
const GLOBAL_SLAB_ENTITY_MEM_LEN: u32 = 7;
const GLOBAL_SLAB_ENTITY_DATA_BASE: u32 = 8;
const GLOBAL_SLAB_ENTITY_DATA_LEN: u32 = 9;
const GLOBAL_SLAB_ENTITY_SHARED_BASE: u32 = 10;
const GLOBAL_SLAB_ENTITY_SHARED_LEN: u32 = 11;
const GLOBAL_SLAB_ROM_BASE: u32 = 12;
const GLOBAL_SLAB_ROM_LEN: u32 = 13;
const GLOBAL_SLAB_OWN_DATA_BASE: u32 = 14;
const GLOBAL_SLAB_OWN_DATA_LEN: u32 = 15;
const GLOBAL_SLAB_OWN_SHARED_BASE: u32 = 16;
const GLOBAL_SLAB_OWN_SHARED_LEN: u32 = 17;
// Byte address of the 14 f32 cells that carry Draw arguments to the host.
const GLOBAL_DRAW_ARGS_BASE: u32 = 18;

const SLAB_GLOBALS: &[(i64, &str, &str, u32, u32, bool)] = &[
    (
        BLOCK_TEMPORARY_MEMORY,
        "slab_temp_base",
        "slab_temp_len",
        GLOBAL_SLAB_TEMP_BASE,
        GLOBAL_SLAB_TEMP_LEN,
        true,
    ),
    (
        BLOCK_ENTITY_MEMORY,
        "slab_entity_mem_base",
        "slab_entity_mem_len",
        GLOBAL_SLAB_ENTITY_MEM_BASE,
        GLOBAL_SLAB_ENTITY_MEM_LEN,
        true,
    ),
    (
        BLOCK_ENTITY_DATA_ARRAY,
        "slab_entity_data_base",
        "slab_entity_data_len",
        GLOBAL_SLAB_ENTITY_DATA_BASE,
        GLOBAL_SLAB_ENTITY_DATA_LEN,
        false,
    ),
    (
        BLOCK_ENTITY_SHARED_MEMORY_ARRAY,
        "slab_entity_shared_base",
        "slab_entity_shared_len",
        GLOBAL_SLAB_ENTITY_SHARED_BASE,
        GLOBAL_SLAB_ENTITY_SHARED_LEN,
        false,
    ),
    (
        BLOCK_ENGINE_ROM,
        "slab_rom_base",
        "slab_rom_len",
        GLOBAL_SLAB_ROM_BASE,
        GLOBAL_SLAB_ROM_LEN,
        false,
    ),
    // The current entity's part of the shared entity arrays.
    (
        BLOCK_ENTITY_DATA,
        "slab_own_data_base",
        "slab_own_data_len",
        GLOBAL_SLAB_OWN_DATA_BASE,
        GLOBAL_SLAB_OWN_DATA_LEN,
        false,
    ),
    (
        BLOCK_ENTITY_SHARED_MEMORY,
        "slab_own_shared_base",
        "slab_own_shared_len",
        GLOBAL_SLAB_OWN_SHARED_BASE,
        GLOBAL_SLAB_OWN_SHARED_LEN,
        false,
    ),
];

// Return status codes for exported cb_<node>() -> i32
pub const STATUS_OK: i32 = 0;
pub const STATUS_BAIL: i32 = 1;
pub const STATUS_EVAL_LIMIT: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileMode {
    /// Only pure scalar/control-flow/memory callbacks (no Draw/Play/Spawn/BeatToTime).
    PureCompute,
    /// Also hand `Draw` to the host as values, and every operation without a
    /// compiled form to the host as a whole node.
    WithHostImports,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompiledEntry {
    pub name: String,
    pub node_index: usize,
    pub export_name: String,
    pub fully_compiled: bool,
    pub unsupported_op: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CompileReport {
    pub total_callbacks: usize,
    pub compiled_callbacks: usize,
    pub fallback_callbacks: usize,
    pub total_nodes_in_callbacks: usize,
    pub compiled_nodes: usize,
    pub unsupported_ops: BTreeMap<String, usize>,
    pub entries: Vec<CompiledEntry>,
    pub wasm_bytes_len: usize,
}

#[derive(Debug, Clone)]
pub struct CompiledWasmModule {
    pub wasm_bytes: Vec<u8>,
    pub report: CompileReport,
}

/// Which nodes have a compiled form of their own (literals do not count). The
/// others are handed to the host as whole nodes.
pub fn nodes_with_compiled_form(nodes: &[EngineNode]) -> Vec<bool> {
    let helpers = BTreeMap::new();
    let mut cache: BTreeMap<(&str, usize), bool> = BTreeMap::new();
    nodes
        .iter()
        .map(|node| {
            let Some(name) = node.func.as_deref() else {
                return false;
            };
            *cache.entry((name, node.args.len())).or_insert_with(|| {
                // The same operation over constant arguments.
                let mut probe: Vec<EngineNode> =
                    (0..node.args.len()).map(|_| literal_node(1.0)).collect();
                let root = probe.len();
                probe.push(EngineNode {
                    func: Some(name.to_owned()),
                    args: (0..root).map(Value::from).collect(),
                    value: None,
                    extra: Default::default(),
                });
                let mut compiler = FuncCompiler::new(
                    &probe,
                    CompileMode::WithHostImports,
                    &helpers,
                    false,
                    Some(root),
                );
                compiler.emit_expr(root).is_ok() && !compiler.used_host_eval
            })
        })
        .collect()
}

fn literal_node(value: f64) -> EngineNode {
    EngineNode {
        func: None,
        args: Vec::new(),
        value: Some(Value::from(value)),
        extra: Default::default(),
    }
}

/// Every node reachable from `roots`.
pub fn reachable_nodes(nodes: &[EngineNode], roots: &[usize]) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut open: Vec<usize> = roots.to_vec();
    while let Some(index) = open.pop() {
        if index < nodes.len() && seen.insert(index) {
            open.extend(nodes[index].args.iter().filter_map(node_arg_index));
        }
    }
    seen
}

/// The callbacks of an engine, each entry node once.
pub fn callback_targets(watch: &WatchData) -> Vec<(String, usize)> {
    let mut targets: Vec<(String, usize)> = Vec::new();
    let mut seen_nodes = BTreeSet::new();

    for arch in &watch.archetypes {
        for (stage, opt) in [
            ("preprocess", &arch.preprocess),
            ("spawnTime", &arch.spawn_time),
            ("despawnTime", &arch.despawn_time),
            ("initialize", &arch.initialize),
            ("updateSequential", &arch.update_sequential),
            ("updateParallel", &arch.update_parallel),
            ("terminate", &arch.terminate),
        ] {
            if let Some(node_idx) = callback_index(opt.as_ref()) {
                if node_idx < watch.nodes.len() && seen_nodes.insert(node_idx) {
                    targets.push((format!("{}.{stage}", arch.name), node_idx));
                }
            }
        }
    }

    targets
}

/// Compile all eligible Watch callbacks into a single WebAssembly MVP module.
///
/// Defense-in-depth: callers must only invoke this JIT in
/// [`crate::experimental_vm::RuntimeMode::Strict`].
pub fn compile_watch_callbacks(watch: &WatchData) -> CompiledWasmModule {
    compile_watch_callbacks_with_mode(watch, CompileMode::PureCompute)
}

/// Compile Watch callbacks only when `runtime_mode` permits the WASM JIT
/// (strict Sonolus 1.1.5 Watch mode only).
pub fn compile_watch_callbacks_for_runtime_mode(
    watch: &WatchData,
    mode: CompileMode,
    runtime_mode: crate::experimental_vm::RuntimeMode,
) -> Option<CompiledWasmModule> {
    if !runtime_mode.allows_wasm_jit() {
        return None;
    }
    Some(compile_watch_callbacks_with_mode(watch, mode))
}

/// Compile all eligible Watch callbacks with explicit compile mode.
///
/// Defense-in-depth: callers must only invoke this JIT in
/// [`crate::experimental_vm::RuntimeMode::Strict`].
pub fn compile_watch_callbacks_with_mode(
    watch: &WatchData,
    mode: CompileMode,
) -> CompiledWasmModule {
    compile_targets(&watch.nodes, &callback_targets(watch), mode)
}

/// Compile a single root node into a standalone WebAssembly MVP module.
pub fn compile_single_node(nodes: &[EngineNode], root: usize) -> CompiledWasmModule {
    let targets = if root < nodes.len() {
        vec![(format!("node_{root}"), root)]
    } else {
        Vec::new()
    };
    compile_targets(nodes, &targets, CompileMode::PureCompute)
}

const OUTLINE_MIN_SUBTREE_SIZE: usize = 4;
const OUTLINE_LARGE_SUBTREE_SIZE: usize = 48;

fn analyze_outline_candidates(nodes: &[EngineNode], targets: &[(String, usize)]) -> Vec<usize> {
    let target_roots: BTreeSet<usize> = targets.iter().map(|(_, r)| *r).collect();
    let mut visited: BTreeSet<usize> = BTreeSet::new();
    let mut in_degree: BTreeMap<usize, usize> = BTreeMap::new();
    let mut stack: Vec<usize> = targets.iter().map(|(_, r)| *r).collect();

    while let Some(idx) = stack.pop() {
        if idx >= nodes.len() || !visited.insert(idx) {
            continue;
        }
        for arg in &nodes[idx].args {
            if let Some(child) = node_arg_index(arg) {
                if child < nodes.len() {
                    *in_degree.entry(child).or_default() += 1;
                    if !visited.contains(&child) {
                        stack.push(child);
                    }
                }
            }
        }
    }

    // Memoized capped subtree size (avoids exponential DAG traversal).
    let mut size_memo: BTreeMap<usize, usize> = BTreeMap::new();
    fn subtree_size(
        nodes: &[EngineNode],
        idx: usize,
        memo: &mut BTreeMap<usize, usize>,
        active: &mut BTreeSet<usize>,
    ) -> usize {
        if idx >= nodes.len() {
            return 0;
        }
        if let Some(&s) = memo.get(&idx) {
            return s;
        }
        if !active.insert(idx) {
            return 1;
        }
        let mut total = 1usize;
        for arg in &nodes[idx].args {
            if let Some(child) = node_arg_index(arg) {
                total = total.saturating_add(subtree_size(nodes, child, memo, active));
                if total >= OUTLINE_LARGE_SUBTREE_SIZE {
                    break;
                }
            }
        }
        active.remove(&idx);
        memo.insert(idx, total);
        total
    }

    let mut active_sz = BTreeSet::new();
    let mut break_memo = BTreeMap::new();
    let mut active_br = BTreeSet::new();
    let mut candidates: Vec<usize> = Vec::new();
    for (&idx, &deg) in &in_degree {
        if target_roots.contains(&idx) {
            continue;
        }
        let sz = subtree_size(nodes, idx, &mut size_memo, &mut active_sz);
        let should_outline =
            (deg > 1 && sz >= OUTLINE_MIN_SUBTREE_SIZE) || sz >= OUTLINE_LARGE_SUBTREE_SIZE;
        if !should_outline {
            continue;
        }
        if has_escaping_break(nodes, idx, 0, &mut break_memo, &mut active_br) {
            continue;
        }
        candidates.push(idx);
    }
    // Every branch of a large dispatch becomes a function of its own.
    for &idx in &visited {
        let Some(args) = table_branches(&nodes[idx]) else {
            continue;
        };
        for child in args.iter().filter_map(node_arg_index) {
            if child < nodes.len()
                && !has_escaping_break(nodes, child, 0, &mut break_memo, &mut active_br)
            {
                candidates.push(child);
            }
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    candidates
}

pub fn compile_targets(
    nodes: &[EngineNode],
    targets: &[(String, usize)],
    mode: CompileMode,
) -> CompiledWasmModule {
    let mut report = CompileReport {
        total_callbacks: targets.len(),
        ..CompileReport::default()
    };

    // Pre-assign helper function indices only for shared nodes that actually compile.
    let raw_candidates = analyze_outline_candidates(nodes, targets);
    let mut valid_helpers: Vec<usize> = Vec::new();
    let empty_helpers = BTreeMap::new();
    for &idx in &raw_candidates {
        let mut probe = FuncCompiler::new(nodes, mode, &empty_helpers, true, Some(idx));
        if probe.compile_helper(idx).is_ok() {
            valid_helpers.push(idx);
        }
    }

    let mut helper_map: BTreeMap<usize, u32> = BTreeMap::new();
    let mut next_func_index = NUM_IMPORTS;

    let mut callback_bodies: Vec<(u32, String, u32, Vec<u8>)> = Vec::new();
    let mut compiled_target_count = 0usize;
    for (_, root) in targets {
        let mut c = FuncCompiler::new(nodes, mode, &empty_helpers, false, None);
        if c.compile_callback(*root).is_ok() {
            compiled_target_count += 1;
        }
    }
    let _ = compiled_target_count;

    // First pass: check which targets succeed with outlining enabled.
    // Assign func indices: callbacks first (type 3), then helpers (type 6).
    let mut pending_targets: Vec<(&String, usize)> = Vec::new();
    let mut temp_helper_map: BTreeMap<usize, u32> = BTreeMap::new();
    for &idx in &valid_helpers {
        temp_helper_map.insert(idx, 0); // dummy for probe
    }
    for (name, root) in targets {
        let mut reachable = BTreeSet::new();
        count_reachable(nodes, *root, &mut reachable, 0);
        report.total_nodes_in_callbacks += reachable.len();

        let mut probe = FuncCompiler::new(nodes, mode, &temp_helper_map, false, None);
        match probe.compile_callback(*root) {
            Ok(_) => {
                report.compiled_callbacks += 1;
                report.compiled_nodes += reachable.len();
                report.entries.push(CompiledEntry {
                    name: name.clone(),
                    node_index: *root,
                    export_name: format!("cb_{root}"),
                    fully_compiled: true,
                    unsupported_op: None,
                });
                pending_targets.push((name, *root));
            }
            Err(op) => {
                report.fallback_callbacks += 1;
                *report.unsupported_ops.entry(op.clone()).or_default() += 1;
                report.entries.push(CompiledEntry {
                    name: name.clone(),
                    node_index: *root,
                    export_name: format!("cb_{root}"),
                    fully_compiled: false,
                    unsupported_op: Some(op),
                });
            }
        }
    }

    // Reserve function indices for compiled callbacks first, then valid helpers.
    let cb_base = next_func_index;
    next_func_index += pending_targets.len() as u32;
    for &idx in &valid_helpers {
        helper_map.insert(idx, next_func_index);
        next_func_index += 1;
    }

    // The probes above added table entries too; keep only the final bodies'.
    ELEMENTS.with(|elements| elements.borrow_mut().clear());
    // Emit final callback bodies (with real helper function indices).
    for (i, (_, root)) in pending_targets.iter().enumerate() {
        let mut compiler = FuncCompiler::new(nodes, mode, &helper_map, false, None);
        let body = compiler
            .compile_callback(*root)
            .expect("probed callback must compile");
        callback_bodies.push((cb_base + i as u32, format!("cb_{root}"), 3, body));
    }

    // Emit final helper bodies (type 6: () -> f32).
    let mut all_bodies = callback_bodies;
    for &idx in &valid_helpers {
        let mut compiler = FuncCompiler::new(nodes, mode, &helper_map, true, Some(idx));
        let body = compiler
            .compile_helper(idx)
            .expect("probed helper must compile");
        all_bodies.push((helper_map[&idx], format!("fn_sub_{idx}"), 6, body));
    }

    let wasm_bytes = emit_module(&all_bodies);
    report.wasm_bytes_len = wasm_bytes.len();
    CompiledWasmModule { wasm_bytes, report }
}

fn callback_index(value: Option<&Value>) -> Option<usize> {
    let obj = value?.as_object()?;
    let idx = obj.get("index")?.as_u64()?;
    usize::try_from(idx).ok()
}

fn node_arg_index(value: &Value) -> Option<usize> {
    value.as_u64().and_then(|v| usize::try_from(v).ok())
}

fn count_reachable(nodes: &[EngineNode], idx: usize, seen: &mut BTreeSet<usize>, depth: usize) {
    if depth > 512 || idx >= nodes.len() || !seen.insert(idx) {
        return;
    }
    for arg in &nodes[idx].args {
        if let Some(child) = node_arg_index(arg) {
            count_reachable(nodes, child, seen, depth + 1);
        }
    }
}

// Check whether subtree contains a Break escaping above its own Block depth.
fn has_escaping_break(
    nodes: &[EngineNode],
    idx: usize,
    local_block_depth: usize,
    memo: &mut BTreeMap<(usize, usize), bool>,
    active: &mut BTreeSet<(usize, usize)>,
) -> bool {
    let Some(node) = nodes.get(idx) else {
        return false;
    };
    let key = (idx, local_block_depth);
    if let Some(&v) = memo.get(&key) {
        return v;
    }
    if !active.insert(key) {
        return false;
    }
    let func = node.func.as_deref().unwrap_or("");
    let escapes = if func == "Break" {
        let count = node
            .args
            .first()
            .and_then(node_arg_index)
            .and_then(|n| nodes.get(n))
            .and_then(|n| n.value.as_ref())
            .and_then(Value::as_f64);
        match count {
            Some(c) if c.is_finite() && c >= 1.0 && c.trunc() == c => {
                (c as usize) > local_block_depth
            }
            _ => true,
        }
    } else {
        let next_depth = if func == "Block" {
            local_block_depth + 1
        } else {
            local_block_depth
        };
        node.args.iter().any(|arg| {
            node_arg_index(arg)
                .is_some_and(|c| has_escaping_break(nodes, c, next_depth, memo, active))
        })
    };
    active.remove(&key);
    memo.insert(key, escapes);
    escapes
}

/// Whether the interpreter accepts this operand count for an operation that has
/// a compiled form. Anything else is left to the host, which reports it.
fn compiled_arity(func: &str, count: usize) -> bool {
    match func {
        "Negate" | "Abs" | "Ceil" | "Floor" | "Trunc" | "Round" | "Sin" | "Cos" | "Tan" | "Log"
        | "Sign" | "Frac" | "Not" | "Block" => count == 1,
        "Min" | "Max" | "Equal" | "NotEqual" | "Less" | "Greater" | "LessOr" | "GreaterOr"
        | "Get" | "Break" | "While" | "DoWhile" | "IncrementPre" | "IncrementPost"
        | "DecrementPre" | "DecrementPost" => count == 2,
        "Clamp" | "Lerp" | "LerpClamped" | "Unlerp" | "UnlerpClamped" | "If" | "Set" | "SetAdd"
        | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod" | "SetRem" | "SetPower" => {
            count == 3
        }
        "GetShifted"
        | "IncrementPreShifted"
        | "IncrementPostShifted"
        | "DecrementPreShifted"
        | "DecrementPostShifted" => count == 4,
        "Remap" | "RemapClamped" | "SetShifted" | "SetAddShifted" | "SetSubtractShifted"
        | "SetMultiplyShifted" | "SetDivideShifted" | "SetModShifted" | "SetRemShifted"
        | "SetPowerShifted" => count == 5,
        "Add" | "Subtract" | "Multiply" | "Divide" | "Power" | "Mod" | "Rem" | "And" | "Or"
        | "SwitchInteger" => count >= 1,
        "Switch" => count % 2 == 1,
        "SwitchWithDefault" => count >= 2 && count % 2 == 0,
        "SwitchIntegerWithDefault" => count >= 2,
        "Draw" => count >= 11,
        _ => true,
    }
}

/// Above this many branches, `JumpLoop` and `SwitchInteger` call each branch
/// through the function table: one function holding them all is too large for
/// the browser's optimising compiler.
const MAX_INLINE_BRANCHES: usize = 64;

// Function indices of the module's table, filled while bodies are emitted.
thread_local!(static ELEMENTS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) });

/// The branch arguments of a table dispatch, if `node` is one.
fn table_branches(node: &EngineNode) -> Option<&[Value]> {
    let args = match node.func.as_deref()? {
        "JumpLoop" => &node.args[..],
        "SwitchInteger" => node.args.get(1..)?,
        "SwitchIntegerWithDefault" => node.args.get(1..node.args.len().checked_sub(1)?)?,
        _ => return None,
    };
    (args.len() > MAX_INLINE_BRANCHES).then_some(args)
}

struct FuncCompiler<'a> {
    nodes: &'a [EngineNode],
    mode: CompileMode,
    helpers: &'a BTreeMap<usize, u32>,
    is_helper: bool,
    self_root: Option<usize>,
    code: Vec<u8>,
    next_f32_local: u32,
    /// Active breakable targets (`Block`, `While`, `DoWhile`; 1-indexed for `Break`).
    block_stack: Vec<(usize, u32)>,
    control_depth: usize,
    recursion_depth: usize,
    used_host_eval: bool,
}

impl<'a> FuncCompiler<'a> {
    fn new(
        nodes: &'a [EngineNode],
        mode: CompileMode,
        helpers: &'a BTreeMap<usize, u32>,
        is_helper: bool,
        self_root: Option<usize>,
    ) -> Self {
        Self {
            nodes,
            mode,
            helpers,
            is_helper,
            self_root,
            code: Vec::with_capacity(512),
            next_f32_local: 0,
            block_stack: Vec::new(),
            control_depth: 0,
            recursion_depth: 0,
            used_host_eval: false,
        }
    }

    fn alloc_f32_local(&mut self) -> u32 {
        let idx = self.next_f32_local;
        self.next_f32_local += 1;
        idx
    }

    fn finalize_body(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(self.code.len() + 16);
        if self.next_f32_local > 0 {
            write_u32_leb(&mut body, 1);
            write_u32_leb(&mut body, self.next_f32_local);
            body.push(VAL_F32);
        } else {
            write_u32_leb(&mut body, 0);
        }
        body.extend_from_slice(&self.code);
        body
    }

    fn compile_callback(&mut self, root: usize) -> Result<Vec<u8>, String> {
        // Each callback has its own status and evaluation budget.
        self.i32_const(STATUS_OK);
        self.op(0x24);
        write_u32_leb(&mut self.code, GLOBAL_STATUS);
        self.i32_const(0);
        self.op(0x24);
        write_u32_leb(&mut self.code, GLOBAL_EVALS);
        self.emit_eval_tick();

        self.emit_ctx();
        self.emit_expr(root)?;
        self.op(0x38); // f32.store result
        self.code.push(0x02);
        write_u32_leb(&mut self.code, 0);
        self.i32_const(STATUS_OK);
        self.op(0x0b); // end function
        Ok(self.finalize_body())
    }

    fn compile_helper(&mut self, root: usize) -> Result<Vec<u8>, String> {
        self.emit_eval_tick();
        self.emit_expr(root)?;
        self.op(0x0b); // end function (returns f32)
        Ok(self.finalize_body())
    }

    fn emit_ctx(&mut self) {
        self.op(0x23);
        write_u32_leb(&mut self.code, GLOBAL_SLAB_TEMP_BASE);
    }

    fn emit_slab_field(&mut self, global: u32) {
        self.emit_ctx();
        self.op(0x28); // i32.load
        self.code.push(0x02);
        write_u32_leb(&mut self.code, 8 + (global - GLOBAL_SLAB_TEMP_BASE) * 4);
    }

    fn emit_eval_tick(&mut self) {
        self.op(0x23);
        write_u32_leb(&mut self.code, GLOBAL_EVALS);
        self.i32_const(1);
        self.op(0x6a); // i32.add
        self.op(0x24);
        write_u32_leb(&mut self.code, GLOBAL_EVALS);

        self.op(0x23);
        write_u32_leb(&mut self.code, GLOBAL_EVALS);
        self.op(0x23);
        write_u32_leb(&mut self.code, GLOBAL_EVAL_LIMIT);
        self.op(0x4b); // i32.gt_u
        self.op(0x04); // if void
        self.code.push(BLOCK_VOID);
        self.i32_const(STATUS_EVAL_LIMIT);
        self.op(0x24);
        write_u32_leb(&mut self.code, GLOBAL_STATUS);
        if self.is_helper {
            self.f32_const(0.0);
        } else {
            self.i32_const(STATUS_EVAL_LIMIT);
        }
        self.op(0x0f); // return
        self.op(0x0b); // end if
    }

    fn emit_expr(&mut self, idx: usize) -> Result<(), String> {
        if self.self_root != Some(idx) {
            if let Some(&helper_func_idx) = self.helpers.get(&idx) {
                self.call(helper_func_idx);
                // Propagate eval-limit abort cleanly.
                self.op(0x23);
                write_u32_leb(&mut self.code, GLOBAL_STATUS);
                self.op(0x04); // if status != 0
                self.code.push(BLOCK_VOID);
                if self.is_helper {
                    self.f32_const(0.0);
                } else {
                    self.op(0x23);
                    write_u32_leb(&mut self.code, GLOBAL_STATUS);
                }
                self.op(0x0f); // return
                self.op(0x0b); // end if
                return Ok(());
            }
        }
        if self.recursion_depth > 512 {
            return Err("RecursionLimit".to_owned());
        }
        let node = self
            .nodes
            .get(idx)
            .ok_or_else(|| "InvalidNodeIndex".to_owned())?;
        self.recursion_depth += 1;
        let res = self.emit_node(idx, node);
        self.recursion_depth -= 1;
        res
    }

    fn emit_node(&mut self, node_idx: usize, node: &EngineNode) -> Result<(), String> {
        if let Some(value) = &node.value {
            let v = value
                .as_f64()
                .ok_or_else(|| "NonNumericLiteral".to_owned())?;
            self.f32_const(v as f32);
            return Ok(());
        }

        let func = node
            .func
            .as_deref()
            .ok_or_else(|| "MissingFunc".to_owned())?;

        if !compiled_arity(func, node.args.len()) {
            return self.emit_host(node_idx, node, func);
        }

        match func {
            "Add" => self.emit_variadic_fold(&node.args, 0.0, 0x92),
            "Subtract" => self.emit_variadic_fold(&node.args, 0.0, 0x93),
            "Multiply" => self.emit_variadic_fold(&node.args, 1.0, 0x94),
            "Divide" => self.emit_divide(&node.args),
            "Power" => self.emit_variadic_import(&node.args, 1.0, IMP_POW),
            "Mod" => self.emit_variadic_mod(&node.args),
            "Rem" => self.emit_variadic_rem(&node.args),

            "Negate" => self.emit_unary_op(&node.args, 0x8c),
            "Abs" => self.emit_unary_op(&node.args, 0x8b),
            "Ceil" => self.emit_unary_op(&node.args, 0x8d),
            "Floor" => self.emit_unary_op(&node.args, 0x8e),
            "Trunc" => self.emit_unary_op(&node.args, 0x8f),
            "Round" => self.emit_round(&node.args),
            "Sin" => self.emit_unary_import(&node.args, IMP_SIN),
            "Cos" => self.emit_unary_import(&node.args, IMP_COS),
            "Tan" => self.emit_unary_import(&node.args, IMP_TAN),
            "Log" => self.emit_unary_import(&node.args, IMP_LOG),
            "Sign" => self.emit_sign(&node.args),
            "Frac" => self.emit_frac(&node.args),

            "Min" => self.emit_min_max(&node.args, true),
            "Max" => self.emit_min_max(&node.args, false),

            "Clamp" => {
                let x = self.req_arg(&node.args, 0)?;
                let a = self.req_arg(&node.args, 1)?;
                let b = self.req_arg(&node.args, 2)?;
                self.emit_clamp(x, a, b)
            }
            "Lerp" => self.emit_lerp(&node.args, false),
            "LerpClamped" => self.emit_lerp(&node.args, true),
            "Unlerp" => self.emit_unlerp(&node.args, false),
            "UnlerpClamped" => self.emit_unlerp(&node.args, true),
            "Remap" => self.emit_remap(&node.args, false),
            "RemapClamped" => self.emit_remap(&node.args, true),

            "Equal" => self.emit_cmp(&node.args, 0x5b),
            "NotEqual" => self.emit_cmp(&node.args, 0x5c),
            "Less" => self.emit_cmp(&node.args, 0x5d),
            "Greater" => self.emit_cmp(&node.args, 0x5e),
            "LessOr" => self.emit_cmp(&node.args, 0x5f),
            "GreaterOr" => self.emit_cmp(&node.args, 0x60),

            "Not" => {
                let a = self.req_arg(&node.args, 0)?;
                self.emit_expr(a)?;
                self.f32_const(0.0);
                self.op(0x5b); // f32.eq
                self.op(0x04);
                self.code.push(BLOCK_F32);
                self.f32_const(1.0);
                self.op(0x05);
                self.f32_const(0.0);
                self.op(0x0b);
                Ok(())
            }
            "And" => self.emit_and(&node.args),
            "Or" => self.emit_or(&node.args),

            "Execute" => self.emit_execute(&node.args, false),
            "Execute0" => self.emit_execute(&node.args, true),

            "If" => self.emit_if(&node.args),
            "Switch" => self.emit_switch(&node.args, false),
            "SwitchWithDefault" => self.emit_switch(&node.args, true),
            "SwitchInteger" => self.emit_switch_integer(&node.args, false),
            "SwitchIntegerWithDefault" => self.emit_switch_integer(&node.args, true),
            "JumpLoop" => self.emit_jump_loop(&node.args),
            "While" => self.emit_while(&node.args, false),
            "DoWhile" => self.emit_while(&node.args, true),
            "Block" => self.emit_block(&node.args),
            "Break" => self.emit_break(&node.args),

            "Get" => {
                let id = self.req_arg(&node.args, 0)?;
                let idx = self.req_arg(&node.args, 1)?;
                self.emit_mem_get(id, idx)
            }
            "GetShifted" => self.emit_nary_import(&node.args, 4, IMP_MEM_GET_SHIFTED),
            "Set" => {
                let id = self.req_arg(&node.args, 0)?;
                let idx = self.req_arg(&node.args, 1)?;
                let val = self.req_arg(&node.args, 2)?;
                self.emit_mem_set(id, idx, val)
            }
            "SetShifted" => self.emit_nary_import(&node.args, 5, IMP_MEM_SET_SHIFTED),

            "SetAdd" => self.emit_compound_set(&node.args, false, CompoundOp::Add),
            "SetSubtract" => self.emit_compound_set(&node.args, false, CompoundOp::Sub),
            "SetMultiply" => self.emit_compound_set(&node.args, false, CompoundOp::Mul),
            "SetDivide" => self.emit_compound_set(&node.args, false, CompoundOp::Div),
            "SetMod" => self.emit_compound_set(&node.args, false, CompoundOp::Mod),
            "SetRem" => self.emit_compound_set(&node.args, false, CompoundOp::Rem),
            "SetPower" => self.emit_compound_set(&node.args, false, CompoundOp::Pow),

            "SetAddShifted" => self.emit_compound_set(&node.args, true, CompoundOp::Add),
            "SetSubtractShifted" => self.emit_compound_set(&node.args, true, CompoundOp::Sub),
            "SetMultiplyShifted" => self.emit_compound_set(&node.args, true, CompoundOp::Mul),
            "SetDivideShifted" => self.emit_compound_set(&node.args, true, CompoundOp::Div),
            "SetModShifted" => self.emit_compound_set(&node.args, true, CompoundOp::Mod),
            "SetRemShifted" => self.emit_compound_set(&node.args, true, CompoundOp::Rem),
            "SetPowerShifted" => self.emit_compound_set(&node.args, true, CompoundOp::Pow),

            "IncrementPre" => self.emit_inc_dec(&node.args, false, true, 1.0),
            "IncrementPost" => self.emit_inc_dec(&node.args, false, false, 1.0),
            "DecrementPre" => self.emit_inc_dec(&node.args, false, true, -1.0),
            "DecrementPost" => self.emit_inc_dec(&node.args, false, false, -1.0),
            "IncrementPreShifted" => self.emit_inc_dec(&node.args, true, true, 1.0),
            "IncrementPostShifted" => self.emit_inc_dec(&node.args, true, false, 1.0),
            "DecrementPreShifted" => self.emit_inc_dec(&node.args, true, true, -1.0),
            "DecrementPostShifted" => self.emit_inc_dec(&node.args, true, false, -1.0),

            other => self.emit_host(node_idx, node, other),
        }
    }

    /// Hand an operation without a compiled form to the host. `Draw` sends its
    /// values; anything else is left wholly to the host, so that each argument
    /// is evaluated exactly once.
    fn emit_host(&mut self, node_idx: usize, node: &EngineNode, func: &str) -> Result<(), String> {
        if self.mode != CompileMode::WithHostImports {
            return Err(func.to_owned());
        }
        if func == "Draw" && node.args.len() >= 11 {
            // Missing z2..z4 are 0 and operands after the 14th never run.
            let mut locals = Vec::with_capacity(14);
            for arg in node.args.iter().take(14) {
                let child = node_arg_index(arg).ok_or_else(|| "BadArg".to_owned())?;
                self.emit_expr(child)?;
                let local = self.alloc_f32_local();
                self.local_set(local);
                locals.push(local);
            }
            // Stored only once all are computed: an argument may itself draw.
            for slot in 0..14 {
                self.op(0x23);
                write_u32_leb(&mut self.code, GLOBAL_DRAW_ARGS_BASE);
                match locals.get(slot) {
                    Some(&local) => self.local_get(local),
                    None => self.f32_const(0.0),
                }
                self.op(0x38); // f32.store
                self.code.push(0x02); // align=4
                write_u32_leb(&mut self.code, slot as u32 * 4);
            }
            self.f32_const(node_idx as f32);
            self.f32_const(node.args.len() as f32);
            self.call(IMP_HOST_DRAW);
            return Ok(());
        }
        // A Break inside the host's node could not leave a compiled Block.
        if has_escaping_break(
            self.nodes,
            node_idx,
            0,
            &mut BTreeMap::new(),
            &mut BTreeSet::new(),
        ) {
            return Err(func.to_owned());
        }
        self.used_host_eval = true;
        self.f32_const(node_idx as f32);
        self.call(IMP_HOST_EVAL);
        Ok(())
    }

    fn emit_inc_dec(
        &mut self,
        args: &[Value],
        shifted: bool,
        is_pre: bool,
        delta: f32,
    ) -> Result<(), String> {
        let id = self.req_arg(args, 0)?;
        let idx = self.req_arg(args, 1)?;
        // Shifted forms carry (block, x, y, stride); plain forms (block, index).
        let shift = if shifted {
            Some((self.req_arg(args, 2)?, self.req_arg(args, 3)?))
        } else {
            None
        };
        let id_l = self.alloc_f32_local();
        let idx_l = self.alloc_f32_local();
        let shift_l = shift.map(|_| (self.alloc_f32_local(), self.alloc_f32_local()));
        let old_l = self.alloc_f32_local();
        let new_l = self.alloc_f32_local();

        self.emit_expr(id)?;
        self.local_set(id_l);
        self.emit_expr(idx)?;
        self.local_set(idx_l);
        if let (Some((y, s)), Some((yl, sl))) = (shift, shift_l) {
            self.emit_expr(y)?;
            self.local_set(yl);
            self.emit_expr(s)?;
            self.local_set(sl);
        }

        self.emit_load_cell(id_l, idx_l, shift_l);
        self.local_tee(old_l);
        self.f32_const(delta);
        self.op(0x92); // f32.add
        self.local_set(new_l);
        self.emit_store_cell(id_l, idx_l, shift_l, new_l);
        self.op(0x1a); // drop return value of set

        // Pre returns the value before the change, Post the value after it
        // (official Watch function pages: IncrementPre "Value before increment.").
        self.local_get(if is_pre { old_l } else { new_l });
        Ok(())
    }

    /// Push the current value of a memory cell (plain or shifted address).
    fn emit_load_cell(&mut self, id_l: u32, idx_l: u32, shift_l: Option<(u32, u32)>) {
        self.local_get(id_l);
        self.local_get(idx_l);
        match shift_l {
            Some((yl, sl)) => {
                self.local_get(yl);
                self.local_get(sl);
                self.call(IMP_MEM_GET_SHIFTED);
            }
            None => self.call(IMP_MEM_GET),
        }
    }

    /// Store a value into a memory cell (plain or shifted address); leaves the set result.
    fn emit_store_cell(
        &mut self,
        id_l: u32,
        idx_l: u32,
        shift_l: Option<(u32, u32)>,
        value_l: u32,
    ) {
        self.local_get(id_l);
        self.local_get(idx_l);
        match shift_l {
            Some((yl, sl)) => {
                self.local_get(yl);
                self.local_get(sl);
                self.local_get(value_l);
                self.call(IMP_MEM_SET_SHIFTED);
            }
            None => {
                self.local_get(value_l);
                self.call(IMP_MEM_SET);
            }
        }
    }

    fn emit_compound_set(
        &mut self,
        args: &[Value],
        shifted: bool,
        op: CompoundOp,
    ) -> Result<(), String> {
        let id = self.req_arg(args, 0)?;
        let idx = self.req_arg(args, 1)?;
        // Shifted forms carry (block, x, y, stride, value); plain forms (block, index, value).
        let shift = if shifted {
            Some((self.req_arg(args, 2)?, self.req_arg(args, 3)?))
        } else {
            None
        };
        let val = if shifted {
            self.req_arg(args, 4)?
        } else {
            self.req_arg(args, 2)?
        };
        let id_l = self.alloc_f32_local();
        let idx_l = self.alloc_f32_local();
        let shift_l = shift.map(|_| (self.alloc_f32_local(), self.alloc_f32_local()));
        let old_l = self.alloc_f32_local();
        let val_l = self.alloc_f32_local();
        let new_l = self.alloc_f32_local();

        self.emit_expr(id)?;
        self.local_set(id_l);
        self.emit_expr(idx)?;
        self.local_set(idx_l);
        if let (Some((y, s)), Some((yl, sl))) = (shift, shift_l) {
            self.emit_expr(y)?;
            self.local_set(yl);
            self.emit_expr(s)?;
            self.local_set(sl);
        }
        // Every operand runs before memory is read.
        self.emit_expr(val)?;
        self.local_set(val_l);
        self.emit_load_cell(id_l, idx_l, shift_l);
        self.local_set(old_l);

        match op {
            CompoundOp::Add => {
                self.local_get(old_l);
                self.local_get(val_l);
                self.op(0x92);
            }
            CompoundOp::Sub => {
                self.local_get(old_l);
                self.local_get(val_l);
                self.op(0x93);
            }
            CompoundOp::Mul => {
                self.local_get(old_l);
                self.local_get(val_l);
                self.op(0x94);
            }
            CompoundOp::Div => self.emit_div_locals(old_l, val_l),
            CompoundOp::Mod => self.emit_mod_locals(old_l, val_l),
            CompoundOp::Rem => self.emit_rem_locals(old_l, val_l),
            CompoundOp::Pow => {
                self.local_get(old_l);
                self.local_get(val_l);
                self.call(IMP_POW);
            }
        }
        self.local_set(new_l);
        self.emit_store_cell(id_l, idx_l, shift_l, new_l);
        Ok(())
    }

    fn emit_switch(&mut self, args: &[Value], has_default: bool) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(0.0);
            return Ok(());
        }
        let disc_idx = node_arg_index(&args[0]).ok_or_else(|| "BadArg".to_owned())?;
        let disc_l = self.alloc_f32_local();
        self.emit_expr(disc_idx)?;
        self.local_set(disc_l);

        let rest = &args[1..];
        let pairs = if has_default {
            rest.len().saturating_sub(1) / 2
        } else {
            rest.len() / 2
        };
        let mut depth = 0usize;
        for p in 0..pairs {
            let test_idx = node_arg_index(&rest[p * 2]).ok_or_else(|| "BadArg".to_owned())?;
            let cons_idx = node_arg_index(&rest[p * 2 + 1]).ok_or_else(|| "BadArg".to_owned())?;
            self.local_get(disc_l);
            self.emit_expr(test_idx)?;
            self.op(0x5b); // f32.eq
            self.op(0x04);
            self.code.push(BLOCK_F32);
            self.control_depth += 1;
            self.emit_expr(cons_idx)?;
            self.op(0x05); // else
            depth += 1;
        }
        if has_default && !rest.is_empty() {
            let def_idx =
                node_arg_index(rest.last().unwrap()).ok_or_else(|| "BadArg".to_owned())?;
            self.emit_expr(def_idx)?;
        } else {
            self.f32_const(0.0);
        }
        for _ in 0..depth {
            self.control_depth -= 1;
            self.op(0x0b); // end
        }
        Ok(())
    }

    fn emit_switch_integer(&mut self, args: &[Value], has_default: bool) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(0.0);
            return Ok(());
        }
        let disc_idx = node_arg_index(&args[0]).ok_or_else(|| "BadArg".to_owned())?;
        let disc_l = self.alloc_f32_local();
        self.emit_expr(disc_idx)?;
        self.local_set(disc_l);

        let branches = if has_default {
            if args.len() < 2 {
                return Err("BadSwitchIntegerWithDefault".to_owned());
            }
            &args[1..args.len() - 1]
        } else {
            &args[1..]
        };
        let default_node = has_default.then(|| args[args.len() - 1].clone());

        if branches.is_empty() {
            return match default_node.as_ref().and_then(node_arg_index) {
                Some(def_idx) => self.emit_expr(def_idx),
                None => {
                    self.f32_const(0.0);
                    Ok(())
                }
            };
        }

        let branches: Vec<usize> = branches
            .iter()
            .map(|arg| node_arg_index(arg).ok_or_else(|| "BadArg".to_owned()))
            .collect::<Result<_, _>>()?;
        let res_l = self.alloc_f32_local();
        let default = default_node.as_ref().and_then(node_arg_index);
        self.emit_jump_table(disc_l, res_l, &branches, Some(default))?;
        self.local_get(res_l);
        Ok(())
    }

    /// Run `branches[sel]` and leave its value in `res_l`, in constant time.
    /// With `default`, `sel` may be any number: a value that is not exactly a
    /// branch index runs the default node, or gives 0 without one. Without it,
    /// the caller guarantees `sel` is a valid index.
    fn emit_jump_table(
        &mut self,
        sel_l: u32,
        res_l: u32,
        branches: &[usize],
        default: Option<Option<usize>>,
    ) -> Result<(), String> {
        let count = branches.len();
        if count > MAX_INLINE_BRANCHES
            && branches.iter().all(|node| self.helpers.contains_key(node))
        {
            return self.emit_indirect_table(sel_l, res_l, branches, default);
        }
        // One block to leave, one for the default, then one per branch.
        self.op(0x02);
        self.code.push(BLOCK_VOID);
        self.op(0x02);
        self.code.push(BLOCK_VOID);
        for _ in 0..count {
            self.op(0x02);
            self.code.push(BLOCK_VOID);
        }
        self.control_depth += count + 2;
        if default.is_some() {
            // Not an exact index (NaN, fraction, negative, too large): default.
            self.local_get(sel_l);
            self.local_get(sel_l);
            self.op(0x8f); // f32.trunc
            self.op(0x5b); // f32.eq
            self.local_get(sel_l);
            self.f32_const(0.0);
            self.op(0x60); // f32.ge
            self.op(0x71); // i32.and
            self.local_get(sel_l);
            self.f32_const(count as f32);
            self.op(0x5d); // f32.lt
            self.op(0x71); // i32.and
            self.op(0x45); // i32.eqz
            self.op(0x0d); // br_if default
            write_u32_leb(&mut self.code, count as u32);
        }
        self.local_get(sel_l);
        self.op(0xa8); // i32.trunc_f32_s
        self.op(0x0e); // br_table
        write_u32_leb(&mut self.code, count as u32);
        for label in 0..count {
            write_u32_leb(&mut self.code, label as u32);
        }
        write_u32_leb(&mut self.code, count as u32);
        for (i, &branch) in branches.iter().enumerate() {
            self.op(0x0b); // end of this branch's label
            self.control_depth -= 1;
            self.emit_expr(branch)?;
            self.local_set(res_l);
            self.op(0x0c); // br leave
            write_u32_leb(&mut self.code, (count - i) as u32);
        }
        self.op(0x0b); // end of the default label
        self.control_depth -= 1;
        match default {
            Some(Some(node)) => self.emit_expr(node)?,
            _ => self.f32_const(0.0),
        }
        self.local_set(res_l);
        self.control_depth -= 1;
        self.op(0x0b); // end leave
        Ok(())
    }

    /// The same dispatch through the function table.
    fn emit_indirect_table(
        &mut self,
        sel_l: u32,
        res_l: u32,
        branches: &[usize],
        default: Option<Option<usize>>,
    ) -> Result<(), String> {
        let base = ELEMENTS.with(|elements| {
            let mut elements = elements.borrow_mut();
            let base = elements.len();
            elements.extend(branches.iter().map(|node| self.helpers[node]));
            base
        });
        if default.is_some() {
            self.local_get(sel_l);
            self.local_get(sel_l);
            self.op(0x8f); // f32.trunc
            self.op(0x5b); // f32.eq
            self.local_get(sel_l);
            self.f32_const(0.0);
            self.op(0x60); // f32.ge
            self.op(0x71); // i32.and
            self.local_get(sel_l);
            self.f32_const(branches.len() as f32);
            self.op(0x5d); // f32.lt
            self.op(0x71); // i32.and
            self.op(0x04);
            self.code.push(BLOCK_VOID);
            self.control_depth += 1;
        }
        self.i32_const(base as i32);
        self.local_get(sel_l);
        self.op(0xa8); // i32.trunc_f32_s
        self.op(0x6a); // i32.add
        self.op(0x11); // call_indirect, type () -> f32, table 0
        write_u32_leb(&mut self.code, 6);
        write_u32_leb(&mut self.code, 0);
        self.local_set(res_l);
        self.emit_status_check();
        if let Some(fallback) = default {
            self.op(0x05);
            match fallback {
                Some(node) => self.emit_expr(node)?,
                None => self.f32_const(0.0),
            }
            self.local_set(res_l);
            self.control_depth -= 1;
            self.op(0x0b);
        }
        Ok(())
    }

    /// Return at once if the helper just called hit the evaluation limit.
    fn emit_status_check(&mut self) {
        self.op(0x23);
        write_u32_leb(&mut self.code, GLOBAL_STATUS);
        self.op(0x04);
        self.code.push(BLOCK_VOID);
        if self.is_helper {
            self.f32_const(0.0);
        } else {
            self.op(0x23);
            write_u32_leb(&mut self.code, GLOBAL_STATUS);
        }
        self.op(0x0f); // return
        self.op(0x0b);
    }

    fn emit_jump_loop(&mut self, args: &[Value]) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(0.0);
            return Ok(());
        }
        let sel_l = self.alloc_f32_local();
        let res_l = self.alloc_f32_local();
        let out_l = self.alloc_f32_local();
        self.f32_const(0.0);
        self.local_set(sel_l);
        let last = (args.len() - 1) as f32;
        let len = args.len() as f32;

        // Testing VM: the selected branch runs and its value is the next selector. On the
        // last branch the value is returned. A non-integral, negative, non-finite or
        // out-of-range value returns 0.
        //   block (exit)
        //     loop (dispatch)
        //       jump table on sel -> branch i ... result in res
        //       sel == last -> out = res, exit
        //       res integral and in range -> sel = res, continue
        //       else out = 0, exit
        //   end
        // local.get out
        self.op(0x02);
        self.code.push(BLOCK_VOID);
        self.op(0x03);
        self.code.push(BLOCK_VOID);
        self.control_depth += 2;
        self.emit_eval_tick();

        // The selector is always a valid index when the dispatch runs.
        let branches: Vec<usize> = args
            .iter()
            .map(|arg| node_arg_index(arg).ok_or_else(|| "BadArg".to_owned()))
            .collect::<Result<_, _>>()?;
        self.emit_jump_table(sel_l, res_l, &branches, None)?;

        // sel == last: exit with the branch value.
        self.local_get(sel_l);
        self.f32_const(last);
        self.op(0x5b); // f32.eq
        self.op(0x04);
        self.code.push(BLOCK_VOID);
        self.local_get(res_l);
        self.local_set(out_l);
        self.op(0x0c); // br exit
        write_u32_leb(&mut self.code, 2);
        self.op(0x0b);

        // Integral value in [0, len): continue; otherwise exit with 0.
        self.local_get(res_l);
        self.f32_const(0.0);
        self.op(0x60); // f32.ge
        self.local_get(res_l);
        self.f32_const(len);
        self.op(0x5d); // f32.lt
        self.op(0x71); // i32.and
        self.local_get(res_l);
        self.local_get(res_l);
        self.op(0x8f); // f32.trunc
        self.op(0x5b); // f32.eq
        self.op(0x71); // i32.and
        self.op(0x04);
        self.code.push(BLOCK_VOID);
        self.local_get(res_l);
        self.local_set(sel_l);
        self.op(0x0c); // br loop
        write_u32_leb(&mut self.code, 1);
        self.op(0x05);
        self.f32_const(0.0);
        self.local_set(out_l);
        self.op(0x0c); // br exit
        write_u32_leb(&mut self.code, 2);
        self.op(0x0b);

        self.control_depth -= 2;
        self.op(0x0b); // end loop
        self.op(0x0b); // end block
        self.local_get(out_l);
        Ok(())
    }

    fn req_arg(&self, args: &[Value], index: usize) -> Result<usize, String> {
        args.get(index)
            .and_then(node_arg_index)
            .ok_or_else(|| format!("MissingArg{index}"))
    }

    fn emit_unary_op(&mut self, args: &[Value], opcode: u8) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        self.emit_expr(a)?;
        self.op(opcode);
        Ok(())
    }

    fn constant_slab_block(&self, node_idx: usize) -> Option<(i64, u32, u32, bool)> {
        let v = self.nodes.get(node_idx)?.value.as_ref()?.as_f64()?;
        if !v.is_finite() || v.fract() != 0.0 {
            return None;
        }
        let block = v as i64;
        SLAB_GLOBALS
            .iter()
            .find(|(id, _, _, _, _, _)| *id == block)
            .map(|(id, _, _, base, len, writable)| (*id, *base, *len, *writable))
    }

    /// The slot a constant index node names, if it is one a slab could hold.
    fn constant_slot(&self, node_idx: usize) -> Option<u32> {
        let value = self.nodes.get(node_idx)?.value.as_ref()?.as_f64()? as f32;
        (value >= 0.0 && value.fract() == 0.0 && value < 65_536.0).then_some(value as u32)
    }

    /// Open the branch taken when the slab holds `slot`, which needs none of
    /// the checks a computed index does.
    fn emit_slot_in_slab(&mut self, len_g: u32, slot: u32) {
        self.i32_const(slot as i32);
        self.emit_slab_field(len_g);
        self.op(0x49); // i32.lt_u
        self.op(0x04);
        self.code.push(BLOCK_F32);
    }

    fn emit_mem_get(&mut self, id_node: usize, idx_node: usize) -> Result<(), String> {
        if let Some((block_id, base_g, len_g, _)) = self.constant_slab_block(id_node) {
            if let Some(slot) = self.constant_slot(idx_node) {
                self.emit_slot_in_slab(len_g, slot);
                self.emit_slab_field(base_g);
                self.op(0x2b); // f64.load
                self.code.push(0x03); // align=8
                write_u32_leb(&mut self.code, slot * 8);
                self.op(0xb6); // f32.demote_f64
                self.op(0x05);
                self.f32_const(block_id as f32);
                self.f32_const(slot as f32);
                self.call(IMP_MEM_GET);
                self.op(0x0b);
                return Ok(());
            }
            let idx_l = self.alloc_f32_local();
            self.emit_expr(idx_node)?;
            self.local_set(idx_l);
            self.emit_slab_get_local(block_id, base_g, len_g, idx_l);
            return Ok(());
        }
        self.emit_expr(id_node)?;
        self.emit_expr(idx_node)?;
        self.call(IMP_MEM_GET);
        Ok(())
    }

    fn emit_mem_set(
        &mut self,
        id_node: usize,
        idx_node: usize,
        val_node: usize,
    ) -> Result<(), String> {
        if let Some((block_id, base_g, len_g, true)) = self.constant_slab_block(id_node) {
            if let Some(slot) = self.constant_slot(idx_node) {
                let val_l = self.alloc_f32_local();
                self.emit_expr(val_node)?;
                self.local_set(val_l);
                self.emit_slot_in_slab(len_g, slot);
                self.emit_slab_field(base_g);
                self.local_get(val_l);
                self.op(0xbb); // f64.promote_f32
                self.op(0x39); // f64.store
                self.code.push(0x03); // align=8
                write_u32_leb(&mut self.code, slot * 8);
                self.local_get(val_l);
                self.op(0x05);
                self.f32_const(block_id as f32);
                self.f32_const(slot as f32);
                self.local_get(val_l);
                self.call(IMP_MEM_SET);
                self.op(0x0b);
                return Ok(());
            }
            let idx_l = self.alloc_f32_local();
            let val_l = self.alloc_f32_local();
            self.emit_expr(idx_node)?;
            self.local_set(idx_l);
            self.emit_expr(val_node)?;
            self.local_set(val_l);
            self.emit_slab_set_local(block_id, base_g, len_g, idx_l, val_l);
            return Ok(());
        }
        self.emit_expr(id_node)?;
        self.emit_expr(idx_node)?;
        self.emit_expr(val_node)?;
        self.call(IMP_MEM_SET);
        Ok(())
    }

    fn emit_valid_nonneg_i32_cond(&mut self, idx_l: u32) {
        self.local_get(idx_l);
        self.f32_const(0.0);
        self.op(0x60); // f32.ge
        self.local_get(idx_l);
        self.local_get(idx_l);
        self.op(0x8f); // f32.trunc
        self.op(0x5b); // f32.eq
        self.op(0x71); // i32.and
        self.local_get(idx_l);
        self.f32_const(2_147_483_648.0);
        self.op(0x5d); // f32.lt
        self.op(0x71); // i32.and
    }

    fn emit_slab_get_local(&mut self, block_id: i64, base_g: u32, len_g: u32, idx_l: u32) {
        self.emit_valid_nonneg_i32_cond(idx_l);
        self.op(0x04);
        self.code.push(BLOCK_F32);
        // Inner bounds check against slab length global
        self.local_get(idx_l);
        self.op(0xa8); // i32.trunc_f32_s
        self.emit_slab_field(len_g);
        self.op(0x49); // i32.lt_u
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.emit_slab_field(base_g);
        self.local_get(idx_l);
        self.op(0xa8); // i32.trunc_f32_s
        self.i32_const(3);
        self.op(0x74); // i32.shl (* 8)
        self.op(0x6a); // i32.add
        self.op(0x2b); // f64.load
        self.code.push(0x03); // align=8
        write_u32_leb(&mut self.code, 0);
        self.op(0xb6); // f32.demote_f64
        self.op(0x05);
        self.f32_const(block_id as f32);
        self.local_get(idx_l);
        self.call(IMP_MEM_GET);
        self.op(0x0b);
        self.op(0x05);
        self.f32_const(block_id as f32);
        self.local_get(idx_l);
        self.call(IMP_MEM_GET);
        self.op(0x0b);
    }

    fn emit_slab_set_local(
        &mut self,
        block_id: i64,
        base_g: u32,
        len_g: u32,
        idx_l: u32,
        val_l: u32,
    ) {
        self.emit_valid_nonneg_i32_cond(idx_l);
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.local_get(idx_l);
        self.op(0xa8); // i32.trunc_f32_s
        self.emit_slab_field(len_g);
        self.op(0x49); // i32.lt_u
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.emit_slab_field(base_g);
        self.local_get(idx_l);
        self.op(0xa8); // i32.trunc_f32_s
        self.i32_const(3);
        self.op(0x74); // i32.shl (* 8)
        self.op(0x6a); // i32.add
        self.local_get(val_l);
        self.op(0xbb); // f64.promote_f32
        self.op(0x39); // f64.store
        self.code.push(0x03); // align=8
        write_u32_leb(&mut self.code, 0);
        self.local_get(val_l);
        self.op(0x05);
        self.f32_const(block_id as f32);
        self.local_get(idx_l);
        self.local_get(val_l);
        self.call(IMP_MEM_SET);
        self.op(0x0b);
        self.op(0x05);
        self.f32_const(block_id as f32);
        self.local_get(idx_l);
        self.local_get(val_l);
        self.call(IMP_MEM_SET);
        self.op(0x0b);
    }

    /// `Round`: halves to even, and both zeros give positive zero.
    fn emit_round(&mut self, args: &[Value]) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        let x_l = self.alloc_f32_local();
        self.emit_expr(a)?;
        self.local_tee(x_l);
        self.f32_const(0.0);
        self.op(0x5b); // f32.eq
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.f32_const(0.0);
        self.op(0x05);
        self.local_get(x_l);
        self.op(0x90); // f32.nearest
        self.op(0x0b);
        Ok(())
    }

    /// Sonolus 1.1.5 Sign: (x > 0) - (x < 0). Zero and NaN yield 0.
    fn emit_sign(&mut self, args: &[Value]) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        let x_l = self.alloc_f32_local();
        self.emit_expr(a)?;
        self.local_set(x_l);
        self.local_get(x_l);
        self.f32_const(0.0);
        self.op(0x5e); // f32.gt
        self.op(0xb2); // f32.convert_i32_s
        self.local_get(x_l);
        self.f32_const(0.0);
        self.op(0x5d); // f32.lt
        self.op(0xb2); // f32.convert_i32_s
        self.op(0x93); // f32.sub
        Ok(())
    }

    fn emit_frac(&mut self, args: &[Value]) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        let x_l = self.alloc_f32_local();
        self.emit_expr(a)?;
        self.local_tee(x_l);
        self.local_get(x_l);
        self.op(0x8e); // f32.floor (Sonolus 1.1.5: x - floor(x))
        self.op(0x93); // f32.sub
        Ok(())
    }

    fn emit_div_locals(&mut self, lhs_l: u32, rhs_l: u32) {
        // IEEE binary32 division (Testing VM): x / 0 is +/-Infinity, 0 / 0 is NaN.
        self.local_get(lhs_l);
        self.local_get(rhs_l);
        self.op(0x95); // f32.div
    }

    fn emit_rem_locals(&mut self, lhs_l: u32, rhs_l: u32) {
        // Exact truncating remainder (sign follows lhs) supplied by the host. A quotient
        // expression in binary32 loses precision for large quotients (e.g. 1e8 rem 3).
        self.local_get(lhs_l);
        self.local_get(rhs_l);
        self.call(IMP_REM);
    }

    fn emit_mod_locals(&mut self, lhs_l: u32, rhs_l: u32) {
        let r_l = self.alloc_f32_local();
        self.emit_rem_locals(lhs_l, rhs_l);
        self.local_get(rhs_l);
        self.op(0x92); // f32.add (r + rhs)
        self.local_set(r_l);
        self.emit_rem_locals(r_l, rhs_l);
    }

    fn emit_variadic_rem(&mut self, args: &[Value]) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(0.0);
            return Ok(());
        }
        let first = node_arg_index(&args[0]).ok_or_else(|| "BadArg".to_owned())?;
        self.emit_expr(first)?;
        for arg in &args[1..] {
            let lhs_l = self.alloc_f32_local();
            let rhs_l = self.alloc_f32_local();
            self.local_set(lhs_l);
            let next = node_arg_index(arg).ok_or_else(|| "BadArg".to_owned())?;
            self.emit_expr(next)?;
            self.local_set(rhs_l);
            self.emit_rem_locals(lhs_l, rhs_l);
        }
        Ok(())
    }

    fn emit_variadic_mod(&mut self, args: &[Value]) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(0.0);
            return Ok(());
        }
        let first = node_arg_index(&args[0]).ok_or_else(|| "BadArg".to_owned())?;
        self.emit_expr(first)?;
        for arg in &args[1..] {
            let lhs_l = self.alloc_f32_local();
            let rhs_l = self.alloc_f32_local();
            self.local_set(lhs_l);
            let next = node_arg_index(arg).ok_or_else(|| "BadArg".to_owned())?;
            self.emit_expr(next)?;
            self.local_set(rhs_l);
            self.emit_mod_locals(lhs_l, rhs_l);
        }
        Ok(())
    }

    /// Limit the value on the stack to 0..=1: NaN becomes 1 and -0 is kept.
    fn emit_unit_clamp(&mut self) {
        let value = self.alloc_f32_local();
        self.local_set(value);
        // upper = value > 1 || isnan(value) ? 1 : value
        self.local_get(value);
        self.f32_const(1.0);
        self.op(0x5e); // f32.gt
        self.local_get(value);
        self.local_get(value);
        self.op(0x5c); // f32.ne (NaN)
        self.op(0x72); // i32.or
        self.op(0x04);
        self.code.push(BLOCK_VOID);
        self.f32_const(1.0);
        self.local_set(value);
        self.op(0x0b);
        self.local_get(value);
        self.f32_const(0.0);
        self.op(0x5d); // f32.lt
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.f32_const(0.0);
        self.op(0x05);
        self.local_get(value);
        self.op(0x0b);
    }

    /// Push the smaller or larger of two locals: a NaN operand is ignored and
    /// equal operands give the second.
    fn emit_pick(&mut self, a_l: u32, b_l: u32, is_min: bool) {
        self.local_get(a_l);
        self.local_get(b_l);
        self.op(if is_min { 0x5d } else { 0x5e }); // f32.lt / f32.gt
        self.local_get(b_l);
        self.local_get(b_l);
        self.op(0x5c); // f32.ne (NaN)
        self.op(0x72); // i32.or
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.local_get(a_l);
        self.op(0x05);
        self.local_get(b_l);
        self.op(0x0b);
    }

    /// Upper bound first, then lower bound: NaN `x` gives `hi`, inverted bounds
    /// give `lo`.
    fn emit_clamp_locals(&mut self, x_l: u32, lo_l: u32, hi_l: u32) {
        let upper_l = self.alloc_f32_local();
        self.local_get(hi_l);
        self.local_get(x_l);
        self.op(0x5d); // f32.lt
        self.local_get(x_l);
        self.local_get(x_l);
        self.op(0x5c); // f32.ne (NaN)
        self.op(0x72); // i32.or
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.local_get(hi_l);
        self.op(0x05);
        self.local_get(x_l);
        self.op(0x0b);
        self.local_set(upper_l);
        self.local_get(upper_l);
        self.local_get(lo_l);
        self.op(0x5d); // f32.lt
        self.local_get(upper_l);
        self.local_get(upper_l);
        self.op(0x5c); // f32.ne (NaN)
        self.op(0x72); // i32.or
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.local_get(lo_l);
        self.op(0x05);
        self.local_get(upper_l);
        self.op(0x0b);
    }

    fn emit_lerp(&mut self, args: &[Value], clamped: bool) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        let b = self.req_arg(args, 1)?;
        let t = self.req_arg(args, 2)?;
        let a_l = self.alloc_f32_local();
        let b_l = self.alloc_f32_local();
        let t_l = self.alloc_f32_local();
        self.emit_expr(a)?;
        self.local_set(a_l);
        self.emit_expr(b)?;
        self.local_set(b_l);
        self.emit_expr(t)?;
        if clamped {
            self.emit_unit_clamp();
        }
        self.local_set(t_l);
        self.local_get(a_l);
        self.local_get(b_l);
        self.local_get(a_l);
        self.op(0x93); // b - a
        self.local_get(t_l);
        self.op(0x94); // (b - a) * t
        self.op(0x92); // a + ...
        Ok(())
    }

    fn emit_unlerp(&mut self, args: &[Value], clamped: bool) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        let b = self.req_arg(args, 1)?;
        let x = self.req_arg(args, 2)?;
        let a_l = self.alloc_f32_local();
        let num_l = self.alloc_f32_local();
        let den_l = self.alloc_f32_local();
        self.emit_expr(a)?;
        self.local_set(a_l);
        self.emit_expr(b)?;
        self.local_get(a_l);
        self.op(0x93); // b - a
        self.local_set(den_l);
        self.emit_expr(x)?;
        self.local_get(a_l);
        self.op(0x93); // x - a
        self.local_set(num_l);
        self.emit_div_locals(num_l, den_l);
        if clamped {
            self.emit_unit_clamp();
        }
        Ok(())
    }

    fn emit_remap(&mut self, args: &[Value], clamped: bool) -> Result<(), String> {
        let from_min = self.req_arg(args, 0)?;
        let from_max = self.req_arg(args, 1)?;
        let to_min = self.req_arg(args, 2)?;
        let to_max = self.req_arg(args, 3)?;
        let x = self.req_arg(args, 4)?;
        let a_l = self.alloc_f32_local();
        let den_l = self.alloc_f32_local();
        let c_l = self.alloc_f32_local();
        let d_l = self.alloc_f32_local();
        let num_l = self.alloc_f32_local();
        let t_l = self.alloc_f32_local();
        self.emit_expr(from_min)?;
        self.local_set(a_l);
        self.emit_expr(from_max)?;
        self.local_get(a_l);
        self.op(0x93); // from_max - from_min
        self.local_set(den_l);
        self.emit_expr(to_min)?;
        self.local_set(c_l);
        self.emit_expr(to_max)?;
        self.local_set(d_l);
        self.emit_expr(x)?;
        self.local_get(a_l);
        self.op(0x93); // x - from_min
        self.local_set(num_l);
        self.emit_div_locals(num_l, den_l);
        self.local_set(t_l);
        self.local_get(c_l);
        self.local_get(d_l);
        self.local_get(c_l);
        self.op(0x93); // to_max - to_min
        self.local_get(t_l);
        self.op(0x94);
        self.op(0x92);
        if clamped {
            // The result, not the ratio, is limited to the ordered output bounds.
            let value_l = self.alloc_f32_local();
            let low_l = self.alloc_f32_local();
            let high_l = self.alloc_f32_local();
            self.local_set(value_l);
            self.emit_pick(c_l, d_l, true);
            self.local_set(low_l);
            self.emit_pick(c_l, d_l, false);
            self.local_set(high_l);
            self.emit_clamp_locals(value_l, low_l, high_l);
        }
        Ok(())
    }

    fn emit_unary_import(&mut self, args: &[Value], import_idx: u32) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        self.emit_expr(a)?;
        self.call(import_idx);
        Ok(())
    }

    fn emit_nary_import(
        &mut self,
        args: &[Value],
        count: usize,
        import_idx: u32,
    ) -> Result<(), String> {
        for i in 0..count {
            let a = self.req_arg(args, i)?;
            self.emit_expr(a)?;
        }
        self.call(import_idx);
        Ok(())
    }

    fn emit_variadic_fold(
        &mut self,
        args: &[Value],
        identity: f32,
        opcode: u8,
    ) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(identity);
            return Ok(());
        }
        let first = node_arg_index(&args[0]).ok_or_else(|| "BadArg".to_owned())?;
        self.emit_expr(first)?;
        for arg in &args[1..] {
            let next = node_arg_index(arg).ok_or_else(|| "BadArg".to_owned())?;
            self.emit_expr(next)?;
            self.op(opcode);
        }
        Ok(())
    }

    fn emit_variadic_import(
        &mut self,
        args: &[Value],
        identity: f32,
        import_idx: u32,
    ) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(identity);
            return Ok(());
        }
        let first = node_arg_index(&args[0]).ok_or_else(|| "BadArg".to_owned())?;
        self.emit_expr(first)?;
        for arg in &args[1..] {
            let next = node_arg_index(arg).ok_or_else(|| "BadArg".to_owned())?;
            self.emit_expr(next)?;
            self.call(import_idx);
        }
        Ok(())
    }

    fn emit_divide(&mut self, args: &[Value]) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(1.0);
            return Ok(());
        }
        let first = node_arg_index(&args[0]).ok_or_else(|| "BadArg".to_owned())?;
        self.emit_expr(first)?;
        for arg in &args[1..] {
            let lhs_local = self.alloc_f32_local();
            let rhs_local = self.alloc_f32_local();
            self.local_set(lhs_local);
            let next = node_arg_index(arg).ok_or_else(|| "BadArg".to_owned())?;
            self.emit_expr(next)?;
            self.local_set(rhs_local);
            self.emit_div_locals(lhs_local, rhs_local);
        }
        Ok(())
    }

    fn emit_cmp(&mut self, args: &[Value], opcode: u8) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        let b = self.req_arg(args, 1)?;
        self.emit_expr(a)?;
        self.emit_expr(b)?;
        self.op(opcode);
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.f32_const(1.0);
        self.op(0x05);
        self.f32_const(0.0);
        self.op(0x0b);
        Ok(())
    }

    fn emit_truthy(&mut self, node_idx: usize) -> Result<(), String> {
        self.emit_expr(node_idx)?;
        self.f32_const(0.0);
        self.op(0x5c); // f32.ne (NaN is truthy)
        Ok(())
    }

    /// `And` and `Or` yield the deciding operand's own value.
    fn emit_and(&mut self, args: &[Value]) -> Result<(), String> {
        self.emit_logic_chain(args, true)
    }

    fn emit_or(&mut self, args: &[Value]) -> Result<(), String> {
        self.emit_logic_chain(args, false)
    }

    /// Lazily evaluate operands, one nested `if` per operand. And stops on a zero
    /// operand and Or on a non-zero one (NaN is non-zero).
    fn emit_logic_chain(&mut self, args: &[Value], is_and: bool) -> Result<(), String> {
        let mut opened = 0usize;
        for (i, arg) in args.iter().enumerate() {
            let idx = node_arg_index(arg).ok_or_else(|| "BadArg".to_owned())?;
            let t_l = self.alloc_f32_local();
            self.emit_expr(idx)?;
            self.local_set(t_l);
            if i + 1 == args.len() {
                self.local_get(t_l);
                break;
            }
            self.local_get(t_l);
            self.f32_const(0.0);
            self.op(if is_and { 0x5b } else { 0x5c }); // f32.eq (And) / f32.ne (Or)
            self.op(0x04);
            self.code.push(BLOCK_F32);
            self.control_depth += 1;
            opened += 1;
            self.local_get(t_l);
            self.op(0x05);
        }
        for _ in 0..opened {
            self.control_depth -= 1;
            self.op(0x0b);
        }
        Ok(())
    }

    fn emit_min_max(&mut self, args: &[Value], is_min: bool) -> Result<(), String> {
        let a = self.req_arg(args, 0)?;
        let b = self.req_arg(args, 1)?;
        let a_l = self.alloc_f32_local();
        let b_l = self.alloc_f32_local();
        self.emit_expr(a)?;
        self.local_set(a_l);
        self.emit_expr(b)?;
        self.local_set(b_l);
        self.emit_pick(a_l, b_l, is_min);
        Ok(())
    }

    fn emit_clamp(&mut self, x: usize, lo: usize, hi: usize) -> Result<(), String> {
        let x_l = self.alloc_f32_local();
        let lo_l = self.alloc_f32_local();
        let hi_l = self.alloc_f32_local();
        self.emit_expr(x)?;
        self.local_set(x_l);
        self.emit_expr(lo)?;
        self.local_set(lo_l);
        self.emit_expr(hi)?;
        self.local_set(hi_l);
        self.emit_clamp_locals(x_l, lo_l, hi_l);
        Ok(())
    }

    fn emit_execute(&mut self, args: &[Value], zero: bool) -> Result<(), String> {
        if args.is_empty() {
            self.f32_const(0.0);
            return Ok(());
        }
        for (i, arg) in args.iter().enumerate() {
            let idx = node_arg_index(arg).ok_or_else(|| "BadArg".to_owned())?;
            self.emit_expr(idx)?;
            if zero || i + 1 < args.len() {
                self.op(0x1a);
            }
        }
        if zero {
            self.f32_const(0.0);
        }
        Ok(())
    }

    fn emit_if(&mut self, args: &[Value]) -> Result<(), String> {
        let cond = self.req_arg(args, 0)?;
        let then_branch = self.req_arg(args, 1)?;
        self.emit_truthy(cond)?;
        self.op(0x04);
        self.code.push(BLOCK_F32);
        self.control_depth += 1;
        self.emit_expr(then_branch)?;
        self.op(0x05);
        if let Some(else_val) = args.get(2) {
            let else_branch = node_arg_index(else_val).ok_or_else(|| "BadArg".to_owned())?;
            self.emit_expr(else_branch)?;
        } else {
            self.f32_const(0.0);
        }
        self.control_depth -= 1;
        self.op(0x0b);
        Ok(())
    }

    /// A loop is not a Break level, and yields the zero condition value that ended
    /// it.
    fn emit_while(&mut self, args: &[Value], do_while: bool) -> Result<(), String> {
        let first = self.req_arg(args, 0)?;
        let second = self.req_arg(args, 1)?;
        let (cond, body) = if do_while {
            (second, first)
        } else {
            (first, second)
        };
        let cond_l = self.alloc_f32_local();

        self.op(0x02); // block void (exit)
        self.code.push(BLOCK_VOID);
        self.op(0x03); // loop void
        self.code.push(BLOCK_VOID);
        self.control_depth += 2;
        self.emit_eval_tick();

        if do_while {
            self.emit_expr(body)?;
            self.op(0x1a);
        }
        self.emit_expr(cond)?;
        self.local_tee(cond_l);
        self.f32_const(0.0);
        self.op(0x5b); // f32.eq
        self.op(0x0d); // br_if exit
        write_u32_leb(&mut self.code, 1);
        if !do_while {
            self.emit_expr(body)?;
            self.op(0x1a);
        }
        self.op(0x0c); // br loop
        write_u32_leb(&mut self.code, 0);

        self.control_depth -= 2;
        self.op(0x0b);
        self.op(0x0b);
        self.local_get(cond_l);
        Ok(())
    }

    fn emit_block(&mut self, args: &[Value]) -> Result<(), String> {
        let body = self.req_arg(args, 0)?;
        let res_local = self.alloc_f32_local();
        self.f32_const(0.0);
        self.local_set(res_local);

        let depth_at_entry = self.control_depth;
        self.op(0x02);
        self.code.push(BLOCK_VOID);
        self.control_depth += 1;
        self.block_stack.push((depth_at_entry, res_local));

        self.emit_expr(body)?;
        self.local_set(res_local);

        self.block_stack.pop();
        self.control_depth -= 1;
        self.op(0x0b);
        self.local_get(res_local);
        Ok(())
    }

    /// `Break`: the count is truncated toward zero. A count below 1 or above the
    /// open Block levels leaves nothing, and `Break` yields its value.
    fn emit_break(&mut self, args: &[Value]) -> Result<(), String> {
        let levels = self.req_arg(args, 0)?;
        let count = self
            .nodes
            .get(levels)
            .and_then(|n| n.value.as_ref())
            .and_then(Value::as_f64)
            .ok_or_else(|| "DynamicBreak".to_owned())? as f32;
        let level = if count == f32::INFINITY {
            0
        } else {
            usize::try_from(count as i32).unwrap_or(0)
        };
        let val = self.req_arg(args, 1)?;
        if level == 0 {
            return self.emit_expr(val);
        }
        if level > self.block_stack.len() {
            // An outlined function does not see the Blocks around its caller.
            return if self.is_helper {
                Err("BreakOutOfRange".to_owned())
            } else {
                self.emit_expr(val)
            };
        }
        let target_idx = self.block_stack.len() - level;
        let (block_entry_depth, res_local) = self.block_stack[target_idx];
        let br_depth = (self.control_depth - 1 - block_entry_depth) as u32;
        self.emit_expr(val)?;
        self.local_set(res_local);
        self.op(0x0c);
        write_u32_leb(&mut self.code, br_depth);
        self.f32_const(0.0);
        Ok(())
    }

    fn op(&mut self, byte: u8) {
        self.code.push(byte);
    }

    fn i32_const(&mut self, v: i32) {
        self.code.push(0x41);
        write_i32_leb(&mut self.code, v);
    }

    fn f32_const(&mut self, v: f32) {
        self.code.push(0x43);
        self.code.extend_from_slice(&v.to_le_bytes());
    }

    fn local_get(&mut self, idx: u32) {
        self.code.push(0x20);
        write_u32_leb(&mut self.code, idx);
    }

    fn local_set(&mut self, idx: u32) {
        self.code.push(0x21);
        write_u32_leb(&mut self.code, idx);
    }

    fn local_tee(&mut self, idx: u32) {
        self.code.push(0x22);
        write_u32_leb(&mut self.code, idx);
    }

    fn call(&mut self, func_idx: u32) {
        self.code.push(0x10);
        write_u32_leb(&mut self.code, func_idx);
    }
}

#[derive(Debug, Clone, Copy)]
enum CompoundOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Rem,
    Pow,
}

fn emit_module(bodies: &[(u32, String, u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4096);
    out.extend_from_slice(&WASM_HEADER);

    // Section 1: Type
    // 0: (f32) -> f32
    // 1: (f32, f32) -> f32
    // 2: (f32, f32, f32) -> f32
    // 3: () -> i32
    // 4: (f32, f32, f32, f32) -> f32
    // 5: (f32, f32, f32, f32, f32) -> f32
    // 6: () -> f32 (outlined DAG helpers)
    let mut type_sec = Vec::new();
    write_u32_leb(&mut type_sec, 7);
    write_func_type(&mut type_sec, &[VAL_F32], &[VAL_F32]);
    write_func_type(&mut type_sec, &[VAL_F32, VAL_F32], &[VAL_F32]);
    write_func_type(&mut type_sec, &[VAL_F32, VAL_F32, VAL_F32], &[VAL_F32]);
    write_func_type(&mut type_sec, &[], &[VAL_I32]);
    write_func_type(
        &mut type_sec,
        &[VAL_F32, VAL_F32, VAL_F32, VAL_F32],
        &[VAL_F32],
    );
    write_func_type(
        &mut type_sec,
        &[VAL_F32, VAL_F32, VAL_F32, VAL_F32, VAL_F32],
        &[VAL_F32],
    );
    write_func_type(&mut type_sec, &[], &[VAL_F32]);
    write_section(&mut out, SEC_TYPE, &type_sec);

    // Section 2: Import (11 host func imports + env.memory)
    let mut import_sec = Vec::new();
    write_u32_leb(&mut import_sec, NUM_IMPORTS + 1);
    for (name, ty) in [
        ("host_pow", 1u32),
        ("host_mem_get", 1),
        ("host_mem_set", 2),
        ("host_mem_get_shifted", 4),
        ("host_mem_set_shifted", 5),
        ("host_sin", 0),
        ("host_cos", 0),
        ("host_tan", 0),
        ("host_log", 0),
        ("host_eval", 0),
        ("host_rem", 1),
        ("host_draw", 1),
    ] {
        write_str(&mut import_sec, "env");
        write_str(&mut import_sec, name);
        import_sec.push(0x00);
        write_u32_leb(&mut import_sec, ty);
    }
    // Linear memory import: env.memory (min 1 page = 64 KiB, growable)
    write_str(&mut import_sec, "env");
    write_str(&mut import_sec, "memory");
    import_sec.push(0x02);
    import_sec.push(0x00);
    write_u32_leb(&mut import_sec, 1);
    write_section(&mut out, SEC_IMPORT, &import_sec);

    // Section 3: Function (callbacks use type 3, outlined helpers use type 6)
    let mut func_sec = Vec::new();
    write_u32_leb(&mut func_sec, bodies.len() as u32);
    for (_, _, ty, _) in bodies {
        write_u32_leb(&mut func_sec, *ty);
    }
    write_section(&mut out, SEC_FUNCTION, &func_sec);

    // Section 4: Table (funcref) for large dispatches.
    let elements = ELEMENTS.with(|elements| elements.borrow().clone());
    let mut table_sec = vec![1, 0x70, 0x00];
    write_u32_leb(&mut table_sec, elements.len() as u32);
    write_section(&mut out, 4, &table_sec);

    // Section 6: Global (4 runtime globals + 5 slab base/len pairs = 14 globals)
    let mut global_sec = Vec::new();
    let total_globals = 5 + (SLAB_GLOBALS.len() as u32) * 2;
    write_u32_leb(&mut global_sec, total_globals);
    global_sec.push(VAL_F32);
    global_sec.push(0x01);
    global_sec.push(0x43);
    global_sec.extend_from_slice(&0.0f32.to_le_bytes());
    global_sec.push(0x0b);
    global_sec.push(VAL_I32);
    global_sec.push(0x01);
    global_sec.push(0x41);
    write_i32_leb(&mut global_sec, 0);
    global_sec.push(0x0b);
    global_sec.push(VAL_I32);
    global_sec.push(0x01);
    global_sec.push(0x41);
    write_i32_leb(&mut global_sec, 1_000_000);
    global_sec.push(0x0b);
    // 3: status (mut i32 = 0)
    global_sec.push(VAL_I32);
    global_sec.push(0x01);
    global_sec.push(0x41);
    write_i32_leb(&mut global_sec, 0);
    global_sec.push(0x0b);
    // 4..13: slab base/len pairs, 14: draw_args_base (mut i32 = 0)
    for _ in 0..(SLAB_GLOBALS.len() * 2 + 1) {
        global_sec.push(VAL_I32);
        global_sec.push(0x01);
        global_sec.push(0x41);
        write_i32_leb(&mut global_sec, 0);
        global_sec.push(0x0b);
    }
    write_section(&mut out, SEC_GLOBAL, &global_sec);

    // Section 7: Export (only export globals + cb_* callbacks, keep helpers internal)
    let exported_cbs: Vec<_> = bodies.iter().filter(|(_, _, ty, _)| *ty == 3).collect();
    let mut export_sec = Vec::new();
    // Every global but the first: results are returned through the context in memory.
    write_u32_leb(
        &mut export_sec,
        total_globals - 1 + exported_cbs.len() as u32,
    );
    write_str(&mut export_sec, "evals");
    export_sec.push(EXPORT_GLOBAL);
    write_u32_leb(&mut export_sec, GLOBAL_EVALS);
    write_str(&mut export_sec, "eval_limit");
    export_sec.push(EXPORT_GLOBAL);
    write_u32_leb(&mut export_sec, GLOBAL_EVAL_LIMIT);
    write_str(&mut export_sec, "status");
    export_sec.push(EXPORT_GLOBAL);
    write_u32_leb(&mut export_sec, GLOBAL_STATUS);
    for &(_, base_name, len_name, base_g, len_g, _) in SLAB_GLOBALS {
        write_str(&mut export_sec, base_name);
        export_sec.push(EXPORT_GLOBAL);
        write_u32_leb(&mut export_sec, base_g);
        write_str(&mut export_sec, len_name);
        export_sec.push(EXPORT_GLOBAL);
        write_u32_leb(&mut export_sec, len_g);
    }
    write_str(&mut export_sec, "draw_args_base");
    export_sec.push(EXPORT_GLOBAL);
    write_u32_leb(&mut export_sec, GLOBAL_DRAW_ARGS_BASE);
    for (func_idx, name, _, _) in exported_cbs {
        write_str(&mut export_sec, name);
        export_sec.push(EXPORT_FUNC);
        write_u32_leb(&mut export_sec, *func_idx);
    }
    write_section(&mut out, SEC_EXPORT, &export_sec);

    // Section 9: Element (fills the table from slot 0).
    let mut element_sec = vec![1, 0x00, 0x41, 0x00, 0x0b];
    write_u32_leb(&mut element_sec, elements.len() as u32);
    for &func in elements.iter() {
        write_u32_leb(&mut element_sec, func);
    }
    write_section(&mut out, 9, &element_sec);

    // Section 10: Code
    let mut code_sec = Vec::new();
    write_u32_leb(&mut code_sec, bodies.len() as u32);
    for (_, _, _, body) in bodies {
        write_u32_leb(&mut code_sec, body.len() as u32);
        code_sec.extend_from_slice(body);
    }
    write_section(&mut out, SEC_CODE, &code_sec);

    out
}

fn write_func_type(out: &mut Vec<u8>, params: &[u8], results: &[u8]) {
    out.push(FUNC_TYPE);
    write_u32_leb(out, params.len() as u32);
    out.extend_from_slice(params);
    write_u32_leb(out, results.len() as u32);
    out.extend_from_slice(results);
}

fn write_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
    out.push(id);
    write_u32_leb(out, payload.len() as u32);
    out.extend_from_slice(payload);
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    write_u32_leb(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

pub fn write_u32_leb(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

pub fn write_i32_leb(out: &mut Vec<u8>, mut value: i32) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        let done = (value == 0 && (byte & 0x40) == 0) || (value == -1 && (byte & 0x40) != 0);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}

// Run by the web renderer crate, whose loaders the tests use.
#[cfg(all(test, feature = "browser-core"))]
mod tests {
    use super::*;
    use serde_json::json;

    /// Visible skip record (prints `SKIPPED` under `--nocapture` and appends to
    /// `<target>/test-skips.log`). Mirrors `tests/support/skip_report.rs`.
    fn report_skip(test: &str, reason: &str) {
        use std::io::Write;
        eprintln!("SKIPPED {test}: {reason}");
        let path = match std::env::var_os("CARGO_TARGET_DIR") {
            Some(dir) => std::path::PathBuf::from(dir).join("test-skips.log"),
            None => {
                std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../target"))
                    .join("test-skips.log")
            }
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "SKIPPED {test}: {reason}");
        }
    }

    fn lit(v: f64) -> EngineNode {
        EngineNode {
            func: None,
            args: Vec::new(),
            value: Some(json!(v)),
            extra: BTreeMap::new(),
        }
    }

    fn op(name: &str, args: Vec<usize>) -> EngineNode {
        EngineNode {
            func: Some(name.to_owned()),
            args: args.into_iter().map(|i| json!(i)).collect(),
            value: None,
            extra: BTreeMap::new(),
        }
    }

    #[test]
    fn leb128_encoding_matches_wasm_spec() {
        let mut u = Vec::new();
        write_u32_leb(&mut u, 0);
        assert_eq!(u, [0x00]);
        u.clear();
        write_u32_leb(&mut u, 624485);
        assert_eq!(u, [0xe5, 0x8e, 0x26]);

        let mut s = Vec::new();
        write_i32_leb(&mut s, 0);
        assert_eq!(s, [0x00]);
        s.clear();
        write_i32_leb(&mut s, -1);
        assert_eq!(s, [0x7f]);
        s.clear();
        write_i32_leb(&mut s, -123456);
        assert_eq!(s, [0xc0, 0xbb, 0x78]);
    }

    #[test]
    fn compiles_scalar_jumploop_switch_and_shifted_ops() {
        let nodes = vec![
            lit(0.0),                                         // 0
            lit(1.0),                                         // 1
            lit(2.0),                                         // 2
            op("SwitchIntegerWithDefault", vec![0, 1, 2, 0]), // 3
            op("JumpLoop", vec![3, 2]),                       // 4
            op("Clamp", vec![4, 0, 2]),                       // 5
            op("Lerp", vec![0, 2, 5]),                        // 6
            op("GetShifted", vec![0, 1, 2, 0]),               // 7
            op("SetAdd", vec![0, 1, 6]),                      // 8
            op("Execute", vec![8, 0]),                        // 9
        ];
        let compiled = compile_single_node(&nodes, 9);
        assert_eq!(&compiled.wasm_bytes[..8], &WASM_HEADER);
        assert_eq!(compiled.report.compiled_callbacks, 1);
        assert_eq!(compiled.report.fallback_callbacks, 0);
    }

    #[test]
    fn host_mode_leaves_each_argument_to_exactly_one_side() {
        // Draw(Play(1, 2), 1, ...): compiled code computes Draw's values, so the
        // host is asked only for Play and then for the draw itself.
        let mut nodes = vec![lit(1.0), lit(2.0), op("Play", vec![0, 1])];
        let mut args = vec![2];
        args.extend(std::iter::repeat(0).take(10));
        nodes.push(op("Draw", args));
        let compiled = compile_targets(
            &nodes,
            &[("draw".to_owned(), 3)],
            CompileMode::WithHostImports,
        );
        assert_eq!(compiled.report.compiled_callbacks, 1);

        // Block(Play(Break(1, 5), 2)): the Break must leave the Block, which a
        // node evaluated by the host cannot do.
        let nodes = vec![
            lit(1.0),
            lit(5.0),
            op("Break", vec![0, 1]),
            op("Play", vec![2, 1]),
            op("Block", vec![3]),
        ];
        let compiled = compile_targets(
            &nodes,
            &[("escape".to_owned(), 4)],
            CompileMode::WithHostImports,
        );
        assert_eq!(compiled.report.compiled_callbacks, 0);
    }

    #[test]
    fn unsupported_op_falls_back_cleanly_and_reports_reason() {
        let nodes = vec![lit(1.0), op("Draw", vec![0])];
        let compiled = compile_single_node(&nodes, 1);
        assert_eq!(&compiled.wasm_bytes[..8], &WASM_HEADER);
        assert_eq!(compiled.report.compiled_callbacks, 0);
        assert_eq!(compiled.report.fallback_callbacks, 1);
        assert_eq!(compiled.report.unsupported_ops.get("Draw"), Some(&1));
    }

    #[test]
    fn emits_and_reports_phase2_coverage_for_horizon_and_nse() {
        let out_dir = std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../artifacts/native-export-cycle/browser-vm-profile"
        ));
        std::fs::create_dir_all(&out_dir).ok();

        for (label, rel) in [
            ("horizon", "/../../../TestingSuite/Horizon/Horizon.zip"),
            ("nse", "/../../static/nse/next-sekai-engine.zip"),
        ] {
            let zip_path = format!("{}{}", env!("CARGO_MANIFEST_DIR"), rel);
            if !std::path::Path::new(&zip_path).exists() {
                report_skip(
                    "emits_and_reports_phase2_coverage_for_horizon_and_nse",
                    &format!("{label} package unavailable at {zip_path}"),
                );
                continue;
            }
            let bytes = std::fs::read(&zip_path).unwrap();
            let pkg = crate::browser_formats::load_engine(&bytes).unwrap();

            let pure = compile_watch_callbacks_with_mode(&pkg.watch, CompileMode::PureCompute);
            let with_host =
                compile_watch_callbacks_with_mode(&pkg.watch, CompileMode::WithHostImports);

            assert_eq!(&pure.wasm_bytes[..8], &WASM_HEADER);
            assert_eq!(&with_host.wasm_bytes[..8], &WASM_HEADER);

            std::fs::write(out_dir.join(format!("{label}-pure.wasm")), &pure.wasm_bytes).ok();
            std::fs::write(
                out_dir.join(format!("{label}-host.wasm")),
                &with_host.wasm_bytes,
            )
            .ok();

            println!(
                "[{label}] PURE: {}/{} callbacks ({} bytes) | unsupported: {:?}",
                pure.report.compiled_callbacks,
                pure.report.total_callbacks,
                pure.report.wasm_bytes_len,
                pure.report.unsupported_ops
            );
            println!(
                "[{label}] WITH_HOST: {}/{} callbacks ({} bytes) | unsupported: {:?}",
                with_host.report.compiled_callbacks,
                with_host.report.total_callbacks,
                with_host.report.wasm_bytes_len,
                with_host.report.unsupported_ops
            );
        }
    }

    #[test]
    fn emits_live_execution_parity_test_module() {
        let out_dir = std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../artifacts/native-export-cycle/browser-vm-profile"
        ));
        std::fs::create_dir_all(&out_dir).ok();

        // Build test cases exercising every core semantic corner case.
        let nodes = vec![
            lit(0.0),                                            // 0: 0.0
            lit(1.0),                                            // 1: 1.0
            lit(2.0),                                            // 2: 2.0
            lit(3.0),                                            // 3: 3.0
            lit(7.0),                                            // 4: 7.0
            lit(-1.0),                                           // 5: -1.0
            op("Add", vec![2, 3]),                               // 6: 2 + 3 = 5
            op("Divide", vec![6, 0]),                            // 7: 5 / 0 = NaN
            op("Not", vec![7]),                                  // 8: Not(NaN) = 0
            op("If", vec![7, 4, 2]),                             // 9: If(NaN, 7, 2) = 7
            op("Mod", vec![5, 3]),                               // 10: Mod(-1, 3) = 2
            op("Rem", vec![5, 3]),                               // 11: Rem(-1, 3) = -1
            op("SwitchIntegerWithDefault", vec![2, 0, 1, 4, 3]), // 12: disc=2 -> branch 2 -> 4
            op("Break", vec![1, 4]),                             // 13: Break(1, 7)
            op("Execute", vec![13, 2]),                          // 14: Break skips 2 -> returns 7
            op("Block", vec![14]),                               // 15: 7
            op("Break", vec![2, 3]),                             // 16: Break(2, 3)
            op("Block", vec![16]),                               // 17: inner block
            op("Block", vec![17]),                               // 18: outer block -> 3
            op("NotEqual", vec![1, 1]),                          // 19: 0
            op("While", vec![19, 4]),                            // 20: 0
            op("DoWhile", vec![4, 19]),                          // 21: body, then test 0
            op("Set", vec![0, 0, 0]),                            // 22: mem[0][0] = 0
            op("IncrementPost", vec![0, 0]), // 23: returns 1 (value after), mem[0][0]=1
            op("IncrementPre", vec![0, 0]),  // 24: returns 1 (value before), mem[0][0]=2
            op("Execute", vec![22, 23, 24]), // 25: returns 1
            // Shared DAG subtree (>= 6 nodes) referenced twice + JumpLoop counter
            op("Add", vec![1, 2]),   // 26: 1+2=3
            op("Add", vec![26, 2]),  // 27: 5
            op("Add", vec![27, 2]),  // 28: 7
            op("Add", vec![28, 2]),  // 29: 9
            op("Add", vec![29, 2]),  // 30: 11 (size >= 6)
            op("Add", vec![30, 30]), // 31: 22 (in_degree[30] == 2 -> outlined!)
            // JumpLoop: branch 0 increments mem[0][1], returns 1 if < 3 else 99
            op("Set", vec![0, 1, 0]),       // 32: mem[0][1] = 0
            op("IncrementPre", vec![0, 1]), // 33: ++mem[0][1]
            op("Less", vec![33, 3]),        // 34: mem[0][1] < 3
            op("If", vec![34, 1, 4]),       // 35: if < 3 -> 1 (jump to branch 1), else 7 (exit)
            op("IncrementPre", vec![0, 1]), // 36: branch 1: ++mem[0][1]
            op("Less", vec![36, 3]),        // 37: < 3
            op("If", vec![37, 0, 4]),       // 38: if < 3 -> 0 (jump to branch 0), else 7 (exit)
            op("JumpLoop", vec![35, 38]),   // 39: loops 0->1->0, exits returning 7
            op("Execute", vec![32, 39]),    // 40: returns 7 (mem[0][1] == 3)
            // Phase 6: slab f32.load / f32.store + out-of-bounds fallback + inlined math ops
            lit(10000.0),                                 // 41: BLOCK_TEMPORARY_MEMORY
            lit(42.5),                                    // 42: 42.5
            op("Set", vec![41, 2, 42]),                   // 43: slab[2] = 42.5
            op("Get", vec![41, 2]),                       // 44: slab[2] -> 42.5
            op("Execute", vec![43, 44]),                  // 45: slab_rw -> 42.5
            lit(999.0),                                   // 46: OOB index
            op("Get", vec![41, 46]), // 47: slab_oob -> falls back to host_mem_get(10000, 999)
            lit(0.5),                // 48
            lit(-0.5),               // 49
            lit(2.5),                // 50
            lit(-2.5),               // 51
            lit(0.49999997),         // 52
            op("Round", vec![48]),   // 53: 1.0
            op("Round", vec![49]),   // 54: -1.0
            op("Round", vec![50]),   // 55: 3.0
            op("Round", vec![51]),   // 56: -3.0
            op("Round", vec![52]),   // 57: 0.0
            op("Mod", vec![6, 0]),   // 58: Mod(5, 0) = NaN
            lit(-2.0),               // 59
            op("Sign", vec![59]),    // 60: -1.0
            op("Sign", vec![0]),     // 61: Sign(0) = 0
            op("Sign", vec![7]),     // 62: 0.0 (Sign(NaN) = 0 in 1.1.5)
            lit(-3.75),              // 63
            op("Frac", vec![63]),    // 64: 0.25 (x - floor(x))
            lit(10.0),               // 65
            lit(20.0),               // 66
            lit(1.5),                // 67
            op("Lerp", vec![65, 66, 67]), // 68: 25.0
            op("LerpClamped", vec![65, 66, 67]), // 69: 20.0
            lit(15.0),               // 70
            op("Unlerp", vec![65, 66, 70]), // 71: 0.5
            lit(25.0),               // 72
            op("UnlerpClamped", vec![65, 66, 72]), // 73: 1.0
            lit(100.0),              // 74
            lit(200.0),              // 75
            op("Remap", vec![65, 66, 74, 75, 72]), // 76: 250.0
            op("RemapClamped", vec![65, 66, 74, 75, 72]), // 77: 200.0
            // Divergence probes (Testing VM IEEE binary32 semantics; see
            // scripts/watch-jit-parity-run.mjs for the expected values).
            op("Divide", vec![0, 0]),              // 78: 0/0 = NaN
            op("Unlerp", vec![65, 65, 70]),        // 79: equal bounds -> +Inf
            op("Remap", vec![65, 65, 74, 75, 70]), // 80: equal from-bounds -> +Inf
            op("Min", vec![78, 1]),                // 81: Min(NaN, 1) -> 1
            op("Max", vec![78, 1]),                // 82: Max(NaN, 1) -> 1
            op("Clamp", vec![70, 66, 65]),         // 83: reversed bounds, x < lo -> lo = 20
            lit(100000000.0),                      // 84: 1e8 (exact in binary32)
            op("Rem", vec![84, 3]),                // 85: 1e8 rem 3 = 1
            op("Mod", vec![84, 3]),                // 86: 1e8 mod 3 = 1
        ];
        let targets = vec![
            ("add".to_owned(), 6),
            ("div_zero".to_owned(), 7),
            ("not_nan".to_owned(), 8),
            ("if_nan".to_owned(), 9),
            ("mod_neg".to_owned(), 10),
            ("rem_neg".to_owned(), 11),
            ("switch_int".to_owned(), 12),
            ("block_break1".to_owned(), 15),
            ("block_break2".to_owned(), 18),
            ("while_false".to_owned(), 20),
            ("dowhile_false".to_owned(), 21),
            ("inc_pre_post".to_owned(), 25),
            ("dag_outlined".to_owned(), 31),
            ("jumploop".to_owned(), 40),
            ("slab_rw".to_owned(), 45),
            ("slab_oob".to_owned(), 47),
            ("round_pos_half".to_owned(), 53),
            ("round_neg_half".to_owned(), 54),
            ("round_2_5".to_owned(), 55),
            ("round_neg_2_5".to_owned(), 56),
            ("round_below_half".to_owned(), 57),
            ("mod_zero".to_owned(), 58),
            ("sign_neg".to_owned(), 60),
            ("sign_zero".to_owned(), 61),
            ("sign_nan".to_owned(), 62),
            ("frac_neg".to_owned(), 64),
            ("lerp".to_owned(), 68),
            ("lerp_clamped".to_owned(), 69),
            ("unlerp".to_owned(), 71),
            ("unlerp_clamped".to_owned(), 73),
            ("remap".to_owned(), 76),
            ("remap_clamped".to_owned(), 77),
            ("unlerp_equal_bounds".to_owned(), 79),
            ("remap_equal_bounds".to_owned(), 80),
            ("min_nan".to_owned(), 81),
            ("max_nan".to_owned(), 82),
            ("clamp_reversed".to_owned(), 83),
            ("rem_large_quotient".to_owned(), 85),
            ("mod_large_quotient".to_owned(), 86),
        ];
        let compiled = compile_targets(&nodes, &targets, CompileMode::PureCompute);
        assert_eq!(
            compiled.report.compiled_callbacks,
            targets.len(),
            "parity test unsupported: {:?}",
            compiled.report.unsupported_ops
        );
        std::fs::write(out_dir.join("parity-test.wasm"), &compiled.wasm_bytes).unwrap();
    }

    /// One finding-derived graph for the WASM JIT findings parity module (VM-DISP-02).
    /// The graph shape mirrors the case of the same name in
    /// `tests/reference_vm/findings_dispositions.rs`. Seeded memory is written by a `Set`
    /// prelude wrapped in `Execute`, equivalent to the Testing VM `set_mem` call. The
    /// expected value is copied from that case; the root-crate guard
    /// `findings_jit_manifest_matches_testing_vm` fails if the copy drifts.
    struct JitFindingCase {
        finding: &'static str,
        name: &'static str,
        build: fn(&mut Vec<EngineNode>) -> usize,
        mem: &'static [(i64, usize, f64)],
        expected: f64,
    }

    fn jf_val(nodes: &mut Vec<EngineNode>, value: f64) -> usize {
        nodes.push(lit(value));
        nodes.len() - 1
    }

    fn jf_call(nodes: &mut Vec<EngineNode>, func: &str, args: &[usize]) -> usize {
        nodes.push(op(func, args.to_vec()));
        nodes.len() - 1
    }

    fn jf_zero_over_zero(nodes: &mut Vec<EngineNode>) -> usize {
        let z = jf_val(nodes, 0.0);
        jf_call(nodes, "Divide", &[z, z])
    }

    fn jit_finding_cases() -> Vec<JitFindingCase> {
        vec![
            JitFindingCase {
                finding: "B2-D1",
                name: "divide_by_zero_positive",
                build: |n| {
                    let a = jf_val(n, 1.0);
                    let b = jf_val(n, 0.0);
                    jf_call(n, "Divide", &[a, b])
                },
                mem: &[],
                expected: f64::INFINITY,
            },
            JitFindingCase {
                finding: "B2-D1",
                name: "divide_by_zero_negative",
                build: |n| {
                    let a = jf_val(n, -1.0);
                    let b = jf_val(n, 0.0);
                    jf_call(n, "Divide", &[a, b])
                },
                mem: &[],
                expected: f64::NEG_INFINITY,
            },
            JitFindingCase {
                finding: "B2-D2",
                name: "unlerp_equal_bounds_gives_positive_infinity",
                build: |n| {
                    let min = jf_val(n, 2.0);
                    let max = jf_val(n, 2.0);
                    let value = jf_val(n, 3.0);
                    jf_call(n, "Unlerp", &[min, max, value])
                },
                mem: &[],
                expected: f64::INFINITY,
            },
            JitFindingCase {
                finding: "B2-D3a",
                name: "min_nan_left_returns_other_operand",
                build: |n| {
                    let nan = jf_zero_over_zero(n);
                    let two = jf_val(n, 2.0);
                    jf_call(n, "Min", &[nan, two])
                },
                mem: &[],
                expected: 2.0,
            },
            JitFindingCase {
                finding: "B2-D3a",
                name: "min_nan_right_returns_other_operand",
                build: |n| {
                    let nan = jf_zero_over_zero(n);
                    let two = jf_val(n, 2.0);
                    jf_call(n, "Min", &[two, nan])
                },
                mem: &[],
                expected: 2.0,
            },
            JitFindingCase {
                finding: "B2-D4",
                name: "clamp_reversed_bounds_follow_branch_order",
                build: |n| {
                    let x = jf_val(n, 5.0);
                    let a = jf_val(n, 10.0);
                    let b = jf_val(n, 0.0);
                    jf_call(n, "Clamp", &[x, a, b])
                },
                mem: &[],
                expected: 10.0,
            },
            JitFindingCase {
                finding: "B2-D5",
                name: "rem_large_quotient_is_exact",
                build: |n| {
                    let a = jf_val(n, 16777215.0);
                    let b = jf_val(n, 1.75);
                    jf_call(n, "Rem", &[a, b])
                },
                mem: &[],
                expected: 0.0,
            },
            JitFindingCase {
                finding: "B2-D5",
                name: "mod_large_quotient_is_exact",
                build: |n| {
                    let a = jf_val(n, 16777215.0);
                    let b = jf_val(n, 1.75);
                    jf_call(n, "Mod", &[a, b])
                },
                mem: &[],
                expected: 0.0,
            },
            JitFindingCase {
                finding: "B4-DV1",
                name: "copy_returns_zero_and_copies_range",
                build: |n| {
                    let dst_blk = jf_val(n, 10000.0);
                    let dst = jf_val(n, 20.0);
                    let src_blk = jf_val(n, 10000.0);
                    let src = jf_val(n, 10.0);
                    let count = jf_val(n, 2.0);
                    jf_call(n, "Copy", &[src_blk, src, dst_blk, dst, count])
                },
                mem: &[(10000, 10, 7.0), (10000, 11, 8.0)],
                expected: 0.0,
            },
            JitFindingCase {
                finding: "B4-DV2",
                name: "increment_pre_returns_old_value",
                build: |n| {
                    let b = jf_val(n, 10000.0);
                    let s = jf_val(n, 7.0);
                    jf_call(n, "IncrementPre", &[b, s])
                },
                mem: &[(10000, 7, 5.0)],
                expected: 5.0,
            },
            JitFindingCase {
                finding: "B4-DV2",
                name: "increment_post_returns_new_value",
                build: |n| {
                    let b = jf_val(n, 10000.0);
                    let s = jf_val(n, 7.0);
                    jf_call(n, "IncrementPost", &[b, s])
                },
                mem: &[(10000, 7, 5.0)],
                expected: 6.0,
            },
            JitFindingCase {
                finding: "B4-DV3",
                name: "get_shifted_uses_stride",
                build: |n| {
                    let b = jf_val(n, 10000.0);
                    let x = jf_val(n, 1.0);
                    let y = jf_val(n, 2.0);
                    let s = jf_val(n, 3.0);
                    jf_call(n, "GetShifted", &[b, x, y, s])
                },
                mem: &[(10000, 7, 99.0)],
                expected: 99.0,
            },
            JitFindingCase {
                finding: "B4-DV4",
                name: "set_shifted_writes_value_at_shifted_index",
                build: |n| {
                    let b = jf_val(n, 10000.0);
                    let x = jf_val(n, 1.0);
                    let y = jf_val(n, 2.0);
                    let s = jf_val(n, 3.0);
                    let v = jf_val(n, 42.0);
                    jf_call(n, "SetShifted", &[b, x, y, s, v])
                },
                mem: &[],
                expected: 42.0,
            },
            JitFindingCase {
                finding: "B4-DV4",
                name: "set_add_shifted_reads_value_argument",
                build: |n| {
                    let b = jf_val(n, 10000.0);
                    let x = jf_val(n, 1.0);
                    let y = jf_val(n, 2.0);
                    let s = jf_val(n, 3.0);
                    let v = jf_val(n, 5.0);
                    jf_call(n, "SetAddShifted", &[b, x, y, s, v])
                },
                mem: &[(10000, 7, 10.0)],
                expected: 15.0,
            },
            JitFindingCase {
                finding: "B4-DV5",
                name: "set_add_reads_old_value_after_value_operand",
                build: |n| {
                    let b = jf_val(n, 10000.0);
                    let s = jf_val(n, 1.0);
                    let inner_b = jf_val(n, 10000.0);
                    let inner_s = jf_val(n, 1.0);
                    let inner_v = jf_val(n, 10.0);
                    let inner = jf_call(n, "Set", &[inner_b, inner_s, inner_v]);
                    jf_call(n, "SetAdd", &[b, s, inner])
                },
                mem: &[(10000, 1, 3.0)],
                expected: 20.0,
            },
            JitFindingCase {
                finding: "B5-DV1",
                name: "and_returns_last_operand_value",
                build: |n| {
                    let a = jf_val(n, 2.0);
                    let b = jf_val(n, 5.0);
                    jf_call(n, "And", &[a, b])
                },
                mem: &[],
                expected: 5.0,
            },
            JitFindingCase {
                finding: "B5-DV2",
                name: "or_returns_first_nonzero_operand",
                build: |n| {
                    let a = jf_val(n, 3.0);
                    let b = jf_val(n, 5.0);
                    jf_call(n, "Or", &[a, b])
                },
                mem: &[],
                expected: 3.0,
            },
            JitFindingCase {
                finding: "B5-DV3",
                name: "jumploop_continues_until_last_branch_then_returns_its_result",
                build: |n| {
                    let a = jf_val(n, 1.0);
                    let b = jf_val(n, 2.0);
                    let c = jf_val(n, 42.0);
                    jf_call(n, "JumpLoop", &[a, b, c])
                },
                mem: &[],
                expected: 42.0,
            },
            JitFindingCase {
                finding: "B5-DV4",
                name: "jumploop_invalid_selector_returns_zero",
                build: |n| {
                    let a = jf_val(n, 7.0);
                    let c = jf_val(n, 42.0);
                    jf_call(n, "JumpLoop", &[a, c])
                },
                mem: &[],
                expected: 0.0,
            },
            JitFindingCase {
                finding: "B6-BR",
                name: "break_leaves_the_enclosing_block_not_the_loop",
                build: |n| {
                    let one = jf_val(n, 1.0);
                    let five = jf_val(n, 5.0);
                    let seven = jf_val(n, 7.0);
                    let brk = jf_call(n, "Break", &[one, five]);
                    let looped = jf_call(n, "While", &[one, brk]);
                    let done = jf_call(n, "DoWhile", &[brk, one]);
                    let body = jf_call(n, "Execute", &[looped, done, seven]);
                    jf_call(n, "Block", &[body])
                },
                mem: &[],
                expected: 5.0,
            },
        ]
    }

    /// JSON form of an expected value: non-finite values are written as strings.
    fn jit_expected_json(value: f64) -> serde_json::Value {
        if value.is_nan() {
            serde_json::json!("NaN")
        } else if value == f64::INFINITY {
            serde_json::json!("Infinity")
        } else if value == f64::NEG_INFINITY {
            serde_json::json!("-Infinity")
        } else {
            serde_json::json!(value)
        }
    }

    /// Wide comparison of the compiled scalar and control-flow forms. Expected
    /// values come from the interpreter, which the Testing VM's conformance
    /// sweep checks over the same operand classes. Host maths is excluded: the
    /// browser supplies it from the renderer, not from the runner.
    #[test]
    fn emits_sweep_parity_test_module() {
        const VALUES: [f64; 28] = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            2.0,
            -2.0,
            3.0,
            0.5,
            -0.5,
            1.5,
            2.5,
            -2.5,
            0.25,
            7.0,
            100.0,
            -100.0,
            0.1,
            16_777_217.0,
            2_147_483_648.0,
            -2_147_483_649.0,
            1.0e20,
            1.0e39,
            -1.0e39,
            1.0e-46,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            0.999_999_9,
        ];
        const OPERATIONS: &[(&str, usize, usize)] = &[
            ("Add", 1, 4),
            ("Subtract", 1, 4),
            ("Multiply", 1, 4),
            ("Divide", 1, 4),
            ("Mod", 1, 3),
            ("Negate", 1, 1),
            ("Abs", 1, 1),
            ("Ceil", 1, 1),
            ("Floor", 1, 1),
            ("Trunc", 1, 1),
            ("Round", 1, 1),
            ("Sign", 1, 1),
            ("Frac", 1, 1),
            ("Not", 1, 1),
            ("Min", 2, 2),
            ("Max", 2, 2),
            ("Equal", 2, 2),
            ("NotEqual", 2, 2),
            ("Less", 2, 2),
            ("Greater", 2, 2),
            ("LessOr", 2, 2),
            ("GreaterOr", 2, 2),
            ("Clamp", 3, 3),
            ("Lerp", 3, 3),
            ("LerpClamped", 3, 3),
            ("Unlerp", 3, 3),
            ("UnlerpClamped", 3, 3),
            ("Remap", 5, 5),
            ("RemapClamped", 5, 5),
            ("If", 3, 3),
            ("And", 1, 4),
            ("Or", 1, 4),
            ("SwitchInteger", 1, 4),
            ("SwitchIntegerWithDefault", 2, 4),
            ("Switch", 1, 5),
            ("SwitchWithDefault", 2, 6),
            ("JumpLoop", 1, 3),
            ("Execute", 1, 3),
        ];
        fn constant(nodes: &mut Vec<EngineNode>, value: f64) -> usize {
            if value.is_finite() {
                return jf_val(nodes, value);
            }
            let zero = jf_val(nodes, 0.0);
            let numerator = jf_val(nodes, if value.is_nan() { 0.0 } else { value.signum() });
            jf_call(nodes, "Divide", &[numerator, zero])
        }

        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state as usize) % bound
        };
        let mut nodes = Vec::new();
        let mut targets = Vec::new();
        let mut names = Vec::new();
        for &(func, low, high) in OPERATIONS {
            for arity in low..=high {
                for _ in 0..200 {
                    let values: Vec<f64> = (0..arity).map(|_| VALUES[next(VALUES.len())]).collect();
                    let args: Vec<usize> =
                        values.iter().map(|&v| constant(&mut nodes, v)).collect();
                    let root = jf_call(&mut nodes, func, &args);
                    targets.push((format!("{}", targets.len()), root));
                    names.push(format!("{func}{values:?}"));
                }
            }
        }
        // Memory forms over a few Temporary Memory slots.
        for func in [
            "Set",
            "SetAdd",
            "SetSubtract",
            "SetMultiply",
            "SetDivide",
            "SetMod",
            "SetRem",
            "IncrementPre",
            "IncrementPost",
            "DecrementPre",
            "DecrementPost",
            "Get",
        ] {
            for _ in 0..200 {
                let block = jf_val(&mut nodes, 10000.0);
                let slot_value = next(4) as f64;
                let slot = jf_val(&mut nodes, slot_value);
                let stored = VALUES[next(VALUES.len())];
                let stored_node = constant(&mut nodes, stored);
                let seed = jf_call(&mut nodes, "Set", &[block, slot, stored_node]);
                let operand = VALUES[next(VALUES.len())];
                let root = match func {
                    "IncrementPre" | "IncrementPost" | "DecrementPre" | "DecrementPost" | "Get" => {
                        jf_call(&mut nodes, func, &[block, slot])
                    }
                    _ => {
                        let operand = constant(&mut nodes, operand);
                        jf_call(&mut nodes, func, &[block, slot, operand])
                    }
                };
                let after = jf_call(&mut nodes, "Get", &[block, slot]);
                for (label, last) in [("result", root), ("memory", after)] {
                    let all = if label == "result" {
                        jf_call(&mut nodes, "Execute", &[seed, last])
                    } else {
                        jf_call(&mut nodes, "Execute", &[seed, root, last])
                    };
                    targets.push((format!("{}", targets.len()), all));
                    names.push(format!(
                        "{func} {label} stored {stored:?} operand {operand:?}"
                    ));
                }
            }
        }

        let compiled = compile_targets(&nodes, &targets, CompileMode::PureCompute);
        let mut cases = Vec::new();
        for ((name, (_, root)), entry) in names.iter().zip(&targets).zip(&compiled.report.entries) {
            if !entry.fully_compiled {
                continue; // a form left to the host
            }
            let Ok(value) = crate::runtime::WatchVm::new(&nodes).execute(*root) else {
                continue;
            };
            cases.push(serde_json::json!({
                "name": name,
                "export": entry.export_name,
                "bits": format!("{:08x}", (value as f32).to_bits()),
            }));
        }
        let out_dir = match std::env::var_os("SONO_WATCH_JIT_PARITY_OUT") {
            Some(dir) => std::path::PathBuf::from(dir),
            None => std::path::PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../artifacts/native-export-cycle/browser-vm-profile"
            )),
        };
        std::fs::create_dir_all(&out_dir).expect("create parity output directory");
        std::fs::write(out_dir.join("parity-sweep.wasm"), &compiled.wasm_bytes)
            .expect("write parity-sweep.wasm");
        let manifest = serde_json::json!({"wasm": "parity-sweep.wasm", "cases": cases});
        std::fs::write(
            out_dir.join("parity-sweep-manifest.json"),
            serde_json::to_string(&manifest).expect("serialize manifest"),
        )
        .expect("write parity-sweep-manifest.json");
    }

    /// Test-only emitter for the findings parity module and its manifest. It does not change
    /// the production compiler. Callbacks the JIT cannot compile are recorded in the manifest
    /// (`compiled: false` with the unsupported op) rather than failing the emitter. The runner
    /// `web/scripts/watch-jit-findings-run.mjs` reads the manifest. Output directory:
    /// `SONO_WATCH_JIT_PARITY_OUT` when set, else the same artifact directory as
    /// `emits_live_execution_parity_test_module`.
    #[test]
    fn emits_findings_parity_test_module() {
        let out_dir = match std::env::var_os("SONO_WATCH_JIT_PARITY_OUT") {
            Some(dir) => std::path::PathBuf::from(dir),
            None => std::path::PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../artifacts/native-export-cycle/browser-vm-profile"
            )),
        };
        std::fs::create_dir_all(&out_dir).expect("create parity output directory");

        let cases = jit_finding_cases();
        let mut nodes = Vec::new();
        let mut targets = Vec::new();
        for case in &cases {
            let root = (case.build)(&mut nodes);
            let entry = if case.mem.is_empty() {
                root
            } else {
                let mut args = Vec::new();
                for &(block, index, value) in case.mem {
                    let b = jf_val(&mut nodes, block as f64);
                    let s = jf_val(&mut nodes, index as f64);
                    let v = jf_val(&mut nodes, value);
                    args.push(jf_call(&mut nodes, "Set", &[b, s, v]));
                }
                args.push(root);
                jf_call(&mut nodes, "Execute", &args)
            };
            targets.push((format!("{}::{}", case.finding, case.name), entry));
        }

        let compiled = compile_targets(&nodes, &targets, CompileMode::PureCompute);
        assert_eq!(compiled.report.total_callbacks, cases.len());
        assert_eq!(compiled.report.entries.len(), cases.len());
        std::fs::write(out_dir.join("parity-findings.wasm"), &compiled.wasm_bytes)
            .expect("write parity-findings.wasm");

        let manifest_cases: Vec<serde_json::Value> = cases
            .iter()
            .zip(&compiled.report.entries)
            .map(|(case, entry)| {
                serde_json::json!({
                    "finding": case.finding,
                    "name": case.name,
                    "root": entry.node_index,
                    "export": entry.export_name,
                    "compiled": entry.fully_compiled,
                    "unsupported_op": entry.unsupported_op,
                    "expected": jit_expected_json(case.expected),
                    "seed": case.mem.iter().map(|&(b, s, v)| serde_json::json!([b, s, v])).collect::<Vec<_>>(),
                })
            })
            .collect();
        let manifest = serde_json::json!({
            "schema": "watch-jit-findings-manifest-v1",
            "wasm": "parity-findings.wasm",
            "total_callbacks": compiled.report.total_callbacks,
            "compiled_callbacks": compiled.report.compiled_callbacks,
            "cases": manifest_cases,
        });
        let mut text = serde_json::to_string_pretty(&manifest).expect("serialize manifest");
        text.push('\n');
        std::fs::write(out_dir.join("parity-findings-manifest.json"), text)
            .expect("write parity-findings-manifest.json");
        eprintln!(
            "findings parity module: {}/{} callbacks compiled",
            compiled.report.compiled_callbacks, compiled.report.total_callbacks
        );
    }
}
