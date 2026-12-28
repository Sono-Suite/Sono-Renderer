//! Independent, test-only Reference VM Correctness Oracle for Sono-Renderer.
//!
//! This integration test intentionally avoids all production VM internals
//! (`CompiledWatchGraph`, Sono-GCC, WASM JIT, `Memory::entity_mem`, and
//! internal memory/numeric helpers). It implements a minimal, readable,
//! spec-oriented `RefVm` with plain `BTreeMap<(i64, usize), f64>` memory,
//! explicit evaluation/depth/block accounting, and a recorded side-effect log,
//! then compares results with the public `renderer::runtime::WatchVm` API.
//! That comparison is a production consistency check only: `WatchVm` output is
//! never used as an expected value, and agreement is not independent evidence.

use renderer::runtime::{AudioEffectEvent, DebugEvent, WatchVm};
use renderer::watch::EngineNode;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[path = "reference_vm/b6_regression_cases.rs"]
mod b6_regression_cases;
#[path = "reference_vm/backend_adapters.rs"]
mod backend_adapters;
#[path = "reference_vm/backend_runs.rs"]
mod backend_runs;
#[path = "reference_vm/block_write_permissions.rs"]
mod block_write_permissions;
#[path = "reference_vm/composition.rs"]
mod composition;
#[path = "reference_vm/curved_and_scheduled.rs"]
mod curved_and_scheduled;
#[path = "reference_vm/documented_operations.rs"]
mod documented_operations;
#[path = "reference_vm/effects.rs"]
mod effects;
#[path = "reference_vm/findings_dispositions.rs"]
mod findings_dispositions;
#[path = "reference_vm/guard.rs"]
mod guard;
#[path = "reference_vm/math_literals.rs"]
mod math_literals;
#[path = "reference_vm/mode_backends.rs"]
mod mode_backends;
#[path = "reference_vm/mode_contracts.rs"]
mod mode_contracts;
#[path = "reference_vm/random.rs"]
mod random;
#[path = "support/skip_report.rs"]
mod skip_report;
#[path = "reference_vm/streams_loops.rs"]
mod streams_loops;
#[path = "reference_vm/time_beat.rs"]
mod time_beat;

const DEFAULT_MAX_EVALUATIONS: usize = 100_000;
const DEFAULT_MAX_DEPTH: usize = 2048;
const I64_UPPER_BOUND_EXCLUSIVE: f64 = 9_223_372_036_854_775_808.0;
const TEMP_BLOCK: i64 = 10000;
const TEMP_SLOTS: usize = 4096;
const STACK_FP_SLOT: usize = TEMP_SLOTS - 2;
const STACK_SP_SLOT: usize = TEMP_SLOTS - 1;
const STACK_DATA_END_SLOT: usize = TEMP_SLOTS - 3;

/// Official Sonolus Watch callback lifecycle stages for memory write enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefStage {
    Preprocess,
    SpawnTime,
    DespawnTime,
    Initialize,
    UpdateSpawn,
    UpdateSequential,
    UpdateParallel,
    Terminate,
}

fn ref_block_write_allowed(block: i64, stage: RefStage) -> Option<bool> {
    use RefStage::*;
    match block {
        1001 | 2002 | 3000 | 4003 | 4103 => Some(false),
        // Official Watch block pages; literal table and provenance in
        // tests/reference_vm/block_write_permissions.rs.
        1000
        | 1005
        | 1006
        | 1007
        | 2001
        | 2003..=2005
        | 4001
        | 4005..=4006
        | 4101
        | 4104..=4106
        | 5000..=5001 => Some(stage == Preprocess),
        1002..=1004 | 2000 | 4002 | 4102 => Some(matches!(stage, Preprocess | UpdateSequential)),
        4000 | 4004 => Some(stage != UpdateSpawn),
        10000 => Some(true),
        _ => None,
    }
}

/// Read cells on which the official Watch pages disagree: the overview read table denies
/// these entity blocks at `updateSpawn`, while each block's own page allows the read. Every
/// other documented block and stage is readable according to both.
fn ref_block_read_unresolved(block: i64, stage: RefStage) -> bool {
    stage == RefStage::UpdateSpawn && matches!(block, 4000..=4006)
}

/// Recorded observable side effects produced during `RefVm` execution.
#[derive(Debug, Clone, PartialEq)]
enum RefEffect {
    MemoryRead {
        block: i64,
        slot: usize,
        value: f64,
    },
    MemoryWrite {
        block: i64,
        slot: usize,
        old: f64,
        new: f64,
    },
    Break {
        target_depth: usize,
        value: f64,
    },
    DebugLog {
        value: f64,
    },
    DebugPause,
    Draw {
        sprite_id: f64,
        corners: [[f64; 2]; 4],
        /// Depths for corners BL, TL, TR, BR (z1..z4).
        z: [f64; 4],
        alpha: f64,
    },
    Play {
        clip_id: f64,
        min_distance: f64,
        scheduled_time: Option<f64>,
    },
    Spawn {
        archetype_id: f64,
        data: Vec<f64>,
    },
    LoopedPlay {
        instance_id: i64,
        clip_id: f64,
        start_time: Option<f64>,
    },
    LoopedStop {
        loop_id: f64,
        end_time: Option<f64>,
    },
    ParticleSpawn {
        instance_id: i64,
        effect_id: f64,
        corners: [[f64; 2]; 4],
        duration: f64,
        looped: f64,
    },
    ParticleMove {
        instance_id: f64,
        corners: [[f64; 2]; 4],
    },
    ParticleDestroy {
        instance_id: f64,
    },
    /// `DrawCurvedB/BT/L/LR/R/T`: all operands in documented order (geometry not evaluated).
    CurvedDraw {
        kind: &'static str,
        operands: Vec<f64>,
    },
    /// `AddLifeScheduled(value, time)`; the meaning of `time` is unresolved.
    ScheduledLife {
        value: f64,
        time: f64,
    },
}

/// Independent, spec-oriented reference interpreter for Sonolus Watch nodes.
struct RefVm<'a> {
    nodes: &'a [EngineNode],
    memory: BTreeMap<(i64, usize), f64>,
    evaluations: usize,
    max_evaluations: usize,
    depth: usize,
    max_depth: usize,
    block_depth: usize,
    break_signal: Option<(usize, f64)>,
    effects: Vec<RefEffect>,
    lifecycle_stage: Option<RefStage>,
    skin_sprites: BTreeSet<u32>,
    effect_clips: BTreeSet<u32>,
    particle_effects: BTreeSet<u32>,
    /// xorshift32 state for Random/RandomInteger (ASSUMED initial state).
    random_state: u32,
    /// Host-provided BPM changes as (beat, bpm), sorted by beat.
    bpm_changes: Vec<(f64, f64)>,
    /// Host-provided time-scale changes as (beat, scale), sorted by beat.
    timescale_changes: Vec<(f64, f64)>,
    /// Host-provided stream tables: id -> sorted (key, value) pairs.
    host_streams: BTreeMap<i64, Vec<(f64, f64)>>,
    next_loop_instance: i64,
    next_particle_instance: i64,
}

impl<'a> RefVm<'a> {
    fn new(nodes: &'a [EngineNode]) -> Self {
        Self {
            nodes,
            memory: BTreeMap::new(),
            evaluations: 0,
            max_evaluations: DEFAULT_MAX_EVALUATIONS,
            depth: 0,
            max_depth: DEFAULT_MAX_DEPTH,
            block_depth: 0,
            break_signal: None,
            effects: Vec::new(),
            lifecycle_stage: None,
            skin_sprites: BTreeSet::new(),
            effect_clips: BTreeSet::new(),
            particle_effects: BTreeSet::new(),
            random_state: random::TEST_FIXTURE_STATE,
            bpm_changes: Vec::new(),
            timescale_changes: Vec::new(),
            host_streams: BTreeMap::new(),
            next_loop_instance: effects::ASSUMED_FIRST_INSTANCE_ID,
            next_particle_instance: effects::ASSUMED_FIRST_INSTANCE_ID,
        }
    }

    fn with_max_evaluations(mut self, max_evaluations: usize) -> Self {
        self.max_evaluations = max_evaluations;
        self
    }

    fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = max_depth;
        self
    }

    fn with_lifecycle_stage(mut self, stage: RefStage) -> Self {
        self.lifecycle_stage = Some(stage);
        self
    }

    fn checkpoint(&self) -> BTreeMap<(i64, usize), f64> {
        self.memory.clone()
    }

    fn restore(&mut self, snapshot: BTreeMap<(i64, usize), f64>) {
        self.memory = snapshot;
    }

    /// `Ok(false)` when the Sonolus v1.1.5 write-access table denies the write. `Err` is
    /// reserved for Temporary Memory slots outside RefVm's capacity.
    fn write_permitted(&self, block: i64, slot: usize) -> Result<bool, String> {
        if block == TEMP_BLOCK && slot >= TEMP_SLOTS {
            return Err(format!(
                "Temporary Memory slot {slot} out of bounds (capacity {TEMP_SLOTS})"
            ));
        }
        if let Some(stage) = self.lifecycle_stage {
            if ref_block_write_allowed(block, stage) == Some(false) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn set_mem(&mut self, block: i64, slot: usize, value: f64) {
        let rounded = f32_boundary(value);
        let old = self.memory.get(&(block, slot)).copied().unwrap_or(0.0);
        self.memory.insert((block, slot), rounded);
        self.effects.push(RefEffect::MemoryWrite {
            block,
            slot,
            old,
            new: rounded,
        });
    }

    /// Sonolus v1.1.5 `Set` silently skips a write to a
    /// block whose writable range does not admit it (for example a denied block, which has
    /// range 0). The instruction still yields its assigned value; no error is raised.
    fn set_mem_checked(&mut self, block: i64, slot: usize, value: f64) -> Result<(), String> {
        if self.write_permitted(block, slot)? {
            self.set_mem(block, slot, value);
        }
        Ok(())
    }

    fn stack_slot(&self, logical_index: i64) -> Result<usize, String> {
        if logical_index < 0 {
            return Err(format!("stack index {logical_index} must be non-negative"));
        }
        let idx = usize::try_from(logical_index)
            .map_err(|_| format!("stack index {logical_index} overflows usize"))?;
        if idx > STACK_DATA_END_SLOT {
            return Err(format!(
                "stack index {logical_index} overflows stack region"
            ));
        }
        Ok(STACK_DATA_END_SLOT - idx)
    }

    fn stack_read_raw(&mut self, logical_base: i64, offset: f64) -> Result<f64, String> {
        let off = to_i64(offset)?;
        let logical = logical_base
            .checked_add(off)
            .ok_or_else(|| "stack address overflow".to_owned())?;
        let slot = self.stack_slot(logical)?;
        Ok(self.get_mem(TEMP_BLOCK, slot))
    }

    fn stack_write_raw(
        &mut self,
        logical_base: i64,
        offset: f64,
        value: f64,
    ) -> Result<(), String> {
        let off = to_i64(offset)?;
        let logical = logical_base
            .checked_add(off)
            .ok_or_else(|| "stack address overflow".to_owned())?;
        let slot = self.stack_slot(logical)?;
        self.set_mem_checked(TEMP_BLOCK, slot, value)
    }

    fn stack_pointer(&mut self) -> i64 {
        self.get_mem(TEMP_BLOCK, STACK_SP_SLOT) as i64
    }

    fn stack_frame_pointer(&mut self) -> i64 {
        self.get_mem(TEMP_BLOCK, STACK_FP_SLOT) as i64
    }

    fn set_stack_pointer(&mut self, ptr: i64) {
        self.set_mem(TEMP_BLOCK, STACK_SP_SLOT, ptr as f64);
    }

    fn set_stack_frame_pointer(&mut self, fp: i64) {
        self.set_mem(TEMP_BLOCK, STACK_FP_SLOT, fp as f64);
    }

    fn get_mem(&mut self, block: i64, slot: usize) -> f64 {
        let value = self.memory.get(&(block, slot)).copied().unwrap_or(0.0);
        self.effects
            .push(RefEffect::MemoryRead { block, slot, value });
        value
    }

    /// Instruction-level read. Under an enforced lifecycle stage, a read whose permission is
    /// unresolved fails closed, so that no expectation can depend on either answer.
    fn read_mem(&mut self, block: i64, slot: usize) -> Result<f64, String> {
        if let Some(stage) = self.lifecycle_stage {
            if ref_block_read_unresolved(block, stage) {
                return Err(format!(
                    "read permission for block {block} at {stage:?} is unresolved"
                ));
            }
        }
        Ok(self.get_mem(block, slot))
    }

    fn execute(&mut self, entry: usize) -> Result<f64, String> {
        self.evaluations = 0;
        self.depth = 0;
        self.block_depth = 0;
        self.break_signal = None;
        self.effects.clear();
        self.eval(entry)
    }

    fn eval_arg(&mut self, node_index: usize, arg_index: usize) -> Result<f64, String> {
        let node = self
            .nodes
            .get(node_index)
            .ok_or_else(|| format!("node index {node_index} out of bounds"))?;
        let raw = node
            .args
            .get(arg_index)
            .ok_or_else(|| format!("node {node_index} missing argument {arg_index}"))?;
        let child_index = raw
            .as_u64()
            .ok_or_else(|| format!("node {node_index} argument {arg_index} is not a node index"))?
            as usize;
        self.depth += 1;
        let result = self.eval(child_index);
        self.depth -= 1;
        result
    }

    fn eval_all_args(&mut self, node_index: usize) -> Result<Vec<f64>, String> {
        let count = self
            .nodes
            .get(node_index)
            .ok_or_else(|| format!("node index {node_index} out of bounds"))?
            .args
            .len();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            out.push(self.eval_arg(node_index, i)?);
        }
        Ok(out)
    }

    fn finish_block(
        &mut self,
        this_depth: usize,
        result: Result<f64, String>,
    ) -> Result<f64, String> {
        match result {
            Ok(value) => {
                if let Some((target, break_value)) = self.break_signal {
                    if target == this_depth {
                        self.break_signal = None;
                        return Ok(break_value);
                    }
                    return Err("__ref_break__".to_owned());
                }
                Ok(value)
            }
            Err(err) if err == "__ref_break__" => {
                if let Some((target, break_value)) = self.break_signal {
                    if target == this_depth {
                        self.break_signal = None;
                        return Ok(break_value);
                    }
                }
                Err(err)
            }
            Err(err) => Err(err),
        }
    }

    fn resolve_pointed(
        &mut self,
        block_v: f64,
        idx_v: f64,
        offset: f64,
    ) -> Result<(Option<(i64, usize)>, bool), String> {
        let base_block = to_i64(block_v).ok();
        let slot0 = to_usize(idx_v).ok();
        let target_block_f = match (base_block, slot0) {
            (Some(b), Some(s)) => self.read_mem(b, s)?,
            _ => 0.0,
        };
        let slot1 = to_usize(idx_v + 1.0).ok();
        let target_base_f = match (base_block, slot1) {
            (Some(b), Some(s)) => self.read_mem(b, s)?,
            _ => 0.0,
        };
        let target_block = to_i64(target_block_f).ok();
        let target_index = to_usize(target_base_f + offset).ok();
        Ok(match (target_block, target_index) {
            (Some(b), Some(s)) => (Some((b, s)), true),
            _ => (None, false),
        })
    }

    fn apply_compound_op(op: &str, old: f64, rhs: f64) -> Result<f64, String> {
        let result = match op {
            "Set" | "SetShifted" | "SetPointed" => rhs,
            "SetAdd" | "SetAddShifted" | "SetAddPointed" => old + rhs,
            "SetSubtract" | "SetSubtractShifted" | "SetSubtractPointed" => old - rhs,
            "SetMultiply" | "SetMultiplyShifted" | "SetMultiplyPointed" => old * rhs,
            "SetDivide" | "SetDivideShifted" | "SetDividePointed" => old / rhs,
            "SetMod" | "SetModShifted" | "SetModPointed" => math_mod_f32(old, rhs),
            "SetRem" | "SetRemShifted" | "SetRemPointed" => old % rhs,
            "SetPower" | "SetPowerShifted" | "SetPowerPointed" => old.powf(rhs),
            _ => return Err(format!("unsupported compound op {op}")),
        };
        Ok(f32_boundary(result))
    }

    fn eval(&mut self, index: usize) -> Result<f64, String> {
        self.evaluations += 1;
        if self.evaluations > self.max_evaluations {
            return Err(format!(
                "RefVm evaluation limit exceeded ({})",
                self.max_evaluations
            ));
        }
        if self.depth >= self.max_depth {
            return Err(format!("RefVm recursion limit exceeded at node {index}"));
        }
        let node = self
            .nodes
            .get(index)
            .ok_or_else(|| format!("node index {index} out of bounds"))?;
        if let Some(value) = node.value.as_ref().and_then(|v| v.as_f64()) {
            return Ok(f32_boundary(value));
        }
        let func = node
            .func
            .as_deref()
            .ok_or_else(|| format!("node {index} has neither value nor func"))?;
        let count = node.args.len();

        let raw_result = match func {
            // ---------------- Scalar arithmetic (variadic, binary32 fold) ----------------
            "Add" => fold_f32(&self.eval_all_args(index)?, |a, b| a + b)?,
            "Subtract" => fold_f32(&self.eval_all_args(index)?, |a, b| a - b)?,
            "Multiply" => fold_f32(&self.eval_all_args(index)?, |a, b| a * b)?,
            "Divide" => fold_f32(&self.eval_all_args(index)?, |a, b| a / b)?,
            "Power" => fold_f32(&self.eval_all_args(index)?, |a, b| a.powf(b))?,
            "Mod" => {
                let args = self.eval_all_args(index)?;
                let (first, rest) = args
                    .split_first()
                    .ok_or_else(|| "Mod requires at least one argument".to_owned())?;
                rest.iter()
                    .fold(f32_boundary(*first), |acc, &v| math_mod_f32(acc, v))
            }
            "Rem" => fold_f32(&self.eval_all_args(index)?, |a, b| a % b)?,
            "Negate" => {
                require_arity(func, count, 1)?;
                -self.eval_arg(index, 0)?
            }
            "Abs" => {
                require_arity(func, count, 1)?;
                self.eval_arg(index, 0)?.abs()
            }
            "Min" => {
                require_arity(func, count, 2)?;
                let a = self.eval_arg(index, 0)?;
                let b = self.eval_arg(index, 1)?;
                a.min(b)
            }
            "Max" => {
                require_arity(func, count, 2)?;
                let a = self.eval_arg(index, 0)?;
                let b = self.eval_arg(index, 1)?;
                a.max(b)
            }
            "Clamp" => {
                require_arity(func, count, 3)?;
                let args = self.eval_all_args(index)?;
                let (x, lo, hi) = (args[0], args[1], args[2]);
                if x < lo {
                    lo
                } else if x > hi {
                    hi
                } else {
                    x
                }
            }
            "Lerp" | "LerpClamped" => {
                require_arity(func, count, 3)?;
                let args = self.eval_all_args(index)?;
                let (a, b, t_raw) = (args[0], args[1], args[2]);
                let t = if func == "LerpClamped" {
                    t_raw.clamp(0.0, 1.0)
                } else {
                    t_raw
                };
                f32_boundary(a + f32_boundary(f32_boundary(b - a) * t))
            }
            "Unlerp" | "UnlerpClamped" => {
                require_arity(func, count, 3)?;
                let args = self.eval_all_args(index)?;
                let (min_v, max_v, val) = (args[0], args[1], args[2]);
                let t = f32_boundary(f32_boundary(val - min_v) / f32_boundary(max_v - min_v));
                if func == "UnlerpClamped" {
                    t.clamp(0.0, 1.0)
                } else {
                    t
                }
            }
            "Remap" | "RemapClamped" => {
                require_arity(func, count, 5)?;
                let args = self.eval_all_args(index)?;
                let (from_min, from_max, to_min, to_max, val) =
                    (args[0], args[1], args[2], args[3], args[4]);
                let t_raw =
                    f32_boundary(f32_boundary(val - from_min) / f32_boundary(from_max - from_min));
                let t = if func == "RemapClamped" {
                    t_raw.clamp(0.0, 1.0)
                } else {
                    t_raw
                };
                f32_boundary(to_min + f32_boundary(f32_boundary(to_max - to_min) * t))
            }

            // ---------------- Comparisons & logic ----------------
            "Equal" | "NotEqual" | "Greater" | "GreaterOr" | "Less" | "LessOr" => {
                require_arity(func, count, 2)?;
                let a = self.eval_arg(index, 0)?;
                let b = self.eval_arg(index, 1)?;
                let matched = match func {
                    "Equal" => a == b,
                    "NotEqual" => a != b,
                    "Greater" => a > b,
                    "GreaterOr" => a >= b,
                    "Less" => a < b,
                    "LessOr" => a <= b,
                    _ => unreachable!(),
                };
                if matched {
                    1.0
                } else {
                    0.0
                }
            }
            "Not" => {
                require_arity(func, count, 1)?;
                if self.eval_arg(index, 0)? == 0.0 {
                    1.0
                } else {
                    0.0
                }
            }
            "And" => {
                if count == 0 {
                    return Err("And requires at least one argument".to_owned());
                }
                let mut last = 0.0;
                for i in 0..count {
                    last = self.eval_arg(index, i)?;
                    if last == 0.0 {
                        return Ok(0.0);
                    }
                }
                last
            }
            "Or" => {
                if count == 0 {
                    return Err("Or requires at least one argument".to_owned());
                }
                for i in 0..count {
                    let v = self.eval_arg(index, i)?;
                    if v != 0.0 {
                        return Ok(v);
                    }
                }
                0.0
            }

            // ---------------- Math ----------------
            "Floor" | "Ceil" | "Round" | "Trunc" | "Frac" | "Sign" | "Sin" | "Cos" | "Tan"
            | "Arcsin" | "Arccos" | "Arctan" | "Sinh" | "Cosh" | "Tanh" | "Log" | "Radian"
            | "Degree" => {
                require_arity(func, count, 1)?;
                let v = self.eval_arg(index, 0)?;
                match func {
                    "Floor" => v.floor(),
                    "Ceil" => v.ceil(),
                    "Round" => v.round(),
                    "Trunc" => v.trunc(),
                    // Sonolus v1.1.5 Frac: x - floor(x).
                    "Frac" => v - v.floor(),
                    // Sonolus v1.1.5 Sign: (x > 0) - (x < 0); zero and NaN give 0.
                    "Sign" => {
                        if v > 0.0 {
                            1.0
                        } else if v < 0.0 {
                            -1.0
                        } else {
                            0.0
                        }
                    }
                    "Sin" => v.sin(),
                    "Cos" => v.cos(),
                    "Tan" => v.tan(),
                    "Arcsin" => v.asin(),
                    "Arccos" => v.acos(),
                    "Arctan" => v.atan(),
                    "Sinh" => v.sinh(),
                    "Cosh" => v.cosh(),
                    "Tanh" => v.tanh(),
                    "Log" => v.ln(),
                    "Radian" => v.to_radians(),
                    "Degree" => v.to_degrees(),
                    _ => unreachable!(),
                }
            }
            "Arctan2" => {
                require_arity(func, count, 2)?;
                let y = self.eval_arg(index, 0)?;
                let x = self.eval_arg(index, 1)?;
                y.atan2(x)
            }

            // ---------------- Control flow ----------------
            "Execute" => {
                let mut last = 0.0;
                for i in 0..count {
                    last = self.eval_arg(index, i)?;
                    if self.break_signal.is_some() {
                        break;
                    }
                }
                last
            }
            "Execute0" => {
                for i in 0..count {
                    self.eval_arg(index, i)?;
                }
                0.0
            }
            "If" => {
                require_arity(func, count, 3)?;
                let cond = self.eval_arg(index, 0)?;
                if cond == 0.0 {
                    self.eval_arg(index, 2)?
                } else {
                    self.eval_arg(index, 1)?
                }
            }
            "While" => {
                if count != 1 && count != 2 {
                    return Err(format!("While requires 1 or 2 arguments, got {count}"));
                }
                let (cond, body) = if count == 1 { (None, 0) } else { (Some(0), 1) };
                self.block_depth += 1;
                let this_depth = self.block_depth;
                let loop_res = (|| -> Result<f64, String> {
                    loop {
                        if let Some(c) = cond {
                            if self.eval_arg(index, c)? == 0.0 {
                                return Ok(0.0);
                            }
                        }
                        self.eval_arg(index, body)?;
                    }
                })();
                self.block_depth -= 1;
                self.finish_block(this_depth, loop_res)?
            }
            "DoWhile" => {
                require_arity(func, count, 2)?;
                self.block_depth += 1;
                let this_depth = self.block_depth;
                let loop_res = (|| -> Result<f64, String> {
                    loop {
                        self.eval_arg(index, 0)?;
                        if self.eval_arg(index, 1)? == 0.0 {
                            return Ok(0.0);
                        }
                    }
                })();
                self.block_depth -= 1;
                self.finish_block(this_depth, loop_res)?
            }
            "Block" => {
                require_arity(func, count, 1)?;
                self.block_depth += 1;
                let this_depth = self.block_depth;
                let res = self.eval_arg(index, 0);
                self.block_depth -= 1;
                self.finish_block(this_depth, res)?
            }
            "Break" => {
                require_arity(func, count, 2)?;
                let levels = to_usize(self.eval_arg(index, 0)?)?;
                let value = self.eval_arg(index, 1)?;
                if self.block_depth == 0 {
                    return Err("Break executed outside a Block".to_owned());
                }
                if levels == 0 || levels > self.block_depth {
                    return Err(format!(
                        "Break count {levels} outside active block depth {}",
                        self.block_depth
                    ));
                }
                let target_depth = self.block_depth - levels + 1;
                self.break_signal = Some((target_depth, value));
                self.effects.push(RefEffect::Break {
                    target_depth,
                    value,
                });
                return Err("__ref_break__".to_owned());
            }
            "Switch" => {
                if count == 0 || count % 2 == 0 {
                    return Err("Switch requires discriminant and test/branch pairs".to_owned());
                }
                let disc = self.eval_arg(index, 0)?;
                let mut matched = None;
                for pair in 0..(count - 1) / 2 {
                    if disc == self.eval_arg(index, 1 + pair * 2)? {
                        matched = Some(self.eval_arg(index, 2 + pair * 2)?);
                        break;
                    }
                }
                matched.unwrap_or(0.0)
            }
            "SwitchWithDefault" => {
                if count < 2 || count % 2 != 0 {
                    return Err(
                        "SwitchWithDefault requires discriminant, pairs, and default".to_owned(),
                    );
                }
                let disc = self.eval_arg(index, 0)?;
                let pair_count = (count - 2) / 2;
                let mut matched = None;
                for pair in 0..pair_count {
                    if disc == self.eval_arg(index, 1 + pair * 2)? {
                        matched = Some(self.eval_arg(index, 2 + pair * 2)?);
                        break;
                    }
                }
                match matched {
                    Some(v) => v,
                    None => self.eval_arg(index, count - 1)?,
                }
            }
            "SwitchInteger" => {
                if count == 0 {
                    return Err("SwitchInteger requires a discriminant".to_owned());
                }
                let disc = self.eval_arg(index, 0)?;
                match (0..count - 1).find(|b| disc == *b as f64) {
                    Some(b) => self.eval_arg(index, b + 1)?,
                    None => 0.0,
                }
            }
            "SwitchIntegerWithDefault" => {
                if count < 2 {
                    return Err(
                        "SwitchIntegerWithDefault requires discriminant and default".to_owned()
                    );
                }
                let disc = self.eval_arg(index, 0)?;
                let selected = (0..count - 2)
                    .find(|b| disc == *b as f64)
                    .map(|b| b + 1)
                    .unwrap_or(count - 1);
                self.eval_arg(index, selected)?
            }

            // ---------------- Memory ----------------
            "Get" => {
                require_arity(func, count, 2)?;
                let block_v = self.eval_arg(index, 0)?;
                let slot_v = self.eval_arg(index, 1)?;
                match (to_i64(block_v).ok(), to_usize(slot_v).ok()) {
                    (Some(b), Some(s)) => self.read_mem(b, s)?,
                    _ => 0.0,
                }
            }
            "GetShifted" => {
                require_arity(func, count, 4)?;
                let block_v = self.eval_arg(index, 0)?;
                let x = self.eval_arg(index, 1)?;
                let y = self.eval_arg(index, 2)?;
                let stride = self.eval_arg(index, 3)?;
                let idx_v = x + y * stride;
                match (to_i64(block_v).ok(), to_usize(idx_v).ok()) {
                    (Some(b), Some(s)) => self.read_mem(b, s)?,
                    _ => 0.0,
                }
            }
            "GetPointed" => {
                if count < 3 {
                    return Err("GetPointed requires at least 3 arguments".to_owned());
                }
                let block_v = self.eval_arg(index, 0)?;
                let ptr_idx = self.eval_arg(index, 1)?;
                let offset = self.eval_arg(index, 2)?;
                for i in 3..count {
                    self.eval_arg(index, i)?;
                }
                let (addr, _) = self.resolve_pointed(block_v, ptr_idx, offset)?;
                match addr {
                    Some((b, s)) => self.read_mem(b, s)?,
                    None => 0.0,
                }
            }
            "Set" | "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod"
            | "SetRem" | "SetPower" => {
                require_arity(func, count, 3)?;
                let block = to_i64(self.eval_arg(index, 0)?)?;
                let slot_v = self.eval_arg(index, 1)?;
                let slot = to_usize_for_block(block, slot_v)?;
                let old = if func == "Set" {
                    0.0
                } else {
                    match slot {
                        Some(s) => self.read_mem(block, s)?,
                        None => 0.0,
                    }
                };
                let rhs = self.eval_arg(index, 2)?;
                let result = Self::apply_compound_op(func, old, rhs)?;
                if let Some(s) = slot {
                    if self.lifecycle_stage.is_some() {
                        self.set_mem_checked(block, s, result)?;
                    } else {
                        self.set_mem(block, s, result);
                    }
                }
                result
            }
            "SetShifted" | "SetAddShifted" | "SetSubtractShifted" | "SetMultiplyShifted"
            | "SetDivideShifted" | "SetModShifted" | "SetRemShifted" | "SetPowerShifted" => {
                require_arity(func, count, 5)?;
                let block = to_i64(self.eval_arg(index, 0)?)?;
                let x = self.eval_arg(index, 1)?;
                let y = self.eval_arg(index, 2)?;
                let stride = self.eval_arg(index, 3)?;
                let slot = to_usize_for_block(block, x + y * stride)?;
                let old = if func == "SetShifted" {
                    0.0
                } else {
                    match slot {
                        Some(s) => self.read_mem(block, s)?,
                        None => 0.0,
                    }
                };
                let rhs = self.eval_arg(index, 4)?;
                let result = Self::apply_compound_op(func, old, rhs)?;
                if let Some(s) = slot {
                    if self.lifecycle_stage.is_some() {
                        self.set_mem_checked(block, s, result)?;
                    } else {
                        self.set_mem(block, s, result);
                    }
                }
                result
            }
            "SetPointed" | "SetAddPointed" | "SetSubtractPointed" | "SetMultiplyPointed"
            | "SetDividePointed" | "SetModPointed" | "SetRemPointed" | "SetPowerPointed" => {
                require_arity(func, count, 4)?;
                let block_v = self.eval_arg(index, 0)?;
                let ptr_idx = self.eval_arg(index, 1)?;
                let offset = self.eval_arg(index, 2)?;
                let (addr, _) = self.resolve_pointed(block_v, ptr_idx, offset)?;
                let old = if func == "SetPointed" {
                    0.0
                } else {
                    match addr {
                        Some((b, s)) => self.read_mem(b, s)?,
                        None => 0.0,
                    }
                };
                let rhs = self.eval_arg(index, 3)?;
                let result = Self::apply_compound_op(func, old, rhs)?;
                if let Some((b, s)) = addr {
                    if self.lifecycle_stage.is_some() {
                        self.set_mem_checked(b, s, result)?;
                    } else {
                        self.set_mem(b, s, result);
                    }
                }
                result
            }
            "IncrementPre"
            | "IncrementPost"
            | "DecrementPre"
            | "DecrementPost"
            | "IncrementPrePointed"
            | "IncrementPostPointed"
            | "DecrementPrePointed"
            | "DecrementPostPointed" => {
                let pointed = func.ends_with("Pointed");
                require_arity(func, count, if pointed { 3 } else { 2 })?;
                let addr = if pointed {
                    let block_v = self.eval_arg(index, 0)?;
                    let ptr_idx = self.eval_arg(index, 1)?;
                    let offset = self.eval_arg(index, 2)?;
                    self.resolve_pointed(block_v, ptr_idx, offset)?.0
                } else {
                    let block = to_i64(self.eval_arg(index, 0)?)?;
                    let slot = to_usize_for_block(block, self.eval_arg(index, 1)?)?;
                    slot.map(|s| (block, s))
                };
                let old = match addr {
                    Some((b, s)) => self.read_mem(b, s)?,
                    None => 0.0,
                };
                let delta = if func.starts_with("Increment") {
                    1.0
                } else {
                    -1.0
                };
                let new = f32_boundary(old + delta);
                if let Some((b, s)) = addr {
                    if self.lifecycle_stage.is_some() {
                        self.set_mem_checked(b, s, new)?;
                    } else {
                        self.set_mem(b, s, new);
                    }
                }
                // Official Sonolus convention: Pre returns old, Post returns new.
                if func.contains("Pre") {
                    old
                } else {
                    new
                }
            }
            "IncrementPreShifted"
            | "IncrementPostShifted"
            | "DecrementPreShifted"
            | "DecrementPostShifted" => {
                require_arity(func, count, 4)?;
                let block = to_i64(self.eval_arg(index, 0)?)?;
                let x = self.eval_arg(index, 1)?;
                let y = self.eval_arg(index, 2)?;
                let stride = self.eval_arg(index, 3)?;
                let slot = to_usize_for_block(block, x + y * stride)?;
                let old = match slot {
                    Some(s) => self.read_mem(block, s)?,
                    None => 0.0,
                };
                let delta = if func.starts_with("Increment") {
                    1.0
                } else {
                    -1.0
                };
                let new = f32_boundary(old + delta);
                if let Some(s) = slot {
                    if self.lifecycle_stage.is_some() {
                        self.set_mem_checked(block, s, new)?;
                    } else {
                        self.set_mem(block, s, new);
                    }
                }
                if func.contains("Pre") {
                    old
                } else {
                    new
                }
            }

            // ---------------- Judgment ----------------
            "Judge" | "JudgeSimple" => {
                let expected = if func == "Judge" { 8 } else { 5 };
                require_arity(func, count, expected)?;
                // Sonolus v1.1.5 Judge/JudgeSimple take Single operands and subtract in Single.
                let args: Vec<f64> = self
                    .eval_all_args(index)?
                    .into_iter()
                    .map(f32_boundary)
                    .collect();
                let distance = f32_boundary(args[0] - args[1]);
                let (perfect, great, good) = if func == "Judge" {
                    ((args[2], args[3]), (args[4], args[5]), (args[6], args[7]))
                } else {
                    (
                        (-args[2], args[2]),
                        (-args[3], args[3]),
                        (-args[4], args[4]),
                    )
                };
                let in_range = |(lo, hi): (f64, f64)| distance >= lo && distance <= hi;
                if in_range(perfect) {
                    1.0
                } else if in_range(great) {
                    2.0
                } else if in_range(good) {
                    3.0
                } else {
                    0.0
                }
            }

            // ---------------- Overlap-safe Memory Copy ----------------
            "Copy" => {
                require_arity(func, count, 5)?;
                let src_block = to_i64(self.eval_arg(index, 0)?)?;
                let src_idx = to_usize(self.eval_arg(index, 1)?)?;
                let dst_block = to_i64(self.eval_arg(index, 2)?)?;
                let dst_idx = to_usize(self.eval_arg(index, 3)?)?;
                let len = to_usize(self.eval_arg(index, 4)?)?;
                let mut snapshot = Vec::with_capacity(len);
                for offset in 0..len {
                    snapshot.push(self.read_mem(src_block, src_idx + offset)?);
                }
                for (offset, value) in snapshot.into_iter().enumerate() {
                    if self.lifecycle_stage.is_some() {
                        self.set_mem_checked(dst_block, dst_idx + offset, value)?;
                    } else {
                        self.set_mem(dst_block, dst_idx + offset, value);
                    }
                }
                0.0
            }

            // ---------------- Watch no-ops that still evaluate operands ----------------
            "StreamSet" => {
                require_arity(func, count, 3)?;
                let _ = self.eval_all_args(index)?;
                0.0
            }
            "ExportValue" => {
                require_arity(func, count, 2)?;
                let _ = self.eval_all_args(index)?;
                0.0
            }

            // ---------------- Debug & Resource queries ----------------
            "DebugLog" => {
                require_arity(func, count, 1)?;
                let value = self.eval_arg(index, 0)?;
                self.effects.push(RefEffect::DebugLog { value });
                0.0
            }
            "DebugPause" => {
                require_arity(func, count, 0)?;
                self.effects.push(RefEffect::DebugPause);
                0.0
            }
            "HasSkinSprite" | "HasEffectClip" | "HasParticleEffect" => {
                require_arity(func, count, 1)?;
                let id = to_i64(self.eval_arg(index, 0)?)?;
                let ok = match u32::try_from(id) {
                    Ok(id) => match func {
                        "HasSkinSprite" => self.skin_sprites.contains(&id),
                        "HasEffectClip" => self.effect_clips.contains(&id),
                        _ => self.particle_effects.contains(&id),
                    },
                    Err(_) => false,
                };
                if ok {
                    1.0
                } else {
                    0.0
                }
            }

            // ---------------- External event recording (Draw / Play / Spawn) ----------------
            "Draw" => {
                // Official Draw page: id, four corners, z1, alpha, optional z2-z4.
                // 1.1.5 Compile (static) carries operand counts 11 and 14. Counts 12
                // and 13 are unspecified and fail closed. Absent z2-z4 reuse z1 (policy
                // that production also follows; ASSUMPTION, not official, not independent).
                if count != 11 && count != 14 {
                    return Err(format!("Draw expects 11 or 14 args, got {count}"));
                }
                let a = self.eval_all_args(index)?;
                let z = if count == 14 {
                    [a[9], a[11], a[12], a[13]]
                } else {
                    [a[9]; 4]
                };
                self.effects.push(RefEffect::Draw {
                    sprite_id: a[0],
                    corners: [[a[1], a[2]], [a[3], a[4]], [a[5], a[6]], [a[7], a[8]]],
                    z,
                    alpha: a[10],
                });
                0.0
            }
            "Play" => {
                require_arity(func, count, 2)?;
                let clip_id = self.eval_arg(index, 0)?;
                let min_distance = self.eval_arg(index, 1)?;
                self.effects.push(RefEffect::Play {
                    clip_id,
                    min_distance,
                    scheduled_time: None,
                });
                0.0
            }
            "PlayScheduled" => {
                require_arity(func, count, 3)?;
                let clip_id = self.eval_arg(index, 0)?;
                let time = self.eval_arg(index, 1)?;
                let min_distance = self.eval_arg(index, 2)?;
                self.effects.push(RefEffect::Play {
                    clip_id,
                    min_distance,
                    scheduled_time: Some(time),
                });
                0.0
            }
            "Spawn" => {
                if count == 0 {
                    return Err("Spawn requires at least an archetype id".to_owned());
                }
                let args = self.eval_all_args(index)?;
                self.effects.push(RefEffect::Spawn {
                    archetype_id: args[0],
                    data: args[1..].to_vec(),
                });
                0.0
            }

            // ---------------- Curved draws and scheduled life (Phase 1 completion) ----------------
            "DrawCurvedB" | "DrawCurvedBT" | "DrawCurvedL" | "DrawCurvedLR" | "DrawCurvedR"
            | "DrawCurvedT" => curved_and_scheduled::eval_curved(self, index, func)?,
            "AddLifeScheduled" => curved_and_scheduled::eval_add_life_scheduled(self, index)?,

            // ---------------- Stack operations (block 10000 layout) ----------------
            "StackInit" => {
                require_arity(func, count, 0)?;
                self.set_stack_pointer(-1);
                self.set_stack_frame_pointer(-1);
                0.0
            }
            "StackEnter" => {
                require_arity(func, count, 1)?;
                let size = to_i64(self.eval_arg(index, 0)?)?;
                let next_fp = self.stack_pointer().wrapping_add(1);
                self.set_stack_pointer(next_fp);
                let prev_fp = self.stack_frame_pointer();
                self.stack_write_raw(next_fp, 0.0, prev_fp as f64)?;
                self.set_stack_frame_pointer(next_fp);
                self.set_stack_pointer(next_fp.wrapping_add(size));
                0.0
            }
            "StackLeave" => {
                require_arity(func, count, 0)?;
                let fp = self.stack_frame_pointer();
                self.set_stack_pointer(fp);
                let prev_fp = self.stack_read_raw(fp, 0.0)? as i64;
                self.set_stack_frame_pointer(prev_fp);
                self.set_stack_pointer(fp.wrapping_sub(1));
                0.0
            }
            "StackGrow" => {
                require_arity(func, count, 1)?;
                let size = to_i64(self.eval_arg(index, 0)?)?;
                let ptr = self.stack_pointer().wrapping_add(size);
                self.set_stack_pointer(ptr);
                ptr as f64
            }
            "StackPush" => {
                require_arity(func, count, 1)?;
                let value = self.eval_arg(index, 0)?;
                let ptr = self.stack_pointer().wrapping_add(1);
                self.set_stack_pointer(ptr);
                self.stack_write_raw(ptr, 0.0, value)?;
                ptr as f64
            }
            "StackPop" => {
                require_arity(func, count, 0)?;
                let ptr = self.stack_pointer();
                let value = self.stack_read_raw(ptr, 0.0)?;
                self.set_stack_pointer(ptr.wrapping_sub(1));
                value
            }
            "StackGet" | "StackGetFrame" => {
                require_arity(func, count, 1)?;
                let offset = self.eval_arg(index, 0)?;
                let base = if func == "StackGet" {
                    self.stack_pointer()
                } else {
                    self.stack_frame_pointer()
                };
                self.stack_read_raw(base, offset)?
            }
            "StackSet" | "StackSetFrame" => {
                require_arity(func, count, 2)?;
                let offset = self.eval_arg(index, 0)?;
                let value = self.eval_arg(index, 1)?;
                let base = if func == "StackSet" {
                    self.stack_pointer()
                } else {
                    self.stack_frame_pointer()
                };
                self.stack_write_raw(base, offset, value)?;
                // Official pages: returns the assigned value.
                f32_boundary(value)
            }
            "StackGetPointer" => {
                require_arity(func, count, 0)?;
                self.stack_pointer() as f64
            }
            "StackSetPointer" => {
                require_arity(func, count, 1)?;
                let ptr = to_i64(self.eval_arg(index, 0)?)?;
                self.set_stack_pointer(ptr);
                0.0
            }
            "StackGetFramePointer" => {
                require_arity(func, count, 0)?;
                self.stack_frame_pointer() as f64
            }
            "StackSetFramePointer" => {
                require_arity(func, count, 1)?;
                let fp = to_i64(self.eval_arg(index, 0)?)?;
                self.set_stack_frame_pointer(fp);
                0.0
            }

            // ---------------- Random, time/beat, streams, loops, particles (VM-1 P2-P5) ----------------
            "Random" | "RandomInteger" => random::eval(self, index, func)?,
            "BeatToTime"
            | "BeatToStartingTime"
            | "BeatToBPM"
            | "BeatToStartingBeat"
            | "TimeToScaledTime"
            | "TimeToTimeScale"
            | "TimeToStartingTime"
            | "TimeToStartingScaledTime" => time_beat::eval(self, index, func)?,
            "StreamHas" | "StreamGetValue" | "StreamGetPreviousKey" | "StreamGetNextKey" => {
                streams_loops::eval_stream(self, index, func)?
            }
            "JumpLoop" => streams_loops::eval_jump_loop(self, index)?,
            "PlayLooped" | "PlayLoopedScheduled" | "StopLooped" | "StopLoopedScheduled" => {
                effects::eval_looped(self, index, func)?
            }
            "SpawnParticleEffect" | "MoveParticleEffect" | "DestroyParticleEffect" => {
                effects::eval_particle(self, index, func)?
            }

            // ---------------- Easing curves (36 ops) ----------------
            name if name.starts_with("Ease") => {
                require_arity(func, count, 1)?;
                let x = self.eval_arg(index, 0)?;
                ref_ease(name, x).ok_or_else(|| format!("RefVm unsupported opcode: {name}"))?
            }

            other => return Err(format!("RefVm unsupported opcode: {other}")),
        };

        Ok(f32_boundary(raw_result))
    }
}

fn ref_ease(name: &str, value: f64) -> Option<f64> {
    let suffix = name.strip_prefix("Ease")?;
    let (direction, family) = ["InOut", "OutIn", "In", "Out"]
        .into_iter()
        .find_map(|d| suffix.strip_prefix(d).map(|f| (d, f)))?;
    if !matches!(
        family,
        "Sine" | "Quad" | "Cubic" | "Quart" | "Quint" | "Expo" | "Circ" | "Back" | "Elastic"
    ) {
        return None;
    }

    fn ease_in(family: &str, x: f64) -> f64 {
        match family {
            "Sine" => 1.0 - (x * std::f64::consts::FRAC_PI_2).cos(),
            "Quad" => x * x,
            "Cubic" => x * x * x,
            "Quart" => x * x * x * x,
            "Quint" => x * x * x * x * x,
            "Expo" => {
                if x == 0.0 {
                    0.0
                } else {
                    (10.0 * x - 10.0).exp2()
                }
            }
            "Circ" => 1.0 - (1.0 - x * x).sqrt(),
            "Back" => {
                const C1: f64 = 1.70158;
                const C3: f64 = C1 + 1.0;
                C3 * x * x * x - C1 * x * x
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    -(10.0 * x - 10.0).exp2()
                        * ((x * 10.0 - 10.75) * (2.0 * std::f64::consts::PI / 3.0)).sin()
                }
            }
            _ => unreachable!(),
        }
    }

    fn ease_out(family: &str, x: f64) -> f64 {
        match family {
            "Sine" => (x * std::f64::consts::FRAC_PI_2).sin(),
            "Quad" => 1.0 - (1.0 - x) * (1.0 - x),
            "Cubic" => {
                let t = 1.0 - x;
                1.0 - t * t * t
            }
            "Quart" => {
                let t = 1.0 - x;
                1.0 - t * t * t * t
            }
            "Quint" => {
                let t = 1.0 - x;
                1.0 - t * t * t * t * t
            }
            "Expo" => {
                if x == 1.0 {
                    1.0
                } else {
                    -((-10.0 * x) * std::f64::consts::LN_2).exp_m1()
                }
            }
            "Circ" => (1.0 - (x - 1.0) * (x - 1.0)).sqrt(),
            "Back" => {
                const C1: f64 = 1.70158;
                const C3: f64 = C1 + 1.0;
                let t = x - 1.0;
                1.0 + C3 * t * t * t + C1 * t * t
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    (-10.0 * x).exp2()
                        * ((x * 10.0 - 0.75) * (2.0 * std::f64::consts::PI / 3.0)).sin()
                        + 1.0
                }
            }
            _ => unreachable!(),
        }
    }

    Some(match direction {
        "In" => ease_in(family, value),
        "Out" => ease_out(family, value),
        "InOut" => match family {
            "Back" => {
                const C1: f64 = 1.70158;
                let c2 = C1 * 1.525;
                if value < 0.5 {
                    let d = 2.0 * value;
                    d * d * ((c2 + 1.0) * d - c2) / 2.0
                } else {
                    let s = 2.0 * value - 2.0;
                    (s * s * ((c2 + 1.0) * s + c2) + 2.0) / 2.0
                }
            }
            "Elastic" => {
                if value == 0.0 {
                    0.0
                } else if value == 1.0 {
                    1.0
                } else {
                    let c5 = 2.0 * std::f64::consts::PI / 4.5;
                    if value < 0.5 {
                        -((20.0 * value - 10.0).exp2() * ((20.0 * value - 11.125) * c5).sin()) / 2.0
                    } else {
                        (((-20.0 * value + 10.0).exp2()) * ((20.0 * value - 11.125) * c5).sin())
                            / 2.0
                            + 1.0
                    }
                }
            }
            _ => {
                if value < 0.5 {
                    ease_in(family, value * 2.0) / 2.0
                } else {
                    ease_out(family, value * 2.0 - 1.0) / 2.0 + 0.5
                }
            }
        },
        "OutIn" => {
            if value < 0.5 {
                ease_out(family, value * 2.0) / 2.0
            } else {
                ease_in(family, value * 2.0 - 1.0) / 2.0 + 0.5
            }
        }
        _ => return None,
    })
}

fn f32_boundary(v: f64) -> f64 {
    f64::from(v as f32)
}

fn math_mod_f32(lhs: f64, rhs: f64) -> f64 {
    let l = lhs as f32;
    let r = rhs as f32;
    f64::from(((l % r) + r) % r)
}

fn fold_f32(values: &[f64], op: impl Fn(f64, f64) -> f64) -> Result<f64, String> {
    let (first, rest) = values
        .split_first()
        .ok_or_else(|| "variadic op requires at least one argument".to_owned())?;
    Ok(rest
        .iter()
        .fold(f32_boundary(*first), |acc, &v| f32_boundary(op(acc, v))))
}

fn require_arity(func: &str, got: usize, expected: usize) -> Result<(), String> {
    if got != expected {
        return Err(format!("{func} expects {expected} args, got {got}"));
    }
    Ok(())
}

fn to_i64(value: f64) -> Result<i64, String> {
    if !value.is_finite()
        || value.fract() != 0.0
        || value < i64::MIN as f64
        || value >= I64_UPPER_BOUND_EXCLUSIVE
    {
        return Err(format!("expected finite integer, got {value}"));
    }
    Ok(value as i64)
}

fn to_usize(value: f64) -> Result<usize, String> {
    let upper = (usize::MAX as u128 + 1) as f64;
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value >= upper {
        return Err(format!("expected finite non-negative integer, got {value}"));
    }
    Ok(value as usize)
}

fn to_usize_for_block(block: i64, value: f64) -> Result<Option<usize>, String> {
    if matches!(block, 4000..=4002) && value.is_finite() && value < 0.0 {
        return Ok(None);
    }
    to_usize(value).map(Some)
}

// ---------------- Graph builder helpers ----------------

struct Graph {
    nodes: Vec<EngineNode>,
}

impl Graph {
    fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    fn val(&mut self, v: f64) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(EngineNode {
            func: None,
            args: Vec::new(),
            value: Some(json!(v)),
            extra: BTreeMap::new(),
        });
        idx
    }

    fn call(&mut self, func: &str, args: &[usize]) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(EngineNode {
            func: Some(func.to_owned()),
            args: args.iter().map(|&a| json!(a)).collect(),
            value: None,
            extra: BTreeMap::new(),
        });
        idx
    }
}

/// Deterministic xorshift64 PRNG for seeded randomized testing.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn usize(&mut self, max: usize) -> usize {
        (self.next() as usize) % max
    }

    fn choice<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.usize(items.len())]
    }
}

fn assert_f64_same_value(actual: f64, expected: f64, context: &str) {
    if actual.is_nan() && expected.is_nan() {
        return;
    }
    assert_eq!(
        actual.to_bits(),
        expected.to_bits(),
        "{context}: bit mismatch (actual={actual} [0x{:016x}], expected={expected} [0x{:016x}])",
        actual.to_bits(),
        expected.to_bits()
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VmErrorKind {
    EvalLimit,
    StackDepth,
    WriteDenied,
    InvalidAddress,
    InvalidArg,
    UnsupportedOp,
    Other,
}

fn classify_vm_error(message: &str) -> VmErrorKind {
    let lower = message.to_ascii_lowercase();
    if lower.contains("evaluation limit") || lower.contains("eval limit") {
        VmErrorKind::EvalLimit
    } else if lower.contains("recursion limit") || lower.contains("stack depth") {
        VmErrorKind::StackDepth
    } else if lower.contains("read-only") || lower.contains("denied") {
        VmErrorKind::WriteDenied
    } else if lower.contains("stack index")
        || lower.contains("out of range")
        || lower.contains("out of bounds")
        || lower.contains("exceeds")
        || lower.contains("invalid node")
        || lower.contains("invalid address")
        || lower.contains("missing node")
        || lower.contains("address")
    {
        VmErrorKind::InvalidAddress
    } else if lower.contains("unsupported")
        || lower.contains("unknown")
        || lower.contains("strict policy rejects")
    {
        VmErrorKind::UnsupportedOp
    } else if lower.contains("requires")
        || lower.contains("expects")
        || lower.contains("expected finite")
        || lower.contains("does not take arguments")
        || lower.contains("must be")
        || lower.contains("invalid")
        || lower.contains("got ")
        || lower.contains("outside a block")
        || lower.contains("__ref_break__")
    {
        VmErrorKind::InvalidArg
    } else {
        VmErrorKind::Other
    }
}

fn assert_parity_with_memory(
    nodes: &[EngineNode],
    entry: usize,
    initial_mem: &[(i64, usize, f64)],
    watched_slots: &[(i64, usize)],
    context: &str,
) -> (f64, Vec<RefEffect>) {
    let mut ref_vm = RefVm::new(nodes);
    let mut prod_vm = WatchVm::new(nodes);
    for &(b, s, v) in initial_mem {
        ref_vm.set_mem(b, s, v);
        prod_vm.memory.set(b, s, v);
    }
    let ref_res = ref_vm.execute(entry);
    let prod_res = prod_vm.execute(entry);
    let mut mismatches = Vec::new();
    match (&ref_res, &prod_res) {
        (Ok(rv), Ok(pv)) => {
            if !same_f64_bits(*pv, *rv) {
                mismatches.push(format!("result: RefVm {} / WatchVm {}", fx(*rv), fx(*pv)));
            }
        }
        (Err(re), Err(pe)) => {
            let pe_msg = pe.to_string();
            let ref_kind = classify_vm_error(re);
            let prod_kind = classify_vm_error(&pe_msg);
            if prod_kind != ref_kind {
                mismatches.push(format!(
                    "error kind: RefVm {ref_kind:?} ({re}) / WatchVm {prod_kind:?} ({pe_msg})"
                ));
            }
        }
        _ => panic!(
            "{context}: Ok/Err divergence!\n  RefVm:  {ref_res:?}\n  WatchVm: {prod_res:?}\n  nodes: {nodes:?}"
        ),
    }
    // Memory and effects are compared on both the success and the error path.
    mismatches.extend(state_mismatches(
        &ref_vm,
        &prod_vm,
        nodes,
        watched_slots,
        initial_mem,
    ));
    assert!(
        mismatches.is_empty(),
        "{context}: complete-state mismatches:\n  {}\n  nodes: {nodes:?}",
        mismatches.join("\n  ")
    );
    let value = ref_res.as_ref().map_or(0.0, |v| *v);
    (value, ref_vm.effects)
}

/// Bit-exact f64 equality where all NaNs compare equal.
fn same_f64_bits(actual: f64, expected: f64) -> bool {
    (actual.is_nan() && expected.is_nan()) || actual.to_bits() == expected.to_bits()
}

/// Canonical text for an f64: bit pattern, with every NaN folded to one form.
fn fx(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else {
        format!("{:016x}", value.to_bits())
    }
}

fn fx_list(values: &[f64]) -> String {
    values.iter().map(|&v| fx(v)).collect::<Vec<_>>().join(",")
}

/// Integer-valued literal numbers in the graph: the candidate memory blocks
/// that a production write can target without being named by RefVm.
fn literal_integer_blocks(nodes: &[EngineNode]) -> BTreeSet<i64> {
    nodes
        .iter()
        .filter_map(|n| n.value.as_ref()?.as_f64())
        .filter(|v| v.fract() == 0.0 && v.abs() < 1.0e6)
        .map(|v| v as i64)
        .collect()
}

/// Comparable effect records, as (category, canonical text). Looped-audio,
/// particle and memory-trace records are excluded here; they are compared by
/// the dedicated differential tests in `reference_vm/effects.rs`.
fn ref_effect_records(effects: &[RefEffect]) -> Vec<(&'static str, String)> {
    effects
        .iter()
        .filter_map(|e| match e {
            RefEffect::Draw {
                sprite_id,
                corners,
                z,
                alpha,
            } => {
                let flat: Vec<f64> = corners.iter().flatten().copied().collect();
                Some((
                    "draw",
                    format!(
                        "{} {} {} {}",
                        fx(*sprite_id),
                        fx_list(&flat),
                        fx_list(z),
                        fx(*alpha)
                    ),
                ))
            }
            RefEffect::Spawn { archetype_id, data } => Some((
                "spawn",
                format!("{} [{}]", fx(*archetype_id), fx_list(data)),
            )),
            RefEffect::Play {
                clip_id,
                min_distance,
                scheduled_time: None,
            } => Some(("play", format!("{} {}", fx(*clip_id), fx(*min_distance)))),
            RefEffect::Play {
                clip_id,
                min_distance,
                scheduled_time: Some(time),
            } => Some((
                "scheduled-play",
                format!("{} {} {}", fx(*clip_id), fx(*min_distance), fx(*time)),
            )),
            RefEffect::DebugLog { value } => Some(("debug-log", fx(*value))),
            RefEffect::DebugPause => Some(("debug-pause", String::new())),
            _ => None,
        })
        .collect()
}

fn prod_effect_records(vm: &WatchVm<'_>) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for d in &vm.display_list.sprites {
        let flat: Vec<f64> = d.corners.iter().flatten().copied().collect();
        out.push((
            "draw",
            format!(
                "{} {} {} {}",
                fx(d.sprite_id as f64),
                fx_list(&flat),
                fx_list(&d.z),
                fx(d.alpha)
            ),
        ));
    }
    for s in &vm.spawn_queue {
        out.push((
            "spawn",
            format!("{} [{}]", fx(s.archetype_id as f64), fx_list(&s.data)),
        ));
    }
    for a in &vm.audio_events {
        if let AudioEffectEvent::Play {
            clip_id,
            minimum_distance,
            ..
        } = a
        {
            out.push((
                "play",
                format!("{} {}", fx(*clip_id as f64), fx(*minimum_distance)),
            ));
        }
    }
    for s in &vm.scheduled_effects {
        out.push((
            "scheduled-play",
            format!(
                "{} {} {}",
                fx(s.clip_id as f64),
                fx(s.minimum_distance),
                fx(s.time)
            ),
        ));
    }
    for d in &vm.debug_events {
        match d {
            DebugEvent::Log { value, .. } => out.push(("debug-log", fx(*value))),
            DebugEvent::Pause { .. } => out.push(("debug-pause", String::new())),
        }
    }
    out
}

/// Every difference in memory and comparable effects between the two VMs.
fn state_mismatches(
    ref_vm: &RefVm<'_>,
    prod_vm: &WatchVm<'_>,
    nodes: &[EngineNode],
    watched_slots: &[(i64, usize)],
    initial_mem: &[(i64, usize, f64)],
) -> Vec<String> {
    let mut out = Vec::new();

    // Memory: union of candidate blocks; slots compared over the union, with
    // absent entries read as +0.0 on both sides.
    let mut blocks = literal_integer_blocks(nodes);
    blocks.extend(watched_slots.iter().map(|&(b, _)| b));
    blocks.extend(initial_mem.iter().map(|&(b, _, _)| b));
    blocks.extend(ref_vm.memory.keys().map(|&(b, _)| b));
    for block in blocks {
        let prod: BTreeMap<usize, f64> = prod_vm
            .memory
            .entries_for_block(block)
            .into_iter()
            .collect();
        let refs: BTreeMap<usize, f64> = ref_vm
            .memory
            .iter()
            .filter(|(&(b, _), _)| b == block)
            .map(|(&(_, s), &v)| (s, v))
            .collect();
        let slots: BTreeSet<usize> = prod.keys().chain(refs.keys()).copied().collect();
        for slot in slots {
            let r = refs.get(&slot).copied().unwrap_or(0.0);
            let p = prod.get(&slot).copied().unwrap_or(0.0);
            if !same_f64_bits(p, r) {
                out.push(format!(
                    "memory[{block}, {slot}]: RefVm {} / WatchVm {}",
                    fx(r),
                    fx(p)
                ));
            }
        }
    }

    // Effects: per category, in record order.
    let ref_records = ref_effect_records(&ref_vm.effects);
    let prod_records = prod_effect_records(prod_vm);
    let categories = [
        "draw",
        "spawn",
        "play",
        "scheduled-play",
        "debug-log",
        "debug-pause",
    ];
    for category in categories {
        let r: Vec<&String> = ref_records
            .iter()
            .filter(|(c, _)| *c == category)
            .map(|(_, t)| t)
            .collect();
        let p: Vec<&String> = prod_records
            .iter()
            .filter(|(c, _)| *c == category)
            .map(|(_, t)| t)
            .collect();
        if r != p {
            out.push(format!(
                "effects[{category}]: RefVm {} record(s) {r:?} / WatchVm {} record(s) {p:?}",
                r.len(),
                p.len()
            ));
        }
    }
    out
}

#[test]
fn state_comparison_detects_seeded_memory_and_effect_differences() {
    // The complete-state helper must flag differences, not pass vacuously.
    let mut g = Graph::new();
    let block = g.val(10000.0);
    let index = g.val(3.0);
    let value = g.val(2.5);
    let entry = g.call("Set", &[block, index, value]);
    let nodes = g.nodes;

    let mut ref_vm = RefVm::new(&nodes);
    let mut prod_vm = WatchVm::new(&nodes);
    ref_vm.execute(entry).unwrap();
    prod_vm.execute(entry).unwrap();
    assert!(state_mismatches(&ref_vm, &prod_vm, &nodes, &[], &[]).is_empty());

    // Seeded RefVm-only memory write in a block that no node names directly.
    ref_vm.set_mem(77, 5, 1.0);
    let mismatches = state_mismatches(&ref_vm, &prod_vm, &nodes, &[], &[]);
    assert!(
        mismatches.iter().any(|m| m.starts_with("memory[77, 5]")),
        "seeded memory difference not detected: {mismatches:?}"
    );

    // Seeded RefVm-only debug record.
    ref_vm.effects.push(RefEffect::DebugLog { value: 4.0 });
    let mismatches = state_mismatches(&ref_vm, &prod_vm, &nodes, &[], &[]);
    assert!(
        mismatches
            .iter()
            .any(|m| m.starts_with("effects[debug-log]")),
        "seeded effect difference not detected: {mismatches:?}"
    );
}

// =========================================================================
// 1. Official-spec expected-value unit tests (independent of WatchVm)
// =========================================================================

#[test]
fn ref_vm_special_float_and_signed_zero_semantics() {
    let mut g = Graph::new();
    let neg_zero = g.val(-0.0);
    let pos_zero = g.val(0.0);
    let one = g.val(1.0);
    let neg_one = g.val(-1.0);

    // Single-arg Add preserves -0.0.
    let add_nz = g.call("Add", &[neg_zero]);
    // Division by zero follows IEEE-754.
    let div_pos = g.call("Divide", &[one, pos_zero]);
    let div_neg = g.call("Divide", &[neg_one, pos_zero]);
    let div_nan = g.call("Divide", &[pos_zero, pos_zero]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(add_nz).unwrap().to_bits(), (-0.0_f64).to_bits());
    assert_eq!(vm.execute(div_pos).unwrap(), f64::INFINITY);
    assert_eq!(vm.execute(div_neg).unwrap(), f64::NEG_INFINITY);
    assert!(vm.execute(div_nan).unwrap().is_nan());
}

#[test]
fn ref_vm_mod_vs_rem_negative_operands() {
    let mut g = Graph::new();
    let n7 = g.val(-7.0);
    let p3 = g.val(3.0);
    let p7 = g.val(7.0);
    let n3 = g.val(-3.0);
    let mod_np = g.call("Mod", &[n7, p3]);
    let mod_pn = g.call("Mod", &[p7, n3]);
    let mod_nn = g.call("Mod", &[n7, n3]);
    let rem_np = g.call("Rem", &[n7, p3]);
    let rem_pn = g.call("Rem", &[p7, n3]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(mod_np).unwrap(), 2.0);
    assert_eq!(vm.execute(mod_pn).unwrap(), -2.0);
    assert_eq!(vm.execute(mod_nn).unwrap(), -1.0);
    assert_eq!(vm.execute(rem_np).unwrap(), -1.0);
    assert_eq!(vm.execute(rem_pn).unwrap(), 1.0);
}

#[test]
fn ref_vm_set_returns_assigned_value_and_inc_pre_post_semantics() {
    let mut g = Graph::new();
    let blk = g.val(4000.0);
    let slot = g.val(3.0);
    let ten = g.val(10.0);
    let set_n = g.call("Set", &[blk, slot, ten]);
    let inc_pre = g.call("IncrementPre", &[blk, slot]);
    let inc_post = g.call("IncrementPost", &[blk, slot]);
    let dec_pre = g.call("DecrementPre", &[blk, slot]);
    let dec_post = g.call("DecrementPost", &[blk, slot]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(set_n).unwrap(), 10.0);
    assert_eq!(vm.execute(inc_pre).unwrap(), 10.0); // Pre returns old
    assert_eq!(vm.memory.get(&(4000, 3)).copied(), Some(11.0));
    assert_eq!(vm.execute(inc_post).unwrap(), 12.0); // Post returns new
    assert_eq!(vm.execute(dec_pre).unwrap(), 12.0); // Pre returns old
    assert_eq!(vm.execute(dec_post).unwrap(), 10.0); // Post returns new
}

#[test]
fn ref_vm_and_or_short_circuit_skips_side_effects() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let zero = g.val(0.0);
    let five = g.val(5.0);
    let write_side_effect = g.call("Set", &[blk, s0, five]);
    let and_short = g.call("And", &[zero, write_side_effect]);
    let or_short = g.call("Or", &[five, write_side_effect]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(and_short).unwrap(), 0.0);
    assert_eq!(vm.memory.get(&(10000, 0)), None);
    assert_eq!(vm.execute(or_short).unwrap(), 5.0);
    assert_eq!(vm.memory.get(&(10000, 0)), None);
}

#[test]
fn ref_vm_while_dowhile_nested_block_break_and_switch() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let five = g.val(5.0);
    let one = g.val(1.0);
    let two = g.val(2.0);
    let ninety_nine = g.val(99.0);
    let get_s0 = g.call("Get", &[blk, s0]);
    let cond = g.call("Less", &[get_s0, five]);
    let body = g.call("IncrementPost", &[blk, s0]);
    let while_n = g.call("While", &[cond, body]);

    // DoWhile runs body at least once even when test is false (0.0).
    let zero = g.val(0.0);
    let s1 = g.val(1.0);
    let dw_body = g.call("IncrementPost", &[blk, s1]);
    let dw = g.call("DoWhile", &[dw_body, zero]);

    // Nested Block + Break(2, 99.0) exits both blocks.
    let brk = g.call("Break", &[two, ninety_nine]);
    let inner_exec = g.call("Execute", &[brk, one]);
    let inner_blk = g.call("Block", &[inner_exec]);
    let outer_exec = g.call("Execute", &[inner_blk, two]);
    let outer_blk = g.call("Block", &[outer_exec]);

    // Switch*
    let v10 = g.val(10.0);
    let v20 = g.val(20.0);
    let sw = g.call("Switch", &[one, zero, v10, one, v20]);
    let sw_def = g.call(
        "SwitchWithDefault",
        &[five, zero, v10, one, v20, ninety_nine],
    );
    let sw_int = g.call("SwitchInteger", &[one, v10, v20]);
    let sw_int_def = g.call("SwitchIntegerWithDefault", &[five, v10, v20, ninety_nine]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(while_n).unwrap(), 0.0);
    assert_eq!(vm.memory.get(&(10000, 0)), Some(&5.0));
    assert_eq!(vm.execute(dw).unwrap(), 0.0);
    assert_eq!(vm.memory.get(&(10000, 1)), Some(&1.0));
    assert_eq!(vm.execute(outer_blk).unwrap(), 99.0);
    assert_eq!(vm.execute(sw).unwrap(), 20.0);
    assert_eq!(vm.execute(sw_def).unwrap(), 99.0);
    assert_eq!(vm.execute(sw_int).unwrap(), 20.0);
    assert_eq!(vm.execute(sw_int_def).unwrap(), 99.0);
}

#[test]
fn ref_vm_eval_limit_exhaustion_and_unsupported_op_error() {
    let mut g = Graph::new();
    let one = g.val(1.0);
    let inf_loop = g.call("While", &[one, one]);
    let mut vm = RefVm::new(&g.nodes).with_max_evaluations(25);
    let err = vm.execute(inf_loop).unwrap_err();
    assert!(err.contains("evaluation limit"), "unexpected error: {err}");

    let mut g2 = Graph::new();
    let bogus = g2.call("TotallyFakeOpcode", &[one]);
    let mut vm2 = RefVm::new(&g2.nodes);
    let err2 = vm2.execute(bogus).unwrap_err();
    assert!(
        err2.contains("unsupported opcode"),
        "unexpected error: {err2}"
    );
}

// =========================================================================
// 2. Production consistency tests: RefVm vs public renderer::runtime::WatchVm
// (agreement is not independent evidence; see docs/REFERENCE_VM.md)
// =========================================================================

#[test]
fn differential_arithmetic_math_and_logic() {
    let mut g = Graph::new();
    let a = g.val(3.5);
    let b = g.val(-2.25);
    let c = g.val(0.35);
    let d = g.val(10.0);
    let e = g.val(20.0);

    let two = g.val(2.0);
    let one_five = g.val(1.5);
    let fifteen = g.val(15.0);
    let twenty_five = g.val(25.0);
    let zero = g.val(0.0);
    let hundred = g.val(100.0);
    let twelve_five = g.val(12.5);
    let fifty = g.val(50.0);
    let ninety = g.val(90.0);
    let pi = g.val(std::f64::consts::PI);

    let entries = vec![
        ("Add", g.call("Add", &[a, b, c])),
        ("Subtract", g.call("Subtract", &[a, b, c])),
        ("Multiply", g.call("Multiply", &[a, b, c])),
        ("Divide", g.call("Divide", &[a, b])),
        ("Mod", g.call("Mod", &[b, a])),
        ("Rem", g.call("Rem", &[b, a])),
        ("Power", g.call("Power", &[a, two])),
        ("Negate", g.call("Negate", &[b])),
        ("Abs", g.call("Abs", &[b])),
        ("Min", g.call("Min", &[a, b])),
        ("Max", g.call("Max", &[a, b])),
        ("Clamp", g.call("Clamp", &[a, c, d])),
        ("Lerp", g.call("Lerp", &[d, e, c])),
        ("LerpClamped", g.call("LerpClamped", &[d, e, one_five])),
        ("Unlerp", g.call("Unlerp", &[d, e, fifteen])),
        (
            "UnlerpClamped",
            g.call("UnlerpClamped", &[d, e, twenty_five]),
        ),
        (
            "Remap",
            g.call("Remap", &[d, e, zero, hundred, twelve_five]),
        ),
        (
            "RemapClamped",
            g.call("RemapClamped", &[d, e, zero, hundred, fifty]),
        ),
        ("Floor", g.call("Floor", &[b])),
        ("Ceil", g.call("Ceil", &[b])),
        ("Round", g.call("Round", &[a])),
        ("Trunc", g.call("Trunc", &[b])),
        ("Frac", g.call("Frac", &[b])),
        ("Sign", g.call("Sign", &[b])),
        ("Sin", g.call("Sin", &[c])),
        ("Cos", g.call("Cos", &[c])),
        ("Tan", g.call("Tan", &[c])),
        ("Arcsin", g.call("Arcsin", &[c])),
        ("Arccos", g.call("Arccos", &[c])),
        ("Arctan", g.call("Arctan", &[a])),
        ("Arctan2", g.call("Arctan2", &[a, b])),
        ("Sinh", g.call("Sinh", &[c])),
        ("Cosh", g.call("Cosh", &[c])),
        ("Tanh", g.call("Tanh", &[c])),
        ("Log", g.call("Log", &[a])),
        ("Radian", g.call("Radian", &[ninety])),
        ("Degree", g.call("Degree", &[pi])),
        ("Equal", g.call("Equal", &[a, a])),
        ("NotEqual", g.call("NotEqual", &[a, b])),
        ("Greater", g.call("Greater", &[a, b])),
        ("GreaterOr", g.call("GreaterOr", &[a, a])),
        ("Less", g.call("Less", &[b, a])),
        ("LessOr", g.call("LessOr", &[b, b])),
        ("Not", g.call("Not", &[zero])),
        ("And", g.call("And", &[a, b, c])),
        ("Or", g.call("Or", &[zero, b, c])),
    ];

    for (name, entry) in entries {
        assert_parity_with_memory(&g.nodes, entry, &[], &[], name);
    }
}

#[test]
fn differential_memory_blocks_4000_5000_10000_and_boundary_slots() {
    for &block in &[4000_i64, 5000, 10000] {
        for &slot in &[0_usize, 15, 4095, 4096] {
            let mut g = Graph::new();
            let b = g.val(block as f64);
            let s = g.val(slot as f64);
            let v1 = g.val(42.5);
            let v2 = g.val(7.25);

            let set_n = g.call("Set", &[b, s, v1]);
            let add_n = g.call("SetAdd", &[b, s, v2]);
            let inc_pre = g.call("IncrementPre", &[b, s]);
            let inc_post = g.call("IncrementPost", &[b, s]);
            let dec_pre = g.call("DecrementPre", &[b, s]);
            let dec_post = g.call("DecrementPost", &[b, s]);
            let get_n = g.call("Get", &[b, s]);
            let seq = g.call(
                "Execute",
                &[set_n, add_n, inc_pre, inc_post, dec_pre, dec_post, get_n],
            );

            assert_parity_with_memory(
                &g.nodes,
                seq,
                &[],
                &[(block, slot)],
                &format!("block={block} slot={slot}"),
            );
        }
    }
}

#[test]
fn differential_shifted_and_pointed_memory_ops() {
    let mut g = Graph::new();
    let b10000 = g.val(10000.0);
    let b4000 = g.val(4000.0);
    let x = g.val(2.0);
    let y = g.val(3.0);
    let stride = g.val(5.0); // slot = 17
    let val = g.val(11.0);
    let four = g.val(4.0);
    let set_sh = g.call("SetShifted", &[b10000, x, y, stride, val]);
    let add_sh = g.call("SetAddShifted", &[b10000, x, y, stride, four]);
    let inc_sh = g.call("IncrementPostShifted", &[b10000, x, y, stride]);
    let get_sh = g.call("GetShifted", &[b10000, x, y, stride]);

    // Pointer at (10000, 10) -> (4000, 5), offset 2 => target (4000, 7)
    let p_idx = g.val(10.0);
    let p_idx_1 = g.val(11.0);
    let p_off = g.val(2.0);
    let five = g.val(5.0);
    let nineteen = g.val(19.0);
    let two = g.val(2.0);
    let setup_b = g.call("Set", &[b10000, p_idx, b4000]);
    let setup_i = g.call("Set", &[b10000, p_idx_1, five]);
    let set_pt = g.call("SetPointed", &[b10000, p_idx, p_off, nineteen]);
    let mul_pt = g.call("SetMultiplyPointed", &[b10000, p_idx, p_off, two]);
    let inc_pt = g.call("IncrementPrePointed", &[b10000, p_idx, p_off]);
    let get_pt = g.call("GetPointed", &[b10000, p_idx, p_off]);

    let seq = g.call(
        "Execute",
        &[
            set_sh, add_sh, inc_sh, get_sh, setup_b, setup_i, set_pt, mul_pt, inc_pt, get_pt,
        ],
    );
    assert_parity_with_memory(
        &g.nodes,
        seq,
        &[],
        &[(10000, 17), (10000, 10), (10000, 11), (4000, 7)],
        "shifted_and_pointed",
    );
}

#[test]
fn differential_control_flow_suite() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let limit = g.val(4.0);
    let get_s0_a = g.call("Get", &[blk, s0]);
    let get_s0_b = g.call("Get", &[blk, s0]);
    let cond = g.call("Less", &[get_s0_a, limit]);
    let add_s1 = g.call("SetAdd", &[blk, s1, get_s0_b]);
    let inc_s0 = g.call("IncrementPost", &[blk, s0]);
    let step = g.call("Execute", &[add_s1, inc_s0]);
    let loop_n = g.call("While", &[cond, step]);
    let get_s1 = g.call("Get", &[blk, s1]);
    let v10 = g.val(10.0);
    let v20 = g.val(20.0);
    let v30 = g.val(30.0);
    let sw = g.call("SwitchIntegerWithDefault", &[get_s1, v10, v20, v30]);
    let one = g.val(1.0);
    let v77 = g.val(77.0);
    let v99 = g.val(99.0);
    let brk = g.call("Break", &[one, v77]);
    let body = g.call("Execute", &[loop_n, sw, brk, v99]);
    let blk_n = g.call("Block", &[body]);
    assert_parity_with_memory(
        &g.nodes,
        blk_n,
        &[],
        &[(10000, 0), (10000, 1)],
        "control_flow",
    );
}

// =========================================================================
// 3. Deterministic seeded randomized differential testing (5 seeds × 50)
// =========================================================================

fn generate_random_expr(g: &mut Graph, rng: &mut Rng, depth: usize) -> usize {
    const CONSTS: &[f64] = &[-3.0, -1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.5, 7.0];
    const BLOCKS: &[f64] = &[4000.0, 5000.0, 10000.0];
    const SLOTS: &[f64] = &[0.0, 1.0, 2.0, 3.0];

    if depth == 0 {
        return match rng.usize(3) {
            0 => g.val(*rng.choice(CONSTS)),
            _ => {
                let b = g.val(*rng.choice(BLOCKS));
                let s = g.val(*rng.choice(SLOTS));
                g.call("Get", &[b, s])
            }
        };
    }

    match rng.usize(10) {
        0 => {
            let op = *rng.choice(&["Add", "Subtract", "Multiply"]);
            let a = generate_random_expr(g, rng, depth - 1);
            let b = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[a, b])
        }
        1 => {
            let op = *rng.choice(&["Min", "Max", "Equal", "Greater", "Less"]);
            let a = generate_random_expr(g, rng, depth - 1);
            let b = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[a, b])
        }
        2 => {
            let op = *rng.choice(&["Negate", "Abs", "Floor", "Ceil", "Not"]);
            let a = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[a])
        }
        3 => {
            let c = generate_random_expr(g, rng, depth - 1);
            let t = generate_random_expr(g, rng, depth - 1);
            let f = generate_random_expr(g, rng, depth - 1);
            g.call("If", &[c, t, f])
        }
        4 => {
            let op = *rng.choice(&["And", "Or"]);
            let a = generate_random_expr(g, rng, depth - 1);
            let b = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[a, b])
        }
        5 => {
            let b = g.val(*rng.choice(BLOCKS));
            let s = g.val(*rng.choice(SLOTS));
            let v = generate_random_expr(g, rng, depth - 1);
            g.call("Set", &[b, s, v])
        }
        6 => {
            let op = *rng.choice(&["SetAdd", "SetSubtract"]);
            let b = g.val(*rng.choice(BLOCKS));
            let s = g.val(*rng.choice(SLOTS));
            let v = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[b, s, v])
        }
        7 => {
            let op = *rng.choice(&[
                "IncrementPre",
                "IncrementPost",
                "DecrementPre",
                "DecrementPost",
            ]);
            let b = g.val(*rng.choice(BLOCKS));
            let s = g.val(*rng.choice(SLOTS));
            g.call(op, &[b, s])
        }
        8 => {
            let a = generate_random_expr(g, rng, depth - 1);
            let b = generate_random_expr(g, rng, depth - 1);
            g.call("Execute", &[a, b])
        }
        _ => g.val(*rng.choice(CONSTS)),
    }
}

#[test]
fn differential_randomized_seeded_graphs() {
    const SEEDS: &[u64] = &[
        0x1234_5678,
        0xDEAD_BEEF,
        0xCAFE_BABE,
        0x0BAD_F00D,
        0xFEED_FACE,
    ];
    let watched: Vec<(i64, usize)> = [4000_i64, 5000, 10000]
        .into_iter()
        .flat_map(|b| (0..4_usize).map(move |s| (b, s)))
        .collect();

    for &seed in SEEDS {
        let mut rng = Rng(seed);
        for case_idx in 0..50 {
            let mut g = Graph::new();
            let entry = generate_random_expr(&mut g, &mut rng, 3);
            let init = vec![(4000, 0, 1.0), (5000, 1, -2.0), (10000, 2, 3.0)];
            let context = format!("seed=0x{seed:016x} case={case_idx} entry={entry}");
            assert_parity_with_memory(&g.nodes, entry, &init, &watched, &context);
        }
    }
}

// =========================================================================
// 4. Expanded Sonolus 1.1.5 families (Judge, Copy, Ease*, Stack*, Effects)
// =========================================================================

#[test]
fn differential_judge_and_judge_simple() {
    let mut g = Graph::new();
    let t_src = g.val(1.02);
    let t_dst = g.val(1.0);
    let n05 = g.val(-0.05);
    let p05 = g.val(0.05);
    let n10 = g.val(-0.10);
    let p10 = g.val(0.10);
    let n15 = g.val(-0.15);
    let p15 = g.val(0.15);
    let t_miss = g.val(1.50);

    let j_perf = g.call("Judge", &[t_src, t_dst, n05, p05, n10, p10, n15, p15]);
    let j_miss = g.call("Judge", &[t_miss, t_dst, n05, p05, n10, p10, n15, p15]);
    let t_great = g.val(1.08);
    let t_good = g.val(1.13);
    let js_perf = g.call("JudgeSimple", &[t_src, t_dst, p05, p10, p15]);
    let js_great = g.call("JudgeSimple", &[t_great, t_dst, p05, p10, p15]);
    let js_good = g.call("JudgeSimple", &[t_good, t_dst, p05, p10, p15]);
    let js_miss = g.call("JudgeSimple", &[t_miss, t_dst, p05, p10, p15]);

    for (name, entry) in [
        ("Judge perfect", j_perf),
        ("Judge miss", j_miss),
        ("JudgeSimple perfect", js_perf),
        ("JudgeSimple great", js_great),
        ("JudgeSimple good", js_good),
        ("JudgeSimple miss", js_miss),
    ] {
        assert_parity_with_memory(&g.nodes, entry, &[], &[], name);
    }
}

#[test]
fn differential_copy_overlapping_both_directions() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let s2 = g.val(2.0);
    let three = g.val(3.0);

    let copy_fwd = g.call("Copy", &[blk, s0, blk, s1, three]);
    let copy_bwd = g.call("Copy", &[blk, s2, blk, s0, three]);
    let init = vec![
        (10000, 0, 10.0),
        (10000, 1, 20.0),
        (10000, 2, 30.0),
        (10000, 3, 40.0),
        (10000, 4, 50.0),
    ];
    let watched: Vec<(i64, usize)> = (0..6).map(|s| (10000, s)).collect();
    assert_parity_with_memory(&g.nodes, copy_fwd, &init, &watched, "Copy forward overlap");
    assert_parity_with_memory(&g.nodes, copy_bwd, &init, &watched, "Copy backward overlap");
}

#[test]
fn differential_stream_set_export_value_debug_and_has_resources() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let id = g.val(7.0);
    let key = g.val(1.5);
    let v9 = g.val(9.0);
    let v12 = g.val(12.0);
    let write0 = g.call("Set", &[blk, s0, v9]);
    let write1 = g.call("Set", &[blk, s1, v12]);
    let ss = g.call("StreamSet", &[id, key, write0]);
    let ev = g.call("ExportValue", &[id, write1]);
    let dbg_log = g.call("DebugLog", &[v9]);
    let dbg_pause = g.call("DebugPause", &[]);
    let has_skin = g.call("HasSkinSprite", &[id]);
    let has_clip = g.call("HasEffectClip", &[id]);
    let has_part = g.call("HasParticleEffect", &[id]);
    let seq = g.call(
        "Execute",
        &[ss, ev, dbg_log, dbg_pause, has_skin, has_clip, has_part],
    );

    let (_, effects) = assert_parity_with_memory(
        &g.nodes,
        seq,
        &[],
        &[(10000, 0), (10000, 1)],
        "stream_export_dbg",
    );
    assert!(effects
        .iter()
        .any(|e| matches!(e, RefEffect::DebugLog { value } if *value == 9.0)));
    assert!(effects.iter().any(|e| matches!(e, RefEffect::DebugPause)));
}

#[test]
fn differential_all_36_ease_curves() {
    const DIRECTIONS: &[&str] = &["In", "Out", "InOut", "OutIn"];
    const FAMILIES: &[&str] = &[
        "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
    ];
    const XS: &[f64] = &[0.0, 0.25, 0.5, 0.75, 1.0];

    for dir in DIRECTIONS {
        for fam in FAMILIES {
            let name = format!("Ease{dir}{fam}");
            for &x in XS {
                let mut g = Graph::new();
                let xv = g.val(x);
                let n = g.call(&name, &[xv]);
                assert_parity_with_memory(&g.nodes, n, &[], &[], &format!("{name}({x})"));
            }
        }
    }
}

#[test]
fn differential_stack_lifecycle_round_trip() {
    let mut g = Graph::new();
    let two = g.val(2.0);
    let zero = g.val(0.0);
    let one = g.val(1.0);
    let v11 = g.val(11.0);
    let v22 = g.val(22.0);
    let v33 = g.val(33.0);

    let init = g.call("StackInit", &[]);
    let enter = g.call("StackEnter", &[two]);
    let set_f1 = g.call("StackSetFrame", &[one, v11]);
    let set_f2 = g.call("StackSetFrame", &[two, v22]);
    let push = g.call("StackPush", &[v33]);
    let pop = g.call("StackPop", &[]);
    let get_f1 = g.call("StackGetFrame", &[one]);
    let get_f2 = g.call("StackGetFrame", &[two]);
    let leave = g.call("StackLeave", &[]);
    let get_sp = g.call("StackGetPointer", &[]);
    let get_fp = g.call("StackGetFramePointer", &[]);
    let sum_a = g.call("Add", &[pop, get_f1]);
    let sum_b = g.call("Add", &[sum_a, get_f2]);
    let sum_c = g.call("Add", &[sum_b, get_sp]);
    let sum_d = g.call("Add", &[sum_c, get_fp]);
    let seq = g.call(
        "Execute",
        &[init, enter, set_f1, set_f2, push, sum_d, leave],
    );
    let _ = zero;

    assert_parity_with_memory(
        &g.nodes,
        seq,
        &[],
        &[(10000, STACK_FP_SLOT), (10000, STACK_SP_SLOT)],
        "stack_lifecycle",
    );
}

#[test]
fn ref_vm_enforced_memory_policy_and_checkpoint_restore() {
    let mut g = Graph::new();
    let rom_blk = g.val(3000.0);
    let ent_blk = g.val(4000.0);
    let tmp_blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s_oob = g.val(4096.0);
    let v5 = g.val(5.0);
    let w_rom = g.call("Set", &[rom_blk, s0, v5]);
    let w_ent = g.call("Set", &[ent_blk, s0, v5]);
    let w_tmp_oob = g.call("Set", &[tmp_blk, s_oob, v5]);

    let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::UpdateSpawn);
    // Denied Set writes are silent skips per 1.1.5 (returns the value, memory unchanged).
    assert_eq!(vm.execute(w_rom).unwrap(), 5.0);
    assert_eq!(vm.execute(w_ent).unwrap(), 5.0);
    assert_eq!(vm.memory.get(&(3000, 0)), None);
    assert_eq!(vm.memory.get(&(4000, 0)), None);
    // Temporary Memory overflow is not a denial and stays an error.
    assert!(vm.execute(w_tmp_oob).unwrap_err().contains("out of bounds"));

    // Checkpoint & restore across UpdateParallel write.
    let mut vm2 = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::UpdateParallel);
    let snap = vm2.checkpoint();
    assert_eq!(vm2.execute(w_ent).unwrap(), 5.0);
    assert_eq!(vm2.memory.get(&(4000, 0)), Some(&5.0));
    vm2.restore(snap);
    assert_eq!(vm2.memory.get(&(4000, 0)), None);
}

#[test]
fn ref_vm_draw_optional_z_arity_and_corner_depths() {
    // Eleven operands: z1 applies to every corner (ASSUMPTION for the absent z2-z4).
    // Fourteen operands: z2, z3, z4 map to TL, TR, BR respectively.
    for count in [10usize, 12, 13, 15] {
        let mut g = Graph::new();
        let vals: Vec<usize> = (0..count).map(|i| g.val(i as f64)).collect();
        let entry = g.call("Draw", &vals);
        assert!(
            RefVm::new(&g.nodes).execute(entry).is_err(),
            "Draw with {count} args"
        );
    }
    let mut g = Graph::new();
    let vals: Vec<usize> = (0..14).map(|i| g.val(i as f64)).collect();
    let entry = g.call("Draw", &vals);
    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(entry).unwrap(), 0.0);
    match &vm.effects[0] {
        RefEffect::Draw {
            sprite_id,
            z,
            alpha,
            ..
        } => {
            assert_eq!(*sprite_id, 0.0);
            assert_eq!(*z, [9.0, 11.0, 12.0, 13.0]);
            assert_eq!(*alpha, 10.0);
        }
        other => panic!("unexpected effect {other:?}"),
    }
    let mut g = Graph::new();
    let vals: Vec<usize> = (0..11).map(|i| g.val(i as f64)).collect();
    let entry = g.call("Draw", &vals);
    let mut vm = RefVm::new(&g.nodes);
    vm.execute(entry).unwrap();
    match &vm.effects[0] {
        RefEffect::Draw { z, .. } => assert_eq!(*z, [9.0; 4]),
        other => panic!("unexpected effect {other:?}"),
    }
}

#[test]
fn ref_vm_deterministic_external_effect_recording() {
    let mut g = Graph::new();
    let sprite = g.val(12.0);
    let z = g.val(1.0);
    let alpha = g.val(0.8);
    let c0 = g.val(0.0);
    let c1 = g.val(1.0);
    let draw = g.call("Draw", &[sprite, c0, c0, c0, c1, c1, c1, c1, c0, z, alpha]);
    let play = g.call("Play", &[sprite, c0]);
    let play_s = g.call("PlayScheduled", &[sprite, z, c0]);
    let spawn = g.call("Spawn", &[c1, alpha, z]);
    let seq = g.call("Execute", &[draw, play, play_s, spawn]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(seq).unwrap(), 0.0);
    assert!(vm
        .effects
        .iter()
        .any(|e| matches!(e, RefEffect::Draw { sprite_id, .. } if *sprite_id == 12.0)));
    assert!(vm.effects.iter().any(|e| matches!(
        e,
        RefEffect::Play {
            scheduled_time: None,
            ..
        }
    )));
    assert!(vm
        .effects
        .iter()
        .any(|e| matches!(e, RefEffect::Play { scheduled_time: Some(t), .. } if *t == 1.0)));
    assert!(vm.effects.iter().any(|e| matches!(e, RefEffect::Spawn { archetype_id, data } if *archetype_id == 1.0 && data.len() == 2)));
}

#[test]
fn ref_vm_lifecycle_denied_writes_are_silent_skips_per_1_1_5() {
    let mut g = Graph::new();
    let rom_blk = g.val(3000.0);
    // Entity Data: write denied outside preprocess, read permitted in this stage by both
    // official sources. (Entity Memory at updateSpawn has a disputed read permission.)
    let ent_blk = g.val(4001.0);
    let tmp_blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let s2 = g.val(2.0);
    let v5 = g.val(5.0);
    let ptr_slot = g.val(10.0);
    let ptr_off = g.val(1.0);

    // Direct writes
    let w_direct = g.call("Set", &[ent_blk, s0, v5]);
    let w_direct_add = g.call("SetAdd", &[rom_blk, s0, v5]);
    // Shifted writes
    let w_shifted = g.call("SetShifted", &[ent_blk, s1, s1, s2, v5]);
    let w_shifted_mul = g.call("SetMultiplyShifted", &[rom_blk, s0, s1, s2, v5]);
    // Pointed writes (pointer stored in writable temp block 10000)
    let w_pointed = g.call("SetPointed", &[tmp_blk, ptr_slot, ptr_off, v5]);
    let w_pointed_sub = g.call("SetSubtractPointed", &[tmp_blk, ptr_slot, ptr_off, v5]);
    // Counter ops (direct, shifted, pointed)
    let inc_pre = g.call("IncrementPre", &[ent_blk, s0]);
    let dec_post = g.call("DecrementPost", &[rom_blk, s0]);
    let inc_sh = g.call("IncrementPostShifted", &[ent_blk, s0, s1, s2]);
    let dec_sh = g.call("DecrementPreShifted", &[rom_blk, s0, s1, s2]);
    let inc_pt = g.call("IncrementPrePointed", &[tmp_blk, ptr_slot, ptr_off]);
    let dec_pt = g.call("DecrementPostPointed", &[tmp_blk, ptr_slot, ptr_off]);

    let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::UpdateParallel);
    vm.set_mem(TEMP_BLOCK, 10, 4001.0);
    vm.set_mem(TEMP_BLOCK, 11, 2.0);

    for (name, entry) in [
        ("Set", w_direct),
        ("SetAdd", w_direct_add),
        ("SetShifted", w_shifted),
        ("SetMultiplyShifted", w_shifted_mul),
        ("SetPointed", w_pointed),
        ("SetSubtractPointed", w_pointed_sub),
        ("IncrementPre", inc_pre),
        ("DecrementPost", dec_post),
        ("IncrementPostShifted", inc_sh),
        ("DecrementPreShifted", dec_sh),
        ("IncrementPrePointed", inc_pt),
        ("DecrementPostPointed", dec_pt),
    ] {
        // Sonolus v1.1.5 Set.Execute: a denied write is skipped silently; no error.
        let value = vm
            .execute(entry)
            .unwrap_or_else(|e| panic!("{name} must not raise on a denied write: {e}"));
        assert!(value.is_finite(), "{name} returned {value}");
        if name == "Set" {
            assert_eq!(
                value, 5.0,
                "Set yields the assigned value even when skipped"
            );
        }
        if name == "SetAdd" {
            assert_eq!(value, 5.0, "SetAdd yields old + rhs even when skipped");
        }
    }
    assert_eq!(vm.memory.get(&(4001, 0)), None);
    assert_eq!(vm.memory.get(&(4001, 3)), None);
    assert_eq!(vm.memory.get(&(3000, 0)), None);
    assert!(!vm.effects.iter().any(|e| matches!(
        e,
        RefEffect::MemoryWrite { block, .. } if *block == 3000 || *block == 4001
    )));
}

#[test]
fn differential_nan_inf_signed_zero_graphs() {
    let mut g = Graph::new();
    let zero = g.val(0.0);
    let neg_zero = g.val(-0.0);
    let one = g.val(1.0);
    let neg_one = g.val(-1.0);
    let two = g.val(2.0);
    let neg_two_five = g.val(-2.5);
    let pos_sub = g.val(f64::from(f32::from_bits(1)));
    let neg_sub = g.val(-f64::from(f32::from_bits(1)));

    // Construct NaN, +Inf, -Inf via IEEE-754 operations (JSON has no NaN/Inf literals).
    let nan = g.call("Divide", &[zero, zero]);
    let pos_inf = g.call("Divide", &[one, zero]);
    let neg_inf = g.call("Divide", &[neg_one, zero]);

    let specials = [
        ("nan", nan),
        ("pos_inf", pos_inf),
        ("neg_inf", neg_inf),
        ("neg_zero", neg_zero),
        ("pos_zero", zero),
        ("pos_sub", pos_sub),
        ("neg_sub", neg_sub),
    ];

    for (name, v) in specials {
        for op in [
            "Negate", "Abs", "Not", "Floor", "Ceil", "Round", "Trunc", "Frac", "Sign",
        ] {
            let entry = g.call(op, &[v]);
            assert_parity_with_memory(&g.nodes, entry, &[], &[], &format!("{op}({name})"));
        }
        let clamp_n = g.call("Clamp", &[v, neg_one, one]);
        assert_parity_with_memory(&g.nodes, clamp_n, &[], &[], &format!("Clamp({name},-1,1)"));
        let clamp_neg_zero = g.call("Clamp", &[v, neg_zero, one]);
        assert_parity_with_memory(
            &g.nodes,
            clamp_neg_zero,
            &[],
            &[],
            &format!("Clamp({name},-0.0,1)"),
        );
    }

    let pairs = [
        ("nan", nan, "one", one),
        ("one", one, "nan", nan),
        ("nan", nan, "nan", nan),
        ("pos_inf", pos_inf, "neg_inf", neg_inf),
        ("pos_inf", pos_inf, "zero", zero),
        ("neg_inf", neg_inf, "pos_inf", pos_inf),
        ("pos_inf", pos_inf, "pos_inf", pos_inf),
        ("neg_zero", neg_zero, "pos_zero", zero),
        ("pos_zero", zero, "neg_zero", neg_zero),
        ("neg_zero", neg_zero, "neg_zero", neg_zero),
        ("pos_sub", pos_sub, "neg_sub", neg_sub),
        ("neg_sub", neg_sub, "two", two),
        ("neg_two_five", neg_two_five, "neg_zero", neg_zero),
    ];

    for (an, a, bn, b) in pairs {
        for op in [
            "Add",
            "Subtract",
            "Multiply",
            "Divide",
            "Mod",
            "Rem",
            "Min",
            "Max",
            "Equal",
            "NotEqual",
            "Greater",
            "GreaterOr",
            "Less",
            "LessOr",
            "And",
            "Or",
        ] {
            let entry = g.call(op, &[a, b]);
            assert_parity_with_memory(&g.nodes, entry, &[], &[], &format!("{op}({an},{bn})"));
        }
    }
}

#[test]
fn ref_vm_rejects_malformed_and_cyclic_graphs() {
    // 1. Cyclic node graph (node 0 -> node 0)
    let cyclic = vec![EngineNode {
        func: Some("Negate".to_owned()),
        args: vec![json!(0)],
        value: None,
        extra: BTreeMap::new(),
    }];
    let mut vm_cyclic = RefVm::new(&cyclic).with_max_evaluations(32);
    let err = vm_cyclic.execute(0).unwrap_err();
    assert!(
        err.contains("evaluation limit") || err.contains("recursion limit"),
        "unexpected cyclic error: {err}"
    );

    // 2. Out-of-bounds node index
    let oob = vec![EngineNode {
        func: Some("Negate".to_owned()),
        args: vec![json!(99)],
        value: None,
        extra: BTreeMap::new(),
    }];
    let mut vm_oob = RefVm::new(&oob);
    let err = vm_oob.execute(0).unwrap_err();
    assert!(err.contains("out of bounds"), "unexpected oob error: {err}");

    // 3. Non-integer argument
    let non_int = vec![EngineNode {
        func: Some("Negate".to_owned()),
        args: vec![json!(1.5)],
        value: None,
        extra: BTreeMap::new(),
    }];
    let mut vm_non_int = RefVm::new(&non_int);
    let err = vm_non_int.execute(0).unwrap_err();
    assert!(
        err.contains("not a node index"),
        "unexpected non-integer arg error: {err}"
    );

    // 4. Node missing both value and func
    let empty_node = vec![EngineNode {
        func: None,
        args: Vec::new(),
        value: None,
        extra: BTreeMap::new(),
    }];
    let mut vm_empty = RefVm::new(&empty_node);
    let err = vm_empty.execute(0).unwrap_err();
    assert!(
        err.contains("neither value nor func"),
        "unexpected empty node error: {err}"
    );

    // 5. max_depth exhaustion via deep acyclic chain
    let mut g = Graph::new();
    let mut cur = g.val(1.0);
    for _ in 0..=32 {
        cur = g.call("Negate", &[cur]);
    }
    let mut vm_depth = RefVm::new(&g.nodes).with_max_depth(32);
    let err = vm_depth.execute(cur).unwrap_err();
    assert!(
        err.contains("recursion limit"),
        "unexpected max_depth error: {err}"
    );
}

#[test]
fn ref_vm_break_unwind_clears_signal_for_subsequent_calls() {
    let mut g = Graph::new();
    let one = g.val(1.0);
    let two = g.val(2.0);
    let v42 = g.val(42.0);
    let v99 = g.val(99.0);
    let v7 = g.val(7.0);

    // Multi-level Break(2, 42) inside Block(Block(Execute(Break(2, 42), 99))).
    let brk2 = g.call("Break", &[two, v42]);
    let inner_seq = g.call("Execute", &[brk2, v99]);
    let inner_blk = g.call("Block", &[inner_seq]);
    let outer_blk = g.call("Block", &[inner_blk]);

    // Unmatched Break(1, 7) outside any Block.
    let unmatched = g.call("Break", &[one, v7]);

    // Clean follow-up Block returning 99.
    let clean_blk = g.call("Block", &[v99]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(outer_blk).unwrap(), 42.0);
    assert_eq!(vm.break_signal, None);
    assert_eq!(vm.block_depth, 0);
    assert_eq!(vm.execute(clean_blk).unwrap(), 99.0);
    assert_eq!(vm.break_signal, None);

    // Unmatched Break returns Err cleanly and leaves VM reusable.
    let err = vm.execute(unmatched).unwrap_err();
    assert!(err.contains("outside a Block"), "unexpected error: {err}");
    assert_eq!(vm.break_signal, None);
    assert_eq!(vm.block_depth, 0);
    assert_eq!(vm.execute(clean_blk).unwrap(), 99.0);
    assert_eq!(vm.execute(v7).unwrap(), 7.0);
}

#[test]
fn ref_vm_records_exact_read_write_side_effect_order() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let s2 = g.val(2.0);
    let s3 = g.val(3.0);
    let two = g.val(2.0);

    // Build all nodes before borrowing `g.nodes` for `RefVm`.
    let g0 = g.call("Get", &[blk, s0]);
    let g1 = g.call("Get", &[blk, s1]);
    let add_n = g.call("Add", &[g0, g1]);
    let g1_b = g.call("Get", &[blk, s1]);
    let set_add = g.call("SetAdd", &[blk, s0, g1_b]);
    let inc_pre = g.call("IncrementPre", &[blk, s0]);
    let inc_post = g.call("IncrementPost", &[blk, s0]);
    let copy_n = g.call("Copy", &[blk, s0, blk, s2, two]);
    let _ = s3;

    // 1. Add(Get(0), Get(1)): reads slot 0 then slot 1.
    let mut vm = RefVm::new(&g.nodes);
    vm.set_mem(10000, 0, 10.0);
    vm.set_mem(10000, 1, 20.0);
    assert_eq!(vm.execute(add_n).unwrap(), 30.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 10.0,
            },
            RefEffect::MemoryRead {
                block: 10000,
                slot: 1,
                value: 20.0,
            },
        ]
    );

    // 2. SetAdd(10000, 0, Get(1)): reads target slot 0, then rhs slot 1, then writes slot 0.
    assert_eq!(vm.execute(set_add).unwrap(), 30.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 10.0,
            },
            RefEffect::MemoryRead {
                block: 10000,
                slot: 1,
                value: 20.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 0,
                old: 10.0,
                new: 30.0,
            },
        ]
    );

    // 3. IncrementPre(10000, 0): reads 30, writes 31, returns 30.
    assert_eq!(vm.execute(inc_pre).unwrap(), 30.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 30.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 0,
                old: 30.0,
                new: 31.0,
            },
        ]
    );

    // 4. IncrementPost(10000, 0): reads 31, writes 32, returns 32.
    assert_eq!(vm.execute(inc_post).unwrap(), 32.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 31.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 0,
                old: 31.0,
                new: 32.0,
            },
        ]
    );

    // 5. Copy(10000, 0, 10000, 2, 2): reads all source slots (0, 1) before writing dst slots (2, 3).
    assert_eq!(vm.execute(copy_n).unwrap(), 0.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 32.0,
            },
            RefEffect::MemoryRead {
                block: 10000,
                slot: 1,
                value: 20.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 2,
                old: 0.0,
                new: 32.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 3,
                old: 0.0,
                new: 20.0,
            },
        ]
    );
}

#[test]
fn differential_subnormals_and_boundary_conversions() {
    let mut g = Graph::new();
    let min_pos = g.val(f64::from(f32::MIN_POSITIVE));
    let half_min_pos = g.val(f64::from(f32::MIN_POSITIVE) / 2.0);
    let neg_min_pos = g.val(-f64::from(f32::MIN_POSITIVE));
    let f32_max = g.val(f64::from(f32::MAX));
    let neg_f32_max = g.val(-f64::from(f32::MAX));
    let two = g.val(2.0);
    let zero = g.val(0.0);
    let one = g.val(1.0);
    let neg_one = g.val(-1.0);

    let subnormal_div = g.call("Divide", &[min_pos, two]);
    let pos_overflow = g.call("Multiply", &[f32_max, two]);
    let neg_overflow = g.call("Multiply", &[neg_f32_max, two]);
    let pos_div_zero = g.call("Divide", &[one, zero]);
    let neg_div_zero = g.call("Divide", &[neg_one, zero]);
    let zero_div_zero = g.call("Divide", &[zero, zero]);

    for (label, entry) in [
        ("f32::MIN_POSITIVE", min_pos),
        ("f32::MIN_POSITIVE / 2.0 literal", half_min_pos),
        ("-f32::MIN_POSITIVE", neg_min_pos),
        ("Divide(MIN_POSITIVE, 2.0)", subnormal_div),
        ("overflow +Inf", pos_overflow),
        ("overflow -Inf", neg_overflow),
        ("1 / 0", pos_div_zero),
        ("-1 / 0", neg_div_zero),
        ("0 / 0", zero_div_zero),
    ] {
        assert_parity_with_memory(&g.nodes, entry, &[], &[], label);
        for op in ["Negate", "Abs", "Sign", "Not"] {
            let n = g.call(op, &[entry]);
            assert_parity_with_memory(&g.nodes, n, &[], &[], &format!("{op}({label})"));
        }
    }

    // Subnormal stored to memory and read back.
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let store = g.call("Set", &[blk, s0, subnormal_div]);
    let load = g.call("Get", &[blk, s0]);
    let roundtrip = g.call("Execute", &[store, load]);
    assert_parity_with_memory(
        &g.nodes,
        roundtrip,
        &[],
        &[(10000, 0)],
        "subnormal memory roundtrip",
    );
}

// =========================================================================
// Literal expectations for arithmetic, unary and rounding operations
// (hand-written values; not produced by RefVm or by WatchVm)
// =========================================================================

type LiteralCase = (&'static str, &'static [f64], f64);

const LITERAL_RAW_BLOCK: i64 = 10000;

// Hand-written expectations. Expected NaN means "any NaN". Subnormal inputs
// and zero-argument calls are excluded because their behaviour is not
/// established.
const LITERAL_F32_MAX: f64 = f32::MAX as f64;
const LITERAL_TWO_POW_MINUS_24: f64 = 5.9604644775390625e-8;
const LITERAL_TWO_POW_MINUS_23: f64 = 1.1920928955078125e-7;
const LITERAL_TWO_POW_24: f64 = 16777216.0;

const ADD_LITERALS: &[LiteralCase] = &[
    ("Add", &[1.0, 2.0], 3.0),
    ("Add", &[-1.5, 0.25], -1.25),
    ("Add", &[-0.0, -0.0], -0.0),
    ("Add", &[-0.0, 0.0], 0.0),
    ("Add", &[0.0, -0.0], 0.0),
    ("Add", &[-0.0], -0.0),
    ("Add", &[0.0], 0.0),
    ("Add", &[LITERAL_TWO_POW_24, 1.0], LITERAL_TWO_POW_24),
    ("Add", &[16777218.0, 1.0], 16777220.0),
    ("Add", &[1.0, LITERAL_TWO_POW_MINUS_24], 1.0),
    (
        "Add",
        &[1.0, LITERAL_TWO_POW_MINUS_23],
        1.00000011920928955078125,
    ),
    ("Add", &[LITERAL_F32_MAX, LITERAL_F32_MAX], f64::INFINITY),
    (
        "Add",
        &[-LITERAL_F32_MAX, -LITERAL_F32_MAX],
        f64::NEG_INFINITY,
    ),
    ("Add", &[f64::INFINITY, 1.0], f64::INFINITY),
    ("Add", &[f64::INFINITY, f64::NEG_INFINITY], f64::NAN),
    ("Add", &[f64::NAN, 1.0], f64::NAN),
    ("Add", &[1.0, 1.0, LITERAL_TWO_POW_24], 16777218.0),
    ("Add", &[LITERAL_TWO_POW_24, 1.0, 1.0], LITERAL_TWO_POW_24),
    ("Add", &[1.0, 2.0, 3.0, 4.0], 10.0),
    ("Add", &[-0.0, 0.0, -0.0], 0.0),
];

const SUBTRACT_LITERALS: &[LiteralCase] = &[
    ("Subtract", &[5.0, 3.0], 2.0),
    ("Subtract", &[3.0, 5.0], -2.0),
    ("Subtract", &[0.0, 0.0], 0.0),
    ("Subtract", &[-0.0, 0.0], -0.0),
    ("Subtract", &[-0.0, -0.0], 0.0),
    ("Subtract", &[0.0, -0.0], 0.0),
    ("Subtract", &[16777218.0, 1.0], LITERAL_TWO_POW_24),
    ("Subtract", &[f64::INFINITY, 1.0], f64::INFINITY),
    ("Subtract", &[1.0, f64::INFINITY], f64::NEG_INFINITY),
    ("Subtract", &[f64::INFINITY, f64::INFINITY], f64::NAN),
    (
        "Subtract",
        &[LITERAL_F32_MAX, -LITERAL_F32_MAX],
        f64::INFINITY,
    ),
    ("Subtract", &[f64::NAN, 1.0], f64::NAN),
];

const MULTIPLY_LITERALS: &[LiteralCase] = &[
    ("Multiply", &[2.0, 3.0], 6.0),
    ("Multiply", &[-2.0, 3.0], -6.0),
    ("Multiply", &[-0.0, 5.0], -0.0),
    ("Multiply", &[-0.0, -5.0], 0.0),
    ("Multiply", &[0.0, -5.0], -0.0),
    ("Multiply", &[f64::INFINITY, 0.0], f64::NAN),
    ("Multiply", &[f64::INFINITY, -2.0], f64::NEG_INFINITY),
    ("Multiply", &[LITERAL_F32_MAX, 2.0], f64::INFINITY),
    ("Multiply", &[f64::NAN, 0.0], f64::NAN),
    (
        "Multiply",
        &[1.00000011920928955078125, 1.00000011920928955078125],
        1.0000002384185791015625,
    ),
    ("Multiply", &[2.0, 3.0, 4.0], 24.0),
];

const NEGATE_LITERALS: &[LiteralCase] = &[
    ("Negate", &[2.5], -2.5),
    ("Negate", &[-2.5], 2.5),
    ("Negate", &[0.0], -0.0),
    ("Negate", &[-0.0], 0.0),
    ("Negate", &[f64::INFINITY], f64::NEG_INFINITY),
    ("Negate", &[f64::NEG_INFINITY], f64::INFINITY),
    ("Negate", &[LITERAL_F32_MAX], -LITERAL_F32_MAX),
    ("Negate", &[f64::NAN], f64::NAN),
];

const ABS_LITERALS: &[LiteralCase] = &[
    ("Abs", &[-3.5], 3.5),
    ("Abs", &[3.5], 3.5),
    ("Abs", &[-0.0], 0.0),
    ("Abs", &[0.0], 0.0),
    ("Abs", &[f64::NEG_INFINITY], f64::INFINITY),
    ("Abs", &[f64::INFINITY], f64::INFINITY),
    ("Abs", &[-LITERAL_F32_MAX], LITERAL_F32_MAX),
    ("Abs", &[f64::NAN], f64::NAN),
];

const NOT_LITERALS: &[LiteralCase] = &[
    ("Not", &[0.0], 1.0),
    ("Not", &[-0.0], 1.0),
    ("Not", &[1.0], 0.0),
    ("Not", &[-3.0], 0.0),
    ("Not", &[1.0e-30], 0.0),
    ("Not", &[LITERAL_F32_MAX], 0.0),
    ("Not", &[f64::INFINITY], 0.0),
    ("Not", &[f64::NEG_INFINITY], 0.0),
    ("Not", &[f64::NAN], 0.0),
];

const FLOOR_LITERALS: &[LiteralCase] = &[
    ("Floor", &[3.75], 3.0),
    ("Floor", &[-3.75], -4.0),
    ("Floor", &[-2.5], -3.0),
    ("Floor", &[-0.5], -1.0),
    ("Floor", &[0.5], 0.0),
    ("Floor", &[-0.0], -0.0),
    ("Floor", &[LITERAL_TWO_POW_24], LITERAL_TWO_POW_24),
    ("Floor", &[LITERAL_F32_MAX], LITERAL_F32_MAX),
    ("Floor", &[f64::INFINITY], f64::INFINITY),
    ("Floor", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
    ("Floor", &[f64::NAN], f64::NAN),
];

const CEIL_LITERALS: &[LiteralCase] = &[
    ("Ceil", &[3.25], 4.0),
    ("Ceil", &[-3.25], -3.0),
    ("Ceil", &[2.5], 3.0),
    ("Ceil", &[0.5], 1.0),
    ("Ceil", &[-0.5], -0.0),
    ("Ceil", &[-0.0], -0.0),
    ("Ceil", &[0.0], 0.0),
    ("Ceil", &[-LITERAL_F32_MAX], -LITERAL_F32_MAX),
    ("Ceil", &[f64::INFINITY], f64::INFINITY),
    ("Ceil", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
    ("Ceil", &[f64::NAN], f64::NAN),
];

const TRUNC_LITERALS: &[LiteralCase] = &[
    ("Trunc", &[3.75], 3.0),
    ("Trunc", &[-3.75], -3.0),
    ("Trunc", &[2.5], 2.0),
    ("Trunc", &[-2.5], -2.0),
    ("Trunc", &[0.5], 0.0),
    ("Trunc", &[-0.5], -0.0),
    ("Trunc", &[-0.0], -0.0),
    ("Trunc", &[LITERAL_TWO_POW_24], LITERAL_TWO_POW_24),
    ("Trunc", &[LITERAL_F32_MAX], LITERAL_F32_MAX),
    ("Trunc", &[f64::INFINITY], f64::INFINITY),
    ("Trunc", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
    ("Trunc", &[f64::NAN], f64::NAN),
];

const FRAC_LITERALS: &[LiteralCase] = &[
    ("Frac", &[3.75], 0.75),
    ("Frac", &[-3.75], 0.25),
    ("Frac", &[4.0], 0.0),
    ("Frac", &[0.5], 0.5),
    ("Frac", &[-0.5], 0.5),
    ("Frac", &[-0.0], 0.0),
    (
        "Frac",
        &[-LITERAL_TWO_POW_MINUS_24],
        0.999999940395355224609375,
    ),
    ("Frac", &[LITERAL_F32_MAX], 0.0),
    ("Frac", &[f64::INFINITY], f64::NAN),
    ("Frac", &[f64::NEG_INFINITY], f64::NAN),
    ("Frac", &[f64::NAN], f64::NAN),
];

const SIGN_LITERALS: &[LiteralCase] = &[
    ("Sign", &[2.0], 1.0),
    ("Sign", &[-2.0], -1.0),
    ("Sign", &[1.0e-30], 1.0),
    ("Sign", &[-1.0e-30], -1.0),
    ("Sign", &[0.0], 0.0),
    ("Sign", &[-0.0], 0.0),
    ("Sign", &[LITERAL_F32_MAX], 1.0),
    ("Sign", &[-LITERAL_F32_MAX], -1.0),
    ("Sign", &[f64::INFINITY], 1.0),
    ("Sign", &[f64::NEG_INFINITY], -1.0),
    ("Sign", &[f64::NAN], 0.0),
];

struct LiteralBatch {
    graph: Graph,
    raw: Vec<(usize, f64)>,
    roots: Vec<usize>,
}

impl LiteralBatch {
    fn new() -> Self {
        Self {
            graph: Graph::new(),
            raw: Vec::new(),
            roots: Vec::new(),
        }
    }

    /// Non-finite operands cannot be written as JSON numbers, so they are
    /// preset in temporary memory and read back with `Get`.
    fn value(&mut self, value: f64) -> usize {
        if value.is_finite() {
            return self.graph.val(value);
        }
        let slot = self.raw.len();
        self.raw.push((slot, value));
        let block = self.graph.val(LITERAL_RAW_BLOCK as f64);
        let index = self.graph.val(slot as f64);
        self.graph.call("Get", &[block, index])
    }

    fn push_case(&mut self, case: &LiteralCase) {
        let args: Vec<usize> = case.1.iter().map(|&v| self.value(v)).collect();
        let root = self.graph.call(case.0, &args);
        self.roots.push(root);
    }
}

fn literal_matches(actual: &Result<f64, String>, expected: f64) -> bool {
    match actual {
        Ok(value) if expected.is_nan() => value.is_nan(),
        Ok(value) => value.to_bits() == expected.to_bits(),
        Err(_) => false,
    }
}

fn check_literal_cases(op: &str, cases: &[LiteralCase]) {
    let mut batch = LiteralBatch::new();
    for case in cases {
        assert_eq!(case.0, op, "table entry under the wrong operation");
        batch.push_case(case);
    }
    let nodes = batch.graph.nodes.clone();
    let mut failures = Vec::new();

    for (case, &root) in cases.iter().zip(&batch.roots) {
        let mut ref_vm = RefVm::new(&nodes);
        for &(slot, value) in &batch.raw {
            ref_vm.set_mem(LITERAL_RAW_BLOCK, slot, value);
        }
        let ref_outcome = ref_vm.execute(root).map_err(|e| e.to_string());
        if !literal_matches(&ref_outcome, case.2) {
            failures.push(format!(
                "RefVm: {op}{:?} expected {:?}, got {ref_outcome:?}",
                case.1, case.2
            ));
        }

        let mut prod_vm = WatchVm::new(&nodes);
        for &(slot, value) in &batch.raw {
            prod_vm.memory.set(LITERAL_RAW_BLOCK, slot, value);
        }
        let prod_outcome = prod_vm.execute(root).map_err(|e| format!("{e:#}"));
        if !literal_matches(&prod_outcome, case.2) {
            failures.push(format!(
                "WatchVm: {op}{:?} expected {:?}, got {prod_outcome:?}",
                case.1, case.2
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "literal expectation mismatches:\n{}",
        failures.join("\n")
    );
}

#[test]
fn literal_add_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Add", ADD_LITERALS);
}

#[test]
fn literal_subtract_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Subtract", SUBTRACT_LITERALS);
}

#[test]
fn literal_multiply_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Multiply", MULTIPLY_LITERALS);
}

#[test]
fn literal_negate_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Negate", NEGATE_LITERALS);
}

#[test]
fn literal_abs_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Abs", ABS_LITERALS);
}

#[test]
fn literal_not_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Not", NOT_LITERALS);
}

#[test]
fn literal_floor_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Floor", FLOOR_LITERALS);
}

#[test]
fn literal_ceil_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Ceil", CEIL_LITERALS);
}

#[test]
fn literal_trunc_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Trunc", TRUNC_LITERALS);
}

#[test]
fn literal_frac_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Frac", FRAC_LITERALS);
}

#[test]
fn literal_sign_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Sign", SIGN_LITERALS);
}

// =========================================================================
// VM-INV: executed RefVm probe of every official matrix row
// =========================================================================

/// Rows probed up to 19 arguments: the curved draws take 17 or 19 operands
/// (`z2..z4` optional). Every other row keeps the 0..=14 window and its recorded arities.
const EXTENDED_PROBE_ROWS: &[&str] = &[
    "DrawCurvedB",
    "DrawCurvedBT",
    "DrawCurvedL",
    "DrawCurvedLR",
    "DrawCurvedR",
    "DrawCurvedT",
];

/// Executes each official operation through RefVm with 0..=14 constant
/// arguments (0..=19 for `EXTENDED_PROBE_ROWS`). `executes` means RefVm accepted the name (it returned a value or
/// a non-"unsupported opcode" error such as an arity or domain rejection);
/// `missing` means every probe returned "unsupported opcode".
/// Writes the probe result to `VM_MATRIX_PROBE_OUT` when that variable is set,
/// and checks the matrix `testing_vm` field against the executed result.
#[test]
fn matrix_probe_refvm_execution_status_matches_matrix() {
    let matrix: serde_json::Value =
        serde_json::from_str(include_str!("../docs/vm-conformance-matrix.json"))
            .expect("matrix JSON parses");
    let rows = matrix["official"].as_array().expect("official array");
    let mut report = serde_json::Map::new();
    let mut mismatches = Vec::new();
    for row in rows {
        let name = row["name"].as_str().expect("row name");
        let mut accepted = Vec::new();
        let mut recognized_rejections = Vec::new();
        let max_arity = if EXTENDED_PROBE_ROWS.contains(&name) {
            19
        } else {
            14
        };
        for arity in 0..=max_arity {
            let mut graph = Graph::new();
            let args: Vec<usize> = (0..arity).map(|_| graph.val(1.0)).collect();
            let root = graph.call(name, &args);
            let mut vm = RefVm::new(&graph.nodes);
            match vm.execute(root) {
                Ok(_) => accepted.push(arity),
                Err(e) if e.contains("unsupported opcode") => {}
                Err(_) => recognized_rejections.push(arity),
            }
        }
        let status = if accepted.is_empty() && recognized_rejections.is_empty() {
            "missing"
        } else {
            "executes"
        };
        let matrix_missing = row["testing_vm"].as_str() == Some("missing");
        if matrix_missing != (status == "missing") {
            mismatches.push(format!(
                "{name}: matrix testing_vm={:?}, executed status={status}",
                row["testing_vm"]
            ));
        }
        let gap_flagged = row["coverage_gap"]
            .as_array()
            .is_some_and(|gaps| gaps.iter().any(|g| g == "Testing VM missing"));
        if gap_flagged != matrix_missing {
            mismatches.push(format!(
                "{name}: coverage_gap 'Testing VM missing' disagrees with testing_vm"
            ));
        }
        let recorded: Vec<u64> = row["testing_vm_accepted_arities"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();
        let executed: Vec<u64> = accepted.iter().map(|&a| a as u64).collect();
        if recorded != executed {
            mismatches.push(format!(
                "{name}: recorded accepted arities {recorded:?} differ from executed {executed:?}"
            ));
        }
        report.insert(
            name.to_owned(),
            json!({
                "status": status,
                "accepted_arities": accepted,
                "rejected_arities": recognized_rejections,
            }),
        );
    }
    if let Ok(path) = std::env::var("VM_MATRIX_PROBE_OUT") {
        std::fs::write(&path, serde_json::to_string_pretty(&report).unwrap())
            .expect("write probe output");
    }
    assert!(
        mismatches.is_empty(),
        "matrix testing_vm disagrees with executed RefVm probe:\n{}",
        mismatches.join("\n")
    );
}
