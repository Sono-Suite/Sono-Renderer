use super::operand_count;
use crate::watch_memory_address::{to_index, watch_cell};
use crate::watch_numeric::watch_single;

/// Compact pre-resolved Watch execution graph built once per immutable
/// `WatchData.nodes` slice. Avoids per-node `serde_json::Value` inspection
/// and string dispatch on the hot path while falling back cleanly to the
/// generic evaluator for unsupported/rare ops or diagnostic modes.
pub(crate) struct CompiledWatchGraph {
    pub(super) nodes: Vec<CompiledNode>,
    pub(super) args: Vec<u32>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct CompiledNode {
    pub(super) op: WatchOp,
    pub(super) args_len: u32,
    /// For `WatchOp::Const`, stores `watch_single(value).to_bits()`.
    /// For call nodes, stores `args_start as u64`.
    pub(super) payload: u64,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WatchOp {
    Const,
    Execute,
    Execute0,
    If,
    Switch,
    SwitchWithDefault,
    SwitchInteger,
    SwitchIntegerWithDefault,
    JumpLoop,
    While,
    DoWhile,
    Block,
    Break,
    Get,
    GetConst,
    GetShifted,
    Set,
    SetConst,
    SetAdd,
    SetSubtract,
    SetMultiply,
    SetDivide,
    SetMod,
    SetRem,
    SetPower,
    SetShifted,
    SetAddShifted,
    SetSubtractShifted,
    SetMultiplyShifted,
    SetDivideShifted,
    SetModShifted,
    SetRemShifted,
    SetPowerShifted,
    IncrementPre,
    IncrementPost,
    DecrementPre,
    DecrementPost,
    Add,
    Subtract,
    Multiply,
    Divide,
    Mod,
    Rem,
    Power,
    Negate,
    Abs,
    Min,
    Max,
    Clamp,
    Equal,
    NotEqual,
    Less,
    LessOr,
    Greater,
    GreaterOr,
    And,
    Or,
    Not,
    Lerp,
    LerpClamped,
    Unlerp,
    UnlerpClamped,
    Remap,
    RemapClamped,
    Trunc,
    Floor,
    Ceil,
    Round,
    Frac,
    Sign,
    Sin,
    Cos,
    Tan,
    Arcsin,
    Arccos,
    Arctan,
    Arctan2,
    Log,
    EaseInQuad,
    EaseOutQuad,
    EaseInOutQuad,
    EaseOutInQuad,
    EaseInCubic,
    EaseOutCubic,
    EaseInOutCubic,
    EaseOutInCubic,
    HasSkinSprite,
    HasEffectClip,
    HasParticleEffect,
    BeatToTime,
    BeatToBPM,
    TimeToScaledTime,
    TimeToTimeScale,
    Draw,
    Generic,
}

#[derive(Clone, Copy)]
pub(super) struct FastReadRefs<'r> {
    pub(super) entity_data_array: Option<&'r [f64]>,
    pub(super) entity_shared_memory_array: Option<&'r [f64]>,
    pub(super) entity_info_array: Option<&'r [f64]>,
    pub(super) runtime_background: Option<&'r [f64; 8]>,
}

pub(super) fn watch_op_from_name(name: &str) -> WatchOp {
    match name {
        "Execute" => WatchOp::Execute,
        "Execute0" => WatchOp::Execute0,
        "If" => WatchOp::If,
        "Switch" => WatchOp::Switch,
        "SwitchWithDefault" => WatchOp::SwitchWithDefault,
        "SwitchInteger" => WatchOp::SwitchInteger,
        "SwitchIntegerWithDefault" => WatchOp::SwitchIntegerWithDefault,
        "JumpLoop" => WatchOp::JumpLoop,
        "While" => WatchOp::While,
        "DoWhile" => WatchOp::DoWhile,
        "Block" => WatchOp::Block,
        "Break" => WatchOp::Break,
        "Get" => WatchOp::Get,
        "GetShifted" => WatchOp::GetShifted,
        "Set" => WatchOp::Set,
        "SetAdd" => WatchOp::SetAdd,
        "SetSubtract" => WatchOp::SetSubtract,
        "SetMultiply" => WatchOp::SetMultiply,
        "SetDivide" => WatchOp::SetDivide,
        "SetMod" => WatchOp::SetMod,
        "SetRem" => WatchOp::SetRem,
        "SetPower" => WatchOp::SetPower,
        "SetShifted" => WatchOp::SetShifted,
        "SetAddShifted" => WatchOp::SetAddShifted,
        "SetSubtractShifted" => WatchOp::SetSubtractShifted,
        "SetMultiplyShifted" => WatchOp::SetMultiplyShifted,
        "SetDivideShifted" => WatchOp::SetDivideShifted,
        "SetModShifted" => WatchOp::SetModShifted,
        "SetRemShifted" => WatchOp::SetRemShifted,
        "SetPowerShifted" => WatchOp::SetPowerShifted,
        "IncrementPre" => WatchOp::IncrementPre,
        "IncrementPost" => WatchOp::IncrementPost,
        "DecrementPre" => WatchOp::DecrementPre,
        "DecrementPost" => WatchOp::DecrementPost,
        "Add" => WatchOp::Add,
        "Subtract" => WatchOp::Subtract,
        "Multiply" => WatchOp::Multiply,
        "Divide" => WatchOp::Divide,
        "Mod" => WatchOp::Mod,
        "Rem" => WatchOp::Rem,
        "Power" => WatchOp::Power,
        "Negate" => WatchOp::Negate,
        "Abs" => WatchOp::Abs,
        "Min" => WatchOp::Min,
        "Max" => WatchOp::Max,
        "Clamp" => WatchOp::Clamp,
        "Equal" => WatchOp::Equal,
        "NotEqual" => WatchOp::NotEqual,
        "Less" => WatchOp::Less,
        "LessOr" => WatchOp::LessOr,
        "Greater" => WatchOp::Greater,
        "GreaterOr" => WatchOp::GreaterOr,
        "And" => WatchOp::And,
        "Or" => WatchOp::Or,
        "Not" => WatchOp::Not,
        "Lerp" => WatchOp::Lerp,
        "LerpClamped" => WatchOp::LerpClamped,
        "Unlerp" => WatchOp::Unlerp,
        "UnlerpClamped" => WatchOp::UnlerpClamped,
        "Remap" => WatchOp::Remap,
        "RemapClamped" => WatchOp::RemapClamped,
        "Trunc" => WatchOp::Trunc,
        "Floor" => WatchOp::Floor,
        "Ceil" => WatchOp::Ceil,
        "Round" => WatchOp::Round,
        "Frac" => WatchOp::Frac,
        "Sign" => WatchOp::Sign,
        "Sin" => WatchOp::Sin,
        "Cos" => WatchOp::Cos,
        "Tan" => WatchOp::Tan,
        "Arcsin" => WatchOp::Arcsin,
        "Arccos" => WatchOp::Arccos,
        "Arctan" => WatchOp::Arctan,
        "Arctan2" => WatchOp::Arctan2,
        "Log" => WatchOp::Log,
        "EaseInQuad" => WatchOp::EaseInQuad,
        "EaseOutQuad" => WatchOp::EaseOutQuad,
        "EaseInOutQuad" => WatchOp::EaseInOutQuad,
        "EaseOutInQuad" => WatchOp::EaseOutInQuad,
        "EaseInCubic" => WatchOp::EaseInCubic,
        "EaseOutCubic" => WatchOp::EaseOutCubic,
        "EaseInOutCubic" => WatchOp::EaseInOutCubic,
        "EaseOutInCubic" => WatchOp::EaseOutInCubic,
        "HasSkinSprite" => WatchOp::HasSkinSprite,
        "HasEffectClip" => WatchOp::HasEffectClip,
        "HasParticleEffect" => WatchOp::HasParticleEffect,
        "BeatToTime" => WatchOp::BeatToTime,
        "BeatToBPM" => WatchOp::BeatToBPM,
        "TimeToScaledTime" => WatchOp::TimeToScaledTime,
        "TimeToTimeScale" => WatchOp::TimeToTimeScale,
        "Draw" => WatchOp::Draw,
        _ => WatchOp::Generic,
    }
}

impl CompiledWatchGraph {
    /// Test support (VM-TEST-03): whether the root node is executed by a
    /// compiled op rather than the generic evaluator fallback. Read-only.
    #[doc(hidden)]
    pub(crate) fn root_is_direct(&self, root: usize) -> bool {
        self.nodes
            .get(root)
            .is_some_and(|node| node.op != WatchOp::Generic)
    }

    pub(crate) fn compile(raw_nodes: &[crate::watch::EngineNode]) -> Self {
        let mut nodes = Vec::with_capacity(raw_nodes.len());
        let mut args = Vec::with_capacity(raw_nodes.len().saturating_mul(2));
        for node in raw_nodes {
            if let Some(value) = node
                .value
                .as_ref()
                .and_then(serde_json::Value::as_f64)
                .map(|value| watch_single(value) + 0.0)
            {
                nodes.push(CompiledNode {
                    op: WatchOp::Const,
                    args_len: 0,
                    payload: value.to_bits(),
                });
                continue;
            }
            let Some(func) = node.func.as_deref() else {
                nodes.push(CompiledNode {
                    op: WatchOp::Generic,
                    args_len: 0,
                    payload: 0,
                });
                continue;
            };
            // The interpreter runs a call whose surplus operands may run.
            let op = if super::surplus_may_run(raw_nodes, nodes.len()) {
                WatchOp::Generic
            } else {
                watch_op_from_name(func)
            };
            if op == WatchOp::Generic {
                nodes.push(CompiledNode {
                    op: WatchOp::Generic,
                    args_len: 0,
                    payload: 0,
                });
                continue;
            }
            let start = args.len();
            let mut valid = true;
            let count = operand_count(func, node.args.len());
            for arg in &node.args[..count] {
                let Some(child) = arg.as_u64().and_then(|value| u32::try_from(value).ok()) else {
                    valid = false;
                    break;
                };
                args.push(child);
            }
            if !valid || u32::try_from(count).is_err() {
                args.truncate(start);
                nodes.push(CompiledNode {
                    op: WatchOp::Generic,
                    args_len: 0,
                    payload: 0,
                });
                continue;
            }
            nodes.push(CompiledNode {
                op,
                args_len: count as u32,
                payload: start as u64,
            });
        }
        // Second pass: fuse Get/Set with constant (block, slot) arguments into
        // single-node ops without changing CompiledNode's 16-byte layout.
        // Preserves exact evaluation accounting, recursion checks, and block policy.
        for i in 0..nodes.len() {
            let node = nodes[i];
            match node.op {
                WatchOp::Get if node.args_len == 2 => {
                    let start = node.payload as usize;
                    let b_idx = args[start] as usize;
                    let s_idx = args[start + 1] as usize;
                    if let (Some(&bn), Some(&sn)) = (nodes.get(b_idx), nodes.get(s_idx)) {
                        if bn.op == WatchOp::Const && sn.op == WatchOp::Const {
                            let bf = f64::from_bits(bn.payload);
                            let sf = f64::from_bits(sn.payload);
                            if let Some((block, slot)) = watch_cell(bf, to_index(sf)) {
                                if let (Ok(b32), Ok(s32)) =
                                    (i32::try_from(block), u32::try_from(slot))
                                {
                                    nodes[i] = CompiledNode {
                                        op: WatchOp::GetConst,
                                        args_len: 0,
                                        payload: (u64::from(b32 as u32) << 32) | u64::from(s32),
                                    };
                                }
                            }
                        }
                    }
                }
                WatchOp::Set if node.args_len == 3 => {
                    let start = node.payload as usize;
                    let b_idx = args[start] as usize;
                    let s_idx = args[start + 1] as usize;
                    let v_idx = args[start + 2];
                    if let (Some(&bn), Some(&sn)) = (nodes.get(b_idx), nodes.get(s_idx)) {
                        if bn.op == WatchOp::Const && sn.op == WatchOp::Const {
                            let bf = f64::from_bits(bn.payload);
                            let sf = f64::from_bits(sn.payload);
                            if let Some((block, slot)) = watch_cell(bf, to_index(sf)) {
                                {
                                    if let (Ok(b32), Ok(s32)) =
                                        (i32::try_from(block), u32::try_from(slot))
                                    {
                                        nodes[i] = CompiledNode {
                                            op: WatchOp::SetConst,
                                            args_len: v_idx,
                                            payload: (u64::from(b32 as u32) << 32) | u64::from(s32),
                                        };
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Self { nodes, args }
    }
}
