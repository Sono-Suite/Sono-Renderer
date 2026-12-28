//! Testing VM core: the independent `RefVm` interpreter, its lifecycle write policy and
//! its recorded side-effect model. Expected values are never taken from production code.

use super::*;

/// Official Sonolus Watch callback lifecycle stages for memory write enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefStage {
    Preprocess,
    SpawnTime,
    DespawnTime,
    Initialize,
    UpdateSpawn,
    UpdateSequential,
    UpdateParallel,
    Terminate,
}

pub(crate) fn ref_block_write_allowed(block: i64, stage: RefStage) -> Option<bool> {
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
pub(crate) fn ref_block_read_unresolved(block: i64, stage: RefStage) -> bool {
    stage == RefStage::UpdateSpawn && matches!(block, 4000..=4006)
}

/// Recorded observable side effects produced during `RefVm` execution.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RefEffect {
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
pub(crate) struct RefVm<'a> {
    pub(crate) nodes: &'a [EngineNode],
    pub(crate) memory: BTreeMap<(i64, usize), f64>,
    pub(crate) evaluations: usize,
    pub(crate) max_evaluations: usize,
    pub(crate) depth: usize,
    pub(crate) max_depth: usize,
    pub(crate) block_depth: usize,
    pub(crate) break_signal: Option<(usize, f64)>,
    pub(crate) effects: Vec<RefEffect>,
    pub(crate) lifecycle_stage: Option<RefStage>,
    pub(crate) skin_sprites: BTreeSet<u32>,
    pub(crate) effect_clips: BTreeSet<u32>,
    pub(crate) particle_effects: BTreeSet<u32>,
    /// xorshift32 state for Random/RandomInteger (ASSUMED initial state).
    pub(crate) random_state: u32,
    /// Host-provided BPM changes as (beat, bpm), sorted by beat.
    pub(crate) bpm_changes: Vec<(f64, f64)>,
    /// Host-provided time-scale changes as (beat, scale), sorted by beat.
    pub(crate) timescale_changes: Vec<(f64, f64)>,
    /// Host-provided stream tables: id -> sorted (key, value) pairs.
    pub(crate) host_streams: BTreeMap<i64, Vec<(f64, f64)>>,
    pub(crate) next_loop_instance: i64,
    pub(crate) next_particle_instance: i64,
}

impl<'a> RefVm<'a> {
    pub(crate) fn new(nodes: &'a [EngineNode]) -> Self {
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

    pub(crate) fn with_max_evaluations(mut self, max_evaluations: usize) -> Self {
        self.max_evaluations = max_evaluations;
        self
    }

    pub(crate) fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = max_depth;
        self
    }

    pub(crate) fn with_lifecycle_stage(mut self, stage: RefStage) -> Self {
        self.lifecycle_stage = Some(stage);
        self
    }

    pub(crate) fn checkpoint(&self) -> BTreeMap<(i64, usize), f64> {
        self.memory.clone()
    }

    pub(crate) fn restore(&mut self, snapshot: BTreeMap<(i64, usize), f64>) {
        self.memory = snapshot;
    }

    /// `Ok(false)` when the Sonolus v1.1.5 write-access table denies the write. `Err` is
    /// reserved for Temporary Memory slots outside RefVm's capacity.
    pub(crate) fn write_permitted(&self, block: i64, slot: usize) -> Result<bool, String> {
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

    pub(crate) fn set_mem(&mut self, block: i64, slot: usize, value: f64) {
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
    pub(crate) fn set_mem_checked(
        &mut self,
        block: i64,
        slot: usize,
        value: f64,
    ) -> Result<(), String> {
        if self.write_permitted(block, slot)? {
            self.set_mem(block, slot, value);
        }
        Ok(())
    }

    pub(crate) fn stack_slot(&self, logical_index: i64) -> Result<usize, String> {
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

    pub(crate) fn stack_read_raw(&mut self, logical_base: i64, offset: f64) -> Result<f64, String> {
        let off = to_i64(offset)?;
        let logical = logical_base
            .checked_add(off)
            .ok_or_else(|| "stack address overflow".to_owned())?;
        let slot = self.stack_slot(logical)?;
        Ok(self.get_mem(TEMP_BLOCK, slot))
    }

    pub(crate) fn stack_write_raw(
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

    pub(crate) fn stack_pointer(&mut self) -> i64 {
        self.get_mem(TEMP_BLOCK, STACK_SP_SLOT) as i64
    }

    pub(crate) fn stack_frame_pointer(&mut self) -> i64 {
        self.get_mem(TEMP_BLOCK, STACK_FP_SLOT) as i64
    }

    pub(crate) fn set_stack_pointer(&mut self, ptr: i64) {
        self.set_mem(TEMP_BLOCK, STACK_SP_SLOT, ptr as f64);
    }

    pub(crate) fn set_stack_frame_pointer(&mut self, fp: i64) {
        self.set_mem(TEMP_BLOCK, STACK_FP_SLOT, fp as f64);
    }

    pub(crate) fn get_mem(&mut self, block: i64, slot: usize) -> f64 {
        let value = self.memory.get(&(block, slot)).copied().unwrap_or(0.0);
        self.effects
            .push(RefEffect::MemoryRead { block, slot, value });
        value
    }

    /// Instruction-level read. Under an enforced lifecycle stage, a read whose permission is
    /// unresolved fails closed, so that no expectation can depend on either answer.
    pub(crate) fn read_mem(&mut self, block: i64, slot: usize) -> Result<f64, String> {
        if let Some(stage) = self.lifecycle_stage {
            if ref_block_read_unresolved(block, stage) {
                return Err(format!(
                    "read permission for block {block} at {stage:?} is unresolved"
                ));
            }
        }
        Ok(self.get_mem(block, slot))
    }

    pub(crate) fn execute(&mut self, entry: usize) -> Result<f64, String> {
        self.evaluations = 0;
        self.depth = 0;
        self.block_depth = 0;
        self.break_signal = None;
        self.effects.clear();
        self.eval(entry)
    }

    pub(crate) fn eval_arg(&mut self, node_index: usize, arg_index: usize) -> Result<f64, String> {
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

    pub(crate) fn eval_all_args(&mut self, node_index: usize) -> Result<Vec<f64>, String> {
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

    pub(crate) fn finish_block(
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

    pub(crate) fn resolve_pointed(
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

    pub(crate) fn apply_compound_op(op: &str, old: f64, rhs: f64) -> Result<f64, String> {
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

    pub(crate) fn eval(&mut self, index: usize) -> Result<f64, String> {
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
