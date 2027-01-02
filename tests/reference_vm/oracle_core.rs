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

/// Host requests that only some callbacks may make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostGate {
    Spawn,
    Render,
    Audio,
    Particle,
}

/// Blocks that no callback may write.
fn never_writable(block: i64) -> bool {
    matches!(block, 1001 | 2002 | 3000 | 4003 | 4103)
}

pub(crate) fn ref_block_write_allowed(block: i64, stage: RefStage) -> Option<bool> {
    use RefStage::*;
    match block {
        1001 | 2002 | 3000 | 4003 | 4103 => Some(false),
        // Literal table and provenance in tests/reference_vm/block_write_permissions.rs.
        1000
        | 1005
        | 1006
        | 2001
        | 2003..=2005
        | 4001
        | 4004..=4006
        | 4101
        | 4105..=4106
        | 5000..=5001 => Some(stage == Preprocess),
        1002..=1004 | 2000 | 4002 | 4102 => Some(matches!(stage, Preprocess | UpdateSequential)),
        4000 => Some(stage != UpdateSpawn),
        10000 => Some(true),
        _ => None,
    }
}

/// The block a Watch memory instruction addresses. The id must equal a Watch block id
/// exactly; every other value (fractions, NaN, infinities, unknown ids) addresses nothing.
pub(crate) fn map_block(value: f64) -> Option<i64> {
    const BLOCKS: [i64; 29] = [
        1000, 1001, 1002, 1003, 1004, 1005, 1006, 2000, 2001, 2002, 2003, 2004, 2005, 3000, 4000,
        4001, 4002, 4003, 4004, 4005, 4006, 4101, 4102, 4103, 4105, 4106, 5000, 5001, 10000,
    ];
    BLOCKS.into_iter().find(|block| value == *block as f64)
}

/// Index, offset, stride and length operands: truncated toward zero and saturated to
/// 32 bits; NaN is 0.
pub(crate) fn to_index(value: f64) -> i32 {
    value as i32
}

/// Slot count of the blocks whose size does not depend on level or engine data. The other
/// blocks are not bounded by the Testing VM.
fn fixed_block_len(block: i64) -> Option<usize> {
    match block {
        TEMP_BLOCK => Some(TEMP_SLOTS),
        4003 | 4004 => Some(3),
        4005 => Some(1),
        4006 => Some(4),
        _ => None,
    }
}

/// The cell named by a mapped block and an index, if the block has such a slot.
fn cell(block: Option<i64>, index: i32) -> Option<(i64, usize)> {
    let block = block?;
    let slot = usize::try_from(index).ok()?;
    if fixed_block_len(block).is_some_and(|len| slot >= len) {
        return None;
    }
    Some((block, slot))
}

fn plus_zero(value: f64) -> f64 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

/// Functions whose result depends on their operands alone.
fn is_pure(func: &str) -> bool {
    const PURE: &[&str] = &[
        "Abs",
        "Add",
        "And",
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
        "Equal",
        "Execute",
        "Execute0",
        "Floor",
        "Frac",
        "Greater",
        "GreaterOr",
        "If",
        "Judge",
        "JudgeSimple",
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
        "Or",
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
    func.starts_with("Ease") || PURE.contains(&func)
}

/// How many operands 1.1.5 compiles for a pure function; surplus ones are dropped.
/// Variadic functions compile all of them.
fn compiled_operands(func: &str) -> usize {
    match func {
        "Add" | "Subtract" | "Multiply" | "Divide" | "Mod" | "Rem" | "Power" | "And" | "Or"
        | "Execute" | "Execute0" => usize::MAX,
        "Arctan2" | "Equal" | "Greater" | "GreaterOr" | "Less" | "LessOr" | "NotEqual" | "Max"
        | "Min" => 2,
        "Clamp" | "If" | "Lerp" | "LerpClamped" | "Unlerp" | "UnlerpClamped" => 3,
        "JudgeSimple" | "Remap" | "RemapClamped" => 5,
        "Judge" => 8,
        _ => 1,
    }
}

/// Longest `Copy` the Testing VM executes into a block with no fixed size.
const MAX_COPY: i64 = 1 << 16;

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
        instance_id: f64,
        clip_id: f64,
        start_time: Option<f64>,
    },
    LoopedStop {
        loop_id: f64,
        end_time: Option<f64>,
    },
    ParticleSpawn {
        instance_id: f64,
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
    /// Number of archetypes of the level; `None` sets no upper bound on `Spawn` ids.
    pub(crate) archetype_count: Option<u32>,
    /// The entity a callback runs for. When set, the entity blocks are that entity's slots
    /// of the entity array blocks, as in 1.1.5; when unset they are separate storage.
    pub(crate) entity_index: Option<usize>,
    /// Whether `DebugLog` and `DebugPause` act. On by default so tests can observe them.
    pub(crate) debug_enabled: bool,
    /// xorshift32 state for Random/RandomInteger (ASSUMED initial state).
    pub(crate) random_state: u32,
    /// Host-provided BPM changes as (beat, bpm), sorted by beat.
    pub(crate) bpm_changes: Vec<(f64, f64)>,
    /// Host-provided time-scale changes as (beat, scale), sorted by beat.
    pub(crate) timescale_changes: Vec<(f64, f64)>,
    /// Host-provided stream tables: Single id (see `streams_loops::stream_id`) ->
    /// (key, value) pairs in the order the host gave them.
    pub(crate) host_streams: BTreeMap<u32, Vec<(f64, f64)>>,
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
            archetype_count: None,
            entity_index: None,
            debug_enabled: true,
            random_state: random::TEST_FIXTURE_STATE,
            bpm_changes: Vec::new(),
            timescale_changes: Vec::new(),
            host_streams: BTreeMap::new(),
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

    /// A request the current stage may not make is dropped without an error; its operands
    /// still run. Everything is accepted when no stage is set.
    pub(crate) fn host_accepts(&self, gate: HostGate) -> bool {
        use RefStage::*;
        let Some(stage) = self.lifecycle_stage else {
            return true;
        };
        let frame = matches!(
            stage,
            Initialize | UpdateSequential | UpdateParallel | Terminate
        );
        match gate {
            HostGate::Spawn => stage == Preprocess,
            HostGate::Render | HostGate::Particle => frame,
            HostGate::Audio => frame || stage == Preprocess,
        }
    }

    /// Records `effect` if the current stage may make the request.
    pub(crate) fn request(&mut self, gate: HostGate, effect: RefEffect) {
        if self.host_accepts(gate) {
            self.effects.push(effect);
        }
    }

    /// Whether the current stage may write `block`.
    pub(crate) fn write_permitted(&self, block: i64) -> bool {
        match self.lifecycle_stage {
            Some(stage) => ref_block_write_allowed(block, stage) != Some(false),
            // OWNER DECISION (2026-12-28), matching the renderer: the blocks that
            // no callback may write stay read-only when no stage is set.
            None => !never_writable(block),
        }
    }

    /// Where the slot `block[slot]` is stored.
    pub(crate) fn storage(&self, block: i64, slot: usize) -> (i64, usize) {
        // (entity block, its array block, slots per entity)
        const ENTITY: [(i64, i64, usize); 5] = [
            (4001, 4101, 32),
            (4002, 4102, 32),
            (4003, 4103, 3),
            (4005, 4105, 1),
            (4006, 4106, 4),
        ];
        let shared = self.entity_index.and_then(|entity| {
            ENTITY
                .iter()
                .find(|&&(own, _, stride)| own == block && slot < stride)
                .map(|&(_, array, stride)| (array, entity * stride + slot))
        });
        shared.unwrap_or((block, slot))
    }

    pub(crate) fn set_mem(&mut self, block: i64, slot: usize, value: f64) {
        let rounded = f32_boundary(value);
        let key = self.storage(block, slot);
        let old = self.memory.get(&key).copied().unwrap_or(0.0);
        self.memory.insert(key, rounded);
        self.effects.push(RefEffect::MemoryWrite {
            block,
            slot,
            old,
            new: rounded,
        });
    }

    /// A write to a block the stage may not write, or to a slot the block does not have,
    /// is skipped without an error. The instruction still yields its value.
    pub(crate) fn write_mem(&mut self, address: Option<(i64, usize)>, value: f64) {
        if let Some((block, slot)) = address {
            let in_block = fixed_block_len(block).is_none_or(|len| slot < len);
            if in_block && self.write_permitted(block) {
                self.set_mem(block, slot, value);
            }
        }
    }

    /// The Temporary Memory slot `offset` above the logical index `base`: the stack grows
    /// downward from below the two pointer slots, with 32-bit wrapping. Logical indices -1
    /// and -2 reach the pointer slots; an index outside the block names nothing.
    pub(crate) fn stack_slot(base: i32, offset: i32) -> Option<usize> {
        let top = STACK_DATA_END_SLOT as i32 - TEMP_SLOTS as i32;
        let from_end = top.wrapping_sub(base).wrapping_sub(offset);
        (-(TEMP_SLOTS as i32)..0)
            .contains(&from_end)
            .then(|| (TEMP_SLOTS as i32 + from_end) as usize)
    }

    pub(crate) fn stack_read_raw(&mut self, base: i32, offset: f64) -> f64 {
        let address = Self::stack_slot(base, to_index(offset)).map(|slot| (TEMP_BLOCK, slot));
        self.read_mem(address)
    }

    pub(crate) fn stack_write_raw(&mut self, base: i32, offset: f64, value: f64) {
        let address = Self::stack_slot(base, to_index(offset)).map(|slot| (TEMP_BLOCK, slot));
        self.write_mem(address, value);
    }

    /// Pointers are stored as Single values and read back like any index operand.
    pub(crate) fn stack_pointer(&mut self) -> i32 {
        to_index(self.get_mem(TEMP_BLOCK, STACK_SP_SLOT))
    }

    pub(crate) fn stack_frame_pointer(&mut self) -> i32 {
        to_index(self.get_mem(TEMP_BLOCK, STACK_FP_SLOT))
    }

    pub(crate) fn set_stack_pointer(&mut self, ptr: i32) {
        self.set_mem(TEMP_BLOCK, STACK_SP_SLOT, f64::from(ptr));
    }

    pub(crate) fn set_stack_frame_pointer(&mut self, fp: i32) {
        self.set_mem(TEMP_BLOCK, STACK_FP_SLOT, f64::from(fp));
    }

    pub(crate) fn get_mem(&mut self, block: i64, slot: usize) -> f64 {
        let key = self.storage(block, slot);
        let value = self.memory.get(&key).copied().unwrap_or(0.0);
        self.effects
            .push(RefEffect::MemoryRead { block, slot, value });
        value
    }

    /// Instruction-level read: an address that names nothing reads 0, and so do the entity
    /// blocks at `updateSpawn`, which runs without an entity.
    pub(crate) fn read_mem(&mut self, address: Option<(i64, usize)>) -> f64 {
        match address {
            Some((4000..=4006, _)) if self.lifecycle_stage == Some(RefStage::UpdateSpawn) => 0.0,
            Some((block, slot)) => self.get_mem(block, slot),
            None => 0.0,
        }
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

    /// The first `count` operands, in order: all that a fixed-count function runs.
    pub(crate) fn eval_args(
        &mut self,
        node_index: usize,
        count: usize,
    ) -> Result<Vec<f64>, String> {
        (0..count)
            .map(|arg| self.eval_arg(node_index, arg))
            .collect()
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

    /// The cell a pointed instruction addresses: slot `pointer` holds the block, the next
    /// slot the base index, and `offset` is added to the base with 32-bit wrapping.
    pub(crate) fn resolve_pointed(
        &mut self,
        block_v: f64,
        pointer_v: f64,
        offset_v: f64,
    ) -> Option<(i64, usize)> {
        let block = map_block(block_v);
        let pointer = to_index(pointer_v);
        let target_block = self.read_mem(cell(block, pointer));
        let base = self.read_mem(cell(block, pointer.wrapping_add(1)));
        cell(
            map_block(target_block),
            to_index(base).wrapping_add(to_index(offset_v)),
        )
    }

    /// Evaluates the leading address operands of a memory instruction. Every operand of the
    /// instruction is evaluated before any memory is accessed, so the caller evaluates the
    /// remaining operands before calling `address`.
    fn address_operands(&mut self, index: usize, count: usize) -> Result<Vec<f64>, String> {
        (0..count).map(|arg| self.eval_arg(index, arg)).collect()
    }

    /// The cell named by evaluated address operands: `[block, index]`,
    /// `[block, x, y, stride]` or, when `pointed`, `[block, pointer, offset]`.
    fn address(&mut self, operands: &[f64], pointed: bool) -> Option<(i64, usize)> {
        match *operands {
            [block, pointer, offset] if pointed => self.resolve_pointed(block, pointer, offset),
            [block, x] => cell(map_block(block), to_index(x)),
            [block, x, y, stride] => cell(
                map_block(block),
                to_index(x).wrapping_add(to_index(y).wrapping_mul(to_index(stride))),
            ),
            _ => None,
        }
    }

    /// `Copy(source, sourceIndex, destination, destinationIndex, count)`: the destination
    /// range is clipped to the writable slots, and overlapping ranges copy like a move.
    /// Source slots the block does not have read 0 (unverified against the application).
    fn copy_mem(&mut self, operands: &[f64]) -> Result<(), String> {
        let source = map_block(operands[0]);
        let destination = map_block(operands[2]);
        let source_index = to_index(operands[1]);
        let destination_index = to_index(operands[3]);
        let count = to_index(operands[4]);
        let Some(block) = destination.filter(|block| self.write_permitted(*block)) else {
            return Ok(());
        };
        // 1.1.5: the end, the copy direction and the source address use 32-bit arithmetic,
        // so `destinationIndex + count` and `sourceIndex - destinationIndex` wrap.
        let len = fixed_block_len(block).map_or(i32::MAX, |len| len as i32);
        let start = destination_index.max(0);
        let end = destination_index.wrapping_add(count).min(len);
        let delta = source_index.wrapping_sub(destination_index);
        // The direction compares the two indices themselves. Forwards needs `start < end`;
        // backwards starts at the wrapped `end - 1`.
        let forwards = source_index > destination_index;
        let last = end.wrapping_sub(1);
        if (forwards && start >= end) || (!forwards && last < start) {
            return Ok(());
        }
        let last = if forwards { end - 1 } else { last };
        let slots = i64::from(last) - i64::from(start) + 1;
        if slots > MAX_COPY {
            return Err(format!(
                "Copy of {slots} slots exceeds the Testing VM limit"
            ));
        }
        for step in 0..slots as i32 {
            let slot = if forwards { start + step } else { last - step };
            let value = self.read_mem(cell(source, slot.wrapping_add(delta)));
            self.write_mem(Some((block, slot as usize)), value);
        }
        Ok(())
    }

    pub(crate) fn apply_compound_op(op: &str, old: f64, rhs: f64) -> Result<f64, String> {
        let result = match op {
            "Set" | "SetShifted" | "SetPointed" => rhs,
            "SetAdd" | "SetAddShifted" | "SetAddPointed" => old + rhs,
            "SetSubtract" | "SetSubtractShifted" | "SetSubtractPointed" => old - rhs,
            "SetMultiply" | "SetMultiplyShifted" | "SetMultiplyPointed" => old * rhs,
            "SetDivide" | "SetDivideShifted" | "SetDividePointed" => old / rhs,
            "SetMod" | "SetModShifted" | "SetModPointed" => math_mod_f32(old, rhs),
            "SetRem" | "SetRemShifted" | "SetRemPointed" => math_rem_f32(old, rhs),
            "SetPower" | "SetPowerShifted" | "SetPowerPointed" => ref_pow(old, rhs),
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
            // 1.1.5 reads every constant equal to zero as +0.0.
            return Ok(plus_zero(f32_boundary(value)));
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
            "Power" => fold_f32(&self.eval_all_args(index)?, ref_pow)?,
            "Mod" => {
                let args = self.eval_all_args(index)?;
                let (first, rest) = args
                    .split_first()
                    .ok_or_else(|| "Mod requires at least one argument".to_owned())?;
                rest.iter()
                    .fold(f32_boundary(*first), |acc, &v| math_mod_f32(acc, v))
            }
            "Rem" => fold_f32(&self.eval_all_args(index)?, math_rem_f32)?,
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
                ref_min(a, b)
            }
            "Max" => {
                require_arity(func, count, 2)?;
                let a = self.eval_arg(index, 0)?;
                let b = self.eval_arg(index, 1)?;
                ref_max(a, b)
            }
            "Clamp" => {
                require_arity(func, count, 3)?;
                let args = self.eval_args(index, 3)?;
                ref_clamp(args[0], args[1], args[2])
            }
            "Lerp" | "LerpClamped" => {
                require_arity(func, count, 3)?;
                let args = self.eval_args(index, 3)?;
                let (a, b, t_raw) = (args[0], args[1], args[2]);
                let t = if func == "LerpClamped" {
                    clamp01(t_raw)
                } else {
                    t_raw
                };
                f32_boundary(a + f32_boundary(f32_boundary(b - a) * t))
            }
            "Unlerp" | "UnlerpClamped" => {
                require_arity(func, count, 3)?;
                let args = self.eval_args(index, 3)?;
                let (min_v, max_v, val) = (args[0], args[1], args[2]);
                let t = f32_boundary(f32_boundary(val - min_v) / f32_boundary(max_v - min_v));
                if func == "UnlerpClamped" {
                    clamp01(t)
                } else {
                    t
                }
            }
            "Remap" | "RemapClamped" => {
                require_arity(func, count, 5)?;
                let args = self.eval_args(index, 5)?;
                let (from_min, from_max, to_min, to_max, val) =
                    (args[0], args[1], args[2], args[3], args[4]);
                let t_raw =
                    f32_boundary(f32_boundary(val - from_min) / f32_boundary(from_max - from_min));
                let value =
                    f32_boundary(to_min + f32_boundary(f32_boundary(to_max - to_min) * t_raw));
                if func == "RemapClamped" {
                    // The result, not the ratio, is clamped to the ordered output bounds.
                    ref_clamp(value, ref_min(to_min, to_max), ref_max(to_min, to_max))
                } else {
                    value
                }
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
                // 1.1.5: the deciding operand's own value is the result, so -0.0 survives.
                let mut last = 0.0;
                for i in 0..count {
                    last = self.eval_arg(index, i)?;
                    if last == 0.0 {
                        break;
                    }
                }
                last
            }
            "Or" => {
                if count == 0 {
                    return Err("Or requires at least one argument".to_owned());
                }
                // 1.1.5: when every operand is zero the result is the last operand's value.
                let mut last = 0.0;
                for i in 0..count {
                    last = self.eval_arg(index, i)?;
                    if last != 0.0 {
                        break;
                    }
                }
                last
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
                    "Round" => ref_round(v),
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
                    "Sin" => f64::from(float_math::sin(v as f32)),
                    "Cos" => f64::from(float_math::cos(v as f32)),
                    "Tan" => f64::from(float_math::tan(v as f32)),
                    "Arcsin" => f64::from(float_math::asin(v as f32)),
                    "Arccos" => f64::from(float_math::acos(v as f32)),
                    "Arctan" => f64::from(float_math::atan(v as f32)),
                    "Sinh" => f64::from(float_math::sinh(v as f32)),
                    "Cosh" => f64::from(float_math::cosh(v as f32)),
                    "Tanh" => f64::from(float_math::tanh(v as f32)),
                    "Log" => f64::from(float_math::log(v as f32)),
                    // Binary32 products with the binary32 constants.
                    "Radian" => v * f64::from(std::f32::consts::PI / 180.0),
                    "Degree" => v * f64::from(57.295_78_f32),
                    _ => unreachable!(),
                }
            }
            "Arctan2" => {
                require_arity(func, count, 2)?;
                let y = self.eval_arg(index, 0)?;
                let x = self.eval_arg(index, 1)?;
                f64::from(float_math::atan2(y as f32, x as f32))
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
            // 1.1.5: loops are not Break levels (only Block is), and a loop yields the
            // zero condition value that ended it, including -0.0.
            "While" => {
                require_arity(func, count, 2)?;
                loop {
                    let cond = self.eval_arg(index, 0)?;
                    if cond == 0.0 {
                        break cond;
                    }
                    self.eval_arg(index, 1)?;
                }
            }
            "DoWhile" => {
                require_arity(func, count, 2)?;
                loop {
                    self.eval_arg(index, 0)?;
                    let cond = self.eval_arg(index, 1)?;
                    if cond == 0.0 {
                        break cond;
                    }
                }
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
                let raw = self.eval_arg(index, 0)? as f32;
                let value = self.eval_arg(index, 1)?;
                // 1.1.5: the count is truncated toward zero and saturated (NaN -> 0).
                // A count below 1 or above the open Block levels leaves nothing: execution
                // continues and Break yields its value.
                let levels = raw as i32;
                match usize::try_from(levels) {
                    Ok(levels) if levels >= 1 && levels <= self.block_depth => {
                        let target_depth = self.block_depth - levels + 1;
                        self.break_signal = Some((target_depth, value));
                        self.effects.push(RefEffect::Break {
                            target_depth,
                            value,
                        });
                        return Err("__ref_break__".to_owned());
                    }
                    _ => value,
                }
            }
            "Switch" => {
                // 1.1.5 ignores an unpaired last operand.
                if count == 0 {
                    return Err("Switch requires a discriminant".to_owned());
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
                // 1.1.5 takes the last operand as the default; an unpaired one before it
                // is ignored.
                if count < 2 {
                    return Err("SwitchWithDefault requires discriminant and default".to_owned());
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
            "Get" | "GetShifted" | "GetPointed" => {
                let pointed = func == "GetPointed";
                let arity = match func {
                    "Get" => 2,
                    "GetShifted" => 4,
                    _ => 3,
                };
                // 1.1.5 evaluates exactly three GetPointed operands; later ones never run.
                if !pointed || count < arity {
                    require_arity(func, count, arity)?;
                }
                let operands = self.address_operands(index, arity)?;
                let address = self.address(&operands, pointed);
                self.read_mem(address)
            }
            "Set" | "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod"
            | "SetRem" | "SetPower" | "SetShifted" | "SetAddShifted" | "SetSubtractShifted"
            | "SetMultiplyShifted" | "SetDivideShifted" | "SetModShifted" | "SetRemShifted"
            | "SetPowerShifted" | "SetPointed" | "SetAddPointed" | "SetSubtractPointed"
            | "SetMultiplyPointed" | "SetDividePointed" | "SetModPointed" | "SetRemPointed"
            | "SetPowerPointed" => {
                let pointed = func.ends_with("Pointed");
                let address_len = if pointed {
                    3
                } else if func.ends_with("Shifted") {
                    4
                } else {
                    2
                };
                require_arity(func, count, address_len + 1)?;
                let operands = self.address_operands(index, address_len)?;
                let rhs = self.eval_arg(index, address_len)?;
                let address = self.address(&operands, pointed);
                let old = if matches!(func, "Set" | "SetShifted" | "SetPointed") {
                    0.0
                } else {
                    self.read_mem(address)
                };
                let result = Self::apply_compound_op(func, old, rhs)?;
                self.write_mem(address, result);
                result
            }
            "IncrementPre"
            | "IncrementPost"
            | "DecrementPre"
            | "DecrementPost"
            | "IncrementPrePointed"
            | "IncrementPostPointed"
            | "DecrementPrePointed"
            | "DecrementPostPointed"
            | "IncrementPreShifted"
            | "IncrementPostShifted"
            | "DecrementPreShifted"
            | "DecrementPostShifted" => {
                let pointed = func.ends_with("Pointed");
                let arity = if pointed {
                    3
                } else if func.ends_with("Shifted") {
                    4
                } else {
                    2
                };
                require_arity(func, count, arity)?;
                let operands = self.address_operands(index, arity)?;
                let address = self.address(&operands, pointed);
                let old = self.read_mem(address);
                let delta = if func.starts_with("Increment") {
                    1.0
                } else {
                    -1.0
                };
                let new = f32_boundary(old + delta);
                self.write_mem(address, new);
                // Pre returns the old value, Post the new one.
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
                    .eval_args(index, expected)?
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
                let operands = self.address_operands(index, 5)?;
                self.copy_mem(&operands)?;
                0.0
            }

            // ---------------- Watch no-ops that still evaluate operands ----------------
            "StreamSet" => {
                require_arity(func, count, 3)?;
                let _ = self.eval_args(index, 3)?;
                0.0
            }
            "ExportValue" => {
                require_arity(func, count, 2)?;
                let _ = self.eval_args(index, 2)?;
                0.0
            }

            // ---------------- Debug & Resource queries ----------------
            "DebugLog" => {
                require_arity(func, count, 1)?;
                // 1.1.5 runs surplus operands of DebugLog, unlike other fixed counts.
                let value = self.eval_all_args(index)?[0];
                // 1.1.5: the log is recorded only in debug mode.
                if self.debug_enabled {
                    self.effects.push(RefEffect::DebugLog { value });
                }
                0.0
            }
            "DebugPause" => {
                // 1.1.5 never evaluates its arguments, so they do not run.
                if self.debug_enabled {
                    self.effects.push(RefEffect::DebugPause);
                }
                0.0
            }
            "HasSkinSprite" | "HasEffectClip" | "HasParticleEffect" => {
                require_arity(func, count, 1)?;
                let id = self.eval_arg(index, 0)?;
                let loaded = match func {
                    "HasSkinSprite" => &self.skin_sprites,
                    "HasEffectClip" => &self.effect_clips,
                    _ => &self.particle_effects,
                };
                let ok = resource_loaded(loaded, id);
                if ok {
                    1.0
                } else {
                    0.0
                }
            }

            // ---------------- External event recording (Draw / Play / Spawn) ----------------
            "Draw" => {
                // 1.1.5 evaluates exactly 14 operands from at least 11: missing z2-z4 are 0
                // and operands after the 14th are never evaluated. Fewer than 11 fail closed.
                if count < 11 {
                    return Err(format!("Draw expects at least 11 args, got {count}"));
                }
                let mut a = Vec::with_capacity(14);
                for i in 0..14 {
                    a.push(if i < count {
                        self.eval_arg(index, i)?
                    } else {
                        0.0
                    });
                }
                // 1.1.5: a sprite the skin does not have draws nothing.
                if resource_loaded(&self.skin_sprites, a[0]) {
                    self.request(
                        HostGate::Render,
                        RefEffect::Draw {
                            sprite_id: a[0],
                            corners: [[a[1], a[2]], [a[3], a[4]], [a[5], a[6]], [a[7], a[8]]],
                            z: [a[9], a[11], a[12], a[13]],
                            alpha: a[10],
                        },
                    );
                }
                0.0
            }
            "Play" => {
                // 1.1.5 Watch ignores an immediate Play: the operands run, nothing is played.
                require_arity(func, count, 2)?;
                self.eval_args(index, 2)?;
                0.0
            }
            "PlayScheduled" => {
                require_arity(func, count, 3)?;
                let clip_id = self.eval_arg(index, 0)?;
                let time = self.eval_arg(index, 1)?;
                let min_distance = self.eval_arg(index, 2)?;
                // 1.1.5: a clip that is not loaded plays nothing.
                if resource_loaded(&self.effect_clips, clip_id) {
                    self.request(
                        HostGate::Audio,
                        RefEffect::Play {
                            clip_id,
                            min_distance,
                            scheduled_time: Some(time),
                        },
                    );
                }
                0.0
            }
            "Spawn" => {
                if count == 0 {
                    return Err("Spawn requires at least an archetype id".to_owned());
                }
                let args = self.eval_all_args(index)?;
                // 1.1.5: an id that names no archetype spawns nothing, without an error.
                if can_spawn(args[0], self.archetype_count) {
                    self.request(
                        HostGate::Spawn,
                        RefEffect::Spawn {
                            archetype_id: args[0],
                            data: args[1..].to_vec(),
                        },
                    );
                }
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
                let size = to_index(self.eval_arg(index, 0)?);
                let next_fp = self.stack_pointer().wrapping_add(1);
                self.set_stack_pointer(next_fp);
                let prev_fp = self.stack_frame_pointer();
                self.stack_write_raw(next_fp, 0.0, f64::from(prev_fp));
                self.set_stack_frame_pointer(next_fp);
                let top = self.stack_pointer();
                self.set_stack_pointer(top.wrapping_add(size));
                0.0
            }
            "StackLeave" => {
                require_arity(func, count, 0)?;
                let fp = self.stack_frame_pointer();
                self.set_stack_pointer(fp);
                let prev_fp = to_index(self.stack_read_raw(fp, 0.0));
                self.set_stack_frame_pointer(prev_fp);
                let top = self.stack_pointer();
                self.set_stack_pointer(top.wrapping_sub(1));
                0.0
            }
            "StackGrow" => {
                require_arity(func, count, 1)?;
                let size = to_index(self.eval_arg(index, 0)?);
                let ptr = self.stack_pointer().wrapping_add(size);
                self.set_stack_pointer(ptr);
                f64::from(ptr)
            }
            "StackPush" => {
                require_arity(func, count, 1)?;
                let value = self.eval_arg(index, 0)?;
                let ptr = self.stack_pointer().wrapping_add(1);
                self.set_stack_pointer(ptr);
                self.stack_write_raw(ptr, 0.0, value);
                f64::from(ptr)
            }
            "StackPop" => {
                require_arity(func, count, 0)?;
                let ptr = self.stack_pointer();
                let value = self.stack_read_raw(ptr, 0.0);
                let top = self.stack_pointer();
                self.set_stack_pointer(top.wrapping_sub(1));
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
                self.stack_read_raw(base, offset)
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
                self.stack_write_raw(base, offset, value);
                // Returns the assigned value, also when the address names nothing.
                f32_boundary(value)
            }
            "StackGetPointer" => {
                require_arity(func, count, 0)?;
                f64::from(self.stack_pointer())
            }
            "StackSetPointer" => {
                require_arity(func, count, 1)?;
                // 1.1.5: the operand stays as the result; only the stored pointer is truncated.
                let value = self.eval_arg(index, 0)?;
                self.set_stack_pointer(to_index(value));
                f32_boundary(value)
            }
            "StackGetFramePointer" => {
                require_arity(func, count, 0)?;
                f64::from(self.stack_frame_pointer())
            }
            "StackSetFramePointer" => {
                require_arity(func, count, 1)?;
                // 1.1.5: the operand stays as the result; only the stored pointer is truncated.
                let value = self.eval_arg(index, 0)?;
                self.set_stack_frame_pointer(to_index(value));
                f32_boundary(value)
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

        let result = f32_boundary(self.run_surplus(index)?.unwrap_or(raw_result));
        // 1.1.5 precomputes a pure function of constants, and the result is a constant.
        if result == 0.0 && result.is_sign_negative() && self.is_constant(index, 0) {
            return Ok(0.0);
        }
        Ok(result)
    }

    /// Whether the node is a value, or a pure function whose arguments are all constant.
    fn is_constant(&self, index: usize, depth: usize) -> bool {
        let Some(node) = self.nodes.get(index) else {
            return false;
        };
        if node.value.is_some() {
            return true;
        }
        let func = node.func.as_deref().unwrap_or_default();
        if depth >= self.max_depth {
            return false;
        }
        let constant = |count: usize| {
            node.args.iter().take(count).all(|arg| {
                arg.as_u64()
                    .is_some_and(|arg| self.is_constant(arg as usize, depth + 1))
            })
        };
        if is_pure(func) {
            return constant(compiled_operands(func));
        }
        // 1.1.5 also folds a read or compound write whose constant address is not a block,
        // or is the engine ROM.
        let operands = match func {
            "Get" => 2,
            "GetPointed" => 3,
            "GetShifted" => 4,
            _ => match func.strip_prefix("Set") {
                Some(rest) if !matches!(rest, "" | "Shifted" | "Pointed") => {
                    if rest.ends_with("Shifted") {
                        5
                    } else if rest.ends_with("Pointed") {
                        4
                    } else {
                        3
                    }
                }
                _ => return false,
            },
        };
        constant(operands)
            && node
                .args
                .first()
                .and_then(|arg| arg.as_u64())
                .and_then(|arg| self.constant_leaf(arg as usize))
                .is_some_and(|block| matches!(map_block(block), None | Some(3000)))
    }

    /// The value of a literal node.
    fn constant_leaf(&self, index: usize) -> Option<f64> {
        let value = self.nodes.get(index)?.value.as_ref()?.as_f64()?;
        Some(f32_boundary(value))
    }

    /// The value of an operand that is a constant, which has no side effects to evaluate.
    fn constant_operand(&mut self, index: usize, operand: usize) -> Result<Option<f64>, String> {
        let constant = self.nodes[index]
            .args
            .get(operand)
            .and_then(|arg| arg.as_u64())
            .is_some_and(|arg| self.is_constant(arg as usize, 0));
        if constant {
            Ok(Some(self.eval_arg(index, operand)?))
        } else {
            Ok(None)
        }
    }

    /// When constants show that a call does nothing, 1.1.5 replaces it with its operands in
    /// order, so surplus operands run too. A write or `Break` replaced that way returns its
    /// last operand, which is the returned value here.
    fn run_surplus(&mut self, index: usize) -> Result<Option<f64>, String> {
        let func = self.nodes[index].func.clone().unwrap_or_default();
        let count = self.nodes[index].args.len();
        let compiled = match func.as_str() {
            "Break" | "Play" | "PlayLoopedScheduled" => 2,
            "Set" | "PlayScheduled" => 3,
            "SetPointed" => 4,
            "SetShifted" => 5,
            "SpawnParticleEffect" => 11,
            "Draw" => 14,
            "DrawCurvedB" | "DrawCurvedT" | "DrawCurvedL" | "DrawCurvedR" => 17,
            "DrawCurvedBT" | "DrawCurvedLR" => 19,
            _ => return Ok(None),
        };
        if count <= compiled {
            return Ok(None);
        }
        let Some(first) = self.constant_operand(index, 0)? else {
            return Ok(None);
        };
        let does_nothing = match func.as_str() {
            "Break" => first <= 0.0,
            "Play" | "PlayScheduled" | "PlayLoopedScheduled" => {
                !resource_loaded(&self.effect_clips, first)
            }
            "SpawnParticleEffect" => !resource_loaded(&self.particle_effects, first),
            "Set" | "SetShifted" => {
                !map_block(first).is_some_and(|block| self.write_permitted(block))
            }
            "SetPointed" => {
                map_block(first).is_none() && self.constant_operand(index, 1)?.is_some()
            }
            _ => !resource_loaded(&self.skin_sprites, first),
        };
        if !does_nothing {
            return Ok(None);
        }
        let mut last = 0.0;
        for operand in compiled..count {
            last = self.eval_arg(index, operand)?;
        }
        let returns_last = matches!(func.as_str(), "Break" | "Set" | "SetShifted" | "SetPointed");
        Ok(returns_last.then_some(last))
    }
}
