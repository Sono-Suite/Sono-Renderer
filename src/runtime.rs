//! Portable Watch node execution primitives.
//!
//! This is the scalar VM/display-list boundary. Platform rendering and host
//! services are deliberately kept out of this module.

use crate::watch_memory_address::{
    index_of, integer, pointed_values, shifted_index, watch_memory_index,
};
use crate::watch_numeric::{
    add_values, ceil, divide_values, floor, mathematical_modulus, modulus_values, multiply_values,
    power_values, remainder, remainder_values, round, single_add, single_divide, single_multiply,
    single_subtract, subtract_values, trunc, watch_single,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

const MAX_EVALUATIONS: usize = 5_000_000;
const MAX_CALL_DEPTH: usize = 2048;
const ENGINE_ROM_BLOCK: i64 = 3000;
const RUNTIME_UPDATE_BLOCK: i64 = 1001;
const RUNTIME_SKIN_TRANSFORM_BLOCK: i64 = 1002;
pub(crate) const RUNTIME_PARTICLE_TRANSFORM_BLOCK: i64 = 1003;
const ENTITY_DATA_ARRAY_BLOCK: i64 = 4101;
const ENTITY_SHARED_MEMORY_ARRAY_BLOCK: i64 = 4102;
const ENTITY_INFO_ARRAY_BLOCK: i64 = 4103;
const LEGACY_ENTITY_DATA_LENGTH: usize = crate::watch::DEFAULT_ENTITY_DATA_LENGTH as usize;
const LEGACY_ENTITY_SHARED_MEMORY_LENGTH: usize =
    crate::watch::DEFAULT_ENTITY_SHARED_MEMORY_LENGTH as usize;
const TEMPORARY_MEMORY_BLOCK: i64 = 10000;
const TEMPORARY_MEMORY_SLOTS: usize = 4096;
// Sonolus 1.1.4 stores the logical signed pointers in the last two
// Temporary Memory slots. Stack data grows down from the slot before them.
const STACK_FRAME_POINTER_SLOT: usize = TEMPORARY_MEMORY_SLOTS - 2;
const STACK_POINTER_SLOT: usize = TEMPORARY_MEMORY_SLOTS - 1;
const STACK_DATA_END_SLOT: usize = TEMPORARY_MEMORY_SLOTS - 3;
pub(crate) const MAX_RUNTIME_STREAM_ENTRIES: usize = 1_000_000;
pub const DEFAULT_WATCH_RANDOM_SEED: u64 = 0x6a09_e667_f3bc_c909;

#[derive(Debug)]
struct BreakUnwind;

impl std::fmt::Display for BreakUnwind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Watch Break unwinding")
    }
}

impl std::error::Error for BreakUnwind {}

fn is_break_unwind(error: &anyhow::Error) -> bool {
    error
        .chain()
        .any(|cause| cause.downcast_ref::<BreakUnwind>().is_some())
}

/// Delegate official Watch write permissions to the source shared with the
/// browser VM.
fn watch_block_write_allowed(block: i64, stage: Option<u8>) -> Option<bool> {
    crate::watch_block_policy::watch_block_write_allowed(block, stage)
}

/// Static implementation status for a Watch function name. This is a
/// conservative capability inventory maintained beside the VM dispatcher;
/// it says whether this build has an implementation arm, not whether a graph
/// node is reachable or valid for a particular argument shape.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WatchOperationImplementation {
    Supported,
    /// Executed with documented contracts plus explicitly documented
    /// compatibility choices where Sonolus client behavior is underspecified.
    Approximate,
    Unsupported,
    Unknown,
}

/// Controls operations whose supported contract does not establish exact
/// Sonolus client behavior. Permissive is the backward-compatible default.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WatchCompatibilityPolicy {
    #[default]
    Permissive,
    Strict,
}

pub fn watch_operation_implementation(name: &str) -> WatchOperationImplementation {
    use WatchOperationImplementation::{Approximate as Approx, Supported as Yes, Unknown};
    match name {
        "Abs"
        | "Add"
        | "And"
        | "Arccos"
        | "Arcsin"
        | "Arctan"
        | "Arctan2"
        | "BeatToBPM"
        | "BeatToStartingBeat"
        | "BeatToStartingTime"
        | "BeatToTime"
        | "Block"
        | "Break"
        | "Ceil"
        | "Clamp"
        | "Copy"
        | "Cos"
        | "Cosh"
        | "DebugLog"
        | "DebugPause"
        | "Degree"
        | "DecrementPost"
        | "DecrementPostPointed"
        | "DecrementPostShifted"
        | "DecrementPre"
        | "DecrementPrePointed"
        | "DecrementPreShifted"
        | "DestroyParticleEffect"
        | "Divide"
        | "DoWhile"
        | "Draw"
        | "DrawCurvedB"
        | "DrawCurvedBT"
        | "DrawCurvedL"
        | "DrawCurvedLR"
        | "DrawCurvedR"
        | "DrawCurvedT"
        | "Equal"
        | "Execute"
        | "Execute0"
        | "ExportValue"
        | "Floor"
        | "Frac"
        | "Get"
        | "GetPointed"
        | "GetShifted"
        | "Greater"
        | "GreaterOr"
        | "HasEffectClip"
        | "HasParticleEffect"
        | "HasSkinSprite"
        | "If"
        | "IncrementPost"
        | "IncrementPostPointed"
        | "IncrementPostShifted"
        | "IncrementPre"
        | "IncrementPrePointed"
        | "IncrementPreShifted"
        | "Judge"
        | "JudgeSimple"
        | "JumpLoop"
        | "Lerp"
        | "LerpClamped"
        | "Less"
        | "LessOr"
        | "Log"
        | "Max"
        | "Min"
        | "Mod"
        | "MoveParticleEffect"
        | "Multiply"
        | "Negate"
        | "Not"
        | "NotEqual"
        | "Or"
        | "Play"
        | "PlayLooped"
        | "PlayLoopedScheduled"
        | "PlayScheduled"
        | "Power"
        | "Radian"
        | "Rem"
        | "Remap"
        | "RemapClamped"
        | "Round"
        | "Set"
        | "SetAdd"
        | "SetAddPointed"
        | "SetAddShifted"
        | "SetDivide"
        | "SetDividePointed"
        | "SetDivideShifted"
        | "SetMod"
        | "SetModPointed"
        | "SetModShifted"
        | "SetMultiply"
        | "SetMultiplyPointed"
        | "SetMultiplyShifted"
        | "SetPointed"
        | "SetPower"
        | "SetPowerPointed"
        | "SetPowerShifted"
        | "SetRem"
        | "SetRemPointed"
        | "SetRemShifted"
        | "SetShifted"
        | "SetSubtract"
        | "SetSubtractPointed"
        | "SetSubtractShifted"
        | "Sign"
        | "Sin"
        | "Sinh"
        | "Spawn"
        | "SpawnParticleEffect"
        | "StopLooped"
        | "StopLoopedScheduled"
        | "StreamGetNextKey"
        | "StreamGetPreviousKey"
        | "StreamGetValue"
        | "StreamHas"
        | "Subtract"
        | "Switch"
        | "SwitchInteger"
        | "StreamSet"
        | "SwitchIntegerWithDefault"
        | "SwitchWithDefault"
        | "Tan"
        | "Tanh"
        | "TimeToScaledTime"
        | "TimeToStartingScaledTime"
        | "TimeToStartingTime"
        | "TimeToTimeScale"
        | "Trunc"
        | "Unlerp"
        | "UnlerpClamped"
        | "While" => Yes,
        name if is_supported_easing(name) => Yes,
        "Random"
        | "RandomInteger"
        | "StackInit"
        | "StackEnter"
        | "StackLeave"
        | "StackGrow"
        | "StackPush"
        | "StackPop"
        | "StackGet"
        | "StackSet"
        | "StackGetFrame"
        | "StackSetFrame"
        | "StackGetPointer"
        | "StackSetPointer"
        | "StackGetFramePointer"
        | "StackSetFramePointer" => Approx,
        _ => Unknown,
    }
}

fn is_supported_easing(name: &str) -> bool {
    let Some(suffix) = name.strip_prefix("Ease") else {
        return false;
    };
    let Some((direction, family)) =
        ["InOut", "OutIn", "In", "Out"]
            .into_iter()
            .find_map(|direction| {
                suffix
                    .strip_prefix(direction)
                    .map(|family| (direction, family))
            })
    else {
        return false;
    };
    !direction.is_empty()
        && matches!(
            family,
            "Sine" | "Quad" | "Cubic" | "Quart" | "Quint" | "Expo" | "Circ" | "Back" | "Elastic"
        )
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpriteDraw {
    pub sprite_id: u32,
    /// Sonolus order: bottom-left, top-left, top-right, bottom-right.
    pub corners: [[f64; 2]; 4],
    pub z: [f64; 4],
    pub alpha: f64,
    /// Normalized source sprite region, with vertical coordinate zero at the
    /// bottom. Curved Draw is represented as ordered atlas-preserving patches.
    #[serde(default = "full_source_uv", skip_serializing_if = "source_uv_is_full")]
    pub source_uv: [f64; 4],
    #[serde(default)]
    pub provenance: Option<DrawProvenance>,
    #[serde(default)]
    pub trace: Option<DrawTrace>,
}

fn full_source_uv() -> [f64; 4] {
    [0.0, 0.0, 1.0, 1.0]
}

fn source_uv_is_full(source_uv: &[f64; 4]) -> bool {
    *source_uv == full_source_uv()
}

fn map_source_uv(draw: &SpriteDraw, u: f64, v: f64) -> (f64, f64) {
    let [u0, v0, u1, v1] = draw.source_uv;
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    (u0 + u * (u1 - u0), v0 + v * (v1 - v0))
}

pub(crate) fn valid_source_uv([u0, v0, u1, v1]: [f64; 4]) -> bool {
    [u0, v0, u1, v1].iter().all(|value| value.is_finite())
        && 0.0 <= u0
        && u0 <= u1
        && u1 <= 1.0
        && 0.0 <= v0
        && v0 <= v1
        && v1 <= 1.0
}

/// Tessellate the curved edges used by Sonolus DrawCurved operations into
/// ordered quads. Watch's `p` and `q` control values address a point on the
/// bilinear surface of the original BL, TL, TR, BR quad.
fn curved_sprite_patches(
    name: &str,
    corners: [[f64; 2]; 4],
    controls: [[f64; 2]; 2],
    segments: usize,
) -> Vec<([[f64; 2]; 4], [f64; 4])> {
    let point = |u: f64, v: f64| {
        let [bl, tl, tr, br] = corners;
        let lerp =
            |a: [f64; 2], b: [f64; 2], t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        lerp(lerp(bl, br, u), lerp(tl, tr, u), v)
    };
    let control_point = |[p, q]: [f64; 2]| point((p + 1.0) * 0.5, (q + 1.0) * 0.5);
    let bezier = |start: [f64; 2], control: [f64; 2], end: [f64; 2], t: f64| {
        let one_minus_t = 1.0 - t;
        [
            one_minus_t * one_minus_t * start[0]
                + 2.0 * one_minus_t * t * control[0]
                + t * t * end[0],
            one_minus_t * one_minus_t * start[1]
                + 2.0 * one_minus_t * t * control[1]
                + t * t * end[1],
        ]
    };
    let horizontal = matches!(name, "DrawCurvedB" | "DrawCurvedBT" | "DrawCurvedT");
    (0..segments)
        .map(|index| {
            let t0 = index as f64 / segments as f64;
            let t1 = (index + 1) as f64 / segments as f64;
            if horizontal {
                let bottom = |t| {
                    if matches!(name, "DrawCurvedB" | "DrawCurvedBT") {
                        bezier(corners[0], control_point(controls[0]), corners[3], t)
                    } else {
                        point(t, 0.0)
                    }
                };
                let top = |t| {
                    if matches!(name, "DrawCurvedT") {
                        bezier(corners[1], control_point(controls[0]), corners[2], t)
                    } else if name == "DrawCurvedBT" {
                        bezier(corners[1], control_point(controls[1]), corners[2], t)
                    } else {
                        point(t, 1.0)
                    }
                };
                (
                    [bottom(t0), top(t0), top(t1), bottom(t1)],
                    [t0, 0.0, t1, 1.0],
                )
            } else {
                let left = |t| {
                    if matches!(name, "DrawCurvedL" | "DrawCurvedLR") {
                        bezier(corners[0], control_point(controls[0]), corners[1], t)
                    } else {
                        point(0.0, t)
                    }
                };
                let right = |t| {
                    if name == "DrawCurvedR" {
                        bezier(corners[3], control_point(controls[0]), corners[2], t)
                    } else if name == "DrawCurvedLR" {
                        bezier(corners[3], control_point(controls[1]), corners[2], t)
                    } else {
                        point(1.0, t)
                    }
                };
                (
                    [left(t0), left(t1), right(t1), right(t0)],
                    [0.0, t0, 1.0, t1],
                )
            }
        })
        .collect()
}

#[cfg(test)]
mod curved_draw_tests {
    use super::curved_sprite_patches;

    const RECT: [[f64; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];

    #[test]
    fn straight_control_points_preserve_edges_and_cover_source_once() {
        let patches = curved_sprite_patches("DrawCurvedB", RECT, [[0.0, -1.0], [0.0, 0.0]], 4);
        assert_eq!(patches.len(), 4);
        for (index, (corners, source_uv)) in patches.iter().enumerate() {
            let t0 = index as f64 / 4.0;
            let t1 = (index + 1) as f64 / 4.0;
            assert_eq!(corners[0], [t0, 0.0]);
            assert_eq!(corners[3], [t1, 0.0]);
            assert_eq!(*source_uv, [t0, 0.0, t1, 1.0]);
        }
        assert_eq!(patches.first().unwrap().0[0], RECT[0]);
        assert_eq!(patches.last().unwrap().0[3], RECT[3]);
    }

    #[test]
    fn curved_edges_follow_quadratic_control_point_and_keep_opposite_edge() {
        let bottom = curved_sprite_patches("DrawCurvedB", RECT, [[0.0, 1.0], [0.0, 0.0]], 2);
        assert_eq!(bottom[0].0[3], [0.5, 0.5]);
        assert_eq!(bottom[1].0[0], [0.5, 0.5]);
        assert_eq!(bottom[0].0[1], [0.0, 1.0]);

        let left = curved_sprite_patches("DrawCurvedL", RECT, [[1.0, 0.0], [0.0, 0.0]], 2);
        assert_eq!(left[0].0[1], [0.5, 0.5]);
        assert_eq!(left[1].0[0], [0.5, 0.5]);
        assert_eq!(left[0].0[3], [1.0, 0.0]);
        assert_eq!(left[0].1, [0.0, 0.0, 1.0, 0.5]);
    }

    #[test]
    fn all_curved_draw_variants_tessellate_the_documented_edges() {
        for name in ["DrawCurvedB", "DrawCurvedBT", "DrawCurvedT"] {
            let controls = if name == "DrawCurvedBT" {
                [[0.0, 1.0], [0.0, -1.0]]
            } else {
                [[0.0, 1.0], [0.0, 0.0]]
            };
            let patches = curved_sprite_patches(name, RECT, controls, 3);
            assert_eq!(patches.len(), 3, "{name}");
            assert_eq!(patches[0].1[0], 0.0, "{name}");
            assert_eq!(patches[2].1[2], 1.0, "{name}");
        }
        for name in ["DrawCurvedL", "DrawCurvedLR", "DrawCurvedR"] {
            let controls = if name == "DrawCurvedLR" {
                [[1.0, 0.0], [-1.0, 0.0]]
            } else {
                [[1.0, 0.0], [0.0, 0.0]]
            };
            let patches = curved_sprite_patches(name, RECT, controls, 3);
            assert_eq!(patches.len(), 3, "{name}");
            assert_eq!(patches[0].1[1], 0.0, "{name}");
            assert_eq!(patches[2].1[3], 1.0, "{name}");
        }
    }

    fn reference_bilinear(corners: [[f64; 2]; 4], u: f64, v: f64) -> [f64; 2] {
        let [bl, tl, tr, br] = corners;
        let weights = [(1.0 - u) * (1.0 - v), (1.0 - u) * v, u * v, u * (1.0 - v)];
        std::array::from_fn(|axis| {
            weights[0] * bl[axis]
                + weights[1] * tl[axis]
                + weights[2] * tr[axis]
                + weights[3] * br[axis]
        })
    }

    fn reference_bezier(start: [f64; 2], control: [f64; 2], end: [f64; 2], t: f64) -> [f64; 2] {
        let inverse = 1.0 - t;
        std::array::from_fn(|axis| {
            inverse * inverse * start[axis] + 2.0 * inverse * t * control[axis] + t * t * end[axis]
        })
    }

    fn reference_control(corners: [[f64; 2]; 4], control: [f64; 2]) -> [f64; 2] {
        reference_bilinear(corners, (control[0] + 1.0) * 0.5, (control[1] + 1.0) * 0.5)
    }

    fn assert_close_point(actual: [f64; 2], expected: [f64; 2], name: &str) {
        for axis in 0..2 {
            assert!(
                (actual[axis] - expected[axis]).abs() <= 1e-12,
                "{name} axis {axis}: expected {}, got {}",
                expected[axis],
                actual[axis]
            );
        }
    }

    #[test]
    fn every_curved_variant_matches_documented_bilinear_control_and_bezier_sampling() {
        // This skew quad makes bilinear (p, q) placement distinguishable from
        // applying p/q as raw Cartesian coordinates or lerping only one edge.
        let corners = [[-2.0, -1.0], [-3.0, 2.0], [2.0, 3.0], [4.0, -2.0]];
        let controls = [[0.25, -0.5], [-0.5, 0.75]];
        let segments = 4;

        for name in [
            "DrawCurvedB",
            "DrawCurvedBT",
            "DrawCurvedL",
            "DrawCurvedLR",
            "DrawCurvedR",
            "DrawCurvedT",
        ] {
            let horizontal = matches!(name, "DrawCurvedB" | "DrawCurvedBT" | "DrawCurvedT");
            let edge = |edge: &str, t: f64| {
                let (start, end, control_index) = match edge {
                    "bottom" if matches!(name, "DrawCurvedB" | "DrawCurvedBT") => {
                        (corners[0], corners[3], Some(0))
                    }
                    "top" if matches!(name, "DrawCurvedT") => (corners[1], corners[2], Some(0)),
                    "top" if name == "DrawCurvedBT" => (corners[1], corners[2], Some(1)),
                    "left" if matches!(name, "DrawCurvedL" | "DrawCurvedLR") => {
                        (corners[0], corners[1], Some(0))
                    }
                    "right" if name == "DrawCurvedR" => (corners[3], corners[2], Some(0)),
                    "right" if name == "DrawCurvedLR" => (corners[3], corners[2], Some(1)),
                    _ => {
                        let (u, v) = match edge {
                            "bottom" => (t, 0.0),
                            "top" => (t, 1.0),
                            "left" => (0.0, t),
                            "right" => (1.0, t),
                            _ => unreachable!(),
                        };
                        return reference_bilinear(corners, u, v);
                    }
                };
                reference_bezier(
                    start,
                    reference_control(corners, controls[control_index.unwrap()]),
                    end,
                    t,
                )
            };

            let patches = curved_sprite_patches(name, corners, controls, segments);
            assert_eq!(patches.len(), segments, "{name}");
            for (index, (actual_corners, actual_uv)) in patches.iter().enumerate() {
                let t0 = index as f64 / segments as f64;
                let t1 = (index + 1) as f64 / segments as f64;
                let expected_corners = if horizontal {
                    [
                        edge("bottom", t0),
                        edge("top", t0),
                        edge("top", t1),
                        edge("bottom", t1),
                    ]
                } else {
                    [
                        edge("left", t0),
                        edge("left", t1),
                        edge("right", t1),
                        edge("right", t0),
                    ]
                };
                for corner in 0..4 {
                    assert_close_point(actual_corners[corner], expected_corners[corner], name);
                }
                let expected_uv = if horizontal {
                    [t0, 0.0, t1, 1.0]
                } else {
                    [0.0, t0, 1.0, t1]
                };
                assert_eq!(*actual_uv, expected_uv, "{name} patch {index} UV");
            }
        }
    }

    #[test]
    fn ordinary_draw_json_keeps_legacy_shape_and_defaults_to_full_source() {
        let draw: super::SpriteDraw = serde_json::from_value(serde_json::json!({
            "sprite_id":0,
            "corners":[[0.0,0.0],[0.0,1.0],[1.0,1.0],[1.0,0.0]],
            "z":[0.0,0.0,0.0,0.0],
            "alpha":1.0
        }))
        .unwrap();
        assert_eq!(draw.source_uv, [0.0, 0.0, 1.0, 1.0]);
        let encoded = serde_json::to_value(draw).unwrap();
        assert!(encoded.get("source_uv").is_none());
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawTrace {
    /// WatchData node IDs corresponding positionally to the Draw arguments.
    pub argument_nodes: Vec<usize>,
    /// Values observed while evaluating the executed argument graph.
    pub node_values: BTreeMap<usize, f64>,
    /// Text form preserves NaN and infinities, which JSON numbers cannot encode.
    #[serde(default)]
    pub node_value_texts: BTreeMap<usize, String>,
    /// Memory reads performed while evaluating the Draw arguments, including
    /// the most recent in-callback write to the same block/index when known.
    pub memory_reads: Vec<MemoryReadTrace>,
    /// Latest writes to memory locations at the point this Draw executes.
    pub memory_writes: Vec<MemoryWriteTrace>,
    /// Compound memory operations with their old value, operand, and result.
    #[serde(default)]
    pub memory_operations: Vec<MemoryOperationTrace>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryOperationTrace {
    pub node: usize,
    pub function: String,
    pub block: i64,
    pub index: usize,
    pub old_value: String,
    pub operand: String,
    pub result: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryReadTrace {
    pub node: usize,
    pub block: i64,
    pub index: usize,
    pub value: f64,
    pub last_write: Option<(usize, f64)>,
    #[serde(default)]
    pub value_text: String,
    #[serde(default)]
    pub last_write_value_text: Option<String>,
    #[serde(default)]
    pub last_write_origin: Option<MemoryWriteOrigin>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryWriteOrigin {
    pub node: usize,
    pub entity_id: Option<usize>,
    pub archetype: Option<String>,
    pub callback: Option<String>,
    pub callback_node: Option<usize>,
    pub value: String,
    #[serde(default)]
    pub operation: Option<MemoryOperationTrace>,
    #[serde(default)]
    pub expression_values: BTreeMap<usize, String>,
    #[serde(default)]
    pub expression_reads: Vec<MemoryReadTrace>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryWriteTrace {
    pub node: usize,
    pub block: i64,
    pub index: usize,
    pub value: f64,
    #[serde(default)]
    pub value_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DrawProvenance {
    pub entity_id: Option<usize>,
    pub archetype: Option<String>,
    pub callback: Option<String>,
    pub callback_node: Option<usize>,
    pub draw_node: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayList {
    pub sprites: Vec<SpriteDraw>,
}

impl DisplayList {
    /// Stable fingerprint of Watch Draw commands, shared by native and browser diagnostics.
    pub fn draw_sha1(&self) -> String {
        use sha1::{Digest, Sha1};

        let mut digest = Sha1::new();
        digest.update((self.sprites.len() as u64).to_le_bytes());
        for draw in &self.sprites {
            digest.update(draw.sprite_id.to_le_bytes());
            for coordinate in draw.corners.iter().flatten().chain(draw.z.iter()) {
                digest.update(coordinate.to_bits().to_le_bytes());
            }
            if draw.source_uv != [0.0, 0.0, 1.0, 1.0] {
                digest.update(b"source-uv");
                for coordinate in draw.source_uv {
                    digest.update(coordinate.to_bits().to_le_bytes());
                }
            }
            digest.update(draw.alpha.to_bits().to_le_bytes());
            if let Some(source) = &draw.provenance {
                digest.update(
                    source
                        .entity_id
                        .map(|id| id as u64)
                        .unwrap_or(u64::MAX)
                        .to_le_bytes(),
                );
                digest.update((source.draw_node as u64).to_le_bytes());
                for text in [source.archetype.as_deref(), source.callback.as_deref()] {
                    if let Some(text) = text {
                        digest.update((text.len() as u64).to_le_bytes());
                        digest.update(text.as_bytes());
                    }
                }
            }
        }
        hex::encode(digest.finalize())
    }
}

pub(crate) struct ResolvedSkinDraw<'draw, 'skin> {
    pub display_list_index: usize,
    pub render_order: usize,
    pub draw: &'draw SpriteDraw,
    pub sprite_name: &'skin str,
    pub sprite: &'skin crate::formats::SkinSpriteAsset,
}

/// Per-command observations for auditing the skin-backed rendering pipeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinDrawDiagnostic {
    pub display_list_index: usize,
    pub render_order: usize,
    pub provenance: Option<DrawProvenance>,
    pub sprite_id: u32,
    pub sprite_name: String,
    pub atlas_size: [u32; 2],
    pub atlas_interpolation: bool,
    /// 8x8 linear transform supplied by this skin sprite's SkinData entry.
    pub sprite_transform: [[f64; 8]; 8],
    pub atlas_nontransparent_pixels: u32,
    pub atlas_alpha_range: [u8; 2],
    pub input_corners: [[f64; 2]; 4],
    /// Corners after Runtime Skin Transform and before the sprite Skin Data transform.
    #[serde(default)]
    pub runtime_transformed_corners: [[f64; 2]; 4],
    pub transformed_corners: [[f64; 2]; 4],
    pub screen_pixel_corners: [[f64; 2]; 4],
    pub atlas_rect: [u32; 4],
    /// Atlas positions corresponding to input BL, TL, TR, BR after UV mapping.
    pub atlas_corner_samples: [[f64; 2]; 4],
    pub z: [f64; 4],
    /// Full tuple used by the renderer's painter ordering. The observed
    /// Sonolus behavior establishes lexicographic ordering for ordinary
    /// finite unequal tuples; exceptional float values and exact ties remain
    /// implementation-defined here.
    pub z_order_key: [f64; 4],
    pub alpha: f64,
    pub unclipped_pixel_bounds: [i64; 4],
    pub clipped_pixel_bounds: [i64; 4],
    /// Pixel centers inside the bilinear destination quad and with sampled
    /// nonzero sprite alpha, independent of the sprite's RGB color.
    pub nontransparent_quad_pixels: u64,
    pub sampled_alpha_range: Option<[u8; 2]>,
    pub sampled_rgb_range: Option<[[u8; 2]; 3]>,
}

/// A deferred entity creation requested by WatchData's `Spawn` function.
/// Sonolus queues these until the next spawning system pass.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnRequest {
    pub archetype_id: i64,
    pub data: Vec<f64>,
}

/// Deferred audio intent emitted by Watch. Times remain in the BGM/gameplay
/// timeline; an audio backend applies its device/audio offset when dispatching.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledEffect {
    pub clip_id: i64,
    pub time: f64,
    pub minimum_distance: f64,
    pub requested_at: f64,
    pub has_required_lead_time: bool,
}

/// Deferred life change requested by Watch preprocessing. The host applies it
/// on the level timeline, allowing seeks to reconstruct the scheduled value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledLifeChange {
    pub value: f64,
    pub time: f64,
    pub requested_at: f64,
}

/// Deferred request to start a looping effect clip on the BGM timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledLoopedEffect {
    pub instance_id: i64,
    pub clip_id: i64,
    pub start_time: f64,
    pub requested_at: f64,
    pub has_required_lead_time: bool,
}

/// Deferred request to stop one looping effect instance on the BGM timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledLoopedEffectStop {
    pub instance_id: i64,
    pub end_time: f64,
    pub requested_at: f64,
    pub has_required_lead_time: bool,
}

/// Backend-neutral audio commands emitted by Watch VM calls. These preserve
/// the operation request and timeline time; they do not perform playback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AudioEffectEvent {
    Play {
        clip_id: i64,
        minimum_distance: f64,
        requested_at: f64,
    },
    StartLoop {
        instance_id: i64,
        clip_id: i64,
        requested_at: f64,
    },
    StopLoop {
        instance_id: i64,
        requested_at: f64,
    },
}

/// Request to destroy a previously spawned particle-effect instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DestroyedParticleEffect {
    pub particle_id: i64,
}

/// Backend-neutral description of a live particle-effect instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticleEffectInstance {
    pub instance_id: i64,
    pub effect_id: i64,
    /// Sonolus corner order: bottom-left, top-left, top-right, bottom-right.
    pub corners: [[f64; 2]; 4],
    pub duration: f64,
    pub is_looped: bool,
    pub spawned_at: f64,
}

pub fn hash_particle_instances(instances: &[ParticleEffectInstance]) -> String {
    use sha1::{Digest, Sha1};

    let mut digest = Sha1::new();
    digest.update((instances.len() as u64).to_le_bytes());
    for instance in instances {
        digest.update(instance.instance_id.to_le_bytes());
        digest.update(instance.effect_id.to_le_bytes());
        for coordinate in instance.corners.iter().flatten() {
            digest.update(coordinate.to_bits().to_le_bytes());
        }
        digest.update(instance.duration.to_bits().to_le_bytes());
        digest.update([u8::from(instance.is_looped)]);
        digest.update(instance.spawned_at.to_bits().to_le_bytes());
    }
    hex::encode(digest.finalize())
}

/// Particle host events emitted by Watch operations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ParticleEffectEvent {
    Spawn(ParticleEffectInstance),
    Move {
        instance_id: i64,
        /// Sonolus corner order: bottom-left, top-left, top-right, bottom-right.
        corners: [[f64; 2]; 4],
    },
    Destroy {
        instance_id: i64,
    },
}

/// Headless observations of Sonolus debug operations. `value` remains the
/// original VM `f64`; `value_text` is the JSON-safe display form used by CLI
/// and serialized frame reports for exceptional values.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DebugEvent {
    Log {
        #[serde(skip_serializing)]
        value: f64,
        value_text: String,
        entity_id: Option<usize>,
        archetype: Option<String>,
        callback: Option<String>,
        callback_node: Option<usize>,
        node: usize,
    },
    Pause {
        entity_id: Option<usize>,
        archetype: Option<String>,
        callback: Option<String>,
        callback_node: Option<usize>,
        node: usize,
    },
}

impl DebugEvent {
    pub fn display_value(value: f64) -> String {
        if value.is_nan() {
            "NaN".to_owned()
        } else if value == f64::INFINITY {
            "inf".to_owned()
        } else if value == f64::NEG_INFINITY {
            "-inf".to_owned()
        } else if value == 0.0 && value.is_sign_negative() {
            "-0".to_owned()
        } else {
            value.to_string()
        }
    }
}

/// Shared particle instance allocator and live-instance table for a Watch run.
#[derive(Debug, Default, Clone)]
pub struct ParticleEffectState {
    next_instance_id: i64,
    instances: BTreeMap<i64, ParticleEffectInstance>,
}

impl ParticleEffectState {
    pub fn instances(&self) -> &BTreeMap<i64, ParticleEffectInstance> {
        &self.instances
    }
}

impl DisplayList {
    /// Explain the same geometry, resource, UV, screen, and painter-order
    /// conversions used by `render_skin_ppm`, without altering any command.
    pub fn skin_render_diagnostics(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
    ) -> Result<Vec<SkinDrawDiagnostic>> {
        self.skin_render_diagnostics_with_runtime_transform(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            &identity_skin_transform(),
        )
    }

    pub fn skin_render_diagnostics_with_runtime_transform(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
    ) -> Result<Vec<SkinDrawDiagnostic>> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            bail!("frame dimensions must be in 1..=8192");
        }
        if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            bail!("screen aspect ratio must be finite and positive");
        }
        let expected_texture_bytes = (skin.width as usize)
            .checked_mul(skin.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .context("skin texture dimensions overflow address space")?;
        if skin.width == 0 || skin.height == 0 || skin.rgba.len() != expected_texture_bytes {
            bail!("skin atlas dimensions do not match its RGBA pixel buffer");
        }
        let resolved = resolve_skin_draws(self, skin, bindings)?;
        let mut diagnostics = Vec::with_capacity(resolved.len());
        for resolved in resolved {
            let display_list_index = resolved.display_list_index;
            let render_order = resolved.render_order;
            let draw = resolved.draw;
            let sprite_name = resolved.sprite_name;
            let sprite = resolved.sprite;
            let right = sprite.x + sprite.width;
            let bottom = sprite.y + sprite.height;
            let runtime_transformed_corners =
                transform_runtime_skin_corners(draw, runtime_transform);
            let transformed_corners = transform_skin_corners(runtime_transformed_corners, sprite);
            let screen_pixel_corners = transformed_corners.map(|[x, y]| {
                [
                    ((x / aspect_ratio + 1.0) * 0.5) * f64::from(width),
                    ((1.0 - y) * 0.5) * f64::from(height),
                ]
            });
            let min_x = screen_pixel_corners
                .iter()
                .map(|p| p[0])
                .fold(f64::INFINITY, f64::min);
            let max_x = screen_pixel_corners
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let min_y = screen_pixel_corners
                .iter()
                .map(|p| p[1])
                .fold(f64::INFINITY, f64::min);
            let max_y = screen_pixel_corners
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max);
            let unclipped_pixel_bounds = [
                min_x.floor() as i64,
                min_y.floor() as i64,
                max_x.ceil() as i64,
                max_y.ceil() as i64,
            ];
            let clipped_pixel_bounds = [
                unclipped_pixel_bounds[0].clamp(0, i64::from(width)),
                unclipped_pixel_bounds[1].clamp(0, i64::from(height)),
                unclipped_pixel_bounds[2].clamp(0, i64::from(width)),
                unclipped_pixel_bounds[3].clamp(0, i64::from(height)),
            ];
            let mut atlas_nontransparent_pixels = 0u32;
            let mut min_alpha = u8::MAX;
            let mut max_alpha = u8::MIN;
            for y in sprite.y..bottom {
                for x in sprite.x..right {
                    let offset = (y as usize * skin.width as usize + x as usize) * 4;
                    let alpha = skin.rgba.get(offset + 3).copied().unwrap_or(0);
                    min_alpha = min_alpha.min(alpha);
                    max_alpha = max_alpha.max(alpha);
                    atlas_nontransparent_pixels += u32::from(alpha > 0);
                }
            }
            let mut nontransparent_quad_pixels = 0u64;
            let mut sampled_alpha_min = u8::MAX;
            let mut sampled_alpha_max = u8::MIN;
            let mut sampled_rgb_min = [u8::MAX; 3];
            let mut sampled_rgb_max = [u8::MIN; 3];
            let mut covered_quad_pixels = 0u64;
            let quad_inv = QuadInverse::new(&transformed_corners);
            let inv_w = 1.0 / f64::from(width);
            let inv_h = 1.0 / f64::from(height);
            for py in clipped_pixel_bounds[1]..clipped_pixel_bounds[3] {
                let target_y = 1.0 - ((py as f64 + 0.5) * inv_h) * 2.0;
                let Some(row) = quad_inv.row(target_y, -1e-7, 1.0000001) else {
                    continue;
                };
                for px in clipped_pixel_bounds[0]..clipped_pixel_bounds[2] {
                    let target_x = (((px as f64 + 0.5) * inv_w) * 2.0 - 1.0) * aspect_ratio;
                    let Some((u, v)) = row.eval(target_x) else {
                        continue;
                    };
                    if !(-1e-7..=1.0000001).contains(&u) || !(-1e-7..=1.0000001).contains(&v) {
                        continue;
                    }
                    let (u, v) = map_source_uv(draw, u, v);
                    let tex_x = f64::from(sprite.x) + u * f64::from(sprite.width) - 0.5;
                    let tex_y = f64::from(sprite.y) + (1.0 - v) * f64::from(sprite.height) - 0.5;
                    let sample = sample_skin(skin, sprite, tex_x, tex_y);
                    let sample_alpha = sample[3];
                    sampled_alpha_min = sampled_alpha_min.min(sample_alpha);
                    sampled_alpha_max = sampled_alpha_max.max(sample_alpha);
                    for channel in 0..3 {
                        sampled_rgb_min[channel] = sampled_rgb_min[channel].min(sample[channel]);
                        sampled_rgb_max[channel] = sampled_rgb_max[channel].max(sample[channel]);
                    }
                    covered_quad_pixels += 1;
                    nontransparent_quad_pixels += u64::from(sample_alpha > 0);
                }
            }
            diagnostics.push(SkinDrawDiagnostic {
                display_list_index,
                render_order,
                provenance: draw.provenance.clone(),
                sprite_id: draw.sprite_id,
                sprite_name: sprite_name.to_owned(),
                atlas_size: [skin.width, skin.height],
                atlas_interpolation: skin.interpolation,
                sprite_transform: sprite.transform,
                atlas_nontransparent_pixels,
                atlas_alpha_range: [min_alpha, max_alpha],
                input_corners: draw.corners,
                runtime_transformed_corners,
                transformed_corners,
                screen_pixel_corners,
                atlas_rect: [sprite.x, sprite.y, sprite.width, sprite.height],
                atlas_corner_samples: [
                    [f64::from(sprite.x) - 0.5, f64::from(bottom) - 0.5],
                    [f64::from(sprite.x) - 0.5, f64::from(sprite.y) - 0.5],
                    [f64::from(right) - 0.5, f64::from(sprite.y) - 0.5],
                    [f64::from(right) - 0.5, f64::from(bottom) - 0.5],
                ],
                z: draw.z,
                z_order_key: draw.z,
                alpha: draw.alpha,
                unclipped_pixel_bounds,
                clipped_pixel_bounds,
                nontransparent_quad_pixels,
                sampled_alpha_range: (covered_quad_pixels > 0)
                    .then_some([sampled_alpha_min, sampled_alpha_max]),
                sampled_rgb_range: (covered_quad_pixels > 0).then(|| {
                    std::array::from_fn(|channel| {
                        [sampled_rgb_min[channel], sampled_rgb_max[channel]]
                    })
                }),
            });
        }
        Ok(diagnostics)
    }

    /// Rasterize the current abstract sprites to a portable RGB PPM frame.
    /// This simple color-ID rasterizer is a diagnostic boundary; it is not yet
    /// a Sonolus skin atlas renderer.
    pub fn render_ppm(&self, width: u32, height: u32) -> Result<Vec<u8>> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            bail!("frame dimensions must be in 1..=8192");
        }
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(3))
            .context("frame dimensions overflow address space")?;
        let mut rgb = vec![0u8; pixels];
        let mut order: Vec<_> = self.sprites.iter().collect();
        order.sort_by(|a, b| compare_z_tuples(&a.z, &b.z));
        for sprite in order {
            let left = sprite
                .corners
                .iter()
                .map(|p| p[0])
                .fold(f64::INFINITY, f64::min);
            let right = sprite
                .corners
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let bottom = sprite
                .corners
                .iter()
                .map(|p| p[1])
                .fold(f64::INFINITY, f64::min);
            let top = sprite
                .corners
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max);
            if ![left, right, bottom, top, sprite.alpha]
                .iter()
                .all(|x| x.is_finite())
            {
                continue;
            }
            let x0 = (((left + 1.0) * 0.5 * width as f64).floor() as i64).clamp(0, width as i64);
            let x1 = (((right + 1.0) * 0.5 * width as f64).ceil() as i64).clamp(0, width as i64);
            let y0 = (((1.0 - top) * 0.5 * height as f64).floor() as i64).clamp(0, height as i64);
            let y1 = (((1.0 - bottom) * 0.5 * height as f64).ceil() as i64).clamp(0, height as i64);
            let alpha = sprite.alpha.clamp(0.0, 1.0);
            let color = sprite_color(sprite.sprite_id);
            for y in y0..y1 {
                for x in x0..x1 {
                    let offset = (y as usize * width as usize + x as usize) * 3;
                    for channel in 0..3 {
                        rgb[offset + channel] = (rgb[offset + channel] as f64 * (1.0 - alpha)
                            + color[channel] as f64 * alpha)
                            .round() as u8;
                    }
                }
            }
        }
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        ppm.extend_from_slice(&rgb);
        Ok(ppm)
    }

    /// Rasterize sprites by sampling their actual skin atlas rectangles.
    /// Geometry follows Sonolus' BL, TL, TR, BR quad corner order.
    pub fn render_skin_ppm(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
    ) -> Result<Vec<u8>> {
        self.render_skin_ppm_with_background(width, height, aspect_ratio, skin, bindings, None)
    }

    /// Render the Sonolus background first, then the unchanged skin display
    /// list using the existing geometry, sampling, alpha, and painter rules.
    pub fn render_skin_ppm_with_background(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
    ) -> Result<Vec<u8>> {
        self.render_skin_ppm_with_runtime_transform_and_background(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            &identity_skin_transform(),
            background,
        )
    }

    pub fn render_skin_ppm_with_runtime_transform_and_background(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
    ) -> Result<Vec<u8>> {
        self.render_skin_ppm_with_runtime_transform_background_and_mode(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            runtime_transform,
            background,
            crate::skin_render_mode::SkinRenderMode::Standard,
        )
    }

    pub fn render_skin_ppm_with_runtime_transform_background_and_mode(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
        mode: crate::skin_render_mode::SkinRenderMode,
    ) -> Result<Vec<u8>> {
        let rgb = self.render_skin_rgb_with_mode(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            runtime_transform,
            background,
            mode,
        )?;
        Ok(rgb_to_ppm(&rgb, width, height))
    }

    /// Rasterize the skin and background directly to tightly packed RGB24.
    /// Call the PPM API when a serialized P6 image is part of the output contract.
    pub fn render_skin_rgb_with_runtime_transform_and_background(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
    ) -> Result<Vec<u8>> {
        self.render_skin_rgb_with_mode(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            runtime_transform,
            background,
            crate::skin_render_mode::SkinRenderMode::Standard,
        )
    }

    pub fn render_skin_rgb_with_mode(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
        mode: crate::skin_render_mode::SkinRenderMode,
    ) -> Result<Vec<u8>> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            bail!("frame dimensions must be in 1..=8192");
        }
        if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            bail!("screen aspect ratio must be finite and positive");
        }
        let expected_texture_bytes = (skin.width as usize)
            .checked_mul(skin.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .context("skin texture dimensions overflow address space")?;
        if skin.width == 0 || skin.height == 0 || skin.rgba.len() != expected_texture_bytes {
            bail!("skin atlas dimensions do not match its RGBA pixel buffer");
        }
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .context("frame dimensions overflow address space")?;
        let byte_count = pixel_count
            .checked_mul(3)
            .context("frame dimensions overflow address space")?;
        let mut rgb = vec![0u8; byte_count];
        if let Some((background, quad)) = background {
            render_background(&mut rgb, width, height, aspect_ratio, background, quad)?;
        }
        for resolved in resolve_skin_draws(self, skin, bindings)? {
            let draw = resolved.draw;
            let sprite = resolved.sprite;
            if !draw.alpha.is_finite()
                || !draw.corners.iter().flatten().all(|value| value.is_finite())
                || !draw.z.iter().all(|value| value.is_finite())
                || !valid_source_uv(draw.source_uv)
            {
                continue;
            }
            let runtime_corners = transform_runtime_skin_corners(draw, runtime_transform);
            let corners = transform_skin_corners(runtime_corners, sprite);
            let projective_weights = if mode == crate::skin_render_mode::SkinRenderMode::Lightweight
            {
                crate::skin_render_mode::projective_weights(&corners)
            } else {
                [0.0; 4]
            };
            if !corners.iter().flatten().all(|value| value.is_finite()) {
                continue;
            }
            let left = corners.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
            let right = corners
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let bottom = corners.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            let top = corners
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max);
            let x0 = (((left / aspect_ratio + 1.0) * 0.5 * width as f64).floor() as i64)
                .clamp(0, width as i64);
            let x1 = (((right / aspect_ratio + 1.0) * 0.5 * width as f64).ceil() as i64)
                .clamp(0, width as i64);
            let y0 = (((1.0 - top) * 0.5 * height as f64).floor() as i64).clamp(0, height as i64);
            let y1 = (((1.0 - bottom) * 0.5 * height as f64).ceil() as i64).clamp(0, height as i64);
            let alpha = draw.alpha.clamp(0.0, 1.0);
            if alpha == 0.0 || x0 >= x1 || y0 >= y1 {
                continue;
            }
            let width_usize = width as usize;
            let inv_w = 1.0 / width as f64;
            let inv_h = 1.0 / height as f64;
            let x_step = 2.0 * aspect_ratio * inv_w;
            let sprite_x = sprite.x as f64;
            let sprite_y = sprite.y as f64;
            let sprite_w = sprite.width as f64;
            let sprite_h = sprite.height as f64;
            let alpha_over_255 = alpha / 255.0;
            let [src_u0, src_v0, src_u1, src_v1] = draw.source_uv;
            let src_du = src_u1 - src_u0;
            let src_dv = src_v1 - src_v0;
            let full_uv = source_uv_is_full(&draw.source_uv);
            match mode {
                crate::skin_render_mode::SkinRenderMode::Standard => {
                    let quad_inv = QuadInverse::new(&corners);
                    for py in y0..y1 {
                        let target_y = 1.0 - ((py as f64 + 0.5) * inv_h) * 2.0;
                        let Some(row) = quad_inv.row(target_y, -1e-7, 1.0000001) else {
                            continue;
                        };
                        let x_origin = (0.5 * inv_w * 2.0 - 1.0) * aspect_ratio;
                        let (px_start, px_end) =
                            row.clip_px_range(x0, x1, x_origin, x_step, -1e-7, 1.0000001);
                        if px_start >= px_end {
                            continue;
                        }
                        let row_offset = py as usize * width_usize;
                        for px in px_start..px_end {
                            let target_x = (((px as f64 + 0.5) * inv_w) * 2.0 - 1.0) * aspect_ratio;
                            let Some((u, v)) = row.eval(target_x) else {
                                continue;
                            };
                            if !(-1e-7..=1.0000001).contains(&u)
                                || !(-1e-7..=1.0000001).contains(&v)
                            {
                                continue;
                            }
                            let cu = u.clamp(0.0, 1.0);
                            let cv = v.clamp(0.0, 1.0);
                            let (mu, mv) = if full_uv {
                                (cu, cv)
                            } else {
                                (src_u0 + cu * src_du, src_v0 + cv * src_dv)
                            };
                            let tex_x = sprite_x + mu * sprite_w - 0.5;
                            let tex_y = sprite_y + (1.0 - mv) * sprite_h - 0.5;
                            let sample = sample_skin(skin, sprite, tex_x, tex_y);
                            if sample[3] == 0 {
                                continue;
                            }
                            let offset = (row_offset + px as usize) * 3;
                            if alpha == 1.0 && sample[3] == 255 {
                                rgb[offset] = sample[0];
                                rgb[offset + 1] = sample[1];
                                rgb[offset + 2] = sample[2];
                            } else {
                                let source_alpha = f64::from(sample[3]) * alpha_over_255;
                                let inv_alpha = 1.0 - source_alpha;
                                rgb[offset] = round_u8_nonneg(
                                    f64::from(rgb[offset]) * inv_alpha
                                        + f64::from(sample[0]) * source_alpha,
                                );
                                rgb[offset + 1] = round_u8_nonneg(
                                    f64::from(rgb[offset + 1]) * inv_alpha
                                        + f64::from(sample[1]) * source_alpha,
                                );
                                rgb[offset + 2] = round_u8_nonneg(
                                    f64::from(rgb[offset + 2]) * inv_alpha
                                        + f64::from(sample[2]) * source_alpha,
                                );
                            }
                        }
                    }
                }
                crate::skin_render_mode::SkinRenderMode::Lightweight => {
                    for py in y0..y1 {
                        let ty = f64::from(1.0 - ((py as f32 + 0.5) / height as f32) * 2.0);
                        let row_offset = py as usize * width_usize;
                        for px in x0..x1 {
                            let tx = f64::from(
                                (((px as f32 + 0.5) / width as f32) * 2.0 - 1.0)
                                    * aspect_ratio as f32,
                            );
                            // Lightweight coverage was already decided in triangle space.
                            // Re-testing projective UV amplifies tiny edge errors by q.
                            let Some((u, v)) = crate::skin_render_mode::projective_uv(
                                &corners,
                                &projective_weights,
                                [tx, ty],
                            ) else {
                                continue;
                            };
                            let (u, v) = map_source_uv(draw, u, v);
                            let tex_x = sprite_x + u * sprite_w - 0.5;
                            let tex_y = sprite_y + (1.0 - v) * sprite_h - 0.5;
                            let sample = sample_skin(skin, sprite, tex_x, tex_y);
                            if sample[3] == 0 {
                                continue;
                            }
                            let offset = (row_offset + px as usize) * 3;
                            if alpha == 1.0 && sample[3] == 255 {
                                rgb[offset] = sample[0];
                                rgb[offset + 1] = sample[1];
                                rgb[offset + 2] = sample[2];
                            } else {
                                let source_alpha = f64::from(sample[3]) * alpha_over_255;
                                let inv_alpha = 1.0 - source_alpha;
                                rgb[offset] = round_u8_nonneg(
                                    f64::from(rgb[offset]) * inv_alpha
                                        + f64::from(sample[0]) * source_alpha,
                                );
                                rgb[offset + 1] = round_u8_nonneg(
                                    f64::from(rgb[offset + 1]) * inv_alpha
                                        + f64::from(sample[1]) * source_alpha,
                                );
                                rgb[offset + 2] = round_u8_nonneg(
                                    f64::from(rgb[offset + 2]) * inv_alpha
                                        + f64::from(sample[2]) * source_alpha,
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(rgb)
    }

    /// Composite particle atlas sprites above an already rendered RGB frame.
    pub fn composite_particle_sprites(
        rgb: &mut [u8],
        width: u32,
        height: u32,
        aspect_ratio: f64,
        assets: &crate::formats::ParticleAssets,
        draws: &[crate::particles::ParticleSpriteDraw],
        runtime_transform: &[f64; 16],
    ) -> Result<()> {
        if width == 0 || height == 0 || !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            bail!("particle render dimensions and aspect ratio must be positive");
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(3))
            .context("particle target frame size overflows")?;
        if rgb.len() != expected {
            bail!("particle target frame has an invalid RGB buffer length");
        }
        if assets.width == 0
            || assets.height == 0
            || assets.rgba.len()
                != (assets.width as usize)
                    .checked_mul(assets.height as usize)
                    .and_then(|pixels| pixels.checked_mul(4))
                    .context("particle atlas size overflows")?
        {
            bail!("particle atlas dimensions do not match its pixel buffer");
        }
        for draw in draws {
            let sprite = assets.sprites.get(draw.sprite_id).with_context(|| {
                format!("particle references missing sprite {}", draw.sprite_id)
            })?;
            if draw.alpha <= 0.0
                || !draw.alpha.is_finite()
                || !draw.corners.iter().flatten().all(|value| value.is_finite())
            {
                continue;
            }
            let corners = transform_runtime_skin_corners(
                &SpriteDraw {
                    sprite_id: 0,
                    corners: draw.corners,
                    z: [0.0; 4],
                    alpha: draw.alpha,
                    source_uv: full_source_uv(),
                    provenance: None,
                    trace: None,
                },
                runtime_transform,
            );
            let left = corners
                .iter()
                .map(|point| point[0])
                .fold(f64::INFINITY, f64::min);
            let right = corners
                .iter()
                .map(|point| point[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let bottom = corners
                .iter()
                .map(|point| point[1])
                .fold(f64::INFINITY, f64::min);
            let top = corners
                .iter()
                .map(|point| point[1])
                .fold(f64::NEG_INFINITY, f64::max);
            let x0 = (((left / aspect_ratio + 1.0) * 0.5 * f64::from(width)).floor() as i64)
                .clamp(0, i64::from(width));
            let x1 = (((right / aspect_ratio + 1.0) * 0.5 * f64::from(width)).ceil() as i64)
                .clamp(0, i64::from(width));
            let y0 = (((1.0 - top) * 0.5 * f64::from(height)).floor() as i64)
                .clamp(0, i64::from(height));
            let y1 = (((1.0 - bottom) * 0.5 * f64::from(height)).ceil() as i64)
                .clamp(0, i64::from(height));
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let quad_inv = QuadInverse::new(&corners);
            let inv_w = 1.0 / f64::from(width);
            let inv_h = 1.0 / f64::from(height);
            let x_step = 2.0 * aspect_ratio * inv_w;
            let x_origin = (0.5 * inv_w * 2.0 - 1.0) * aspect_ratio;
            let alpha_over_255 = draw.alpha.clamp(0.0, 1.0) / 255.0;
            let tint = [
                f64::from(draw.color[0]) / 255.0,
                f64::from(draw.color[1]) / 255.0,
                f64::from(draw.color[2]) / 255.0,
            ];
            let sprite_x = f64::from(sprite.x);
            let sprite_y = f64::from(sprite.y);
            let sprite_w = f64::from(sprite.width);
            let sprite_h = f64::from(sprite.height);
            let width_usize = width as usize;
            for py in y0..y1 {
                let target_y = 1.0 - ((py as f64 + 0.5) * inv_h) * 2.0;
                let Some(row) = quad_inv.row(target_y, -1e-7, 1.0000001) else {
                    continue;
                };
                let (px_start, px_end) =
                    row.clip_px_range(x0, x1, x_origin, x_step, -1e-7, 1.0000001);
                if px_start >= px_end {
                    continue;
                }
                let row_offset = py as usize * width_usize;
                for px in px_start..px_end {
                    let target_x = (((px as f64 + 0.5) * inv_w) * 2.0 - 1.0) * aspect_ratio;
                    let Some((u, v)) = row.eval(target_x) else {
                        continue;
                    };
                    if !(-1e-7..=1.0000001).contains(&u) || !(-1e-7..=1.0000001).contains(&v) {
                        continue;
                    }
                    let tex_x = sprite_x + u.clamp(0.0, 1.0) * sprite_w - 0.5;
                    let tex_y = sprite_y + (1.0 - v.clamp(0.0, 1.0)) * sprite_h - 0.5;
                    let sample = sample_particle_sprite(assets, sprite, tex_x, tex_y);
                    if sample[3] == 0 {
                        continue;
                    }
                    let source_alpha = f64::from(sample[3]) * alpha_over_255;
                    let inv_alpha = 1.0 - source_alpha;
                    let offset = (row_offset + px as usize) * 3;
                    for channel in 0..3 {
                        let tinted = f64::from(sample[channel]) * tint[channel];
                        rgb[offset + channel] = round_u8_nonneg(
                            f64::from(rgb[offset + channel]) * inv_alpha + tinted * source_alpha,
                        );
                    }
                }
            }
        }
        Ok(())
    }
}

/// Resolve the EngineWatchData sprite identifier against the selected skin.
/// Sonolus 1.1.4's Draw interpreter uses `TryGetValue` and jumps past the draw
/// when no Sprite is available; absent identifiers and absent SkinData names
/// therefore contribute no draw, while malformed present atlas entries fail.
pub(crate) fn resolve_skin_draws<'draw, 'skin>(
    display_list: &'draw DisplayList,
    skin: &'skin crate::formats::SkinAssets,
    bindings: &'skin BTreeMap<u32, String>,
) -> Result<Vec<ResolvedSkinDraw<'draw, 'skin>>> {
    let mut order: Vec<_> = display_list.sprites.iter().enumerate().collect();
    order.sort_by(|(_, left), (_, right)| compare_z_tuples(&left.z, &right.z));
    let mut resolved = Vec::with_capacity(order.len());
    for (render_order, (display_list_index, draw)) in order.into_iter().enumerate() {
        let Some(sprite_name) = bindings.get(&draw.sprite_id) else {
            continue;
        };
        let Some(sprite) = skin.sprites.get(sprite_name) else {
            continue;
        };
        let right = sprite
            .x
            .checked_add(sprite.width)
            .context("sprite x range overflow")?;
        let bottom = sprite
            .y
            .checked_add(sprite.height)
            .context("sprite y range overflow")?;
        if sprite.width == 0 || sprite.height == 0 || right > skin.width || bottom > skin.height {
            bail!("skin sprite {sprite_name:?} has an invalid atlas rectangle");
        }
        resolved.push(ResolvedSkinDraw {
            display_list_index,
            render_order,
            draw,
            sprite_name,
            sprite,
        });
    }
    Ok(resolved)
}

#[cfg(test)]
mod skin_sprite_availability_tests {
    use super::{resolve_skin_draws, DisplayList, SpriteDraw};
    use crate::formats::{SkinAssets, SkinSpriteAsset};
    use std::collections::BTreeMap;

    fn skin() -> SkinAssets {
        SkinAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![220, 30, 10, 255],
            sprites: BTreeMap::from([(
                "Present".to_owned(),
                SkinSpriteAsset {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    transform: std::array::from_fn(|row| {
                        std::array::from_fn(|column| if row == column { 1.0 } else { 0.0 })
                    }),
                },
            )]),
        }
    }

    fn draw(sprite_id: u32, z: f64) -> SpriteDraw {
        SpriteDraw {
            sprite_id,
            corners: [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]],
            z: [z; 4],
            alpha: 1.0,
            source_uv: [0.0, 0.0, 1.0, 1.0],
            provenance: None,
            trace: None,
        }
    }

    #[test]
    fn unavailable_draw_sprites_are_skipped_and_later_draws_remain_renderable() {
        let skin = skin();
        let bindings = BTreeMap::from([
            (0, "Present".to_owned()),
            (1, "Absent From SkinData".to_owned()),
        ]);
        let display_list = DisplayList {
            sprites: vec![draw(1, 0.0), draw(99, 1.0), draw(0, 2.0)],
        };
        let resolved = resolve_skin_draws(&display_list, &skin, &bindings).unwrap();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].display_list_index, 2);
        assert_eq!(resolved[0].render_order, 2);
        assert_eq!(resolved[0].sprite_name, "Present");

        let actual = display_list
            .render_skin_rgb_with_runtime_transform_and_background(
                2,
                2,
                1.0,
                &skin,
                &bindings,
                &super::identity_skin_transform(),
                None,
            )
            .unwrap();
        assert_eq!(actual, [220, 30, 10].repeat(4));

        let diagnostics = display_list
            .skin_render_diagnostics(2, 2, 1.0, &skin, &bindings)
            .unwrap();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].display_list_index, 2);
        assert_eq!(diagnostics[0].sprite_name, "Present");
    }

    #[test]
    fn malformed_present_skin_sprites_remain_errors() {
        let mut skin = skin();
        skin.sprites.get_mut("Present").unwrap().width = 0;
        let bindings = BTreeMap::from([(0, "Present".to_owned())]);
        let display_list = DisplayList {
            sprites: vec![draw(0, 0.0)],
        };

        let error = resolve_skin_draws(&display_list, &skin, &bindings)
            .err()
            .expect("malformed present sprite should be rejected");
        assert!(error.to_string().contains("invalid atlas rectangle"));
    }
}

#[inline(always)]
fn round_u8_nonneg(v: f64) -> u8 {
    // Exact IEEE-754 round-half-away-from-zero for finite v in [0.0, 255.0],
    // avoiding libm `round()` calls on baseline x86-64 (SSE2 without SSE4.1).
    let i = v as u32;
    (i + u32::from(v - f64::from(i) >= 0.5)) as u8
}

#[inline(always)]
fn floor_to_i64(v: f64) -> i64 {
    if v >= 0.0 {
        v as i64
    } else {
        v.floor() as i64
    }
}

#[inline(always)]
fn sample_particle_sprite(
    assets: &crate::formats::ParticleAssets,
    sprite: &crate::formats::ParticleSpriteAsset,
    x: f64,
    y: f64,
) -> [u8; 4] {
    let min_x = sprite.x as i64;
    let max_x = (sprite.x + sprite.width - 1) as i64;
    let min_y = sprite.y as i64;
    let max_y = (sprite.y + sprite.height - 1) as i64;
    let w = assets.width as usize;
    if !assets.interpolation {
        let px = floor_to_i64(x + 0.5).clamp(min_x, max_x) as usize;
        let py = floor_to_i64(y + 0.5).clamp(min_y, max_y) as usize;
        let offset = (py * w + px) * 4;
        return assets.rgba[offset..offset + 4].try_into().unwrap_or([0; 4]);
    }
    let x0_i = floor_to_i64(x);
    let y0_i = floor_to_i64(y);
    let fx = x - x0_i as f64;
    let fy = y - y0_i as f64;
    let (x0, x1, y0, y1) = if x0_i >= min_x && x0_i < max_x && y0_i >= min_y && y0_i < max_y {
        (
            x0_i as usize,
            (x0_i + 1) as usize,
            y0_i as usize,
            (y0_i + 1) as usize,
        )
    } else {
        (
            x0_i.clamp(min_x, max_x) as usize,
            (x0_i + 1).clamp(min_x, max_x) as usize,
            y0_i.clamp(min_y, max_y) as usize,
            (y0_i + 1).clamp(min_y, max_y) as usize,
        )
    };
    let row0 = y0 * w;
    let row1 = y1 * w;
    let i00 = (row0 + x0) * 4;
    let i10 = (row0 + x1) * 4;
    let i01 = (row1 + x0) * 4;
    let i11 = (row1 + x1) * 4;
    let rgba = &assets.rgba;
    if (rgba[i00 + 3] | rgba[i10 + 3] | rgba[i01 + 3] | rgba[i11 + 3]) == 0 {
        return [0, 0, 0, 0];
    }
    let one_minus_fx = 1.0 - fx;
    let one_minus_fy = 1.0 - fy;
    let w00 = one_minus_fx * one_minus_fy;
    let w10 = fx * one_minus_fy;
    let w01 = one_minus_fx * fy;
    let w11 = fx * fy;
    [
        round_u8_nonneg(
            f64::from(rgba[i00]) * w00
                + f64::from(rgba[i10]) * w10
                + f64::from(rgba[i01]) * w01
                + f64::from(rgba[i11]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 1]) * w00
                + f64::from(rgba[i10 + 1]) * w10
                + f64::from(rgba[i01 + 1]) * w01
                + f64::from(rgba[i11 + 1]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 2]) * w00
                + f64::from(rgba[i10 + 2]) * w10
                + f64::from(rgba[i01 + 2]) * w01
                + f64::from(rgba[i11 + 2]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 3]) * w00
                + f64::from(rgba[i10 + 3]) * w10
                + f64::from(rgba[i01 + 3]) * w01
                + f64::from(rgba[i11 + 3]) * w11,
        ),
    ]
}

fn render_background(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    aspect_ratio: f64,
    background: &crate::formats::BackgroundAssets,
    quad: [[f64; 2]; 4],
) -> Result<()> {
    if background.width == 0 || background.height == 0 {
        bail!("background image dimensions must be positive");
    }
    let expected = (background.width as usize)
        .checked_mul(background.height as usize)
        .and_then(|count| count.checked_mul(4))
        .context("background image dimensions overflow address space")?;
    if background.rgba.len() != expected {
        bail!("background image dimensions do not match its RGBA pixel buffer");
    }
    if background.configuration.blur != 0.0 {
        bail!("nonzero Sonolus background blur is not yet supported");
    }
    if !quad
        .iter()
        .flatten()
        .all(|coordinate| coordinate.is_finite())
    {
        bail!("Runtime Background quad contains a non-finite coordinate");
    }
    let base = crate::formats::parse_background_color(&background.data.color, false)?;
    let mask = crate::formats::parse_background_color(&background.configuration.mask, true)?;
    let mask_alpha = f64::from(mask[3]) / 255.0;
    let apply_mask = mask[3] != 0;
    let mut outside_rgb = [base[0], base[1], base[2]];
    if apply_mask {
        blend_rgb(&mut outside_rgb, mask, mask_alpha);
    }
    let left = quad.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let right = quad.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    let bottom = quad.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let top = quad.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    let x0 = (((left / aspect_ratio + 1.0) * 0.5 * f64::from(width)).floor() as i64)
        .clamp(0, i64::from(width)) as u32;
    let x1 = (((right / aspect_ratio + 1.0) * 0.5 * f64::from(width)).ceil() as i64)
        .clamp(0, i64::from(width)) as u32;
    let y0 =
        (((1.0 - top) * 0.5 * f64::from(height)).floor() as i64).clamp(0, i64::from(height)) as u32;
    let y1 = (((1.0 - bottom) * 0.5 * f64::from(height)).ceil() as i64).clamp(0, i64::from(height))
        as u32;

    // Fast single-pass fill for pixels outside the background quad bounds.
    let width_usize = width as usize;
    let bg_max_x = f64::from(background.width - 1);
    let bg_max_y = f64::from(background.height - 1);
    let inv_w = 1.0 / f64::from(width);
    let inv_h = 1.0 / f64::from(height);
    let x_step = 2.0 * aspect_ratio * inv_w;
    let x_origin = (0.5 * inv_w * 2.0 - 1.0) * aspect_ratio;
    let quad_inv = QuadInverse::new(&quad);

    for py in 0..height {
        let row_slice = &mut rgb[py as usize * width_usize * 3..][..width_usize * 3];
        if py < y0 || py >= y1 || x0 >= x1 {
            for pixel in row_slice.chunks_exact_mut(3) {
                pixel.copy_from_slice(&outside_rgb);
            }
            continue;
        }
        let target_y = 1.0 - ((f64::from(py) + 0.5) * inv_h) * 2.0;
        let Some(row) = quad_inv.row(target_y, 0.0, 1.0) else {
            for pixel in row_slice.chunks_exact_mut(3) {
                pixel.copy_from_slice(&outside_rgb);
            }
            continue;
        };
        let (px_start_i, px_end_i) =
            row.clip_px_range(i64::from(x0), i64::from(x1), x_origin, x_step, 0.0, 1.0);
        let px_start = px_start_i as usize;
        let px_end = px_end_i as usize;
        if px_start >= px_end {
            for pixel in row_slice.chunks_exact_mut(3) {
                pixel.copy_from_slice(&outside_rgb);
            }
            continue;
        }
        for pixel in row_slice[..px_start * 3].chunks_exact_mut(3) {
            pixel.copy_from_slice(&outside_rgb);
        }
        for px in px_start..px_end {
            let target_x = (((px as f64 + 0.5) * inv_w) * 2.0 - 1.0) * aspect_ratio;
            let pixel = &mut row_slice[px * 3..px * 3 + 3];
            let Some((u, v)) = row.eval(target_x) else {
                pixel.copy_from_slice(&outside_rgb);
                continue;
            };
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                pixel.copy_from_slice(&outside_rgb);
                continue;
            }
            let sample = sample_rgba_bilinear(
                &background.rgba,
                background.width,
                background.height,
                u * bg_max_x,
                (1.0 - v) * bg_max_y,
            );
            if sample[3] == 255 {
                pixel[0] = sample[0];
                pixel[1] = sample[1];
                pixel[2] = sample[2];
                if apply_mask {
                    blend_rgb(pixel, mask, mask_alpha);
                }
            } else if sample[3] == 0 {
                pixel.copy_from_slice(&outside_rgb);
            } else {
                pixel[0] = base[0];
                pixel[1] = base[1];
                pixel[2] = base[2];
                blend_rgb(pixel, sample, f64::from(sample[3]) / 255.0);
                if apply_mask {
                    blend_rgb(pixel, mask, mask_alpha);
                }
            }
        }
        for pixel in row_slice[px_end * 3..].chunks_exact_mut(3) {
            pixel.copy_from_slice(&outside_rgb);
        }
    }
    Ok(())
}

/// Rasterize only the Sonolus background layer, using the same quad sampling
/// path as gameplay frame composition. Useful for deterministic diagnostics.
pub fn render_background_ppm(
    width: u32,
    height: u32,
    aspect_ratio: f64,
    background: &crate::formats::BackgroundAssets,
    quad: [[f64; 2]; 4],
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        bail!("frame dimensions must be in 1..=8192");
    }
    if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
        bail!("screen aspect ratio must be finite and positive");
    }
    let byte_count = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(3))
        .context("frame dimensions overflow address space")?;
    let mut rgb = vec![0u8; byte_count];
    render_background(&mut rgb, width, height, aspect_ratio, background, quad)?;
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    ppm.extend_from_slice(&rgb);
    Ok(ppm)
}

fn rgb_to_ppm(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    ppm.extend_from_slice(rgb);
    ppm
}

#[inline(always)]
fn sample_rgba_bilinear(rgba: &[u8], width: u32, height: u32, x: f64, y: f64) -> [u8; 4] {
    let max_x = width - 1;
    let max_y = height - 1;
    let x0_i = floor_to_i64(x).clamp(0, i64::from(max_x));
    let y0_i = floor_to_i64(y).clamp(0, i64::from(max_y));
    let x0 = x0_i as u32;
    let y0 = y0_i as u32;
    let x1 = (x0 + 1).min(max_x);
    let y1 = (y0 + 1).min(max_y);
    let tx = x - x0_i as f64;
    let ty = y - y0_i as f64;
    let one_minus_tx = 1.0 - tx;
    let one_minus_ty = 1.0 - ty;
    let w = width as usize;
    let row0 = y0 as usize * w;
    let row1 = y1 as usize * w;
    let i00 = (row0 + x0 as usize) * 4;
    let i10 = (row0 + x1 as usize) * 4;
    let i01 = (row1 + x0 as usize) * 4;
    let i11 = (row1 + x1 as usize) * 4;
    let top0 = f64::from(rgba[i00]) * one_minus_tx + f64::from(rgba[i10]) * tx;
    let bot0 = f64::from(rgba[i01]) * one_minus_tx + f64::from(rgba[i11]) * tx;
    let top1 = f64::from(rgba[i00 + 1]) * one_minus_tx + f64::from(rgba[i10 + 1]) * tx;
    let bot1 = f64::from(rgba[i01 + 1]) * one_minus_tx + f64::from(rgba[i11 + 1]) * tx;
    let top2 = f64::from(rgba[i00 + 2]) * one_minus_tx + f64::from(rgba[i10 + 2]) * tx;
    let bot2 = f64::from(rgba[i01 + 2]) * one_minus_tx + f64::from(rgba[i11 + 2]) * tx;
    let top3 = f64::from(rgba[i00 + 3]) * one_minus_tx + f64::from(rgba[i10 + 3]) * tx;
    let bot3 = f64::from(rgba[i01 + 3]) * one_minus_tx + f64::from(rgba[i11 + 3]) * tx;
    [
        round_u8_nonneg(top0 * one_minus_ty + bot0 * ty),
        round_u8_nonneg(top1 * one_minus_ty + bot1 * ty),
        round_u8_nonneg(top2 * one_minus_ty + bot2 * ty),
        round_u8_nonneg(top3 * one_minus_ty + bot3 * ty),
    ]
}

// Reuse the actual CPU sampler for focused compositing diagnostics.
#[cfg(test)]
pub(crate) fn skin_sample_at_pixel(
    draw: &SpriteDraw,
    skin: &crate::formats::SkinAssets,
    name: &str,
    matrix: &[f64; 16],
    width: u32,
    height: u32,
    px: u32,
    py: u32,
) -> Option<[u8; 4]> {
    skin_sample_at_pixel_in_mode(
        draw,
        skin,
        name,
        matrix,
        width,
        height,
        px,
        py,
        crate::skin_render_mode::SkinRenderMode::Standard,
    )
}

#[cfg(test)]
pub(crate) fn skin_sample_at_pixel_in_mode(
    draw: &SpriteDraw,
    skin: &crate::formats::SkinAssets,
    name: &str,
    matrix: &[f64; 16],
    width: u32,
    height: u32,
    px: u32,
    py: u32,
    mode: crate::skin_render_mode::SkinRenderMode,
) -> Option<[u8; 4]> {
    let sprite = &skin.sprites[name];
    let corners = transform_skin_corners(transform_runtime_skin_corners(draw, matrix), sprite);
    let coord = [
        ((f64::from(px) + 0.5) / f64::from(width) * 2.0 - 1.0) * f64::from(width)
            / f64::from(height),
        1.0 - (f64::from(py) + 0.5) / f64::from(height) * 2.0,
    ];
    let coord = if mode == crate::skin_render_mode::SkinRenderMode::Lightweight {
        [
            f64::from(
                (((px as f32 + 0.5) / width as f32) * 2.0 - 1.0)
                    * (width as f64 / height as f64) as f32,
            ),
            f64::from(1.0 - ((py as f32 + 0.5) / height as f32) * 2.0),
        ]
    } else {
        coord
    };
    let (u, v) = match mode {
        crate::skin_render_mode::SkinRenderMode::Standard => inverse_bilinear(&corners, coord),
        crate::skin_render_mode::SkinRenderMode::Lightweight => {
            crate::skin_render_mode::projective_uv(
                &corners,
                &crate::skin_render_mode::projective_weights(&corners),
                coord,
            )
        }
    }?;
    if mode == crate::skin_render_mode::SkinRenderMode::Standard
        && (!(-1e-7..=1.0000001).contains(&u) || !(-1e-7..=1.0000001).contains(&v))
    {
        return None;
    }
    let (u, v) = map_source_uv(draw, u, v);
    Some(sample_skin(
        skin,
        sprite,
        f64::from(sprite.x) + u * f64::from(sprite.width) - 0.5,
        f64::from(sprite.y) + (1.0 - v) * f64::from(sprite.height) - 0.5,
    ))
}

#[inline(always)]
fn blend_rgb(target: &mut [u8], source: [u8; 4], alpha: f64) {
    let inv_alpha = 1.0 - alpha;
    target[0] = round_u8_nonneg(f64::from(target[0]) * inv_alpha + f64::from(source[0]) * alpha);
    target[1] = round_u8_nonneg(f64::from(target[1]) * inv_alpha + f64::from(source[1]) * alpha);
    target[2] = round_u8_nonneg(f64::from(target[2]) * inv_alpha + f64::from(source[2]) * alpha);
}

/// Compare Draw z tuples in component order. `total_cmp` gives the Rust
/// renderer a deterministic ordering for all f64 bit patterns; the real-client
/// conformance observations establish the larger-first-difference behavior
/// only for ordinary finite, unequal tuples. Exact ties remain equal so the
/// stable `sort_by` calls preserve Draw submission order.
pub fn compare_z_tuples(left: &[f64; 4], right: &[f64; 4]) -> std::cmp::Ordering {
    for (left, right) in left.iter().zip(right.iter()) {
        let ordering = left.total_cmp(right);
        if ordering != std::cmp::Ordering::Equal {
            return ordering;
        }
    }
    std::cmp::Ordering::Equal
}

fn identity_skin_transform() -> [f64; 16] {
    std::array::from_fn(|index| if index % 5 == 0 { 1.0 } else { 0.0 })
}

/// Transfer the affine transform emitted for Sonolus' Runtime Background
/// quad to another background quad, such as selected MV footage. Corners use
/// Sonolus BL, TL, TR, BR order. This reads the transform from Watch output;
/// it does not infer camera behavior from chart data.
pub fn transfer_runtime_background_transform(
    reference: [[f64; 2]; 4],
    transformed: [[f64; 2]; 4],
    target: [[f64; 2]; 4],
) -> Result<[[f64; 2]; 4]> {
    if !reference
        .iter()
        .chain(transformed.iter())
        .chain(target.iter())
        .flatten()
        .all(|value| value.is_finite())
    {
        bail!("background transform contains a non-finite coordinate");
    }

    fn is_affine_quad(quad: [[f64; 2]; 4]) -> bool {
        let expected = [
            quad[1][0] + quad[3][0] - quad[0][0],
            quad[1][1] + quad[3][1] - quad[0][1],
        ];
        let scale = quad
            .iter()
            .flatten()
            .map(|value| value.abs())
            .fold(1.0_f64, f64::max);
        (expected[0] - quad[2][0]).abs() <= scale * 1e-8
            && (expected[1] - quad[2][1]).abs() <= scale * 1e-8
    }

    if !is_affine_quad(reference) || !is_affine_quad(transformed) {
        bail!("Runtime Background transform is not an affine quad");
    }

    let reference_x = [
        reference[3][0] - reference[0][0],
        reference[3][1] - reference[0][1],
    ];
    let reference_y = [
        reference[1][0] - reference[0][0],
        reference[1][1] - reference[0][1],
    ];
    let determinant = reference_x[0] * reference_y[1] - reference_x[1] * reference_y[0];
    if !determinant.is_finite() || determinant.abs() <= 1e-12 {
        bail!("initial Runtime Background quad is degenerate");
    }

    let transformed_x = [
        transformed[3][0] - transformed[0][0],
        transformed[3][1] - transformed[0][1],
    ];
    let transformed_y = [
        transformed[1][0] - transformed[0][0],
        transformed[1][1] - transformed[0][1],
    ];

    // The option transfers engine-driven background rotation. Some engines
    // update the Runtime Background quad for non-rotational layout purposes
    // (for example, a uniform cover-scale adjustment). Those updates must not
    // change a custom MV merely because rotation-following is enabled. Extract
    // the 2D affine transform's rotational component relative to the original
    // quad and leave the target untouched when that component is identity.
    let a00 = (transformed_x[0] * reference_y[1] - transformed_y[0] * reference_x[1]) / determinant;
    let a01 =
        (-transformed_x[0] * reference_y[0] + transformed_y[0] * reference_x[0]) / determinant;
    let a10 = (transformed_x[1] * reference_y[1] - transformed_y[1] * reference_x[1]) / determinant;
    let a11 =
        (-transformed_x[1] * reference_y[0] + transformed_y[1] * reference_x[0]) / determinant;
    let rotation_sine = a10 - a01;
    let rotation_cosine = a00 + a11;
    if rotation_sine.hypot(rotation_cosine) > 1e-12
        && rotation_sine.atan2(rotation_cosine).abs() <= 1e-8
    {
        return Ok(target);
    }

    Ok(std::array::from_fn(|index| {
        let offset = [
            target[index][0] - reference[0][0],
            target[index][1] - reference[0][1],
        ];
        let u = (offset[0] * reference_y[1] - offset[1] * reference_y[0]) / determinant;
        let v = (reference_x[0] * offset[1] - reference_x[1] * offset[0]) / determinant;
        [
            transformed[0][0] + u * transformed_x[0] + v * transformed_y[0],
            transformed[0][1] + u * transformed_x[1] + v * transformed_y[1],
        ]
    }))
}

fn transform_runtime_skin_corners(draw: &SpriteDraw, matrix: &[f64; 16]) -> [[f64; 2]; 4] {
    // Watch Draw corners are 2D screen positions; the Z tuple remains the
    // painter-order input. Apply the first two rows of Runtime Skin Transform
    // to each XY corner before the per-sprite Skin Data transform.
    std::array::from_fn(|corner| {
        let [x, y] = draw.corners[corner];
        [
            x * matrix[0] + y * matrix[1] + matrix[2] + matrix[3],
            x * matrix[4] + y * matrix[5] + matrix[6] + matrix[7],
        ]
    })
}

pub(crate) fn gpu_transform_skin_corners(
    draw: &SpriteDraw,
    matrix: &[f64; 16],
    sprite: &crate::formats::SkinSpriteAsset,
) -> [[f64; 2]; 4] {
    transform_skin_corners(transform_runtime_skin_corners(draw, matrix), sprite)
}

pub(crate) fn gpu_transform_particle_corners(
    draw: &crate::particles::ParticleSpriteDraw,
    matrix: &[f64; 16],
) -> [[f64; 2]; 4] {
    transform_runtime_skin_corners(
        &SpriteDraw {
            sprite_id: 0,
            corners: draw.corners,
            z: [0.0; 4],
            alpha: draw.alpha,
            source_uv: full_source_uv(),
            provenance: None,
            trace: None,
        },
        matrix,
    )
}

fn transform_skin_corners(
    input_corners: [[f64; 2]; 4],
    sprite: &crate::formats::SkinSpriteAsset,
) -> [[f64; 2]; 4] {
    let input = [
        input_corners[0][0],
        input_corners[0][1],
        input_corners[1][0],
        input_corners[1][1],
        input_corners[2][0],
        input_corners[2][1],
        input_corners[3][0],
        input_corners[3][1],
    ];
    std::array::from_fn(|vertex| {
        [
            dot8(&sprite.transform[vertex * 2], &input),
            dot8(&sprite.transform[vertex * 2 + 1], &input),
        ]
    })
}

fn dot8(coefficients: &[f64; 8], values: &[f64; 8]) -> f64 {
    coefficients.iter().zip(values).map(|(a, b)| a * b).sum()
}

/// Precomputed closed-form inverse mapping for common quad shapes, falling
/// back to Newton `inverse_bilinear` for general perspective quads.
#[derive(Clone, Copy)]
enum QuadInverse {
    /// Exact axis-aligned rectangle: `p10.y == p00.y && p01.x == p00.x && cross == [0, 0]`.
    AxisAligned {
        x0: f64,
        y0: f64,
        w: f64,
        h: f64,
        inv_w: f64,
        inv_h: f64,
    },
    /// Exact parallelogram: `cross == [0, 0]`.
    Parallelogram {
        p00: [f64; 2],
        e1: [f64; 2],
        e2: [f64; 2],
        inv_det: f64,
    },
    /// Exact horizontal trapezoid: `p10.y == p00.y && p11.y == p01.y` (`cross.y == 0`).
    HorizontalTrapezoid {
        p00: [f64; 2],
        e1x: f64,
        e2x: f64,
        e2y: f64,
        inv_e2y: f64,
        cross_x: f64,
    },
    /// Degenerate exact-affine or exact-trapezoid quad (determinant < 1e-12).
    Degenerate,
    /// General bilinear quad requiring Newton iteration.
    General { corners: [[f64; 2]; 4] },
}

#[derive(Clone, Copy)]
enum QuadInverseRow {
    AxisAligned {
        x0: f64,
        inv_w: f64,
        v: f64,
    },
    Parallelogram {
        p00x: f64,
        u_base: f64,
        du_dx: f64,
        v_base: f64,
        dv_dx: f64,
    },
    General {
        corners: [[f64; 2]; 4],
        target_y: f64,
    },
}

impl QuadInverse {
    fn new(corners: &[[f64; 2]; 4]) -> Self {
        let p00 = corners[0];
        let p01 = corners[1];
        let p11 = corners[2];
        let p10 = corners[3];
        let cross = [
            p11[0] - p10[0] - p01[0] + p00[0],
            p11[1] - p10[1] - p01[1] + p00[1],
        ];
        if cross[0] == 0.0 && cross[1] == 0.0 {
            let e1 = [p10[0] - p00[0], p10[1] - p00[1]];
            let e2 = [p01[0] - p00[0], p01[1] - p00[1]];
            let det = e1[0] * e2[1] - e2[0] * e1[1];
            if !det.is_finite() || det.abs() < 1e-12 {
                return Self::Degenerate;
            }
            if e1[1] == 0.0 && e2[0] == 0.0 {
                return Self::AxisAligned {
                    x0: p00[0],
                    y0: p00[1],
                    w: e1[0],
                    h: e2[1],
                    inv_w: 1.0 / e1[0],
                    inv_h: 1.0 / e2[1],
                };
            }
            return Self::Parallelogram {
                p00,
                e1,
                e2,
                inv_det: 1.0 / det,
            };
        }
        if p10[1] == p00[1] && p11[1] == p01[1] {
            let e2y = p01[1] - p00[1];
            if !e2y.is_finite() || e2y == 0.0 {
                return Self::Degenerate;
            }
            return Self::HorizontalTrapezoid {
                p00,
                e1x: p10[0] - p00[0],
                e2x: p01[0] - p00[0],
                e2y,
                inv_e2y: 1.0 / e2y,
                cross_x: cross[0],
            };
        }
        Self::General { corners: *corners }
    }

    #[inline(always)]
    fn row(&self, target_y: f64, v_min: f64, v_max: f64) -> Option<QuadInverseRow> {
        match *self {
            Self::Degenerate => None,
            Self::AxisAligned {
                x0,
                y0,
                w,
                h,
                inv_w,
                inv_h,
            } => {
                let v = (target_y - y0) * inv_h;
                if !(v_min..=v_max).contains(&v) || !(w * h).is_finite() {
                    return None;
                }
                Some(QuadInverseRow::AxisAligned { x0, inv_w, v })
            }
            Self::Parallelogram {
                p00,
                e1,
                e2,
                inv_det,
            } => {
                let dpy = target_y - p00[1];
                Some(QuadInverseRow::Parallelogram {
                    p00x: p00[0],
                    u_base: -e2[0] * dpy * inv_det,
                    du_dx: e2[1] * inv_det,
                    v_base: e1[0] * dpy * inv_det,
                    dv_dx: -e1[1] * inv_det,
                })
            }
            Self::HorizontalTrapezoid {
                p00,
                e1x,
                e2x,
                e2y,
                inv_e2y,
                cross_x,
            } => {
                let v = (target_y - p00[1]) * inv_e2y;
                if !(v_min..=v_max).contains(&v) {
                    return None;
                }
                let row_w = e1x + v * cross_x;
                if !row_w.is_finite() || (row_w * e2y).abs() < 1e-12 {
                    return None;
                }
                Some(QuadInverseRow::AxisAligned {
                    x0: p00[0] + v * e2x,
                    inv_w: 1.0 / row_w,
                    v,
                })
            }
            Self::General { corners } => Some(QuadInverseRow::General { corners, target_y }),
        }
    }
}

impl QuadInverseRow {
    #[inline(always)]
    fn eval(&self, target_x: f64) -> Option<(f64, f64)> {
        match *self {
            Self::AxisAligned { x0, inv_w, v } => Some(((target_x - x0) * inv_w, v)),
            Self::Parallelogram {
                p00x,
                u_base,
                du_dx,
                v_base,
                dv_dx,
            } => {
                let dpx = target_x - p00x;
                Some((u_base + dpx * du_dx, v_base + dpx * dv_dx))
            }
            Self::General { corners, target_y } => inverse_bilinear(&corners, [target_x, target_y]),
        }
    }

    #[inline(always)]
    fn clip_px_range(
        &self,
        x0: i64,
        x1: i64,
        x_origin: f64,
        x_step: f64,
        u_min: f64,
        u_max: f64,
    ) -> (i64, i64) {
        match *self {
            Self::AxisAligned {
                x0: quad_x0, inv_w, ..
            } => {
                // Convert u in [u_min, u_max] to x span with a small 1-pixel guard so
                // endpoint rounding matches per-pixel evaluation exactly.
                let w = 1.0 / inv_w;
                let xa = quad_x0 + u_min * w;
                let xb = quad_x0 + u_max * w;
                let (x_lo, x_hi) = if xa <= xb { (xa, xb) } else { (xb, xa) };
                let lo = ((x_lo - x_origin) / x_step).floor() as i64 - 1;
                let hi = ((x_hi - x_origin) / x_step).ceil() as i64 + 1;
                (lo.max(x0), hi.min(x1))
            }
            Self::Parallelogram { .. } | Self::General { .. } => (x0, x1),
        }
    }
}

fn inverse_bilinear(corners: &[[f64; 2]; 4], target: [f64; 2]) -> Option<(f64, f64)> {
    // Sonolus corner order is bottom-left, top-left, top-right, bottom-right.
    let p00 = corners[0];
    let p10 = corners[3];
    let p01 = corners[1];
    let p11 = corners[2];
    let cross = [
        p11[0] - p10[0] - p01[0] + p00[0],
        p11[1] - p10[1] - p01[1] + p00[1],
    ];
    let mut u = 0.5;
    let mut v = 0.5;
    for _ in 0..12 {
        let point = [
            p00[0] + u * (p10[0] - p00[0]) + v * (p01[0] - p00[0]) + u * v * cross[0],
            p00[1] + u * (p10[1] - p00[1]) + v * (p01[1] - p00[1]) + u * v * cross[1],
        ];
        let error = [point[0] - target[0], point[1] - target[1]];
        if error[0].abs().max(error[1].abs()) < 1e-7 {
            return Some((u, v));
        }
        let du = [
            p10[0] - p00[0] + v * cross[0],
            p10[1] - p00[1] + v * cross[1],
        ];
        let dv = [
            p01[0] - p00[0] + u * cross[0],
            p01[1] - p00[1] + u * cross[1],
        ];
        let determinant = du[0] * dv[1] - dv[0] * du[1];
        if determinant.abs() < 1e-12 {
            return None;
        }
        u -= (error[0] * dv[1] - dv[0] * error[1]) / determinant;
        v -= (du[0] * error[1] - error[0] * du[1]) / determinant;
    }
    let point = [
        p00[0] + u * (p10[0] - p00[0]) + v * (p01[0] - p00[0]) + u * v * cross[0],
        p00[1] + u * (p10[1] - p00[1]) + v * (p01[1] - p00[1]) + u * v * cross[1],
    ];
    ((point[0] - target[0])
        .abs()
        .max((point[1] - target[1]).abs())
        < 1e-5)
        .then_some((u, v))
}

#[inline(always)]
fn sample_skin(
    skin: &crate::formats::SkinAssets,
    sprite: &crate::formats::SkinSpriteAsset,
    x: f64,
    y: f64,
) -> [u8; 4] {
    let min_x = sprite.x as i64;
    let max_x = (sprite.x + sprite.width - 1) as i64;
    let min_y = sprite.y as i64;
    let max_y = (sprite.y + sprite.height - 1) as i64;
    let w = skin.width as usize;
    if !skin.interpolation {
        let px = floor_to_i64(x + 0.5).clamp(min_x, max_x) as usize;
        let py = floor_to_i64(y + 0.5).clamp(min_y, max_y) as usize;
        let offset = (py * w + px) * 4;
        return skin.rgba[offset..offset + 4]
            .try_into()
            .unwrap_or([0, 0, 0, 0]);
    }
    let x0_i = floor_to_i64(x);
    let y0_i = floor_to_i64(y);
    let fx = x - x0_i as f64;
    let fy = y - y0_i as f64;
    let (x0, x1, y0, y1) = if x0_i >= min_x && x0_i < max_x && y0_i >= min_y && y0_i < max_y {
        (
            x0_i as usize,
            (x0_i + 1) as usize,
            y0_i as usize,
            (y0_i + 1) as usize,
        )
    } else {
        (
            x0_i.clamp(min_x, max_x) as usize,
            (x0_i + 1).clamp(min_x, max_x) as usize,
            y0_i.clamp(min_y, max_y) as usize,
            (y0_i + 1).clamp(min_y, max_y) as usize,
        )
    };
    let row0 = y0 * w;
    let row1 = y1 * w;
    let i00 = (row0 + x0) * 4;
    let i10 = (row0 + x1) * 4;
    let i01 = (row1 + x0) * 4;
    let i11 = (row1 + x1) * 4;
    let rgba = &skin.rgba;
    // Fast skip for fully transparent 2x2 neighborhoods (common in sprite borders).
    if (rgba[i00 + 3] | rgba[i10 + 3] | rgba[i01 + 3] | rgba[i11 + 3]) == 0 {
        return [0, 0, 0, 0];
    }
    let one_minus_fx = 1.0 - fx;
    let one_minus_fy = 1.0 - fy;
    let w00 = one_minus_fx * one_minus_fy;
    let w10 = fx * one_minus_fy;
    let w01 = one_minus_fx * fy;
    let w11 = fx * fy;
    [
        round_u8_nonneg(
            f64::from(rgba[i00]) * w00
                + f64::from(rgba[i10]) * w10
                + f64::from(rgba[i01]) * w01
                + f64::from(rgba[i11]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 1]) * w00
                + f64::from(rgba[i10 + 1]) * w10
                + f64::from(rgba[i01 + 1]) * w01
                + f64::from(rgba[i11 + 1]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 2]) * w00
                + f64::from(rgba[i10 + 2]) * w10
                + f64::from(rgba[i01 + 2]) * w01
                + f64::from(rgba[i11 + 2]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 3]) * w00
                + f64::from(rgba[i10 + 3]) * w10
                + f64::from(rgba[i01 + 3]) * w01
                + f64::from(rgba[i11 + 3]) * w11,
        ),
    ]
}

fn sprite_color(id: u32) -> [u8; 3] {
    let value = id.wrapping_mul(0x9e3779b9);
    [
        64 + ((value >> 16) as u8 & 0xbf),
        64 + ((value >> 8) as u8 & 0xbf),
        64 + (value as u8 & 0xbf),
    ]
}

const ENTITY_MEMORY_BLOCK: i64 = 4000;
const DENSE_ENTITY_MEM_CAP: usize = 4096;

#[derive(Debug, Clone, Default)]
pub struct Memory {
    /// Dense contiguous slab for `ENTITY_MEMORY_BLOCK` (4000), slots `< DENSE_ENTITY_MEM_CAP`.
    /// Authoritative storage for those slots; never duplicated into `values`.
    entity_mem: Option<Arc<Vec<f64>>>,
    /// Entries written in this layer. Runtime snapshots and callback-local
    /// changes share immutable maps; a Set copies only the current layer.
    values: Arc<BTreeMap<(i64, usize), f64>>,
    /// Immutable lower-priority memory view. Callback memory layers place the
    /// current entity's memory above the frame's global snapshot.
    base: Option<Arc<Memory>>,
    /// Blocks hidden from this layer and all of its parents.
    hidden_blocks: BTreeSet<i64>,
    /// Number of entries copied by copy-on-write changes to this layer.
    copied_entries: u64,
    /// Original entity layer, reused at commit when the callback leaves it intact.
    entity_baseline: Option<Arc<BTreeMap<(i64, usize), f64>>>,
    /// Tracks whether any entry in `values` was mutated in this layer.
    values_dirty: bool,
}

impl Memory {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub(crate) fn entity_mem_set(&mut self, index: usize, value: f64) -> bool {
        if index >= DENSE_ENTITY_MEM_CAP {
            return false;
        }
        let value = watch_single(value);
        let is_pos_zero = value == 0.0 && value.is_sign_positive();
        let base_is_pos_zero = |m: &Memory| {
            m.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK)
                || m.base.as_ref().is_none_or(|b| {
                    b.get(ENTITY_MEMORY_BLOCK, index).to_bits() == 0.0_f64.to_bits()
                })
        };
        if let Some(em) = &self.entity_mem {
            if index < em.len() && em[index].to_bits() == value.to_bits() {
                return true;
            }
            if index >= em.len() && is_pos_zero && base_is_pos_zero(self) {
                return true;
            }
        } else if is_pos_zero && base_is_pos_zero(self) {
            return true;
        }
        let base_copy =
            if self.entity_mem.is_none() && !self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
                self.base
                    .as_ref()
                    .map(|b| b.entries_for_block(ENTITY_MEMORY_BLOCK))
            } else {
                None
            };
        let em = self.entity_mem.get_or_insert_with(|| {
            let mut cap = (index + 1)
                .next_power_of_two()
                .clamp(16, DENSE_ENTITY_MEM_CAP);
            if let Some(entries) = &base_copy {
                if let Some((max_idx, _)) = entries
                    .iter()
                    .rev()
                    .find(|(idx, _)| *idx < DENSE_ENTITY_MEM_CAP)
                {
                    cap = cap.max(
                        (*max_idx + 1)
                            .next_power_of_two()
                            .clamp(16, DENSE_ENTITY_MEM_CAP),
                    );
                }
            }
            let mut vec = vec![0.0; cap];
            if let Some(entries) = &base_copy {
                for &(slot, v) in entries {
                    if slot < vec.len() {
                        vec[slot] = v;
                    }
                }
            }
            Arc::new(vec)
        });
        if Arc::strong_count(em) > 1 {
            self.copied_entries += em.len() as u64;
        }
        let vec = Arc::make_mut(em);
        if index >= vec.len() {
            let new_len = (index + 1)
                .next_power_of_two()
                .clamp(16, DENSE_ENTITY_MEM_CAP);
            let old_len = vec.len();
            vec.resize(new_len, 0.0);
            if !self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
                if let Some(base) = &self.base {
                    for (slot, v) in base.entries_for_block(ENTITY_MEMORY_BLOCK) {
                        if slot >= old_len && slot < vec.len() {
                            vec[slot] = v;
                        }
                    }
                }
            }
        }
        vec[index] = value;
        true
    }

    /// Ensure the dense entity memory slab exists and is uniquely owned, returning
    /// a raw mutable pointer and valid length capped to `max_len` (for `WatchMemView`).
    #[cfg(windows)]
    #[inline]
    pub(crate) fn ensure_entity_mem_mut_view(
        &mut self,
        max_len: Option<usize>,
    ) -> (*mut f64, usize) {
        let target_cap = max_len
            .map_or(64, |m| m.min(DENSE_ENTITY_MEM_CAP))
            .clamp(0, DENSE_ENTITY_MEM_CAP);
        if target_cap == 0 {
            return (core::ptr::null_mut(), 0);
        }
        let em = self
            .entity_mem
            .get_or_insert_with(|| Arc::new(vec![0.0; target_cap]));
        if Arc::strong_count(em) > 1 {
            self.copied_entries += em.len() as u64;
        }
        let vec = Arc::make_mut(em);
        if vec.len() < target_cap {
            vec.resize(target_cap, 0.0);
        }
        let len = max_len.map_or(vec.len(), |m| vec.len().min(m));
        (vec.as_mut_ptr(), len)
    }

    #[inline]
    pub fn get(&self, block: i64, index: usize) -> f64 {
        if block == ENTITY_MEMORY_BLOCK && index < DENSE_ENTITY_MEM_CAP {
            if let Some(em) = &self.entity_mem {
                if index < em.len() {
                    return em[index];
                }
                if self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) || self.base.is_none() {
                    return 0.0;
                }
            }
            if let Some(&value) = self.values.get(&(block, index)) {
                return value;
            }
            if !self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
                if let Some(base) = &self.base {
                    return base.get(block, index);
                }
            }
            return 0.0;
        }
        self.values
            .get(&(block, index))
            .copied()
            .or_else(|| {
                (!self.hidden_blocks.contains(&block))
                    .then(|| self.base.as_ref().map(|base| base.get(block, index)))
                    .flatten()
            })
            .unwrap_or(0.0)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        let Some(base) = &self.base else {
            return self.values.len();
        };
        let hidden = self
            .hidden_blocks
            .iter()
            .map(|block| base.block_len(*block))
            .sum::<usize>();
        let base_len = base.len().saturating_sub(hidden);
        base_len
            + self
                .values
                .keys()
                .filter(|(block, index)| {
                    self.hidden_blocks.contains(block) || !base.contains(*block, *index)
                })
                .count()
    }

    #[inline]
    pub fn set(&mut self, block: i64, index: usize, value: f64) {
        if block == ENTITY_MEMORY_BLOCK && self.entity_mem_set(index, value) {
            return;
        }
        let value = watch_single(value);
        if self
            .values
            .get(&(block, index))
            .is_some_and(|current| current.to_bits() == value.to_bits())
        {
            return;
        }
        if Arc::strong_count(&self.values) > 1 {
            self.copied_entries += self.values.len() as u64;
        }
        Arc::make_mut(&mut self.values).insert((block, index), value);
        self.values_dirty = true;
    }

    pub(crate) fn copied_entries(&self) -> u64 {
        self.copied_entries
    }

    pub fn entries_for_block(&self, block: i64) -> Vec<(usize, f64)> {
        let mut entries = if self.hidden_blocks.contains(&block) {
            BTreeMap::new()
        } else {
            self.base.as_ref().map_or_else(BTreeMap::new, |base| {
                base.entries_for_block(block).into_iter().collect()
            })
        };
        entries.extend(
            self.values
                .range((block, 0)..=(block, usize::MAX))
                .map(|(&(_, index), &value)| (index, value)),
        );
        if block == ENTITY_MEMORY_BLOCK {
            if let Some(em) = &self.entity_mem {
                for (index, &value) in em.iter().enumerate() {
                    if value != 0.0 || value.is_sign_negative() {
                        entries.insert(index, value);
                    }
                }
            }
        }
        entries.into_iter().collect()
    }

    pub fn retain_other_than(&mut self, block: i64) {
        if block == ENTITY_MEMORY_BLOCK {
            self.entity_mem = None;
        }
        if self
            .values
            .range((block, 0)..=(block, usize::MAX))
            .next()
            .is_some()
        {
            if Arc::strong_count(&self.values) > 1 {
                self.copied_entries += self.values.len() as u64;
            }
            Arc::make_mut(&mut self.values).retain(|(key, _), _| *key != block);
            self.values_dirty = true;
        }
        if self.base.is_some() {
            self.hidden_blocks.insert(block);
        }
    }

    pub fn retain_only(&mut self, block: i64) {
        let materialized = self.materialize();
        let mut entity_mem: Option<Vec<f64>> = None;
        let mut values = BTreeMap::new();
        for ((key, index), value) in materialized {
            if key != block {
                continue;
            }
            if key == ENTITY_MEMORY_BLOCK && index < DENSE_ENTITY_MEM_CAP {
                let vec = entity_mem.get_or_insert_with(|| {
                    let cap = (index + 1)
                        .next_power_of_two()
                        .clamp(16, DENSE_ENTITY_MEM_CAP);
                    vec![0.0; cap]
                });
                if index >= vec.len() {
                    let new_len = (index + 1)
                        .next_power_of_two()
                        .clamp(16, DENSE_ENTITY_MEM_CAP);
                    vec.resize(new_len, 0.0);
                }
                vec[index] = value;
            } else {
                values.insert((key, index), value);
            }
        }
        *self = Self {
            entity_mem: entity_mem.map(Arc::new),
            values: Arc::new(values),
            ..Self::default()
        };
    }

    pub fn overlay(&mut self, source: &Memory) {
        let base = Arc::new(self.clone());
        let (entity_mem, values) = if source.base.is_none() && source.hidden_blocks.is_empty() {
            (source.entity_mem.clone(), source.values.clone())
        } else {
            (None, Arc::new(source.materialize()))
        };
        *self = Self {
            entity_mem,
            values,
            base: Some(base),
            hidden_blocks: BTreeSet::new(),
            copied_entries: 0,
            entity_baseline: None,
            values_dirty: false,
        };
    }

    /// Create a cheap immutable snapshot for a callback that can update global
    /// state. Its writes stay in a small local layer until deterministic commit.
    pub(crate) fn fork(base: &Memory) -> Self {
        Self {
            base: Some(Arc::new(base.clone())),
            ..Self::default()
        }
    }

    /// Place per-entity memory over the frame's shared global memory without
    /// copying either map. Callback writes are isolated in the entity layer.
    pub(crate) fn callback_view(global: &Memory, entity: &Memory) -> Self {
        let (entity_mem, values) = if entity.base.is_none() && entity.hidden_blocks.is_empty() {
            (entity.entity_mem.clone(), entity.values.clone())
        } else {
            (None, Arc::new(entity.materialize()))
        };
        let entity_baseline = Some(Arc::clone(&values));
        Self {
            entity_mem,
            values,
            base: Some(Arc::new(global.clone())),
            hidden_blocks: BTreeSet::new(),
            copied_entries: 0,
            entity_baseline,
            values_dirty: false,
        }
    }

    /// Take-ownership variant of `callback_view` that drops the duplicate `Arc`
    /// reference so sequential entity callbacks mutate `entity_mem` in place!
    pub(crate) fn callback_view_owned(global: &Memory, entity: Memory) -> Self {
        let (entity_mem, values) = if entity.base.is_none() && entity.hidden_blocks.is_empty() {
            (entity.entity_mem, entity.values)
        } else {
            (None, Arc::new(entity.materialize()))
        };
        let entity_baseline = Some(Arc::clone(&values));
        Self {
            entity_mem,
            values,
            base: Some(Arc::new(global.clone())),
            hidden_blocks: BTreeSet::new(),
            copied_entries: 0,
            entity_baseline,
            values_dirty: false,
        }
    }

    /// Detect callback writes to state outside its entity/temporary blocks.
    /// This is used to keep legacy global-memory behavior ordered.
    pub(crate) fn differs_outside_overlay(
        &self,
        original_overlay: &Memory,
        allowed_blocks: &[i64],
    ) -> bool {
        if !self.values_dirty && allowed_blocks.contains(&ENTITY_MEMORY_BLOCK) {
            return false;
        }
        let before = original_overlay.materialize();
        let after = &self.values;
        before
            .keys()
            .chain(after.keys())
            .filter(|(block, _)| !allowed_blocks.contains(block))
            .any(|key| !same_entry(before.get(key), after.get(key)))
    }

    /// Commit a global callback's local writes while retaining its immutable
    /// parent map. Callers may discard temporary blocks before committing.
    pub(crate) fn into_global_memory(self, excluded_blocks: &[i64]) -> Self {
        let Self {
            entity_mem,
            values,
            base,
            mut hidden_blocks,
            ..
        } = self;
        for block in excluded_blocks {
            hidden_blocks.insert(*block);
        }
        let local_values = values
            .iter()
            .filter(|((block, _), _)| !hidden_blocks.contains(block))
            .map(|(key, value)| (*key, *value))
            .collect::<BTreeMap<_, _>>();
        let entity_mem = if hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
            None
        } else {
            entity_mem
        };
        match base {
            None => Self {
                entity_mem,
                values: Arc::new(local_values),
                base: None,
                hidden_blocks: BTreeSet::new(),
                copied_entries: 0,
                entity_baseline: None,
                values_dirty: false,
            },
            Some(base) => {
                let hides_existing = hidden_blocks
                    .iter()
                    .any(|block| base.block_len(*block) != 0);
                if entity_mem.is_none() && local_values.is_empty() && !hides_existing {
                    return (*base).clone();
                }
                Self {
                    entity_mem,
                    values: Arc::new(local_values),
                    base: Some(base),
                    hidden_blocks,
                    copied_entries: 0,
                    entity_baseline: None,
                    values_dirty: false,
                }
                .compact_if_deep()
            }
        }
    }

    pub(crate) fn into_watch_entity_parts(
        mut self,
        entity_memory_block: i64,
        excluded_global_blocks: &[i64],
    ) -> (Self, Self) {
        if self.base.is_none() {
            let mut values =
                Arc::try_unwrap(self.values).unwrap_or_else(|values| (*values).clone());
            let mut entity_and_later = values.split_off(&(entity_memory_block, 0));
            let mut later = entity_and_later.split_off(&(entity_memory_block.saturating_add(1), 0));
            later.retain(|(block, _), _| !excluded_global_blocks.contains(block));
            values.append(&mut later);
            let entity_mem = if entity_memory_block == ENTITY_MEMORY_BLOCK {
                self.entity_mem.take()
            } else {
                None
            };
            return (
                Self {
                    entity_mem: if entity_memory_block == ENTITY_MEMORY_BLOCK {
                        None
                    } else {
                        self.entity_mem
                    },
                    values: Arc::new(values),
                    ..Self::default()
                },
                Self {
                    entity_mem,
                    values: Arc::new(entity_and_later),
                    ..Self::default()
                },
            );
        }

        // Fast path: only dense `entity_mem` (block 4000) was touched — zero BTreeMap work!
        let entity_baseline = self.entity_baseline.take();
        let entity_unchanged = entity_baseline
            .as_ref()
            .is_some_and(|baseline| Arc::ptr_eq(baseline, &self.values));
        if entity_memory_block == ENTITY_MEMORY_BLOCK && !self.values_dirty && entity_unchanged {
            let base = self.base.take().expect("checked above");
            let mut hidden_blocks = self.hidden_blocks;
            hidden_blocks.insert(entity_memory_block);
            hidden_blocks.extend(excluded_global_blocks.iter().copied());
            let hides_existing = hidden_blocks
                .iter()
                .any(|block| base.block_len(*block) != 0);
            let global = if !hides_existing {
                (*base).clone()
            } else {
                Self {
                    entity_mem: None,
                    values: Arc::new(BTreeMap::new()),
                    base: Some(base),
                    hidden_blocks,
                    copied_entries: 0,
                    entity_baseline: None,
                    values_dirty: false,
                }
                .compact_if_deep()
            };
            let entity_values = entity_baseline.unwrap_or_else(|| self.values);
            return (
                global,
                Self {
                    entity_mem: self.entity_mem,
                    values: entity_values,
                    ..Self::default()
                },
            );
        }

        let mut global_values = BTreeMap::new();
        let mut entity_values = BTreeMap::new();
        for (&(block, index), &value) in self.values.iter() {
            if self.hidden_blocks.contains(&block) {
                continue;
            }
            if block == entity_memory_block {
                if !entity_unchanged {
                    entity_values.insert((block, index), value);
                }
            } else if block < entity_memory_block || !excluded_global_blocks.contains(&block) {
                global_values.insert((block, index), value);
            }
        }
        let base = self.base.take().expect("checked above");
        let mut hidden_blocks = self.hidden_blocks;
        hidden_blocks.insert(entity_memory_block);
        hidden_blocks.extend(excluded_global_blocks.iter().copied());
        let hides_existing = hidden_blocks
            .iter()
            .any(|block| base.block_len(*block) != 0);
        let global = if global_values.is_empty() && !hides_existing {
            (*base).clone()
        } else {
            Self {
                entity_mem: None,
                values: Arc::new(global_values),
                base: Some(base),
                hidden_blocks,
                copied_entries: 0,
                entity_baseline: None,
                values_dirty: false,
            }
            .compact_if_deep()
        };
        let entity_values = if entity_unchanged {
            entity_baseline.expect("unchanged entity layer has its baseline")
        } else {
            Arc::new(entity_values)
        };
        (
            global,
            Self {
                entity_mem: if entity_memory_block == ENTITY_MEMORY_BLOCK {
                    self.entity_mem
                } else {
                    None
                },
                values: entity_values,
                ..Self::default()
            },
        )
    }

    fn contains(&self, block: i64, index: usize) -> bool {
        if block == ENTITY_MEMORY_BLOCK && index < DENSE_ENTITY_MEM_CAP {
            if let Some(em) = &self.entity_mem {
                if index < em.len() && (em[index] != 0.0 || em[index].is_sign_negative()) {
                    return true;
                }
            }
        }
        self.values.contains_key(&(block, index))
            || (!self.hidden_blocks.contains(&block)
                && self
                    .base
                    .as_ref()
                    .is_some_and(|base| base.contains(block, index)))
    }

    fn block_len(&self, block: i64) -> usize {
        let hidden = self.hidden_blocks.contains(&block);
        let base_len = if hidden {
            0
        } else {
            self.base.as_ref().map_or(0, |base| base.block_len(block))
        };
        let dense_local = if block == ENTITY_MEMORY_BLOCK {
            self.entity_mem.as_ref().map_or(0, |em| {
                em.iter()
                    .enumerate()
                    .filter(|(idx, v)| {
                        (**v != 0.0 || v.is_sign_negative())
                            && (hidden
                                || self
                                    .base
                                    .as_ref()
                                    .is_none_or(|base| !base.contains(ENTITY_MEMORY_BLOCK, *idx)))
                    })
                    .count()
            })
        } else {
            0
        };
        let local = self
            .values
            .range((block, 0)..=(block, usize::MAX))
            .filter(|((key, index), _)| {
                hidden
                    || self
                        .base
                        .as_ref()
                        .is_none_or(|base| !base.contains(*key, *index))
            })
            .count();
        base_len + dense_local + local
    }

    fn materialize(&self) -> BTreeMap<(i64, usize), f64> {
        let mut values = self
            .base
            .as_ref()
            .map_or_else(BTreeMap::new, |base| base.materialize());
        if !self.hidden_blocks.is_empty() {
            values.retain(|(block, _), _| !self.hidden_blocks.contains(block));
        }
        if let Some(em) = &self.entity_mem {
            for (index, &value) in em.iter().enumerate() {
                if value != 0.0 || value.is_sign_negative() {
                    values.insert((ENTITY_MEMORY_BLOCK, index), value);
                }
            }
        }
        values.extend(self.values.iter().map(|(key, value)| (*key, *value)));
        values
    }

    fn compact_if_deep(self) -> Self {
        const MAX_MEMORY_LAYER_DEPTH: usize = 16;
        let mut depth = 0;
        let mut parent = self.base.as_deref();
        while let Some(memory) = parent {
            depth += 1;
            parent = memory.base.as_deref();
        }
        if depth <= MAX_MEMORY_LAYER_DEPTH {
            self
        } else {
            let materialized = self.materialize();
            let mut entity_mem: Option<Vec<f64>> = None;
            let mut values = BTreeMap::new();
            for ((key, index), value) in materialized {
                if key == ENTITY_MEMORY_BLOCK && index < DENSE_ENTITY_MEM_CAP {
                    let vec = entity_mem.get_or_insert_with(|| {
                        let cap = (index + 1)
                            .next_power_of_two()
                            .clamp(16, DENSE_ENTITY_MEM_CAP);
                        vec![0.0; cap]
                    });
                    if index >= vec.len() {
                        let new_len = (index + 1)
                            .next_power_of_two()
                            .clamp(16, DENSE_ENTITY_MEM_CAP);
                        vec.resize(new_len, 0.0);
                    }
                    vec[index] = value;
                } else {
                    values.insert((key, index), value);
                }
            }
            Self {
                entity_mem: entity_mem.map(Arc::new),
                values: Arc::new(values),
                ..Self::default()
            }
        }
    }
}

fn same_entry(left: Option<&f64>, right: Option<&f64>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => left.to_bits() == right.to_bits(),
        (None, None) => true,
        _ => false,
    }
}

/// Match Sonolus v1.1.5 `Instructions.RandomInteger.Interpret` (`0x2d4cfd0`):
/// `FCVTZS W9, S0; FMOV S1, +Inf; FCMP S0, S1; CSEL W1, 0x80000000, W9, EQ`.
fn random_integer_bound(value: f64) -> i32 {
    let value = value as f32;
    if value == f32::INFINITY {
        i32::MIN
    } else if value.is_nan() {
        0
    } else {
        // Rust `f32 as i32` truncates toward zero and saturates to
        // `i32::MIN..=i32::MAX`, matching ARM64 `FCVTZS`.
        value as i32
    }
}

pub struct WatchVm<'a> {
    nodes: &'a [crate::watch::EngineNode],
    pub memory: Memory,
    pub display_list: DisplayList,
    /// Entities requested by `Spawn`; a Watch host drains this at its next
    /// spawning-system boundary.
    pub spawn_queue: Vec<SpawnRequest>,
    pub scheduled_effects: Vec<ScheduledEffect>,
    pub scheduled_life_changes: Vec<ScheduledLifeChange>,
    pub scheduled_looped_effects: Vec<ScheduledLoopedEffect>,
    pub scheduled_looped_effect_stops: Vec<ScheduledLoopedEffectStop>,
    pub audio_events: Vec<AudioEffectEvent>,
    pub destroyed_particle_effects: Vec<DestroyedParticleEffect>,
    pub particle_events: Vec<ParticleEffectEvent>,
    pub debug_events: Vec<DebugEvent>,
    evaluations: usize,
    depth: usize,
    block_depth: usize,
    break_signal: Option<(usize, f64)>,
    stack: WatchStack,
    compatibility_warnings: BTreeMap<String, String>,
    pub context: VmContext,
    pub function_counts: BTreeMap<String, u64>,
    pub skin_checks: Vec<(i64, bool)>,
    /// Optional bounded VM execution diagnostics.
    diagnostics: Option<VmDiagnostics>,
    loop_trace: Vec<LoopTraceFrame>,
    execution_trace_frames: Vec<(usize, Vec<Option<String>>)>,
    max_evaluations: usize,
    trace_draws: bool,
    capture_draw_argument_values: bool,
    profiling: bool,
    collect_accounting: bool,
    sono_gcc_program: Option<Arc<crate::sono_gcc::SonoGccProgram>>,
    sono_gcc_function_counts: [u64; crate::sono_gcc::NATIVE_FUNCTION_COUNT],
    sono_gcc_touched_functions: [u8; crate::sono_gcc::NATIVE_FUNCTION_COUNT],
    sono_gcc_touched_function_count: usize,
    sono_gcc_regions_executed: u64,
    sono_gcc_vm_to_native_cut_calls: u64,
    sono_gcc_overflow_input_regions: u64,
    sono_gcc_overflow_inputs: Vec<f64>,
    sono_gcc_active_depth: usize,
    sono_gcc_region_size_executions: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    sono_gcc_region_size_cut_calls: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    sono_gcc_small_region_bypasses: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    sono_gcc_cut_operation_counts: HashMap<&'a str, u64>,
    sono_gcc_region_dispatch_time: std::time::Duration,
    sono_gcc_vm_cut_evaluation_time: std::time::Duration,
    sono_gcc_native_execution_time: std::time::Duration,
    pub(crate) profile_function_dispatches: u64,
    draw_argument_values: BTreeMap<usize, f64>,
    draw_argument_value_texts: BTreeMap<usize, String>,
    draw_memory_reads: Vec<MemoryReadTrace>,
    draw_memory_operations: Vec<MemoryOperationTrace>,
    last_memory_writes: BTreeMap<(i64, usize), (usize, f64)>,
    compiled_graph: Option<&'a CompiledWatchGraph>,
    temp_fast_enabled: bool,
    temp_fast: Vec<f64>,
    temp_high_water: usize,
}

/// Compact pre-resolved Watch execution graph built once per immutable
/// `WatchData.nodes` slice. Avoids per-node `serde_json::Value` inspection
/// and string dispatch on the hot path while falling back cleanly to the
/// generic evaluator for unsupported/rare ops or diagnostic modes.
pub(crate) struct CompiledWatchGraph {
    nodes: Vec<CompiledNode>,
    args: Vec<u32>,
}

#[derive(Debug, Clone, Copy)]
struct CompiledNode {
    op: WatchOp,
    args_len: u32,
    /// For `WatchOp::Const`, stores `watch_single(value).to_bits()`.
    /// For call nodes, stores `args_start as u64`.
    payload: u64,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WatchOp {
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
struct FastReadRefs<'r> {
    entity_data_array: Option<&'r [f64]>,
    entity_shared_memory_array: Option<&'r [f64]>,
    entity_info_array: Option<&'r [f64]>,
    runtime_background: Option<&'r [f64; 8]>,
}

fn watch_op_from_name(name: &str) -> WatchOp {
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
    pub(crate) fn compile(raw_nodes: &[crate::watch::EngineNode]) -> Self {
        let mut nodes = Vec::with_capacity(raw_nodes.len());
        let mut args = Vec::with_capacity(raw_nodes.len().saturating_mul(2));
        for node in raw_nodes {
            if let Some(value) = node
                .value
                .as_ref()
                .and_then(serde_json::Value::as_f64)
                .map(watch_single)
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
            let op = watch_op_from_name(func);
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
            for arg in &node.args {
                let Some(child) = arg.as_u64().and_then(|value| u32::try_from(value).ok()) else {
                    valid = false;
                    break;
                };
                args.push(child);
            }
            if !valid || u32::try_from(node.args.len()).is_err() {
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
                args_len: node.args.len() as u32,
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
                            if let (Ok(block), Ok(slot)) = (integer(bf, "block id"), index_of(sf)) {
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
                            if let Ok(block) = integer(bf, "block id") {
                                if let Ok(Some(slot)) = watch_memory_index(block, sf) {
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

/// Owned results from one completed callback. This lets a persistent worker
/// execute a VM that borrows a shared graph and return only commit-ready data.
pub(crate) struct WatchVmCallbackOutput {
    pub result: Result<f64>,
    pub memory: Memory,
    pub display_list: DisplayList,
    pub spawn_queue: Vec<SpawnRequest>,
    pub scheduled_effects: Vec<ScheduledEffect>,
    pub scheduled_life_changes: Vec<ScheduledLifeChange>,
    pub scheduled_looped_effects: Vec<ScheduledLoopedEffect>,
    pub scheduled_looped_effect_stops: Vec<ScheduledLoopedEffectStop>,
    pub audio_events: Vec<AudioEffectEvent>,
    pub destroyed_particle_effects: Vec<DestroyedParticleEffect>,
    pub particle_events: Vec<ParticleEffectEvent>,
    pub debug_events: Vec<DebugEvent>,
    pub compatibility_warnings: BTreeMap<String, String>,
    pub function_counts: BTreeMap<String, u64>,
    pub skin_checks: Vec<(i64, bool)>,
    pub evaluations: usize,
    pub function_dispatches: u64,
    pub sono_gcc_regions_executed: u64,
    pub sono_gcc_vm_to_native_cut_calls: u64,
    pub sono_gcc_overflow_input_regions: u64,
    pub sono_gcc_region_size_executions: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    pub sono_gcc_region_size_cut_calls: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    pub sono_gcc_small_region_bypasses: [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    pub sono_gcc_cut_operation_counts: BTreeMap<String, u64>,
    pub sono_gcc_profile_times: (
        std::time::Duration,
        std::time::Duration,
        std::time::Duration,
    ),
}

#[derive(Debug)]
struct WatchStack {
    stack_floor: usize,
}

impl Default for WatchStack {
    fn default() -> Self {
        Self { stack_floor: 0 }
    }
}

impl WatchStack {
    fn with_floor(stack_floor: usize) -> Self {
        Self {
            stack_floor: stack_floor.min(TEMPORARY_MEMORY_SLOTS),
        }
    }
}

struct VmDiagnostics {
    capacity: usize,
    capture_after_evaluation: usize,
    events: VecDeque<String>,
}

#[derive(Clone, Copy)]
struct LoopTraceFrame {
    node: usize,
    iteration: usize,
    branch: usize,
}

#[derive(Debug, Clone, Default)]
pub struct VmContext {
    pub execution_trace: Option<crate::watch_diagnostics::SharedWatchTrace>,
    pub time: f64,
    pub beat: f64,
    pub timescale: f64,
    pub starting_time: f64,
    pub starting_beat: f64,
    pub skin_sprites: BTreeSet<u32>,
    pub effect_clips: BTreeSet<u32>,
    pub particle_effects: BTreeSet<u32>,
    /// Runtime Background quad in Sonolus BL, TL, TR, BR order, flattened x/y.
    pub runtime_background: Arc<RwLock<[f64; 8]>>,
    /// Live particle instances are shared across callback VMs in a Watch run.
    pub particle_instances: Arc<RwLock<ParticleEffectState>>,
    /// Instance IDs are shared by all callback VMs in a Watch run.
    pub next_looped_effect_id: Arc<AtomicI64>,
    /// Replay input and mutable StreamSet output share one ordered store for
    /// the lifetime of this Watch runtime.
    pub streams: Arc<RwLock<BTreeMap<(i64, i64), Vec<(f64, f64)>>>>,
    pub stream_entry_count: Arc<AtomicUsize>,
    pub random_state: Arc<AtomicU64>,
    pub compatibility_policy: WatchCompatibilityPolicy,
    pub time_map: Vec<(f64, f64)>,
    pub timescale_map: Vec<(f64, f64)>,
    pub bpm_map: Vec<(f64, f64)>,
    /// Shared diagnostic provenance for memory values that survive between
    /// callbacks. This map is only read or written with Draw tracing enabled.
    pub memory_write_origins: Arc<RwLock<BTreeMap<(Option<usize>, i64, usize), MemoryWriteOrigin>>>,
    /// Immutable Engine Rom values shared cheaply by each callback VM.
    pub engine_rom: Arc<Vec<f64>>,
    /// Live rows of entity data indexed by entity ID. WatchRuntime supplies
    /// the engine-declared row length; None retains the legacy standalone VM
    /// behavior for callers without a Watch host.
    pub entity_data_array: Arc<RwLock<Vec<f64>>>,
    /// Host-shared rows for non-spawned level entities.
    pub entity_shared_memory_array: Arc<RwLock<Vec<f64>>>,
    pub entity_memory_length: Option<usize>,
    pub entity_data_length: Option<usize>,
    pub entity_shared_memory_length: Option<usize>,
    /// Three-value rows: entity index, archetype index, and active flag.
    pub entity_info_array: Arc<RwLock<Vec<f64>>>,
    pub entity_archetype: Option<String>,
    pub callback_name: Option<String>,
    pub callback_node: Option<usize>,
    /// Current entity's Entity Info block, unavailable to spawned entities.
    pub entity_info: Option<[f64; 3]>,
    /// Lifecycle permissions for mutable host blocks.
    pub lifecycle_stage: Option<u8>,
    /// Current non-spawned entity ID for entity-local block views.
    pub entity_id: Option<usize>,
    pub has_entity_data: bool,
    pub has_entity_shared_memory: bool,
    /// Entity Data Array writes are permitted only during preprocessing.
    pub entity_data_array_writable: bool,
}

impl<'a> WatchVm<'a> {
    pub fn new(nodes: &'a [crate::watch::EngineNode]) -> Self {
        Self::new_with_stack_floor(nodes, temporary_memory_floor(nodes))
    }

    /// Build a callback VM with the immutable Watch graph's stack reservation
    /// already analyzed by its owning runtime. This avoids rescanning every
    /// engine node for every entity callback.
    pub(crate) fn new_with_stack_floor(
        nodes: &'a [crate::watch::EngineNode],
        stack_floor: usize,
    ) -> Self {
        Self {
            nodes,
            memory: Memory::default(),
            display_list: DisplayList::default(),
            spawn_queue: Vec::new(),
            scheduled_effects: Vec::new(),
            scheduled_life_changes: Vec::new(),
            scheduled_looped_effects: Vec::new(),
            scheduled_looped_effect_stops: Vec::new(),
            audio_events: Vec::new(),
            destroyed_particle_effects: Vec::new(),
            particle_events: Vec::new(),
            debug_events: Vec::new(),
            evaluations: 0,
            depth: 0,
            block_depth: 0,
            break_signal: None,
            stack: WatchStack::with_floor(stack_floor),
            compatibility_warnings: BTreeMap::new(),
            context: VmContext {
                timescale: 1.0,
                random_state: Arc::new(AtomicU64::new(DEFAULT_WATCH_RANDOM_SEED)),
                ..VmContext::default()
            },
            function_counts: BTreeMap::new(),
            skin_checks: Vec::new(),
            diagnostics: None,
            loop_trace: Vec::new(),
            execution_trace_frames: Vec::new(),
            max_evaluations: MAX_EVALUATIONS,
            trace_draws: false,
            capture_draw_argument_values: false,
            profiling: false,
            collect_accounting: true,
            sono_gcc_program: None,
            sono_gcc_function_counts: [0; crate::sono_gcc::NATIVE_FUNCTION_COUNT],
            sono_gcc_touched_functions: [0; crate::sono_gcc::NATIVE_FUNCTION_COUNT],
            sono_gcc_touched_function_count: 0,
            sono_gcc_regions_executed: 0,
            sono_gcc_vm_to_native_cut_calls: 0,
            sono_gcc_overflow_input_regions: 0,
            sono_gcc_overflow_inputs: Vec::new(),
            sono_gcc_active_depth: 0,
            sono_gcc_region_size_executions: [0; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
            sono_gcc_region_size_cut_calls: [0; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
            sono_gcc_small_region_bypasses: [0; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
            sono_gcc_cut_operation_counts: HashMap::new(),
            sono_gcc_region_dispatch_time: std::time::Duration::ZERO,
            sono_gcc_vm_cut_evaluation_time: std::time::Duration::ZERO,
            sono_gcc_native_execution_time: std::time::Duration::ZERO,
            profile_function_dispatches: 0,
            draw_argument_values: BTreeMap::new(),
            draw_argument_value_texts: BTreeMap::new(),
            draw_memory_reads: Vec::new(),
            draw_memory_operations: Vec::new(),
            last_memory_writes: BTreeMap::new(),
            compiled_graph: None,
            temp_fast_enabled: false,
            temp_fast: Vec::new(),
            temp_high_water: 0,
        }
    }

    pub(crate) fn set_compiled_graph(&mut self, graph: Option<&'a CompiledWatchGraph>) {
        self.compiled_graph = graph;
    }

    pub(crate) fn set_fast_temp_memory(&mut self, enabled: bool) {
        self.temp_fast_enabled = enabled;
    }

    pub(crate) fn set_temp_scratch(&mut self, mut buf: Vec<f64>, high_water: usize) {
        let clear_len = high_water.min(buf.len());
        if clear_len > 0 {
            buf[..clear_len].fill(0.0);
        }
        self.temp_fast = buf;
        self.temp_high_water = 0;
    }

    pub(crate) fn take_temp_scratch(&mut self) -> (Vec<f64>, usize) {
        let high_water = std::mem::take(&mut self.temp_high_water);
        (std::mem::take(&mut self.temp_fast), high_water)
    }

    pub fn set_draw_tracing(&mut self, enabled: bool) {
        self.trace_draws = enabled;
        self.capture_draw_argument_values = enabled;
    }

    pub(crate) fn set_profiling(&mut self, enabled: bool) {
        self.profiling = enabled;
    }

    pub(crate) fn set_accounting(&mut self, enabled: bool) {
        self.collect_accounting = enabled;
    }

    pub(crate) fn set_sono_gcc_program(
        &mut self,
        program: Option<Arc<crate::sono_gcc::SonoGccProgram>>,
    ) {
        self.sono_gcc_program = program;
    }

    pub(crate) fn take_compatibility_warnings(&mut self) -> BTreeMap<String, String> {
        std::mem::take(&mut self.compatibility_warnings)
    }

    fn note_approximate_operation(&mut self, name: &str) -> Result<()> {
        let Some((family, warning)) = approximate_operation_warning(name) else {
            return Ok(());
        };
        if self.context.compatibility_policy == WatchCompatibilityPolicy::Strict {
            bail!("Watch operation {name} requires approximate compatibility semantics; Strict policy rejects it because exact Sonolus client behavior is not established");
        }
        self.compatibility_warnings
            .entry(family.to_owned())
            .or_insert_with(|| warning.to_owned());
        Ok(())
    }

    /// Advance the `Unity.Mathematics.Random` xorshift32 state used by Sonolus
    /// v1.1.5 `LevelWatchContext.GetRandom` (`0x253a194`) and
    /// `LevelWatchContext.GetRandomInteger` (`0x253a234`), returning the
    /// pre-step state word used by the caller.
    fn next_unity_random_u32(&self) -> u32 {
        loop {
            let current = self.context.random_state.load(Ordering::Relaxed);
            let state = current as u32;
            let mut next = state;
            next ^= next << 13;
            next ^= next >> 17;
            next ^= next << 5;
            if self
                .context
                .random_state
                .compare_exchange_weak(
                    current,
                    u64::from(next),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                )
                .is_ok()
            {
                return state;
            }
        }
    }

    fn stack_pointer(&self) -> i32 {
        stack_integer(self.memory.get(TEMPORARY_MEMORY_BLOCK, STACK_POINTER_SLOT))
    }

    fn stack_frame_pointer(&self) -> i32 {
        stack_integer(
            self.memory
                .get(TEMPORARY_MEMORY_BLOCK, STACK_FRAME_POINTER_SLOT),
        )
    }

    fn set_stack_pointer(&mut self, pointer: i32) {
        self.memory
            .set(TEMPORARY_MEMORY_BLOCK, STACK_POINTER_SLOT, pointer as f64);
    }

    fn set_stack_frame_pointer(&mut self, pointer: i32) {
        self.memory.set(
            TEMPORARY_MEMORY_BLOCK,
            STACK_FRAME_POINTER_SLOT,
            pointer as f64,
        );
    }

    fn stack_slot(&self, base: i32, offset: f64, label: &str) -> Result<usize> {
        // Engine Tutorial's 1.1.4 context computes 4093 - pointer - offset.
        // These values arrive as binary32 and are converted to signed
        // integers by the official instruction interpreter.
        let slot = STACK_DATA_END_SLOT as i64 - i64::from(base) - i64::from(stack_integer(offset));
        usize::try_from(slot)
            .ok()
            .filter(|slot| *slot >= self.stack.stack_floor && *slot < TEMPORARY_MEMORY_SLOTS)
            .with_context(|| {
                format!("{label} addresses a slot outside bounded Temporary Memory stack storage")
            })
    }

    fn stack_read(&self, base: i32, offset: f64, label: &str) -> Result<f64> {
        let slot = self.stack_slot(base, offset, label)?;
        Ok(self.memory.get(TEMPORARY_MEMORY_BLOCK, slot))
    }

    fn stack_write(&mut self, base: i32, offset: f64, value: f64, label: &str) -> Result<()> {
        let slot = self.stack_slot(base, offset, label)?;
        self.memory.set(TEMPORARY_MEMORY_BLOCK, slot, value);
        Ok(())
    }

    pub(crate) fn sono_gcc_regions_executed(&self) -> u64 {
        self.sono_gcc_regions_executed
    }

    pub(crate) fn sono_gcc_vm_to_native_cut_calls(&self) -> u64 {
        self.sono_gcc_vm_to_native_cut_calls
    }

    pub(crate) fn sono_gcc_overflow_input_regions(&self) -> u64 {
        self.sono_gcc_overflow_input_regions
    }

    pub(crate) fn sono_gcc_region_size_profile(
        &self,
    ) -> (
        [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
        [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
        [u64; crate::sono_gcc::REGION_SIZE_BUCKET_COUNT],
    ) {
        (
            self.sono_gcc_region_size_executions,
            self.sono_gcc_region_size_cut_calls,
            self.sono_gcc_small_region_bypasses,
        )
    }

    pub(crate) fn sono_gcc_cut_operation_counts(&self) -> &HashMap<&'a str, u64> {
        &self.sono_gcc_cut_operation_counts
    }

    pub(crate) fn sono_gcc_profile_times(
        &self,
    ) -> (
        std::time::Duration,
        std::time::Duration,
        std::time::Duration,
    ) {
        (
            self.sono_gcc_region_dispatch_time,
            self.sono_gcc_vm_cut_evaluation_time,
            self.sono_gcc_native_execution_time,
        )
    }

    pub(crate) fn into_callback_output(self, result: Result<f64>) -> WatchVmCallbackOutput {
        let sono_gcc_profile_times = self.sono_gcc_profile_times();
        let sono_gcc_cut_operation_counts = self
            .sono_gcc_cut_operation_counts
            .into_iter()
            .map(|(name, count)| (name.to_owned(), count))
            .collect();
        WatchVmCallbackOutput {
            result,
            memory: self.memory,
            display_list: self.display_list,
            spawn_queue: self.spawn_queue,
            scheduled_effects: self.scheduled_effects,
            scheduled_life_changes: self.scheduled_life_changes,
            scheduled_looped_effects: self.scheduled_looped_effects,
            scheduled_looped_effect_stops: self.scheduled_looped_effect_stops,
            audio_events: self.audio_events,
            destroyed_particle_effects: self.destroyed_particle_effects,
            particle_events: self.particle_events,
            debug_events: self.debug_events,
            compatibility_warnings: self.compatibility_warnings,
            function_counts: self.function_counts,
            skin_checks: self.skin_checks,
            evaluations: self.evaluations,
            function_dispatches: self.profile_function_dispatches,
            sono_gcc_regions_executed: self.sono_gcc_regions_executed,
            sono_gcc_vm_to_native_cut_calls: self.sono_gcc_vm_to_native_cut_calls,
            sono_gcc_overflow_input_regions: self.sono_gcc_overflow_input_regions,
            sono_gcc_region_size_executions: self.sono_gcc_region_size_executions,
            sono_gcc_region_size_cut_calls: self.sono_gcc_region_size_cut_calls,
            sono_gcc_small_region_bypasses: self.sono_gcc_small_region_bypasses,
            sono_gcc_cut_operation_counts,
            sono_gcc_profile_times,
        }
    }

    /// Capture a bounded VM trace from the start of the next execution.
    /// Intended for small, targeted diagnostic calls and tests.
    pub fn enable_diagnostics(&mut self, capacity: usize) -> Result<()> {
        self.enable_diagnostics_after(capacity, 0)
    }

    /// Capture only the tail of a potentially expensive execution. The
    /// evaluation cap and VM operation semantics remain unchanged.
    pub fn enable_limit_diagnostics(&mut self, capacity: usize) -> Result<()> {
        self.enable_diagnostics_after(capacity, self.max_evaluations.saturating_sub(16_384))
    }

    pub(crate) fn set_evaluation_limit(&mut self, limit: usize) {
        self.max_evaluations = limit.max(1);
    }

    fn enable_diagnostics_after(
        &mut self,
        capacity: usize,
        capture_after_evaluation: usize,
    ) -> Result<()> {
        if !(1..=4096).contains(&capacity) {
            bail!("diagnostic event capacity must be in 1..=4096");
        }
        self.diagnostics = Some(VmDiagnostics {
            capacity,
            capture_after_evaluation,
            events: VecDeque::with_capacity(capacity),
        });
        Ok(())
    }

    /// Return bounded diagnostics for an enabled VM, including runtime time
    /// values and the most recent node, loop, and memory events.
    pub fn diagnostic_report(&self) -> Option<String> {
        let diagnostics = self.diagnostics.as_ref()?;
        let current_time = self.memory_get(RUNTIME_UPDATE_BLOCK, 0);
        let delta_time = self.memory_get(RUNTIME_UPDATE_BLOCK, 1);
        let mut report = format!(
            "Watch VM diagnostic: evaluations={}, time={}, deltaTime={}, timescale={}",
            self.evaluations, current_time, delta_time, self.context.timescale
        );
        if !self.loop_trace.is_empty() {
            let active = self
                .loop_trace
                .iter()
                .filter_map(|frame| {
                    let body = self
                        .nodes
                        .get(frame.node)
                        .and_then(|node| node.args.get(frame.branch))
                        .and_then(serde_json::Value::as_u64);
                    body.map(|body| {
                        format!(
                            "node={} iteration={} branch={} body_node={body}",
                            frame.node, frame.iteration, frame.branch
                        )
                    })
                })
                .collect::<Vec<_>>();
            if !active.is_empty() {
                report.push_str(&format!("\nActive loop fingerprint: {}", active.join("; ")));
            }
        }
        if diagnostics.events.is_empty() {
            report.push_str("\n(no events captured before execution stopped)");
        } else {
            let mut loop_branches = BTreeMap::<usize, BTreeSet<(usize, usize)>>::new();
            let mut memory_slots = BTreeMap::<i64, BTreeSet<usize>>::new();
            for event in &diagnostics.events {
                if let Some(rest) = event.split("JumpLoop node=").nth(1) {
                    let mut fields = rest.split_whitespace();
                    let node = fields.next().and_then(|v| v.parse::<usize>().ok());
                    let branch = rest
                        .split("selected_branch=")
                        .nth(1)
                        .and_then(|v| v.split_whitespace().next())
                        .and_then(|v| v.parse::<usize>().ok());
                    let body = rest
                        .split("branch_node=")
                        .nth(1)
                        .and_then(|v| v.split_whitespace().next())
                        .and_then(|v| v.parse::<usize>().ok());
                    if let (Some(node), Some(branch), Some(body)) = (node, branch, body) {
                        loop_branches
                            .entry(node)
                            .or_default()
                            .insert((branch, body));
                    }
                }
                if let (Some(block), Some(slot)) = (
                    event
                        .split(" block=")
                        .nth(1)
                        .and_then(|v| v.split_whitespace().next())
                        .and_then(|v| v.parse::<i64>().ok()),
                    event
                        .split(" index=")
                        .nth(1)
                        .and_then(|v| v.split_whitespace().next())
                        .and_then(|v| v.parse::<usize>().ok()),
                ) {
                    memory_slots.entry(block).or_default().insert(slot);
                }
            }
            if !loop_branches.is_empty() {
                let summaries = loop_branches
                    .iter()
                    .map(|(node, branches)| {
                        let branches = branches
                            .iter()
                            .map(|(branch, body)| format!("{branch}->{body}"))
                            .collect::<Vec<_>>()
                            .join(",");
                        format!("JumpLoop {node} branches [{branches}]")
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                report.push_str(&format!("\nLoop fingerprint in trace window: {summaries}"));
            }
            if !memory_slots.is_empty() {
                let accesses = memory_slots
                    .iter()
                    .map(|(block, slots)| {
                        format!(
                            "{block}=[{}]",
                            slots
                                .iter()
                                .map(usize::to_string)
                                .collect::<Vec<_>>()
                                .join(",")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                report.push_str(&format!(
                    "\nMemory block/index pairs in trace window: {accesses}"
                ));
            }
            report.push_str(&format!(
                "\nlast {} VM events (bounded capacity {}) :",
                diagnostics.events.len(),
                diagnostics.capacity
            ));
            for event in &diagnostics.events {
                report.push_str("\n  ");
                report.push_str(event);
            }
        }
        Some(report)
    }

    fn record_diagnostic(&mut self, message: impl FnOnce() -> String) {
        let Some(diagnostics) = self.diagnostics.as_mut() else {
            return;
        };
        if self.evaluations < diagnostics.capture_after_evaluation {
            return;
        }
        if diagnostics.events.len() == diagnostics.capacity {
            diagnostics.events.pop_front();
        }
        let loops = self
            .loop_trace
            .iter()
            .map(|frame| format!("{}#{}:branch{}", frame.node, frame.iteration, frame.branch))
            .collect::<Vec<_>>()
            .join("/");
        let loop_context = if loops.is_empty() {
            String::new()
        } else {
            format!(" loop={loops}")
        };
        diagnostics.events.push_back(format!(
            "eval={}{} {}",
            self.evaluations,
            loop_context,
            message()
        ));
    }

    pub fn execute(&mut self, entry: usize) -> Result<f64> {
        self.evaluations = 0;
        self.depth = 0;
        self.break_signal = None;
        if let Some(graph) = self.compiled_graph {
            if self.context.execution_trace.is_none()
                && self.diagnostics.is_none()
                && !self.trace_draws
                && !self.capture_draw_argument_values
                && !self.collect_accounting
            {
                let eda_arc = (!self.context.entity_data_array_writable)
                    .then(|| Arc::clone(&self.context.entity_data_array));
                let esma_arc = (!matches!(self.context.lifecycle_stage, Some(0 | 5)))
                    .then(|| Arc::clone(&self.context.entity_shared_memory_array));
                let eia_arc = Arc::clone(&self.context.entity_info_array);
                let bg_arc = (!matches!(self.context.lifecycle_stage, Some(0 | 5)))
                    .then(|| Arc::clone(&self.context.runtime_background));
                let eda_guard = eda_arc.as_ref().and_then(|arc| arc.read().ok());
                let esma_guard = esma_arc.as_ref().and_then(|arc| arc.read().ok());
                let eia_guard = eia_arc.read().ok();
                let bg_guard = bg_arc.as_ref().and_then(|arc| arc.read().ok());
                let refs = FastReadRefs {
                    entity_data_array: eda_guard.as_deref().map(Vec::as_slice),
                    entity_shared_memory_array: esma_guard.as_deref().map(Vec::as_slice),
                    entity_info_array: eia_guard.as_deref().map(Vec::as_slice),
                    runtime_background: bg_guard.as_deref(),
                };
                #[cfg(windows)]
                if let Some(cb) = self
                    .sono_gcc_program
                    .as_deref()
                    .and_then(|p| p.callback(entry))
                {
                    return self.execute_sono_gcc_callback(cb, graph, refs);
                }
                return self.eval_compiled(graph, entry, refs);
            }
        }
        let result = self.eval(entry);
        if self.collect_accounting {
            for touched in &self.sono_gcc_touched_functions[..self.sono_gcc_touched_function_count]
            {
                let index = usize::from(*touched);
                let count = self.sono_gcc_function_counts[index];
                let name = crate::sono_gcc::native_function_name(index);
                *self.function_counts.entry(name.to_owned()).or_default() += count;
                self.sono_gcc_function_counts[index] = 0;
            }
            self.sono_gcc_touched_function_count = 0;
        }
        result
    }

    pub fn evaluation_count(&self) -> usize {
        self.evaluations
    }

    fn eval(&mut self, index: usize) -> Result<f64> {
        if let Some(result) = self.try_sono_gcc_region(index) {
            return result.map(watch_single);
        }
        self.evaluations += 1;
        if self.evaluations > self.max_evaluations {
            bail!("Watch execution exceeded the evaluation limit");
        }
        if self.depth >= MAX_CALL_DEPTH {
            bail!("Watch execution exceeded the recursion limit at node {index}");
        }
        let node = self
            .nodes
            .get(index)
            .with_context(|| format!("Watch node index {index} is out of bounds"))?;
        if let Some(value) = node
            .value
            .as_ref()
            .and_then(serde_json::Value::as_f64)
            .map(watch_single)
        {
            if self.capture_draw_argument_values {
                self.draw_argument_values.insert(index, value);
                self.draw_argument_value_texts
                    .insert(index, trace_value(value));
            }
            if self.context.execution_trace.is_some() {
                self.record_execution_trace(
                    index,
                    "Constant",
                    "evaluation",
                    serde_json::json!({"children":[],"arguments":[],"result":trace_value(value)}),
                );
            }
            return Ok(value);
        }
        let function = node.func.as_deref().with_context(|| {
            format!("Watch node {index} has neither a numeric value nor a function")
        })?;
        self.record_diagnostic(|| format!("node={index} function={function}"));
        if self.context.execution_trace.is_some() {
            self.execution_trace_frames
                .push((index, vec![None; node.args.len()]));
        }
        self.depth += 1;
        let particle_event_count = self.particle_events.len();
        let result = self.eval_function(index, function).map(watch_single);
        self.depth -= 1;
        if self.context.execution_trace.is_some() {
            let (_, arguments) = self.execution_trace_frames.pop().unwrap();
            let kind = if matches!(
                function,
                "Play"
                    | "PlayScheduled"
                    | "PlayLooped"
                    | "PlayLoopedScheduled"
                    | "StopLooped"
                    | "StopLoopedScheduled"
            ) {
                "audio"
            } else if function == "AddLifeScheduled" {
                "life"
            } else if matches!(
                function,
                "SpawnParticleEffect" | "MoveParticleEffect" | "DestroyParticleEffect"
            ) {
                "particle_host"
            } else {
                "evaluation"
            };
            let mut data = serde_json::json!({"children": self.nodes[index].args, "arguments": arguments,
                "result": result.as_ref().ok().map(|v| trace_value(*v)), "error":result.as_ref().err().map(|e| e.to_string())});
            if kind == "audio" && result.is_ok() {
                data["event"] = match function {
                    "PlayScheduled" => serde_json::to_value(self.scheduled_effects.last())?,
                    "PlayLoopedScheduled" => {
                        serde_json::to_value(self.scheduled_looped_effects.last())?
                    }
                    "StopLoopedScheduled" => {
                        serde_json::to_value(self.scheduled_looped_effect_stops.last())?
                    }
                    _ => serde_json::to_value(self.audio_events.last())?,
                };
            }
            if kind == "life" && result.is_ok() {
                data["event"] = serde_json::to_value(self.scheduled_life_changes.last())?;
            }
            if kind == "particle_host" && result.is_ok() {
                data["event"] = if self.particle_events.len() > particle_event_count {
                    serde_json::to_value(self.particle_events.last())?
                } else {
                    serde_json::Value::Null
                };
            }
            self.record_execution_trace(index, function, kind, data);
        }
        let result =
            result.with_context(|| format!("executing Watch function {function} at node {index}"));
        if self.capture_draw_argument_values {
            if let Ok(value) = result.as_ref() {
                self.draw_argument_values.insert(index, *value);
                self.draw_argument_value_texts
                    .insert(index, trace_value(*value));
            }
        }
        result
    }

    fn try_sono_gcc_region(&mut self, index: usize) -> Option<Result<f64>> {
        if self.context.execution_trace.is_some()
            || self.diagnostics.is_some()
            || self.trace_draws
            || self.capture_draw_argument_values
        {
            return None;
        }
        let dispatch_started = self.profiling.then(std::time::Instant::now);
        // SAFETY: `self.sono_gcc_program` is never mutated or dropped while evaluating
        // a Watch callback; only `set_sono_gcc_program` writes it outside execution.
        let program_ptr = Arc::as_ptr(self.sono_gcc_program.as_ref()?);
        let region = unsafe { &*program_ptr }.region_ref(index)?;
        if region.compiled_nodes.len() < crate::sono_gcc::MIN_NATIVE_REGION_NODES {
            if self.profiling {
                self.sono_gcc_small_region_bypasses[region.size_bucket()] += 1;
            }
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return None;
        }
        let base_depth = self.depth;
        if self
            .evaluations
            .checked_add(region.metrics.evaluations)
            .is_none_or(|total| total > self.max_evaluations)
            || base_depth.saturating_add(region.metrics.max_depth) >= MAX_CALL_DEPTH
        {
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return None;
        }

        let mut inline_inputs = [0.0_f64; crate::sono_gcc::INLINE_REGION_INPUTS];
        let mut overflow_inputs = Vec::new();
        let inputs: &mut [f64] = if region.cut_nodes.len() <= inline_inputs.len() {
            &mut inline_inputs[..region.cut_nodes.len()]
        } else {
            self.sono_gcc_overflow_input_regions += 1;
            overflow_inputs.resize(region.cut_nodes.len(), 0.0);
            &mut overflow_inputs
        };
        let cut_started = self.profiling.then(std::time::Instant::now);
        let mut cut_error = None;
        for ((&node, &relative_depth), value) in region
            .cut_nodes
            .iter()
            .zip(&region.cut_depths)
            .zip(inputs.iter_mut())
        {
            self.sono_gcc_vm_to_native_cut_calls += 1;
            if self.profiling {
                if let Some(operation) = self.nodes.get(node).and_then(|node| node.func.as_deref())
                {
                    *self
                        .sono_gcc_cut_operation_counts
                        .entry(operation)
                        .or_default() += 1;
                }
            }
            self.depth = base_depth + relative_depth;
            let result = self.eval(node);
            self.depth = base_depth;
            match result {
                Ok(result) => *value = result,
                Err(error) => {
                    cut_error = Some(error);
                    break;
                }
            }
        }
        if let Some(started) = cut_started {
            self.sono_gcc_vm_cut_evaluation_time += started.elapsed();
        }
        if let Some(error) = cut_error {
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return Some(Err(error));
        }

        self.evaluations += region.metrics.compiled_evaluations;
        if self.profiling {
            self.profile_function_dispatches += region.function_dispatch_count;
        }
        if self.collect_accounting {
            for &(operation, count) in &region.function_counts {
                let index = usize::from(operation);
                if self.sono_gcc_function_counts[index] == 0 {
                    self.sono_gcc_touched_functions[self.sono_gcc_touched_function_count] =
                        operation;
                    self.sono_gcc_touched_function_count += 1;
                }
                self.sono_gcc_function_counts[index] += count;
            }
        }
        self.sono_gcc_regions_executed += 1;
        if self.profiling {
            let bucket = region.size_bucket();
            self.sono_gcc_region_size_executions[bucket] += 1;
            self.sono_gcc_region_size_cut_calls[bucket] += region.cut_nodes.len() as u64;
        }
        let native_started = self.profiling.then(std::time::Instant::now);
        let result = region.run(inputs);
        if let Some(started) = native_started {
            self.sono_gcc_native_execution_time += started.elapsed();
        }
        if let Some(started) = dispatch_started {
            self.sono_gcc_region_dispatch_time += started.elapsed();
        }
        Some(Ok(result))
    }

    fn arg(&mut self, node_index: usize, arg_index: usize) -> Result<f64> {
        let index = self
            .nodes
            .get(node_index)
            .and_then(|n| n.args.get(arg_index))
            .with_context(|| format!("missing argument {arg_index} at node {node_index}"))?;
        let index = index.as_u64().with_context(|| {
            format!("argument {arg_index} of node {node_index} is not a node index")
        })? as usize;
        let value = self.eval(index)?;
        if let Some((_, arguments)) = self.execution_trace_frames.last_mut() {
            if let Some(argument) = arguments.get_mut(arg_index) {
                *argument = Some(trace_value(value));
            }
        }
        Ok(value)
    }

    fn finish_execution_block(&mut self, depth: usize, result: Result<f64>) -> Result<f64> {
        match result {
            Err(error) if is_break_unwind(&error) => match self.break_signal {
                Some((target, value)) if target == depth => {
                    self.break_signal = None;
                    Ok(value)
                }
                _ => Err(error),
            },
            result => result,
        }
    }

    fn record_execution_trace(
        &self,
        node: usize,
        operation: &str,
        kind: &str,
        data: serde_json::Value,
    ) {
        if let Some(trace) = &self.context.execution_trace {
            let loops = self
                .loop_trace
                .iter()
                .map(|f| (f.node, f.iteration, f.branch))
                .collect::<Vec<_>>();
            if let Ok(mut trace) = trace.lock() {
                trace.record(&self.context, node, operation, kind, &loops, data);
            }
        }
    }

    fn memory_get(&self, block: i64, slot: usize) -> f64 {
        let value = self.memory_get_untraced(block, slot);
        if let Some((node, _)) = self.execution_trace_frames.last() {
            self.record_execution_trace(
                *node,
                self.nodes[*node].func.as_deref().unwrap_or("?"),
                "memory_read",
                serde_json::json!({"block":block,"index":slot,"value":trace_value(value)}),
            );
        }
        value
    }

    fn memory_get_untraced(&self, block: i64, slot: usize) -> f64 {
        if self.temp_fast_enabled
            && block == TEMPORARY_MEMORY_BLOCK
            && slot < TEMPORARY_MEMORY_SLOTS
        {
            return self.temp_fast.get(slot).copied().unwrap_or(0.0);
        }
        if block == 1004 {
            self.context
                .runtime_background
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else if block == ENGINE_ROM_BLOCK {
            self.context.engine_rom.get(slot).copied().unwrap_or(0.0)
        } else if block == ENTITY_DATA_ARRAY_BLOCK {
            self.context
                .entity_data_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else if block == 4000 {
            if self
                .context
                .entity_memory_length
                .is_some_and(|length| slot >= length)
            {
                0.0
            } else {
                self.memory.get(block, slot)
            }
        } else if block == 4001 {
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            self.context
                .entity_id
                .filter(|_| self.context.has_entity_data && slot < length)
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
                .and_then(|index| {
                    self.context
                        .entity_data_array
                        .read()
                        .ok()
                        .and_then(|values| values.get(index).copied())
                })
                .unwrap_or(0.0)
        } else if block == 4002 {
            let length = self
                .context
                .entity_shared_memory_length
                .unwrap_or(LEGACY_ENTITY_SHARED_MEMORY_LENGTH);
            self.context
                .entity_id
                .filter(|_| self.context.has_entity_shared_memory && slot < length)
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
                .and_then(|index| {
                    self.context
                        .entity_shared_memory_array
                        .read()
                        .ok()
                        .and_then(|values| values.get(index).copied())
                })
                .unwrap_or(0.0)
        } else if block == ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            self.context
                .entity_shared_memory_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else if block == ENTITY_INFO_ARRAY_BLOCK {
            self.context
                .entity_info_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else if block == 4003 {
            self.context
                .entity_info
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0)
        } else {
            self.memory.get(block, slot)
        }
    }

    /// Resolve the address used by the documented pointed memory operations.
    /// `GetPointed(id, index, offset)` is specified as
    /// `Get(Get(id, index), Get(id, index + 1) + offset)`; pointed writes use
    /// the same two-cell pointer representation before applying Set.
    fn pointed_base_values(&self, block_value: f64, index_value: f64) -> (f64, f64) {
        // Read the documented nested-Get pointer pair separately from offset
        // evaluation so callers can preserve the expansion's argument order.
        pointed_values(block_value, index_value, 0.0, |block, slot| {
            self.memory_get(block, slot)
        })
    }

    fn pointed_location_from_base(
        &self,
        pointed_block_value: f64,
        target_index_base: f64,
        offset: f64,
        writing: bool,
    ) -> Result<Option<(i64, usize)>> {
        let target_index_value = target_index_base + offset;
        if writing {
            let target_block = integer(pointed_block_value, "block id")?;
            Ok(watch_memory_index(target_block, target_index_value)?
                .map(|target_index| (target_block, target_index)))
        } else {
            let target_block = integer(pointed_block_value, "block id").ok();
            let target_index = index_of(target_index_value).ok();
            Ok(target_block.zip(target_index))
        }
    }

    fn pointed_location_values(
        &self,
        block_value: f64,
        index_value: f64,
        offset: f64,
        writing: bool,
    ) -> Result<Option<(i64, usize)>> {
        let (pointed_block_value, target_index_base) =
            self.pointed_base_values(block_value, index_value);
        self.pointed_location_from_base(pointed_block_value, target_index_base, offset, writing)
    }

    fn allocate_looped_effect_id(&self) -> Result<i64> {
        self.context
            .next_looped_effect_id
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                // VM numeric values are f64, so every issued handle remains
                // exactly representable as well as within i64 range.
                (next <= 9_007_199_254_740_991)
                    .then(|| next.checked_add(1))
                    .flatten()
            })
            .map_err(|_| anyhow::anyhow!("looped effect instance ID space exhausted"))
    }

    fn memory_set(&mut self, block: i64, slot: usize, value: f64, node: usize) -> Result<()> {
        if self.context.execution_trace.is_none() {
            return self.memory_set_untraced(block, slot, value, node);
        }
        let old = self.memory_get_untraced(block, slot);
        let result = self.memory_set_untraced(block, slot, value, node);
        self.record_execution_trace(node, self.nodes[node].func.as_deref().unwrap_or("?"), "memory_write",
            serde_json::json!({"block":block,"index":slot,"old":trace_value(old),"value":trace_value(value),"committed":result.is_ok(),"error":result.as_ref().err().map(|e|e.to_string())}));
        result
    }

    fn memory_set_untraced(
        &mut self,
        block: i64,
        slot: usize,
        value: f64,
        node: usize,
    ) -> Result<()> {
        let value = watch_single(value);
        // Enforce the official Watch write-access table before modifying the
        // memory overlay. Verified against Sonolus v1.1.5 ARM64
        // `Instructions.Set.Execute` (`0x2d8a5b8`) and
        // `LevelWatchContext.GetBlockWritableRange` (`0x253ab70`): when the
        // writable range is 0 (denied), the write is silently skipped and the
        // caller still returns the assigned/computed value.
        if watch_block_write_allowed(block, self.context.lifecycle_stage) == Some(false) {
            return Ok(());
        }
        if block == 4000
            && self
                .context
                .entity_memory_length
                .is_some_and(|length| slot >= length)
        {
            return Ok(());
        }
        if block == RUNTIME_SKIN_TRANSFORM_BLOCK {
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Runtime Skin Transform is read-only in this lifecycle stage");
            }
            if slot >= 16 {
                bail!("Runtime Skin Transform index {slot} exceeds 15");
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == RUNTIME_PARTICLE_TRANSFORM_BLOCK {
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Runtime Particle Transform is read-only in this lifecycle stage");
            }
            if slot >= 16 {
                bail!("Runtime Particle Transform index {slot} exceeds 15");
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 1007 {
            if self.context.lifecycle_stage != Some(0) {
                bail!("Runtime UI Configuration is read-only outside preprocessing");
            }
            if slot >= 10 {
                bail!("Runtime UI Configuration index {slot} exceeds 9");
            }
            self.memory.set(block, slot, value);
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 1004 {
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Runtime Background is read-only in this lifecycle stage");
            }
            let mut values = self
                .context
                .runtime_background
                .write()
                .map_err(|_| anyhow::anyhow!("Runtime Background lock was poisoned"))?;
            let target = values
                .get_mut(slot)
                .with_context(|| format!("Runtime Background index {slot} exceeds 7"))?;
            *target = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == ENGINE_ROM_BLOCK {
            bail!("Engine Rom block is read-only");
        }
        if block == ENTITY_DATA_ARRAY_BLOCK {
            if !self.context.entity_data_array_writable {
                bail!("Entity Data Array block is read-only outside preprocessing");
            }
            let mut values = self
                .context
                .entity_data_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Data Array lock was poisoned"))?;
            if slot >= values.len() {
                bail!(
                    "Entity Data Array index {slot} is outside {} values",
                    values.len()
                );
            }
            values[slot] = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Entity Shared Memory Array is read-only in this lifecycle stage");
            }
            let mut values = self
                .context
                .entity_shared_memory_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Shared Memory Array lock was poisoned"))?;
            if slot >= values.len() {
                bail!(
                    "Entity Shared Memory Array index {slot} is outside {} values",
                    values.len()
                );
            }
            values[slot] = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 4001 {
            if self.context.lifecycle_stage != Some(0) {
                bail!("Entity Data is read-only outside preprocessing");
            }
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            if !self.context.has_entity_data || slot >= length {
                return Ok(());
            }
            let Some(index) = self
                .context
                .entity_id
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
            else {
                return Ok(());
            };
            let mut values = self
                .context
                .entity_data_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Data Array lock was poisoned"))?;
            let Some(target) = values.get_mut(index) else {
                return Ok(());
            };
            *target = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == 4002 {
            if !matches!(self.context.lifecycle_stage, Some(0 | 5)) {
                bail!("Entity Shared Memory is read-only in this lifecycle stage");
            }
            let length = self
                .context
                .entity_shared_memory_length
                .unwrap_or(LEGACY_ENTITY_SHARED_MEMORY_LENGTH);
            if !self.context.has_entity_shared_memory || slot >= length {
                return Ok(());
            }
            let Some(index) = self
                .context
                .entity_id
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
            else {
                return Ok(());
            };
            let mut values = self
                .context
                .entity_shared_memory_array
                .write()
                .map_err(|_| anyhow::anyhow!("Entity Shared Memory Array lock was poisoned"))?;
            let Some(target) = values.get_mut(index) else {
                return Ok(());
            };
            *target = value;
            if self.capture_draw_argument_values {
                self.last_memory_writes.insert((block, slot), (node, value));
            }
            return Ok(());
        }
        if block == ENTITY_INFO_ARRAY_BLOCK || block == 4003 {
            return Ok(());
        }
        if self.temp_fast_enabled
            && block == TEMPORARY_MEMORY_BLOCK
            && slot < TEMPORARY_MEMORY_SLOTS
        {
            if slot >= self.temp_fast.len() {
                let new_len = (slot + 1)
                    .next_power_of_two()
                    .clamp(64, TEMPORARY_MEMORY_SLOTS);
                self.temp_fast.resize(new_len, 0.0);
            }
            self.temp_fast[slot] = value;
            if slot + 1 > self.temp_high_water {
                self.temp_high_water = slot + 1;
            }
            return Ok(());
        }
        self.memory.set(block, slot, value);
        if self.capture_draw_argument_values && block != 10000 {
            let operation = self
                .draw_memory_operations
                .iter()
                .rev()
                .find(|operation| operation.node == node)
                .cloned();
            let (expression_values, expression_reads) = if block == 2000 {
                self.trace_memory_write_expression(node)
            } else {
                (BTreeMap::new(), Vec::new())
            };
            if let Ok(mut origins) = self.context.memory_write_origins.write() {
                origins.insert(
                    memory_origin_key(self.context.entity_id, block, slot),
                    MemoryWriteOrigin {
                        node,
                        entity_id: self.context.entity_id,
                        archetype: self.context.entity_archetype.clone(),
                        callback: self.context.callback_name.clone(),
                        callback_node: self.context.callback_node,
                        value: trace_value(value),
                        operation,
                        expression_values,
                        expression_reads,
                    },
                );
            }
        }
        if self.capture_draw_argument_values {
            self.last_memory_writes.insert((block, slot), (node, value));
        }
        Ok(())
    }

    fn trace_memory_write_expression(
        &self,
        writer_node: usize,
    ) -> (BTreeMap<usize, String>, Vec<MemoryReadTrace>) {
        let Some(root) = self
            .nodes
            .get(writer_node)
            .and_then(|node| node.args.last())
            .and_then(serde_json::Value::as_u64)
            .map(|node| node as usize)
        else {
            return (BTreeMap::new(), Vec::new());
        };
        let mut pending = vec![root];
        let mut seen = BTreeSet::new();
        let mut values = BTreeMap::new();
        let mut reads = BTreeMap::<usize, MemoryReadTrace>::new();
        while let Some(index) = pending.pop() {
            if !seen.insert(index) {
                continue;
            }
            if let Some(value) = self.draw_argument_value_texts.get(&index) {
                values.insert(index, value.clone());
            }
            if let Some(read) = self
                .draw_memory_reads
                .iter()
                .rev()
                .find(|read| read.node == index)
            {
                reads.insert(index, read.clone());
            }
            if let Some(node) = self.nodes.get(index) {
                pending.extend(
                    node.args
                        .iter()
                        .filter_map(serde_json::Value::as_u64)
                        .map(|node| node as usize),
                );
            }
        }
        (values, reads.into_values().collect())
    }

    fn all_args(&mut self, node_index: usize) -> Result<Vec<f64>> {
        let count = self
            .nodes
            .get(node_index)
            .with_context(|| format!("Watch node index {node_index} is out of bounds"))?
            .args
            .len();
        (0..count)
            .map(|index| self.arg(node_index, index))
            .collect()
    }

    fn eval_function(&mut self, index: usize, name: &str) -> Result<f64> {
        if self.profiling {
            self.profile_function_dispatches += 1;
        }
        if self.collect_accounting {
            *self.function_counts.entry(name.to_owned()).or_default() += 1;
        }
        let count = self.nodes[index].args.len();
        let unary = |this: &mut Self| -> Result<f64> { this.arg(index, 0) };
        let fixed_unary = |this: &mut Self| -> Result<f64> {
            if count != 1 {
                bail!("{name} requires exactly one argument");
            }
            this.arg(index, 0)
        };
        let binary = |this: &mut Self| -> Result<(f64, f64)> {
            if count != 2 {
                bail!("{name} requires exactly two arguments");
            }
            Ok((this.arg(index, 0)?, this.arg(index, 1)?))
        };
        match name {
            "DebugLog" => {
                if count != 1 {
                    bail!("DebugLog requires exactly one value");
                }
                let value = unary(self)?;
                self.debug_events.push(DebugEvent::Log {
                    value,
                    value_text: DebugEvent::display_value(value),
                    entity_id: self.context.entity_id,
                    archetype: self.context.entity_archetype.clone(),
                    callback: self.context.callback_name.clone(),
                    callback_node: self.context.callback_node,
                    node: index,
                });
                Ok(0.0)
            }
            "DebugPause" => {
                if count != 0 {
                    bail!("DebugPause does not take arguments");
                }
                self.debug_events.push(DebugEvent::Pause {
                    entity_id: self.context.entity_id,
                    archetype: self.context.entity_archetype.clone(),
                    callback: self.context.callback_name.clone(),
                    callback_node: self.context.callback_node,
                    node: index,
                });
                Ok(0.0)
            }
            "Execute" => {
                let mut result = 0.0;
                for arg in 0..count {
                    result = self.arg(index, arg)?;
                    if self.break_signal.is_some() {
                        break;
                    }
                }
                Ok(result)
            }
            "Execute0" => {
                for arg in 0..count {
                    self.arg(index, arg)?;
                }
                Ok(0.0)
            }
            "If" => {
                if count != 3 {
                    bail!("If requires exactly three arguments");
                }
                let test = unary(self)?;
                let selected = if test == 0.0 { 2 } else { 1 };
                self.record_diagnostic(|| {
                    format!("If node={index} condition={test} selected_argument={selected}")
                });
                self.arg(index, selected)
            }
            "HasSkinSprite" | "HasEffectClip" | "HasParticleEffect" => {
                if count != 1 {
                    bail!("{name} requires exactly one argument, got {count}");
                }
                let resource = integer(self.arg(index, 0)?, "resource id")?;
                let exists = match name {
                    "HasSkinSprite" => u32::try_from(resource)
                        .is_ok_and(|id| self.context.skin_sprites.contains(&id)),
                    "HasEffectClip" => u32::try_from(resource)
                        .is_ok_and(|id| self.context.effect_clips.contains(&id)),
                    _ => u32::try_from(resource)
                        .is_ok_and(|id| self.context.particle_effects.contains(&id)),
                };
                if name == "HasSkinSprite" {
                    if self.collect_accounting {
                        self.skin_checks.push((resource, exists));
                    }
                }
                Ok(truth(exists))
            }
            "TimeToTimeScale" => {
                let time = fixed_unary(self)?;
                self.context.time_to_timescale(time)
            }
            "TimeToScaledTime" => {
                let time = fixed_unary(self)?;
                self.context.scaled_time(time)
            }
            "TimeToStartingTime" => {
                let time = fixed_unary(self)?;
                self.context.time_to_starting_time(time)
            }
            "TimeToStartingScaledTime" => {
                let time = fixed_unary(self)?;
                self.context.time_to_starting_scaled_time(time)
            }
            "BeatToTime" => {
                let beat = fixed_unary(self)?;
                self.context.beat_to_time(beat)
            }
            "BeatToStartingTime" => {
                let beat = fixed_unary(self)?;
                self.context.beat_to_starting_time(beat)
            }
            "BeatToStartingBeat" => {
                let beat = fixed_unary(self)?;
                self.context.beat_to_starting_beat(beat)
            }
            "BeatToBPM" => {
                let beat = fixed_unary(self)?;
                self.context.bpm_at_beat(beat)
            }
            "Random" => {
                self.note_approximate_operation(name)?;
                if count != 2 {
                    bail!("Random requires exactly two arguments, got {count}");
                }
                let min = self.arg(index, 0)?;
                let max = self.arg(index, 1)?;
                if !min.is_finite() || !max.is_finite() || min > max {
                    bail!("Random bounds must be finite and ordered, got [{min}, {max}]");
                }
                if min == max {
                    return Ok(min);
                }
                let unit =
                    f32::from_bits(0x3f80_0000 | (self.next_unity_random_u32() >> 9)) - 1.0_f32;
                let min_f = min as f32;
                let max_f = max as f32;
                Ok(f64::from((max_f - min_f) * unit + min_f).clamp(min, max))
            }
            "RandomInteger" => {
                self.note_approximate_operation(name)?;
                if count != 2 {
                    bail!("RandomInteger requires exactly two arguments, got {count}");
                }
                let min = random_integer_bound(self.arg(index, 0)?);
                let max = random_integer_bound(self.arg(index, 1)?);
                // Sonolus v1.1.5 LevelWatchContext.GetRandomInteger (0x253a234):
                // uint range = (uint)(max - min);
                // uint offset = (uint)(((ulong)state * (ulong)range) >> 32);
                // return min + (int)offset;  (wrapping i32, cast via SCVTF S0, W0)
                let range = (max as u32).wrapping_sub(min as u32);
                let sample = self.next_unity_random_u32();
                let offset = ((u64::from(sample) * u64::from(range)) >> 32) as u32;
                Ok(f64::from(min.wrapping_add(offset as i32) as f32))
            }
            "StreamHas" | "StreamGetValue" | "StreamGetPreviousKey" | "StreamGetNextKey" => {
                if count != 2 {
                    bail!("{name} requires exactly two arguments, got {count}");
                }
                let stream = integer(self.arg(index, 0)?, "stream id")?;
                let time = self.arg(index, 1)?;
                let streams = self
                    .context
                    .streams
                    .read()
                    .map_err(|_| anyhow::anyhow!("Watch stream state lock was poisoned"))?;
                let key = streams.get(&(stream, 0));
                match name {
                    "StreamHas" => {
                        Ok(truth(key.is_some_and(|events| {
                            events.iter().any(|(t, _)| *t == time)
                        })))
                    }
                    "StreamGetValue" => {
                        Ok(stream_value(key.map(Vec::as_slice).unwrap_or(&[]), time))
                    }
                    "StreamGetPreviousKey" => Ok(key
                        .and_then(|events| events.iter().rev().find(|(t, _)| *t < time))
                        .map(|(t, _)| *t)
                        .unwrap_or(time)),
                    _ => Ok(key
                        .and_then(|events| events.iter().find(|(t, _)| *t > time))
                        .map(|(t, _)| *t)
                        .unwrap_or(time)),
                }
            }
            "StreamSet" => {
                // Sonolus v1.1.5 LevelWatchContext.StreamSet (LevelWatchContext.txt:8577)
                // is a no-op; Instructions.StreamSet.Interpret evaluates all
                // three operands and returns without mutating Watch streams.
                if count != 3 {
                    bail!("StreamSet requires exactly three arguments, got {count}");
                }
                let _id = self.arg(index, 0)?;
                let _key = self.arg(index, 1)?;
                let _value = self.arg(index, 2)?;
                Ok(0.0)
            }
            "ExportValue" => {
                // Sonolus v1.1.5 LevelWatchContext.ExportValue is a no-op; the
                // compiled instruction evaluates both operands and pushes 0.
                if count != 2 {
                    bail!("ExportValue requires exactly two arguments, got {count}");
                }
                let _index = self.arg(index, 0)?;
                let _value = self.arg(index, 1)?;
                Ok(0.0)
            }
            "StackInit" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackInit does not take arguments, got {count}");
                }
                self.set_stack_pointer(-1);
                self.set_stack_frame_pointer(-1);
                Ok(0.0)
            }
            "StackEnter" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackEnter requires exactly one size argument, got {count}");
                }
                let size = stack_integer(self.arg(index, 0)?);
                let pointer = self.stack_pointer();
                let next_frame_pointer = pointer.wrapping_add(1);
                self.set_stack_pointer(next_frame_pointer);
                let previous_frame_pointer = self.stack_frame_pointer();
                self.stack_write(
                    next_frame_pointer,
                    0.0,
                    previous_frame_pointer as f64,
                    "stack frame",
                )?;
                self.set_stack_frame_pointer(next_frame_pointer);
                self.set_stack_pointer(next_frame_pointer.wrapping_add(size));
                Ok(0.0)
            }
            "StackLeave" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackLeave does not take arguments, got {count}");
                }
                let frame_pointer = self.stack_frame_pointer();
                self.set_stack_pointer(frame_pointer);
                let previous_frame_pointer =
                    stack_integer(self.stack_read(frame_pointer, 0.0, "stack frame")?);
                self.set_stack_frame_pointer(previous_frame_pointer);
                self.set_stack_pointer(frame_pointer.wrapping_sub(1));
                Ok(0.0)
            }
            "StackGrow" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackGrow requires exactly one size argument, got {count}");
                }
                let size = stack_integer(self.arg(index, 0)?);
                let pointer = self.stack_pointer().wrapping_add(size);
                self.set_stack_pointer(pointer);
                Ok(pointer as f64)
            }
            "StackPush" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackPush requires exactly one value argument, got {count}");
                }
                let value = self.arg(index, 0)?;
                let pointer = self.stack_pointer().wrapping_add(1);
                self.set_stack_pointer(pointer);
                self.stack_write(pointer, 0.0, value, "stack push")?;
                Ok(pointer as f64)
            }
            "StackPop" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackPop does not take arguments, got {count}");
                }
                let pointer = self.stack_pointer();
                let value = self.stack_read(pointer, 0.0, "stack pop")?;
                self.set_stack_pointer(pointer.wrapping_sub(1));
                Ok(value)
            }
            "StackGet" | "StackGetFrame" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("{name} requires exactly one offset argument, got {count}");
                }
                let offset = self.arg(index, 0)?;
                let base = if name == "StackGet" {
                    self.stack_pointer()
                } else {
                    self.stack_frame_pointer()
                };
                self.stack_read(base, offset, "stack offset")
            }
            "StackSet" | "StackSetFrame" => {
                self.note_approximate_operation(name)?;
                if count != 2 {
                    bail!("{name} requires exactly an offset and value, got {count} arguments");
                }
                let offset = self.arg(index, 0)?;
                let value = self.arg(index, 1)?;
                let base = if name == "StackSet" {
                    self.stack_pointer()
                } else {
                    self.stack_frame_pointer()
                };
                self.stack_write(base, offset, value, "stack offset")?;
                Ok(0.0)
            }
            "StackGetPointer" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackGetPointer does not take arguments, got {count}");
                }
                Ok(self.stack_pointer() as f64)
            }
            "StackSetPointer" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!("StackSetPointer requires exactly one pointer argument, got {count}");
                }
                let pointer = stack_integer(self.arg(index, 0)?);
                self.set_stack_pointer(pointer);
                Ok(0.0)
            }
            "StackGetFramePointer" => {
                self.note_approximate_operation(name)?;
                if count != 0 {
                    bail!("StackGetFramePointer does not take arguments, got {count}");
                }
                Ok(self.stack_frame_pointer() as f64)
            }
            "StackSetFramePointer" => {
                self.note_approximate_operation(name)?;
                if count != 1 {
                    bail!(
                        "StackSetFramePointer requires exactly one pointer argument, got {count}"
                    );
                }
                let pointer = stack_integer(self.arg(index, 0)?);
                self.set_stack_frame_pointer(pointer);
                Ok(0.0)
            }
            "SwitchWithDefault" => {
                let discriminant = self.arg(index, 0)?;
                if count < 2 {
                    bail!("SwitchWithDefault requires a discriminant and default branch");
                }
                if count % 2 != 0 {
                    bail!("SwitchWithDefault requires test/consequent pairs and a default");
                }
                let pair_count = (count - 2) / 2;
                for pair in 0..pair_count {
                    let test = self.arg(index, 1 + pair * 2)?;
                    if discriminant == test {
                        return self.arg(index, 2 + pair * 2);
                    }
                }
                self.arg(index, count - 1)
            }
            "SwitchIntegerWithDefault" => {
                let discriminant = self.arg(index, 0)?;
                if count < 2 {
                    bail!("SwitchIntegerWithDefault requires a discriminant and default branch");
                }
                // The specification defines matching by equality to branch n;
                // it does not require converting the discriminant to an integer.
                let selected = (0..count - 2)
                    .find(|branch| discriminant == *branch as f64)
                    .map(|branch| branch + 1)
                    .unwrap_or(count - 1);
                self.arg(index, selected)
            }
            "SwitchInteger" => {
                let discriminant = self.arg(index, 0)?;
                // A fractional value simply matches no integer-indexed branch.
                let selected =
                    (0..count.saturating_sub(1)).find(|branch| discriminant == *branch as f64);
                match selected {
                    Some(branch) => self.arg(index, branch + 1),
                    None => Ok(0.0),
                }
            }
            "Switch" => {
                if count == 0 || count % 2 == 0 {
                    bail!("Switch requires a discriminant and test/consequent pairs");
                }
                let discriminant = self.arg(index, 0)?;
                for pair in 0..(count - 1) / 2 {
                    if discriminant == self.arg(index, 1 + pair * 2)? {
                        return self.arg(index, 2 + pair * 2);
                    }
                }
                Ok(0.0)
            }
            "JumpLoop" => {
                if count == 0 {
                    return Ok(0.0);
                }
                let mut selected = 0;
                self.loop_trace.push(LoopTraceFrame {
                    node: index,
                    iteration: 0,
                    branch: selected,
                });
                let result = (|| -> Result<f64> {
                    loop {
                        if let Some(frame) = self.loop_trace.last_mut() {
                            frame.iteration += 1;
                            frame.branch = selected;
                        }
                        let iteration = self
                            .loop_trace
                            .last()
                            .map(|frame| frame.iteration)
                            .unwrap_or_default();
                        let branch_node = self.nodes[index]
                            .args
                            .get(selected)
                            .and_then(serde_json::Value::as_u64)
                            .map(|value| value as usize)
                            .unwrap_or(usize::MAX);
                        self.record_diagnostic(|| {
                        format!(
                            "JumpLoop node={index} iteration={iteration} selected_branch={selected} branch_node={branch_node}"
                        )
                    });
                        let result = self.arg(index, selected)?;
                        if self.context.execution_trace.is_some() {
                            self.record_execution_trace(index, "JumpLoop", "route", serde_json::json!({"slot":selected,"child":branch_node,"next":trace_value(result),"last":selected == count-1,"break":self.break_signal}));
                        }
                        self.record_diagnostic(|| {
                            format!(
                            "JumpLoop node={index} iteration={iteration} branch_result={result}"
                        )
                        });
                        if self.break_signal.is_some() {
                            return Ok(result);
                        }
                        if selected == count - 1 {
                            return Ok(result);
                        }
                        if !result.is_finite()
                            || result.fract() != 0.0
                            || result < 0.0
                            || result >= count as f64
                        {
                            return Ok(0.0);
                        }
                        selected = result as usize;
                    }
                })();
                self.loop_trace.pop();
                result
            }
            "While" => {
                if count != 1 && count != 2 {
                    bail!("While requires a body, or a legacy condition and body; got {count} arguments");
                }
                let (condition, body) = if count == 1 { (None, 0) } else { (Some(0), 1) };
                self.block_depth += 1;
                let loop_depth = self.block_depth;
                let result = (|| -> Result<f64> {
                    loop {
                        if let Some(condition) = condition {
                            if self.arg(index, condition)? == 0.0 {
                                return Ok(0.0);
                            }
                        }
                        self.arg(index, body)?;
                    }
                })();
                self.block_depth -= 1;
                self.finish_execution_block(loop_depth, result)
            }
            "DoWhile" => {
                if count != 2 {
                    bail!("DoWhile requires body and test arguments, got {count}");
                }
                self.block_depth += 1;
                let loop_depth = self.block_depth;
                let result = (|| -> Result<f64> {
                    loop {
                        self.arg(index, 0)?;
                        if self.arg(index, 1)? == 0.0 {
                            return Ok(0.0);
                        }
                    }
                })();
                self.block_depth -= 1;
                self.finish_execution_block(loop_depth, result)
            }
            "Block" => {
                if count != 1 {
                    bail!("Block requires exactly one argument");
                }
                self.block_depth += 1;
                let depth = self.block_depth;
                let result = self.arg(index, 0);
                self.block_depth -= 1;
                self.finish_execution_block(depth, result)
            }
            "Break" => {
                if count != 2 {
                    bail!("Break requires a block count and return value");
                }
                let count = index_of(self.arg(index, 0)?)?;
                let value = self.arg(index, 1)?;
                if self.block_depth == 0 {
                    bail!("Break executed outside a Block");
                }
                if count == 0 || count > self.block_depth {
                    bail!(
                        "Break count {count} is outside the active block depth {}",
                        self.block_depth
                    );
                }
                self.break_signal = Some((self.block_depth - count + 1, value));
                Err(anyhow::Error::new(BreakUnwind))
            }
            "Get" => {
                let block = self.arg(index, 0)?;
                let slot = self.arg(index, 1)?;
                let Ok(block) = integer(block, "block id") else {
                    return Ok(0.0);
                };
                let Ok(slot) = index_of(slot) else {
                    return Ok(0.0);
                };
                let value = self.memory_get(block, slot);

                if self.capture_draw_argument_values {
                    self.draw_memory_reads.push(MemoryReadTrace {
                        node: index,
                        block,
                        index: slot,
                        value,
                        last_write: self.last_memory_writes.get(&(block, slot)).copied(),
                        value_text: trace_value(value),
                        last_write_value_text: self
                            .last_memory_writes
                            .get(&(block, slot))
                            .map(|(_, value)| trace_value(*value)),
                        last_write_origin: self.context.memory_write_origins.read().ok().and_then(
                            |origins| {
                                origins
                                    .get(&memory_origin_key(self.context.entity_id, block, slot))
                                    .cloned()
                            },
                        ),
                    });
                }
                self.record_diagnostic(|| {
                    format!("Get node={index} block={block} index={slot} value={value}")
                });
                Ok(value)
            }
            "GetPointed" => {
                let count = self
                    .nodes
                    .get(index)
                    .with_context(|| format!("Watch node index {index} is out of bounds"))?
                    .args
                    .len();
                if count < 3 {
                    bail!("GetPointed requires at least three arguments");
                }
                let block = self.arg(index, 0)?;
                let pointer_index = self.arg(index, 1)?;
                let (pointed_block, target_index_base) =
                    self.pointed_base_values(block, pointer_index);
                let offset = self.arg(index, 2)?;
                for arg_index in 3..count {
                    self.arg(index, arg_index)?;
                }
                let value = self
                    .pointed_location_from_base(pointed_block, target_index_base, offset, false)?
                    .map(|(block, slot)| self.memory_get(block, slot))
                    .unwrap_or(0.0);
                self.record_diagnostic(|| format!("GetPointed node={index} value={value}"));
                Ok(value)
            }
            "GetShifted" => {
                let block = self.arg(index, 0)?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let Ok(block) = integer(block, "block id") else {
                    return Ok(0.0);
                };
                let Ok(slot) = index_of(shifted_index(x, y, stride)) else {
                    return Ok(0.0);
                };
                let value = self.memory_get(block, slot);
                self.record_diagnostic(|| {
                    format!("GetShifted node={index} block={block} x={x} y={y} stride={stride} index={slot} value={value}")
                });
                Ok(value)
            }
            "Set" | "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod"
            | "SetRem" | "SetPower" => {
                let block = integer(self.arg(index, 0)?, "block id")?;
                let slot = watch_memory_index(block, self.arg(index, 1)?)?;
                // The documented Set* read-modify-write expansions evaluate
                // Get(id,index) before their value expression. Preserve that
                // order when the value argument itself has memory side effects.
                let old = if name == "Set" {
                    None
                } else {
                    Some(slot.map_or(0.0, |slot| self.memory_get(block, slot)))
                };
                let value = self.arg(index, 2)?;
                let old =
                    old.unwrap_or_else(|| slot.map_or(0.0, |slot| self.memory_get(block, slot)));
                let result = match name {
                    "Set" => value,
                    "SetAdd" => old + value,
                    "SetSubtract" => old - value,
                    "SetMultiply" => old * value,
                    "SetDivide" => old / value,
                    "SetMod" => mathematical_modulus(old, value)?,
                    "SetRem" => remainder(old, value),
                    "SetPower" => old.powf(value),
                    _ => unreachable!(),
                };
                if let Some(slot) = slot {
                    if self.capture_draw_argument_values {
                        self.draw_memory_operations.push(MemoryOperationTrace {
                            node: index,
                            function: name.to_owned(),
                            block,
                            index: slot,
                            old_value: trace_value(old),
                            operand: trace_value(value),
                            result: trace_value(result),
                        });
                    }
                    self.memory_set(block, slot, result, index)?;
                }

                self.record_diagnostic(|| {
                    let slot = slot.map_or_else(|| "invalid".to_owned(), |slot| slot.to_string());
                    format!("{name} node={index} block={block} index={slot} old={old} new={result}")
                });
                Ok(result)
            }
            "SetShifted" | "SetAddShifted" | "SetSubtractShifted" | "SetMultiplyShifted"
            | "SetDivideShifted" | "SetModShifted" | "SetRemShifted" | "SetPowerShifted" => {
                let block = integer(self.arg(index, 0)?, "block id")?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let slot = watch_memory_index(block, shifted_index(x, y, stride))?;
                // The documented Set*Shifted expansions read the old cell
                // before evaluating their side-effecting value expression.
                let old = if name == "SetShifted" {
                    None
                } else {
                    Some(slot.map_or(0.0, |slot| self.memory_get(block, slot)))
                };
                let value = self.arg(index, 4)?;
                let old =
                    old.unwrap_or_else(|| slot.map_or(0.0, |slot| self.memory_get(block, slot)));
                let result = match name {
                    "SetShifted" => value,
                    "SetAddShifted" => old + value,
                    "SetSubtractShifted" => old - value,
                    "SetMultiplyShifted" => old * value,
                    "SetDivideShifted" => old / value,
                    "SetModShifted" => mathematical_modulus(old, value)?,
                    "SetRemShifted" => remainder(old, value),
                    "SetPowerShifted" => old.powf(value),
                    _ => unreachable!(),
                };
                if let Some(slot) = slot {
                    self.memory_set(block, slot, result, index)?;
                }
                self.record_diagnostic(|| {
                    let slot = slot.map_or_else(|| "invalid".to_owned(), |slot| slot.to_string());
                    format!("{name} node={index} block={block} x={x} y={y} stride={stride} index={slot} old={old} new={result}")
                });
                Ok(result)
            }
            "SetPointed" | "SetAddPointed" | "SetSubtractPointed" | "SetMultiplyPointed"
            | "SetDividePointed" | "SetModPointed" | "SetRemPointed" | "SetPowerPointed" => {
                let count = self
                    .nodes
                    .get(index)
                    .with_context(|| format!("Watch node index {index} is out of bounds"))?
                    .args
                    .len();
                if count < 4 {
                    bail!("{name} requires at least four arguments");
                }
                let (address, old, value) = if name == "SetPointed" {
                    let block = self.arg(index, 0)?;
                    let pointer_index = self.arg(index, 1)?;
                    let (pointed_block, target_index_base) =
                        self.pointed_base_values(block, pointer_index);
                    let offset = self.arg(index, 2)?;
                    let address = self.pointed_location_from_base(
                        pointed_block,
                        target_index_base,
                        offset,
                        true,
                    )?;
                    let old = address.map_or(0.0, |(block, slot)| self.memory_get(block, slot));
                    let value = self.arg(index, 3)?;
                    for arg_index in 4..count {
                        self.arg(index, arg_index)?;
                    }
                    (address, old, value)
                } else {
                    let block = self.arg(index, 0)?;
                    let pointer_index = self.arg(index, 1)?;
                    let offset = self.arg(index, 2)?;
                    let address =
                        self.pointed_location_values(block, pointer_index, offset, true)?;
                    // The documented Set*Pointed expansion reads through the
                    // pointer before evaluating its side-effecting value.
                    let old = address.map_or(0.0, |(block, slot)| self.memory_get(block, slot));
                    let value = self.arg(index, 3)?;
                    for arg_index in 4..count {
                        self.arg(index, arg_index)?;
                    }
                    (address, old, value)
                };
                let result = match name {
                    "SetPointed" => value,
                    "SetAddPointed" => old + value,
                    "SetSubtractPointed" => old - value,
                    "SetMultiplyPointed" => old * value,
                    "SetDividePointed" => old / value,
                    "SetModPointed" => mathematical_modulus(old, value)?,
                    "SetRemPointed" => remainder(old, value),
                    "SetPowerPointed" => old.powf(value),
                    _ => unreachable!(),
                };
                if let Some((block, slot)) = address {
                    self.memory_set(block, slot, result, index)?;
                }
                self.record_diagnostic(|| {
                    format!("{name} node={index} target={address:?} old={old} new={result}")
                });
                Ok(result)
            }
            "IncrementPre"
            | "IncrementPost"
            | "DecrementPre"
            | "DecrementPost"
            | "IncrementPrePointed"
            | "IncrementPostPointed"
            | "DecrementPrePointed"
            | "DecrementPostPointed" => {
                let pointed = name.ends_with("Pointed");
                let required_arguments = if pointed { 3 } else { 2 };
                let argument_count = self.nodes[index].args.len();
                if argument_count != required_arguments {
                    bail!(
                        "{name} requires exactly {required_arguments} arguments, got {argument_count}"
                    );
                }
                let address = if pointed {
                    let args = self.all_args(index)?;
                    self.pointed_location_values(args[0], args[1], args[2], true)?
                } else {
                    let block = integer(self.arg(index, 0)?, "block id")?;
                    watch_memory_index(block, self.arg(index, 1)?)?.map(|slot| (block, slot))
                };
                let old = address.map_or(0.0, |(block, slot)| self.memory_get(block, slot));
                let new = if name.starts_with("Increment") {
                    old + 1.0
                } else {
                    old - 1.0
                };
                if let Some((block, slot)) = address {
                    self.memory_set(block, slot, new, index)?;
                }
                self.record_diagnostic(|| {
                    format!("{name} node={index} address={address:?} old={old} new={new}")
                });
                // Sonolus names the returned state: Pre returns the value
                // before the update, Post returns the value after it.
                Ok(if name.contains("Pre") { old } else { new })
            }
            "IncrementPreShifted"
            | "IncrementPostShifted"
            | "DecrementPreShifted"
            | "DecrementPostShifted" => {
                let argument_count = self.nodes[index].args.len();
                if argument_count != 4 {
                    bail!("{name} requires exactly 4 arguments, got {argument_count}");
                }
                let block = integer(self.arg(index, 0)?, "block id")?;
                let x = self.arg(index, 1)?;
                let y = self.arg(index, 2)?;
                let stride = self.arg(index, 3)?;
                let slot = watch_memory_index(block, shifted_index(x, y, stride))?;
                let old = slot.map_or(0.0, |slot| self.memory_get(block, slot));
                let new = if name.starts_with("Increment") {
                    old + 1.0
                } else {
                    old - 1.0
                };
                if let Some(slot) = slot {
                    self.memory_set(block, slot, new, index)?;
                }
                self.record_diagnostic(|| {
                    let slot = slot.map_or_else(|| "invalid".to_owned(), |slot| slot.to_string());
                    format!("{name} node={index} block={block} x={x} y={y} stride={stride} index={slot} old={old} new={new}")
                });
                Ok(if name.contains("Pre") { old } else { new })
            }
            "DrawCurvedB" | "DrawCurvedBT" | "DrawCurvedL" | "DrawCurvedLR" | "DrawCurvedR"
            | "DrawCurvedT" => {
                let two_edges = matches!(name, "DrawCurvedBT" | "DrawCurvedLR");
                let required = if two_edges { 16 } else { 14 };
                if count != required && count != required + 3 {
                    bail!(
                        "{name} requires {required} or {} arguments, got {}",
                        required + 3,
                        count
                    );
                }
                let args = self.all_args(index)?;
                // Match Draw's exact no-sprite sentinel after eager argument
                // evaluation; other negative IDs still fail normal validation.
                if args[0] == -1.0 {
                    return Ok(0.0);
                }
                let sprite_id = integer(args[0], "sprite id")?;
                let sprite_id =
                    u32::try_from(sprite_id).context("sprite id is outside u32 range")?;
                let segment_count = index_of(args[11])?;
                if !(1..=4096).contains(&segment_count) {
                    bail!("{name} segment count must be in 1..=4096");
                }
                let corners = [
                    [args[1], args[2]],
                    [args[3], args[4]],
                    [args[5], args[6]],
                    [args[7], args[8]],
                ];
                let controls = if two_edges {
                    [[args[12], args[13]], [args[14], args[15]]]
                } else {
                    [[args[12], args[13]], [0.0, 0.0]]
                };
                let geometry = curved_sprite_patches(name, corners, controls, segment_count);
                let z = if args.len() == required + 3 {
                    [
                        args[9],
                        args[required],
                        args[required + 1],
                        args[required + 2],
                    ]
                } else {
                    [args[9]; 4]
                };
                let provenance = DrawProvenance {
                    entity_id: self.context.entity_id,
                    archetype: self.context.entity_archetype.clone(),
                    callback: self.context.callback_name.clone(),
                    callback_node: self.context.callback_node,
                    draw_node: index,
                };
                let trace = self.trace_draws.then(|| DrawTrace {
                    argument_nodes: self.nodes[index]
                        .args
                        .iter()
                        .map(|argument| {
                            argument
                                .as_u64()
                                .map(|node| node as usize)
                                .unwrap_or(usize::MAX)
                        })
                        .collect(),
                    node_values: self.draw_argument_values.clone(),
                    node_value_texts: self.draw_argument_value_texts.clone(),
                    memory_reads: self.draw_memory_reads.clone(),
                    memory_writes: self
                        .last_memory_writes
                        .iter()
                        .map(|(&(block, slot), &(node, value))| MemoryWriteTrace {
                            node,
                            block,
                            index: slot,
                            value,
                            value_text: trace_value(value),
                        })
                        .collect(),
                    memory_operations: self.draw_memory_operations.clone(),
                });
                self.display_list.sprites.extend(geometry.into_iter().map(
                    |(patch_corners, source_uv)| SpriteDraw {
                        sprite_id,
                        corners: patch_corners,
                        z,
                        alpha: args[10],
                        source_uv,
                        provenance: Some(provenance.clone()),
                        trace: trace.clone(),
                    },
                ));
                Ok(0.0)
            }
            "Draw" => {
                if count != 11 && count != 14 {
                    bail!("Draw requires 11 or 14 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                // A controlled Sonolus v1.1.4 Watch oracle showed that the
                // exact sprite sentinel -1 draws nothing and execution
                // continues. Keep this narrowly scoped; other negative IDs
                // still follow the normal integer/u32 validation below.
                if args[0] == -1.0 {
                    return Ok(0.0);
                }
                let sprite_id = integer(args[0], "sprite id")?;
                let sprite_id =
                    u32::try_from(sprite_id).context("sprite id is outside u32 range")?;
                self.display_list.sprites.push(SpriteDraw {
                    sprite_id,
                    corners: [
                        [args[1], args[2]],
                        [args[3], args[4]],
                        [args[5], args[6]],
                        [args[7], args[8]],
                    ],
                    z: [
                        args[9],
                        *args.get(11).unwrap_or(&args[9]),
                        *args.get(12).unwrap_or(&args[9]),
                        *args.get(13).unwrap_or(&args[9]),
                    ],
                    alpha: args[10],
                    source_uv: full_source_uv(),
                    provenance: Some(DrawProvenance {
                        entity_id: self.context.entity_id,
                        archetype: self.context.entity_archetype.clone(),
                        callback: self.context.callback_name.clone(),
                        callback_node: self.context.callback_node,
                        draw_node: index,
                    }),
                    trace: self.trace_draws.then(|| DrawTrace {
                        argument_nodes: self.nodes[index]
                            .args
                            .iter()
                            .map(|argument| {
                                argument
                                    .as_u64()
                                    .map(|node| node as usize)
                                    .unwrap_or(usize::MAX)
                            })
                            .collect(),
                        node_values: self.draw_argument_values.clone(),
                        node_value_texts: self.draw_argument_value_texts.clone(),
                        memory_reads: self.draw_memory_reads.clone(),
                        memory_writes: self
                            .last_memory_writes
                            .iter()
                            .map(|(&(block, index), &(node, value))| MemoryWriteTrace {
                                node,
                                block,
                                index,
                                value,
                                value_text: trace_value(value),
                            })
                            .collect(),
                        memory_operations: self.draw_memory_operations.clone(),
                    }),
                });
                Ok(0.0)
            }
            "Spawn" => {
                if count == 0 {
                    bail!("Spawn requires an archetype identifier");
                }
                let mut args = self.all_args(index)?.into_iter();
                let archetype_id = integer(args.next().unwrap_or_default(), "archetype id")?;
                self.spawn_queue.push(SpawnRequest {
                    archetype_id,
                    data: args.collect(),
                });
                Ok(0.0)
            }
            "AddLifeScheduled" => {
                if count != 2 {
                    bail!("AddLifeScheduled requires 2 arguments, got {count}");
                }
                if self.context.lifecycle_stage != Some(0) {
                    bail!("AddLifeScheduled may only be called during Watch preprocessing");
                }
                let value = self.arg(index, 0)?;
                let time = self.arg(index, 1)?;
                self.scheduled_life_changes.push(ScheduledLifeChange {
                    value,
                    time,
                    requested_at: self.context.time,
                });
                Ok(0.0)
            }
            "Play" => {
                if count != 2 {
                    bail!("Play requires 2 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                self.audio_events.push(AudioEffectEvent::Play {
                    clip_id: integer(args[0], "effect clip id")?,
                    minimum_distance: args[1],
                    requested_at: self.context.time,
                });
                Ok(0.0)
            }
            "PlayLooped" => {
                if count != 1 {
                    bail!("PlayLooped requires 1 argument, got {count}");
                }
                let args = self.all_args(index)?;
                let clip_id = integer(args[0], "effect clip id")?;
                let instance_id = self.allocate_looped_effect_id()?;
                self.audio_events.push(AudioEffectEvent::StartLoop {
                    instance_id,
                    clip_id,
                    requested_at: self.context.time,
                });
                Ok(instance_id as f64)
            }
            "StopLooped" => {
                if count != 1 {
                    bail!("StopLooped requires 1 argument, got {count}");
                }
                let args = self.all_args(index)?;
                self.audio_events.push(AudioEffectEvent::StopLoop {
                    instance_id: integer(args[0], "looped effect instance id")?,
                    requested_at: self.context.time,
                });
                Ok(0.0)
            }
            "PlayScheduled" => {
                if count != 3 {
                    bail!("PlayScheduled requires 3 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let clip_id = integer(args[0], "effect clip id")?;
                if clip_id < 0 {
                    bail!("effect clip id must be nonnegative, got {clip_id}");
                }
                let time = args[1];
                let minimum_distance = args[2];
                self.scheduled_effects.push(ScheduledEffect {
                    clip_id,
                    time,
                    minimum_distance,
                    requested_at: self.context.time,
                    has_required_lead_time: time - self.context.time >= 0.5,
                });
                Ok(0.0)
            }
            "PlayLoopedScheduled" => {
                if count != 2 {
                    bail!("PlayLoopedScheduled requires 2 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let clip_id = integer(args[0], "effect clip id")?;
                if clip_id < 0 {
                    bail!("effect clip id must be nonnegative, got {clip_id}");
                }
                let start_time = args[1];
                let instance_id = self.allocate_looped_effect_id()?;
                self.scheduled_looped_effects.push(ScheduledLoopedEffect {
                    instance_id,
                    clip_id,
                    start_time,
                    requested_at: self.context.time,
                    has_required_lead_time: start_time - self.context.time >= 0.5,
                });
                Ok(instance_id as f64)
            }
            "StopLoopedScheduled" => {
                if count != 2 {
                    bail!("StopLoopedScheduled requires 2 arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let instance_id = integer(args[0], "looped effect instance id")?;
                let end_time = args[1];
                self.scheduled_looped_effect_stops
                    .push(ScheduledLoopedEffectStop {
                        instance_id,
                        end_time,
                        requested_at: self.context.time,
                        has_required_lead_time: end_time - self.context.time >= 0.5,
                    });
                Ok(0.0)
            }
            "DestroyParticleEffect" => {
                let count = self.nodes[index].args.len();
                if count != 1 {
                    bail!("DestroyParticleEffect requires 1 argument, got {}", count);
                }
                let args = self.all_args(index)?;
                let particle_id = integer(args[0], "particle effect instance id")?;
                self.context
                    .particle_instances
                    .write()
                    .map_err(|_| anyhow::anyhow!("particle instance state lock was poisoned"))?
                    .instances
                    .remove(&particle_id);
                self.destroyed_particle_effects
                    .push(DestroyedParticleEffect { particle_id });
                self.particle_events.push(ParticleEffectEvent::Destroy {
                    instance_id: particle_id,
                });
                Ok(0.0)
            }
            "MoveParticleEffect" => {
                let count = self.nodes[index].args.len();
                if count != 9 {
                    bail!("MoveParticleEffect requires 9 arguments, got {}", count);
                }
                let args = self.all_args(index)?;
                let instance_id = integer(args[0], "particle effect instance id")?;
                let corners = [
                    [args[1], args[2]],
                    [args[3], args[4]],
                    [args[5], args[6]],
                    [args[7], args[8]],
                ];
                if let Some(instance) = self
                    .context
                    .particle_instances
                    .write()
                    .map_err(|_| anyhow::anyhow!("particle instance state lock was poisoned"))?
                    .instances
                    .get_mut(&instance_id)
                {
                    instance.corners = corners;
                }
                self.particle_events.push(ParticleEffectEvent::Move {
                    instance_id,
                    corners,
                });
                Ok(0.0)
            }
            "SpawnParticleEffect" => {
                let count = self.nodes[index].args.len();
                if count != 11 {
                    bail!("SpawnParticleEffect requires 11 arguments, got {}", count);
                }
                let args = self.all_args(index)?;
                let effect_id = integer(args[0], "particle effect id")?;
                if effect_id < 0 {
                    // A missing particle binding is represented by -1 in
                    // WatchData generated by engines. The SDB reference
                    // returns 0 when the requested effect ID is absent; do
                    // not allocate an instance for this sentinel.
                    return Ok(0.0);
                }
                let corners = [
                    [args[1], args[2]],
                    [args[3], args[4]],
                    [args[5], args[6]],
                    [args[7], args[8]],
                ];
                let duration = args[9];
                let is_looped = args[10] != 0.0;

                // The specification requires a unique instance identifier but
                // leaves its numeric origin unspecified. Allocate monotonically
                // from zero so identifiers are unique and deterministic.
                let instance = {
                    let mut state = self.context.particle_instances.write().map_err(|_| {
                        anyhow::anyhow!("particle instance state lock was poisoned")
                    })?;
                    let instance_id = state.next_instance_id;
                    if instance_id > (1_i64 << 53) {
                        bail!("particle instance identifier space exhausted");
                    }
                    state.next_instance_id = instance_id
                        .checked_add(1)
                        .context("particle instance identifier space exhausted")?;
                    let instance = ParticleEffectInstance {
                        instance_id,
                        effect_id,
                        corners,
                        duration,
                        is_looped,
                        spawned_at: self.context.time,
                    };
                    state.instances.insert(instance_id, instance.clone());
                    instance
                };
                self.particle_events
                    .push(ParticleEffectEvent::Spawn(instance.clone()));
                Ok(instance.instance_id as f64)
            }
            "Copy" => {
                if count != 5 {
                    bail!("Copy requires exactly five arguments, got {count}");
                }
                let source_block = integer(self.arg(index, 0)?, "Copy source block")?;
                let source_index = index_of(self.arg(index, 1)?)?;
                let destination_block = integer(self.arg(index, 2)?, "Copy destination block")?;
                let destination_index = index_of(self.arg(index, 3)?)?;
                let count = integer(self.arg(index, 4)?, "Copy count")?;
                let count = usize::try_from(count).context("Copy count must be non-negative")?;
                source_index
                    .checked_add(count)
                    .context("Copy source range overflows address space")?;
                destination_index
                    .checked_add(count)
                    .context("Copy destination range overflows address space")?;

                // Snapshot the source before writing so both overlap directions
                // preserve the original source values as the Sonolus spec requires.
                let mut values = Vec::new();
                values
                    .try_reserve_exact(count)
                    .context("unable to allocate Copy source snapshot")?;
                for offset in 0..count {
                    values.push(self.memory_get(source_block, source_index + offset));
                }
                for (offset, value) in values.into_iter().enumerate() {
                    self.memory_set(destination_block, destination_index + offset, value, index)?;
                }
                Ok(0.0)
            }
            "And" => {
                let argument_count = self.nodes[index].args.len();
                if argument_count == 0 {
                    bail!("And requires at least one argument");
                }
                let mut result = 0.0;
                for argument in 0..argument_count {
                    result = self.arg(index, argument)?;
                    if result == 0.0 {
                        return Ok(0.0);
                    }
                }
                Ok(result)
            }
            "Or" => {
                if count == 0 {
                    bail!("Or requires at least one argument");
                }
                for argument in 0..count {
                    let value = self.arg(index, argument)?;
                    if value != 0.0 {
                        return Ok(value);
                    }
                }
                Ok(0.0)
            }
            "Add" | "Multiply" => {
                let args = self.all_args(index)?;
                match name {
                    "Add" => add_values(&args),
                    "Multiply" => multiply_values(&args),
                    _ => unreachable!(),
                }
            }
            "Min" | "Max" => {
                let (lhs, rhs) = binary(self)?;
                Ok(if name == "Min" {
                    lhs.min(rhs)
                } else {
                    lhs.max(rhs)
                })
            }
            "Mod" | "Rem" => {
                let args = self.all_args(index)?;
                Ok(match name {
                    "Mod" => modulus_values(&args)?,
                    "Rem" => remainder_values(&args)?,
                    _ => unreachable!(),
                })
            }
            "Subtract" => {
                let args = self.all_args(index)?;
                subtract_values(&args)
            }
            "Divide" | "Power" => {
                let args = self.all_args(index)?;
                match name {
                    "Divide" => divide_values(&args),
                    "Power" => power_values(&args),
                    _ => unreachable!(),
                }
            }
            "Equal" | "NotEqual" | "Greater" | "GreaterOr" | "Less" | "LessOr" => {
                let (left, right) = binary(self)?;
                Ok(match name {
                    "Equal" => truth(left == right),
                    "NotEqual" => truth(left != right),
                    "Greater" => truth(left > right),
                    "GreaterOr" => truth(left >= right),
                    "Less" => truth(left < right),
                    "LessOr" => truth(left <= right),
                    _ => unreachable!(),
                })
            }
            "Judge" | "JudgeSimple" => {
                let expected_count = if name == "Judge" { 8 } else { 5 };
                if count != expected_count {
                    bail!("{name} requires exactly {expected_count} arguments, got {count}");
                }
                let args = self.all_args(index)?;
                let distance = args[0] - args[1];
                let (perfect, great, good) = if name == "Judge" {
                    ((args[2], args[3]), (args[4], args[5]), (args[6], args[7]))
                } else {
                    (
                        (-args[2], args[2]),
                        (-args[3], args[3]),
                        (-args[4], args[4]),
                    )
                };
                let in_range =
                    |(minimum, maximum): (f64, f64)| distance >= minimum && distance <= maximum;
                Ok(if in_range(perfect) {
                    1.0
                } else if in_range(great) {
                    2.0
                } else if in_range(good) {
                    3.0
                } else {
                    0.0
                })
            }
            "Arctan2" => {
                if count != 2 {
                    bail!("Arctan2 requires exactly two arguments");
                }
                let (y, x) = binary(self)?;
                Ok(y.atan2(x))
            }
            "Abs" | "Arctan" | "Ceil" | "Cos" | "Floor" | "Log" | "Negate" | "Not" | "Round"
            | "Sin" | "Trunc" | "Frac" | "Sign" | "Radian" | "Degree" | "Arcsin" | "Arccos"
            | "Tan" | "Cosh" | "Sinh" | "Tanh" => {
                let value = fixed_unary(self)?;
                Ok(match name {
                    "Abs" => value.abs(),
                    "Arctan" => value.atan(),
                    "Ceil" => ceil(value),
                    "Cos" => value.cos(),
                    "Floor" => floor(value),
                    "Log" => value.ln(),
                    "Negate" => -value,
                    "Not" => truth(value == 0.0),
                    "Round" => round(value),
                    "Sin" => value.sin(),
                    "Trunc" => trunc(value),
                    "Frac" => value - value.trunc(),
                    "Sign" => value.signum(),
                    "Radian" => value.to_radians(),
                    "Degree" => value.to_degrees(),
                    "Arcsin" => value.asin(),
                    "Arccos" => value.acos(),
                    "Tan" => value.tan(),
                    "Cosh" => value.cosh(),
                    "Sinh" => value.sinh(),
                    "Tanh" => value.tanh(),
                    _ => unreachable!(),
                })
            }
            "Clamp" | "Lerp" | "LerpClamped" | "Unlerp" | "UnlerpClamped" | "Remap"
            | "RemapClamped" => {
                if matches!(
                    name,
                    "Clamp" | "Lerp" | "LerpClamped" | "Unlerp" | "UnlerpClamped"
                ) {
                    let argument_count = self.nodes[index].args.len();
                    if argument_count != 3 {
                        if name == "Clamp" {
                            bail!("Clamp requires exactly three arguments, got {argument_count}");
                        }
                        bail!("{name} requires exactly 3 arguments, got {argument_count}");
                    }
                }
                if matches!(name, "Remap" | "RemapClamped") {
                    let argument_count = self.nodes[index].args.len();
                    if argument_count != 5 {
                        bail!("{name} requires exactly 5 arguments, got {argument_count}");
                    }
                }
                let args = self.all_args(index)?;
                if args.len() < 3 {
                    bail!("{name} requires at least three arguments");
                }
                let (x, a, b) = (args[0], args[1], args[2]);
                let result = match name {
                    "Clamp" => {
                        if x < a {
                            a
                        } else if x > b {
                            b
                        } else {
                            x
                        }
                    }
                    "Lerp" | "LerpClamped" => {
                        let t = if name == "LerpClamped" {
                            b.clamp(0.0, 1.0)
                        } else {
                            b
                        };
                        single_add(x, single_multiply(single_subtract(a, x), t))
                    }
                    // Sonolus orders Unlerp arguments as (minimum, maximum, value),
                    // matching Lerp's endpoint-first convention.
                    "Unlerp" => single_divide(single_subtract(b, x), single_subtract(a, x)),
                    "UnlerpClamped" => {
                        single_divide(single_subtract(b, x), single_subtract(a, x)).clamp(0.0, 1.0)
                    }
                    "Remap" | "RemapClamped" if args.len() == 5 => {
                        let (from_min, from_max, to_min, to_max, value) =
                            (args[0], args[1], args[2], args[3], args[4]);
                        let t = single_divide(
                            single_subtract(value, from_min),
                            single_subtract(from_max, from_min),
                        );
                        let t = if name == "RemapClamped" {
                            t.clamp(0.0, 1.0)
                        } else {
                            t
                        };
                        single_add(to_min, single_multiply(single_subtract(to_max, to_min), t))
                    }
                    _ => bail!("{name} requires five arguments"),
                };
                Ok(result)
            }
            name if name.starts_with("Ease") => {
                let value = fixed_unary(self)?;
                let suffix = name.strip_prefix("Ease").unwrap_or_default();
                let (direction, family) = ["InOut", "OutIn", "In", "Out"]
                    .into_iter()
                    .find_map(|direction| {
                        suffix
                            .strip_prefix(direction)
                            .map(|family| (direction, family))
                    })
                    .context(format!("unsupported Watch function {name} at node {index}"))?;
                if !matches!(
                    family,
                    "Sine"
                        | "Quad"
                        | "Cubic"
                        | "Quart"
                        | "Quint"
                        | "Expo"
                        | "Circ"
                        | "Back"
                        | "Elastic"
                ) {
                    bail!("unsupported Watch function {name} at node {index}");
                }
                Ok(ease_curve(family, direction, value))
            }
            _ => bail!("unsupported Watch function {name} at node {index}"),
        }
    }

    #[inline(always)]
    fn memory_get_fast(&self, block: i64, slot: usize, refs: FastReadRefs<'_>) -> f64 {
        if self.temp_fast_enabled
            && block == TEMPORARY_MEMORY_BLOCK
            && slot < TEMPORARY_MEMORY_SLOTS
        {
            return self.temp_fast.get(slot).copied().unwrap_or(0.0);
        }
        if block == ENTITY_MEMORY_BLOCK && slot < DENSE_ENTITY_MEM_CAP {
            if self
                .context
                .entity_memory_length
                .is_some_and(|length| slot >= length)
            {
                return 0.0;
            }
            return self.memory.get(ENTITY_MEMORY_BLOCK, slot);
        }
        if block == ENTITY_DATA_ARRAY_BLOCK {
            if let Some(slice) = refs.entity_data_array {
                return slice.get(slot).copied().unwrap_or(0.0);
            }
            return self
                .context
                .entity_data_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0);
        }
        if block == ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            if let Some(slice) = refs.entity_shared_memory_array {
                return slice.get(slot).copied().unwrap_or(0.0);
            }
            return self
                .context
                .entity_shared_memory_array
                .read()
                .ok()
                .and_then(|values| values.get(slot).copied())
                .unwrap_or(0.0);
        }
        if block == ENTITY_INFO_ARRAY_BLOCK {
            if let Some(slice) = refs.entity_info_array {
                return slice.get(slot).copied().unwrap_or(0.0);
            }
        }
        if block == 1004 {
            if let Some(bg) = refs.runtime_background {
                return bg.get(slot).copied().unwrap_or(0.0);
            }
        }
        if block == ENGINE_ROM_BLOCK {
            return self.context.engine_rom.get(slot).copied().unwrap_or(0.0);
        }
        if block == 4001 {
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            if !self.context.has_entity_data || slot >= length {
                return 0.0;
            }
            let Some(index) = self
                .context
                .entity_id
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
            else {
                return 0.0;
            };
            if let Some(slice) = refs.entity_data_array {
                return slice.get(index).copied().unwrap_or(0.0);
            }
        }
        if block == 4002 {
            let length = self
                .context
                .entity_shared_memory_length
                .unwrap_or(LEGACY_ENTITY_SHARED_MEMORY_LENGTH);
            if !self.context.has_entity_shared_memory || slot >= length {
                return 0.0;
            }
            let Some(index) = self
                .context
                .entity_id
                .and_then(|id| id.checked_mul(length)?.checked_add(slot))
            else {
                return 0.0;
            };
            if let Some(slice) = refs.entity_shared_memory_array {
                return slice.get(index).copied().unwrap_or(0.0);
            }
        }
        self.memory_get_untraced(block, slot)
    }

    #[inline(always)]
    fn memory_set_fast(&mut self, block: i64, slot: usize, value: f64, node: usize) -> Result<()> {
        if self.temp_fast_enabled
            && block == TEMPORARY_MEMORY_BLOCK
            && slot < TEMPORARY_MEMORY_SLOTS
        {
            let value = watch_single(value);
            if slot >= self.temp_fast.len() {
                let new_len = (slot + 1)
                    .next_power_of_two()
                    .clamp(64, TEMPORARY_MEMORY_SLOTS);
                self.temp_fast.resize(new_len, 0.0);
            }
            self.temp_fast[slot] = value;
            if slot + 1 > self.temp_high_water {
                self.temp_high_water = slot + 1;
            }
            return Ok(());
        }
        if block == ENTITY_MEMORY_BLOCK && slot < DENSE_ENTITY_MEM_CAP {
            if watch_block_write_allowed(ENTITY_MEMORY_BLOCK, self.context.lifecycle_stage)
                == Some(false)
            {
                bail!("Memory block {block} is read-only in this Watch lifecycle stage");
            }
            if self
                .context
                .entity_memory_length
                .is_some_and(|length| slot >= length)
            {
                return Ok(());
            }
            if self.memory.entity_mem_set(slot, value) {
                return Ok(());
            }
        }
        self.memory_set_untraced(block, slot, value, node)
    }

    #[cfg(windows)]
    fn execute_sono_gcc_callback(
        &mut self,
        callback: crate::sono_gcc::NativeCallback,
        graph: &CompiledWatchGraph,
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        struct CfgHostState<'vm, 'a, 'r> {
            vm: &'vm mut WatchVm<'a>,
            graph: &'r CompiledWatchGraph,
            refs: FastReadRefs<'r>,
            last_error: Option<anyhow::Error>,
        }
        unsafe extern "C" fn cfg_eval_node(
            ctx: *mut crate::sono_gcc::WatchHostCtx,
            node: usize,
            out: *mut f64,
        ) -> i32 {
            let ctx_ref = &mut *ctx;
            let state = &mut *(ctx_ref.host_ptr as *mut CfgHostState<'_, '_, '_>);
            let prev_block_depth = state.vm.block_depth;
            state.vm.block_depth = ctx_ref.block_depth;
            let res = state.vm.eval_compiled(state.graph, node, state.refs);
            state.vm.block_depth = prev_block_depth;
            match res {
                Ok(v) => {
                    *out = v;
                    0
                }
                Err(err) if err.is::<BreakUnwind>() => {
                    if let Some((target, val)) = state.vm.break_signal.take() {
                        ctx_ref.break_target = target;
                        ctx_ref.break_value = watch_single(val);
                        *out = ctx_ref.break_value;
                        0
                    } else {
                        state.last_error = Some(err);
                        2
                    }
                }
                Err(err) => {
                    state.last_error = Some(err);
                    2
                }
            }
        }
        unsafe extern "C" fn cfg_mem_get(
            host_ptr: *mut core::ffi::c_void,
            block: i64,
            slot: usize,
            out: *mut f64,
        ) -> i32 {
            let state = &mut *(host_ptr as *mut CfgHostState<'_, '_, '_>);
            *out = state.vm.memory_get_fast(block, slot, state.refs);
            0
        }
        unsafe extern "C" fn cfg_mem_set(
            host_ptr: *mut core::ffi::c_void,
            block: i64,
            slot: usize,
            value: f64,
        ) -> i32 {
            let state = &mut *(host_ptr as *mut CfgHostState<'_, '_, '_>);
            match state.vm.memory_set_fast(block, slot, value, 0) {
                Ok(()) => 0,
                Err(err) => {
                    state.last_error = Some(err);
                    2
                }
            }
        }

        let (entity_mem_ptr, entity_mem_len) =
            if watch_block_write_allowed(ENTITY_MEMORY_BLOCK, self.context.lifecycle_stage)
                == Some(false)
            {
                (core::ptr::null_mut(), 0)
            } else {
                self.memory
                    .ensure_entity_mem_mut_view(self.context.entity_memory_length)
            };
        let (entity_data_row_ptr, entity_data_row_len) = {
            let length = self
                .context
                .entity_data_length
                .unwrap_or(LEGACY_ENTITY_DATA_LENGTH);
            if self.context.has_entity_data {
                if let (Some(id), Some(slice)) = (self.context.entity_id, refs.entity_data_array) {
                    if let Some(start) = id.checked_mul(length) {
                        if start <= slice.len() {
                            let end = start.saturating_add(length).min(slice.len());
                            let row = &slice[start..end];
                            (row.as_ptr(), row.len())
                        } else {
                            (core::ptr::null(), 0)
                        }
                    } else {
                        (core::ptr::null(), 0)
                    }
                } else {
                    (core::ptr::null(), 0)
                }
            } else {
                (core::ptr::null(), 0)
            }
        };
        let (entity_shared_row_ptr, entity_shared_row_len) = {
            let length = self
                .context
                .entity_shared_memory_length
                .unwrap_or(LEGACY_ENTITY_SHARED_MEMORY_LENGTH);
            if self.context.has_entity_shared_memory {
                if let (Some(id), Some(slice)) =
                    (self.context.entity_id, refs.entity_shared_memory_array)
                {
                    if let Some(start) = id.checked_mul(length) {
                        if start <= slice.len() {
                            let end = start.saturating_add(length).min(slice.len());
                            let row = &slice[start..end];
                            (row.as_ptr(), row.len())
                        } else {
                            (core::ptr::null(), 0)
                        }
                    } else {
                        (core::ptr::null(), 0)
                    }
                } else {
                    (core::ptr::null(), 0)
                }
            } else {
                (core::ptr::null(), 0)
            }
        };
        let mem = crate::sono_gcc::WatchMemView {
            temp: if self.temp_fast_enabled {
                self.temp_fast.as_mut_ptr()
            } else {
                core::ptr::null_mut()
            },
            temp_len: if self.temp_fast_enabled {
                self.temp_fast.len()
            } else {
                0
            },
            entity_mem: entity_mem_ptr,
            entity_mem_len,
            entity_mem_block: if entity_mem_ptr.is_null() {
                i64::MIN
            } else {
                ENTITY_MEMORY_BLOCK
            },
            entity_data: refs
                .entity_data_array
                .map_or(core::ptr::null(), |s| s.as_ptr()),
            entity_data_len: refs.entity_data_array.map_or(0, |s| s.len()),
            entity_info: refs
                .entity_info_array
                .map_or(core::ptr::null(), |s| s.as_ptr()),
            entity_info_len: refs.entity_info_array.map_or(0, |s| s.len()),
            entity_shared: refs
                .entity_shared_memory_array
                .map_or(core::ptr::null_mut(), |s| s.as_ptr() as *mut f64),
            entity_shared_len: refs.entity_shared_memory_array.map_or(0, |s| s.len()),
            entity_shared_writable: 0,
            engine_rom: self.context.engine_rom.as_ptr(),
            engine_rom_len: self.context.engine_rom.len(),
            runtime_bg: refs
                .runtime_background
                .map_or(core::ptr::null(), |s| s.as_ptr()),
            runtime_bg_len: refs.runtime_background.map_or(0, |s| s.len()),
            entity_data_row: entity_data_row_ptr,
            entity_data_row_len,
            entity_shared_row: entity_shared_row_ptr,
            entity_shared_row_len,
        };
        let dispatch_started = self.profiling.then(std::time::Instant::now);
        let max_evaluations = self.max_evaluations;
        let initial_evaluations = self.evaluations;
        let initial_block_depth = self.block_depth;
        let mut host_state = CfgHostState {
            vm: self,
            graph,
            refs,
            last_error: None,
        };
        let mut ctx = crate::sono_gcc::WatchHostCtx {
            mem,
            eval_node: cfg_eval_node,
            mem_get: cfg_mem_get,
            mem_set: cfg_mem_set,
            evaluations: initial_evaluations,
            max_evaluations,
            break_target: 0,
            break_value: 0.0,
            block_depth: initial_block_depth,
            host_ptr: (&mut host_state as *mut CfgHostState<'_, '_, '_>).cast(),
        };
        let mut out = 0.0_f64;
        let status = unsafe { callback(&mut ctx, &mut out) };
        let vm = host_state.vm;
        if status != 0 {
            if let Some(err) = host_state.last_error {
                return Err(err);
            }
            bail!(
                "Sono-GCC callback execution failed or exceeded evaluation limit (status {status}, evals {}/{})",
                ctx.evaluations,
                ctx.max_evaluations
            );
        }
        vm.evaluations = ctx.evaluations;
        vm.sono_gcc_regions_executed += 1;
        if let Some(started) = dispatch_started {
            let elapsed = started.elapsed();
            vm.sono_gcc_region_dispatch_time += elapsed;
            vm.sono_gcc_native_execution_time += elapsed;
        }
        Ok(watch_single(out))
    }

    fn try_sono_gcc_region_compiled(
        &mut self,
        graph: &CompiledWatchGraph,
        index: usize,
        refs: FastReadRefs<'_>,
    ) -> Option<Result<f64>> {
        let is_outermost = self.sono_gcc_active_depth == 0;
        let dispatch_started = (self.profiling && is_outermost).then(std::time::Instant::now);
        // SAFETY: `self.sono_gcc_program` is never mutated or dropped while evaluating
        // a Watch callback; only `set_sono_gcc_program` writes it outside execution.
        let program_ptr = Arc::as_ptr(self.sono_gcc_program.as_ref()?);
        let region = unsafe { &*program_ptr }.region_ref(index)?;
        if !region.is_profitable_vs_eval_compiled() {
            if self.profiling {
                self.sono_gcc_small_region_bypasses[region.size_bucket()] += 1;
            }
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return None;
        }
        let base_depth = self.depth;
        if self
            .evaluations
            .checked_add(region.metrics.evaluations)
            .is_none_or(|total| total > self.max_evaluations)
            || base_depth.saturating_add(region.metrics.max_depth) >= MAX_CALL_DEPTH
        {
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return None;
        }

        self.sono_gcc_active_depth += 1;
        let mut inline_inputs = [0.0_f64; crate::sono_gcc::INLINE_REGION_INPUTS];
        let mut used_overflow = false;
        let cut_count = region.cut_nodes.len();
        let mut overflow_buf = if cut_count > inline_inputs.len() {
            used_overflow = true;
            self.sono_gcc_overflow_input_regions += 1;
            let mut buf = std::mem::take(&mut self.sono_gcc_overflow_inputs);
            buf.clear();
            buf.resize(cut_count, 0.0);
            Some(buf)
        } else {
            None
        };
        let inputs: &mut [f64] = match overflow_buf.as_mut() {
            Some(buf) => buf.as_mut_slice(),
            None => &mut inline_inputs[..cut_count],
        };
        let cut_started = (self.profiling && is_outermost).then(std::time::Instant::now);
        let mut cut_error = None;
        for ((&node, &relative_depth), value) in region
            .cut_nodes
            .iter()
            .zip(&region.cut_depths)
            .zip(inputs.iter_mut())
        {
            self.sono_gcc_vm_to_native_cut_calls += 1;
            if self.profiling {
                if let Some(operation) = self.nodes.get(node).and_then(|node| node.func.as_deref())
                {
                    *self
                        .sono_gcc_cut_operation_counts
                        .entry(operation)
                        .or_default() += 1;
                }
            }
            self.depth = base_depth + relative_depth;
            let result = self.eval_compiled(graph, node, refs);
            self.depth = base_depth;
            match result {
                Ok(result) => *value = result,
                Err(error) => {
                    cut_error = Some(error);
                    break;
                }
            }
        }
        if let Some(started) = cut_started {
            self.sono_gcc_vm_cut_evaluation_time += started.elapsed();
        }
        if let Some(error) = cut_error {
            if used_overflow {
                if let Some(buf) = overflow_buf {
                    self.sono_gcc_overflow_inputs = buf;
                }
            }
            self.sono_gcc_active_depth -= 1;
            if let Some(started) = dispatch_started {
                self.sono_gcc_region_dispatch_time += started.elapsed();
            }
            return Some(Err(error));
        }

        self.evaluations += region.metrics.compiled_evaluations;
        if self.profiling {
            self.profile_function_dispatches += region.function_dispatch_count;
        }
        self.sono_gcc_regions_executed += 1;
        if self.profiling {
            let bucket = region.size_bucket();
            self.sono_gcc_region_size_executions[bucket] += 1;
            self.sono_gcc_region_size_cut_calls[bucket] += cut_count as u64;
        }
        let native_started = (self.profiling && is_outermost).then(std::time::Instant::now);
        let result = region.run(inputs);
        if let Some(started) = native_started {
            self.sono_gcc_native_execution_time += started.elapsed();
        }
        if used_overflow {
            if let Some(buf) = overflow_buf {
                self.sono_gcc_overflow_inputs = buf;
            }
        }
        self.sono_gcc_active_depth -= 1;
        if let Some(started) = dispatch_started {
            self.sono_gcc_region_dispatch_time += started.elapsed();
        }
        Some(Ok(result))
    }

    fn eval_compiled(
        &mut self,
        graph: &CompiledWatchGraph,
        index: usize,
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        let Some(&node) = graph.nodes.get(index) else {
            return self.eval(index);
        };
        if node.op == WatchOp::Const {
            self.evaluations += 1;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            if self.depth >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit at node {index}");
            }
            return Ok(f64::from_bits(node.payload));
        }
        if let Some(program) = self.sono_gcc_program.as_deref() {
            if program.has_region(index) {
                if let Some(result) = self.try_sono_gcc_region_compiled(graph, index, refs) {
                    return result.map(watch_single);
                }
            }
        }
        if node.op == WatchOp::GetConst {
            // Accounts for Get + Const(block) + Const(slot) identically to eval_compiled.
            self.evaluations += 1;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            if self.depth >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit at node {index}");
            }
            if self.profiling {
                self.profile_function_dispatches += 1;
            }
            if self.depth + 1 >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit");
            }
            self.evaluations += 2;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            let block = i64::from((node.payload >> 32) as u32 as i32);
            let slot = (node.payload & 0xffff_ffff) as usize;
            return Ok(watch_single(self.memory_get_fast(block, slot, refs)));
        }
        if node.op == WatchOp::SetConst {
            // Accounts for Set + Const(block) + Const(slot) identically, then evaluates value.
            self.evaluations += 1;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            if self.depth >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit at node {index}");
            }
            if self.profiling {
                self.profile_function_dispatches += 1;
            }
            let child_depth = self.depth + 1;
            if child_depth >= MAX_CALL_DEPTH {
                bail!("Watch execution exceeded the recursion limit");
            }
            self.evaluations += 2;
            if self.evaluations > self.max_evaluations {
                bail!("Watch execution exceeded the evaluation limit");
            }
            let block = i64::from((node.payload >> 32) as u32 as i32);
            let slot = (node.payload & 0xffff_ffff) as usize;
            let value_node = node.args_len;
            self.depth = child_depth;
            let value_res = self.eval_compiled_arg(graph, value_node, refs);
            self.depth -= 1;
            let value = value_res?;
            self.memory_set_fast(block, slot, value, index)?;
            return Ok(watch_single(value));
        }
        if node.op == WatchOp::Generic {
            return self.eval(index);
        }
        self.evaluations += 1;
        if self.evaluations > self.max_evaluations {
            bail!("Watch execution exceeded the evaluation limit");
        }
        if self.depth >= MAX_CALL_DEPTH {
            bail!("Watch execution exceeded the recursion limit at node {index}");
        }
        if self.profiling {
            self.profile_function_dispatches += 1;
        }
        let start = node.payload as usize;
        let len = node.args_len as usize;
        let args = &graph.args[start..start + len];
        self.depth += 1;
        let result = self.eval_compiled_op(graph, index, node.op, args, refs);
        self.depth -= 1;
        result.map(watch_single)
    }

    #[inline(always)]
    fn eval_compiled_arg(
        &mut self,
        graph: &CompiledWatchGraph,
        child: u32,
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        let index = child as usize;
        if let Some(&node) = graph.nodes.get(index) {
            if node.op == WatchOp::Const {
                self.evaluations += 1;
                if self.evaluations > self.max_evaluations {
                    bail!("Watch execution exceeded the evaluation limit");
                }
                if self.depth >= MAX_CALL_DEPTH {
                    bail!("Watch execution exceeded the recursion limit at node {index}");
                }
                return Ok(f64::from_bits(node.payload));
            }
        }
        self.eval_compiled(graph, index, refs)
    }

    fn eval_compiled_op(
        &mut self,
        graph: &CompiledWatchGraph,
        index: usize,
        op: WatchOp,
        args: &[u32],
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        let count = args.len();
        match op {
            WatchOp::Execute => {
                let mut result = 0.0;
                for &child in args {
                    result = self.eval_compiled(graph, child as usize, refs)?;
                    if self.break_signal.is_some() {
                        break;
                    }
                }
                Ok(result)
            }
            WatchOp::Execute0 => {
                for &child in args {
                    self.eval_compiled(graph, child as usize, refs)?;
                }
                Ok(0.0)
            }
            WatchOp::If => {
                if count != 3 {
                    bail!("If requires exactly three arguments");
                }
                let test = self.eval_compiled_arg(graph, args[0], refs)?;
                let selected = if test == 0.0 { args[2] } else { args[1] };
                self.eval_compiled_arg(graph, selected, refs)
            }
            WatchOp::SwitchIntegerWithDefault => {
                let discriminant = self.eval_compiled_arg(graph, args[0], refs)?;
                if count < 2 {
                    bail!("SwitchIntegerWithDefault requires a discriminant and default branch");
                }
                let selected = (0..count - 2)
                    .find(|branch| discriminant == *branch as f64)
                    .map(|branch| branch + 1)
                    .unwrap_or(count - 1);
                self.eval_compiled_arg(graph, args[selected], refs)
            }
            WatchOp::SwitchInteger => {
                let discriminant = self.eval_compiled_arg(graph, args[0], refs)?;
                let selected =
                    (0..count.saturating_sub(1)).find(|branch| discriminant == *branch as f64);
                match selected {
                    Some(branch) => self.eval_compiled_arg(graph, args[branch + 1], refs),
                    None => Ok(0.0),
                }
            }
            WatchOp::SwitchWithDefault => {
                if count < 2 || count % 2 != 0 {
                    bail!("SwitchWithDefault requires a discriminant, test/consequent pairs, and default");
                }
                let discriminant = self.eval_compiled_arg(graph, args[0], refs)?;
                for pair in 0..(count - 2) / 2 {
                    if discriminant == self.eval_compiled_arg(graph, args[1 + pair * 2], refs)? {
                        return self.eval_compiled_arg(graph, args[2 + pair * 2], refs);
                    }
                }
                self.eval_compiled_arg(graph, args[count - 1], refs)
            }
            WatchOp::Switch => {
                if count == 0 || count % 2 == 0 {
                    bail!("Switch requires a discriminant and test/consequent pairs");
                }
                let discriminant = self.eval_compiled_arg(graph, args[0], refs)?;
                for pair in 0..(count - 1) / 2 {
                    if discriminant == self.eval_compiled_arg(graph, args[1 + pair * 2], refs)? {
                        return self.eval_compiled_arg(graph, args[2 + pair * 2], refs);
                    }
                }
                Ok(0.0)
            }
            WatchOp::JumpLoop => {
                if count == 0 {
                    return Ok(0.0);
                }
                let mut selected = 0;
                loop {
                    let result = self.eval_compiled_arg(graph, args[selected], refs)?;
                    if self.break_signal.is_some() || selected == count - 1 {
                        return Ok(result);
                    }
                    if !result.is_finite()
                        || result.fract() != 0.0
                        || result < 0.0
                        || result >= count as f64
                    {
                        return Ok(0.0);
                    }
                    selected = result as usize;
                }
            }
            WatchOp::While => {
                if count != 1 && count != 2 {
                    bail!("While requires a body, or a legacy condition and body; got {count} arguments");
                }
                let (condition, body) = if count == 1 {
                    (None, args[0])
                } else {
                    (Some(args[0]), args[1])
                };
                self.block_depth += 1;
                let loop_depth = self.block_depth;
                let result = (|| -> Result<f64> {
                    loop {
                        if let Some(cond) = condition {
                            if self.eval_compiled_arg(graph, cond, refs)? == 0.0 {
                                return Ok(0.0);
                            }
                        }
                        self.eval_compiled_arg(graph, body, refs)?;
                    }
                })();
                self.block_depth -= 1;
                self.finish_execution_block(loop_depth, result)
            }
            WatchOp::DoWhile => {
                if count != 2 {
                    bail!("DoWhile requires body and test arguments, got {count}");
                }
                self.block_depth += 1;
                let loop_depth = self.block_depth;
                let result = (|| -> Result<f64> {
                    loop {
                        self.eval_compiled_arg(graph, args[0], refs)?;
                        if self.eval_compiled_arg(graph, args[1], refs)? == 0.0 {
                            return Ok(0.0);
                        }
                    }
                })();
                self.block_depth -= 1;
                self.finish_execution_block(loop_depth, result)
            }
            WatchOp::Block => {
                if count != 1 {
                    bail!("Block requires exactly one argument");
                }
                self.block_depth += 1;
                let depth = self.block_depth;
                let result = self.eval_compiled_arg(graph, args[0], refs);
                self.block_depth -= 1;
                self.finish_execution_block(depth, result)
            }
            WatchOp::Break => {
                if count != 2 {
                    bail!("Break requires a block count and return value");
                }
                let break_count = index_of(self.eval_compiled_arg(graph, args[0], refs)?)?;
                let value = self.eval_compiled_arg(graph, args[1], refs)?;
                if self.block_depth == 0 {
                    bail!("Break executed outside a Block");
                }
                if break_count == 0 || break_count > self.block_depth {
                    bail!(
                        "Break count {break_count} is outside the active block depth {}",
                        self.block_depth
                    );
                }
                self.break_signal = Some((self.block_depth - break_count + 1, value));
                Err(anyhow::Error::new(BreakUnwind))
            }
            WatchOp::Get => {
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let slot = self.eval_compiled_arg(graph, args[1], refs)?;
                let Ok(block) = integer(block, "block id") else {
                    return Ok(0.0);
                };
                let Ok(slot) = index_of(slot) else {
                    return Ok(0.0);
                };
                Ok(self.memory_get_fast(block, slot, refs))
            }
            WatchOp::GetShifted => {
                let block = self.eval_compiled_arg(graph, args[0], refs)?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                let y = self.eval_compiled_arg(graph, args[2], refs)?;
                let stride = self.eval_compiled_arg(graph, args[3], refs)?;
                let Ok(block) = integer(block, "block id") else {
                    return Ok(0.0);
                };
                let Ok(slot) = index_of(shifted_index(x, y, stride)) else {
                    return Ok(0.0);
                };
                Ok(self.memory_get_fast(block, slot, refs))
            }
            WatchOp::Set
            | WatchOp::SetAdd
            | WatchOp::SetSubtract
            | WatchOp::SetMultiply
            | WatchOp::SetDivide
            | WatchOp::SetMod
            | WatchOp::SetRem
            | WatchOp::SetPower => {
                let block = integer(self.eval_compiled_arg(graph, args[0], refs)?, "block id")?;
                let slot =
                    watch_memory_index(block, self.eval_compiled_arg(graph, args[1], refs)?)?;
                let old = if op == WatchOp::Set {
                    None
                } else {
                    Some(slot.map_or(0.0, |s| self.memory_get_fast(block, s, refs)))
                };
                let value = self.eval_compiled_arg(graph, args[2], refs)?;
                let result = if op == WatchOp::Set {
                    value
                } else {
                    let old = old.unwrap_or(0.0);
                    match op {
                        WatchOp::SetAdd => old + value,
                        WatchOp::SetSubtract => old - value,
                        WatchOp::SetMultiply => old * value,
                        WatchOp::SetDivide => old / value,
                        WatchOp::SetMod => mathematical_modulus(old, value)?,
                        WatchOp::SetRem => remainder(old, value),
                        WatchOp::SetPower => old.powf(value),
                        _ => unreachable!(),
                    }
                };
                if let Some(s) = slot {
                    self.memory_set_fast(block, s, result, index)?;
                }
                Ok(result)
            }
            WatchOp::SetShifted
            | WatchOp::SetAddShifted
            | WatchOp::SetSubtractShifted
            | WatchOp::SetMultiplyShifted
            | WatchOp::SetDivideShifted
            | WatchOp::SetModShifted
            | WatchOp::SetRemShifted
            | WatchOp::SetPowerShifted => {
                let block = integer(self.eval_compiled_arg(graph, args[0], refs)?, "block id")?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                let y = self.eval_compiled_arg(graph, args[2], refs)?;
                let stride = self.eval_compiled_arg(graph, args[3], refs)?;
                let slot = watch_memory_index(block, shifted_index(x, y, stride))?;
                let old = if op == WatchOp::SetShifted {
                    None
                } else {
                    Some(slot.map_or(0.0, |s| self.memory_get_fast(block, s, refs)))
                };
                let value = self.eval_compiled_arg(graph, args[4], refs)?;
                let result = if op == WatchOp::SetShifted {
                    value
                } else {
                    let old = old.unwrap_or(0.0);
                    match op {
                        WatchOp::SetAddShifted => old + value,
                        WatchOp::SetSubtractShifted => old - value,
                        WatchOp::SetMultiplyShifted => old * value,
                        WatchOp::SetDivideShifted => old / value,
                        WatchOp::SetModShifted => mathematical_modulus(old, value)?,
                        WatchOp::SetRemShifted => remainder(old, value),
                        WatchOp::SetPowerShifted => old.powf(value),
                        _ => unreachable!(),
                    }
                };
                if let Some(s) = slot {
                    self.memory_set_fast(block, s, result, index)?;
                }
                Ok(result)
            }
            WatchOp::IncrementPre
            | WatchOp::IncrementPost
            | WatchOp::DecrementPre
            | WatchOp::DecrementPost => {
                if count != 2 {
                    bail!("increment/decrement requires exactly 2 arguments, got {count}");
                }
                let block = integer(self.eval_compiled_arg(graph, args[0], refs)?, "block id")?;
                let slot =
                    watch_memory_index(block, self.eval_compiled_arg(graph, args[1], refs)?)?;
                let old = slot.map_or(0.0, |s| self.memory_get_fast(block, s, refs));
                let new = if matches!(op, WatchOp::IncrementPre | WatchOp::IncrementPost) {
                    old + 1.0
                } else {
                    old - 1.0
                };
                if let Some(s) = slot {
                    self.memory_set_fast(block, s, new, index)?;
                }
                Ok(
                    if matches!(op, WatchOp::IncrementPre | WatchOp::DecrementPre) {
                        old
                    } else {
                        new
                    },
                )
            }
            WatchOp::Add => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc + v);
                }
                Ok(acc)
            }
            WatchOp::Subtract => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc - v);
                }
                Ok(acc)
            }
            WatchOp::Multiply => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc * v);
                }
                Ok(acc)
            }
            WatchOp::Divide => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc / v);
                }
                Ok(acc)
            }
            WatchOp::Power => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(acc.powf(v));
                }
                Ok(acc)
            }
            WatchOp::Mod => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(mathematical_modulus(acc, v)?);
                }
                Ok(acc)
            }
            WatchOp::Rem => {
                let Some((&first, rest)) = args.split_first() else {
                    bail!("variadic function requires an argument");
                };
                let mut acc = watch_single(self.eval_compiled_arg(graph, first, refs)?);
                for &child in rest {
                    let v = watch_single(self.eval_compiled_arg(graph, child, refs)?);
                    acc = watch_single(remainder(acc, v));
                }
                Ok(acc)
            }
            WatchOp::Min | WatchOp::Max => {
                if count != 2 {
                    bail!("Min/Max requires exactly two arguments");
                }
                let lhs = self.eval_compiled_arg(graph, args[0], refs)?;
                let rhs = self.eval_compiled_arg(graph, args[1], refs)?;
                Ok(if op == WatchOp::Min {
                    lhs.min(rhs)
                } else {
                    lhs.max(rhs)
                })
            }
            WatchOp::Equal
            | WatchOp::NotEqual
            | WatchOp::Greater
            | WatchOp::GreaterOr
            | WatchOp::Less
            | WatchOp::LessOr => {
                if count != 2 {
                    bail!("comparison requires exactly two arguments");
                }
                let left = self.eval_compiled_arg(graph, args[0], refs)?;
                let right = self.eval_compiled_arg(graph, args[1], refs)?;
                Ok(truth(match op {
                    WatchOp::Equal => left == right,
                    WatchOp::NotEqual => left != right,
                    WatchOp::Greater => left > right,
                    WatchOp::GreaterOr => left >= right,
                    WatchOp::Less => left < right,
                    WatchOp::LessOr => left <= right,
                    _ => unreachable!(),
                }))
            }
            WatchOp::And => {
                if count == 0 {
                    bail!("And requires at least one argument");
                }
                let mut result = 0.0;
                for &child in args {
                    result = self.eval_compiled_arg(graph, child, refs)?;
                    if result == 0.0 {
                        return Ok(0.0);
                    }
                }
                Ok(result)
            }
            WatchOp::Or => {
                if count == 0 {
                    bail!("Or requires at least one argument");
                }
                for &child in args {
                    let value = self.eval_compiled_arg(graph, child, refs)?;
                    if value != 0.0 {
                        return Ok(value);
                    }
                }
                Ok(0.0)
            }
            WatchOp::Negate
            | WatchOp::Abs
            | WatchOp::Not
            | WatchOp::Trunc
            | WatchOp::Floor
            | WatchOp::Ceil
            | WatchOp::Round
            | WatchOp::Frac
            | WatchOp::Sign
            | WatchOp::Sin
            | WatchOp::Cos
            | WatchOp::Tan
            | WatchOp::Arcsin
            | WatchOp::Arccos
            | WatchOp::Arctan
            | WatchOp::Log
            | WatchOp::EaseInQuad
            | WatchOp::EaseOutQuad
            | WatchOp::EaseInOutQuad
            | WatchOp::EaseOutInQuad
            | WatchOp::EaseInCubic
            | WatchOp::EaseOutCubic
            | WatchOp::EaseInOutCubic
            | WatchOp::EaseOutInCubic => {
                if count != 1 {
                    bail!("unary Watch function requires exactly one argument");
                }
                let v = self.eval_compiled_arg(graph, args[0], refs)?;
                Ok(match op {
                    WatchOp::Negate => -v,
                    WatchOp::Abs => v.abs(),
                    WatchOp::Not => truth(v == 0.0),
                    WatchOp::Trunc => trunc(v),
                    WatchOp::Floor => floor(v),
                    WatchOp::Ceil => ceil(v),
                    WatchOp::Round => round(v),
                    WatchOp::Frac => v - v.trunc(),
                    WatchOp::Sign => v.signum(),
                    WatchOp::Sin => v.sin(),
                    WatchOp::Cos => v.cos(),
                    WatchOp::Tan => v.tan(),
                    WatchOp::Arcsin => v.asin(),
                    WatchOp::Arccos => v.acos(),
                    WatchOp::Arctan => v.atan(),
                    WatchOp::Log => v.ln(),
                    WatchOp::EaseInQuad => ease_curve("Quad", "In", v),
                    WatchOp::EaseOutQuad => ease_curve("Quad", "Out", v),
                    WatchOp::EaseInOutQuad => ease_curve("Quad", "InOut", v),
                    WatchOp::EaseOutInQuad => ease_curve("Quad", "OutIn", v),
                    WatchOp::EaseInCubic => ease_curve("Cubic", "In", v),
                    WatchOp::EaseOutCubic => ease_curve("Cubic", "Out", v),
                    WatchOp::EaseInOutCubic => ease_curve("Cubic", "InOut", v),
                    WatchOp::EaseOutInCubic => ease_curve("Cubic", "OutIn", v),
                    _ => unreachable!(),
                })
            }
            WatchOp::Arctan2 => {
                if count != 2 {
                    bail!("Arctan2 requires exactly two arguments");
                }
                let y = self.eval_compiled_arg(graph, args[0], refs)?;
                let x = self.eval_compiled_arg(graph, args[1], refs)?;
                Ok(y.atan2(x))
            }
            WatchOp::Clamp => {
                if count != 3 {
                    bail!("Clamp requires exactly three arguments, got {count}");
                }
                let x = self.eval_compiled_arg(graph, args[0], refs)?;
                let a = self.eval_compiled_arg(graph, args[1], refs)?;
                let b = self.eval_compiled_arg(graph, args[2], refs)?;
                Ok(if x < a {
                    a
                } else if x > b {
                    b
                } else {
                    x
                })
            }
            WatchOp::Lerp | WatchOp::LerpClamped => {
                if count != 3 {
                    bail!("Lerp requires exactly 3 arguments, got {count}");
                }
                let x = self.eval_compiled_arg(graph, args[0], refs)?;
                let a = self.eval_compiled_arg(graph, args[1], refs)?;
                let b = self.eval_compiled_arg(graph, args[2], refs)?;
                let t = if op == WatchOp::LerpClamped {
                    b.clamp(0.0, 1.0)
                } else {
                    b
                };
                Ok(single_add(x, single_multiply(single_subtract(a, x), t)))
            }
            WatchOp::Unlerp | WatchOp::UnlerpClamped => {
                if count != 3 {
                    bail!("Unlerp requires exactly 3 arguments, got {count}");
                }
                let x = self.eval_compiled_arg(graph, args[0], refs)?;
                let a = self.eval_compiled_arg(graph, args[1], refs)?;
                let b = self.eval_compiled_arg(graph, args[2], refs)?;
                let t = single_divide(single_subtract(b, x), single_subtract(a, x));
                Ok(if op == WatchOp::UnlerpClamped {
                    t.clamp(0.0, 1.0)
                } else {
                    t
                })
            }
            WatchOp::Remap | WatchOp::RemapClamped => {
                if count != 5 {
                    bail!("Remap requires exactly 5 arguments, got {count}");
                }
                let from_min = self.eval_compiled_arg(graph, args[0], refs)?;
                let from_max = self.eval_compiled_arg(graph, args[1], refs)?;
                let to_min = self.eval_compiled_arg(graph, args[2], refs)?;
                let to_max = self.eval_compiled_arg(graph, args[3], refs)?;
                let value = self.eval_compiled_arg(graph, args[4], refs)?;
                let t = single_divide(
                    single_subtract(value, from_min),
                    single_subtract(from_max, from_min),
                );
                let t = if op == WatchOp::RemapClamped {
                    t.clamp(0.0, 1.0)
                } else {
                    t
                };
                Ok(single_add(
                    to_min,
                    single_multiply(single_subtract(to_max, to_min), t),
                ))
            }
            WatchOp::HasSkinSprite | WatchOp::HasEffectClip | WatchOp::HasParticleEffect => {
                if count != 1 {
                    bail!("Has* requires exactly one argument, got {count}");
                }
                let resource =
                    integer(self.eval_compiled_arg(graph, args[0], refs)?, "resource id")?;
                let exists = match op {
                    WatchOp::HasSkinSprite => u32::try_from(resource)
                        .is_ok_and(|id| self.context.skin_sprites.contains(&id)),
                    WatchOp::HasEffectClip => u32::try_from(resource)
                        .is_ok_and(|id| self.context.effect_clips.contains(&id)),
                    _ => u32::try_from(resource)
                        .is_ok_and(|id| self.context.particle_effects.contains(&id)),
                };
                Ok(truth(exists))
            }
            WatchOp::BeatToTime => {
                if count != 1 {
                    bail!("BeatToTime requires exactly one argument");
                }
                let beat = self.eval_compiled_arg(graph, args[0], refs)?;
                self.context.beat_to_time(beat)
            }
            WatchOp::BeatToBPM => {
                if count != 1 {
                    bail!("BeatToBPM requires exactly one argument");
                }
                let beat = self.eval_compiled_arg(graph, args[0], refs)?;
                self.context.bpm_at_beat(beat)
            }
            WatchOp::TimeToScaledTime => {
                if count != 1 {
                    bail!("TimeToScaledTime requires exactly one argument");
                }
                let time = self.eval_compiled_arg(graph, args[0], refs)?;
                self.context.scaled_time(time)
            }
            WatchOp::TimeToTimeScale => {
                if count != 1 {
                    bail!("TimeToTimeScale requires exactly one argument");
                }
                let time = self.eval_compiled_arg(graph, args[0], refs)?;
                self.context.time_to_timescale(time)
            }
            WatchOp::Draw => {
                if count != 11 && count != 14 {
                    bail!("Draw requires 11 or 14 arguments, got {count}");
                }
                let mut vals = [0.0_f64; 14];
                for (i, &child) in args.iter().enumerate() {
                    vals[i] = self.eval_compiled_arg(graph, child, refs)?;
                }
                if vals[0] == -1.0 {
                    return Ok(0.0);
                }
                let sprite_id = integer(vals[0], "sprite id")?;
                let sprite_id =
                    u32::try_from(sprite_id).context("sprite id is outside u32 range")?;
                self.display_list.sprites.push(SpriteDraw {
                    sprite_id,
                    corners: [
                        [vals[1], vals[2]],
                        [vals[3], vals[4]],
                        [vals[5], vals[6]],
                        [vals[7], vals[8]],
                    ],
                    z: if count == 14 {
                        [vals[9], vals[11], vals[12], vals[13]]
                    } else {
                        [vals[9]; 4]
                    },
                    alpha: vals[10],
                    source_uv: full_source_uv(),
                    provenance: Some(DrawProvenance {
                        entity_id: self.context.entity_id,
                        archetype: self.context.entity_archetype.clone(),
                        callback: self.context.callback_name.clone(),
                        callback_node: self.context.callback_node,
                        draw_node: index,
                    }),
                    trace: None,
                });
                Ok(0.0)
            }
            WatchOp::Const | WatchOp::GetConst | WatchOp::SetConst | WatchOp::Generic => {
                self.eval(index)
            }
        }
    }
}

/// Evaluate the documented Sonolus easing families. The easings.net reference
/// distinguishes its InOutBack and InOutElastic curves from simple half-curve
/// composition. OutIn is composed from the listed Out and In curves; extrapolation
/// outside [0, 1] follows these formulas without clamping.
pub(crate) fn ease_curve(family: &str, direction: &str, value: f64) -> f64 {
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
            _ => unreachable!("family validated by caller"),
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
            _ => unreachable!("family validated by caller"),
        }
    }

    match direction {
        "In" => ease_in(family, value),
        "Out" => ease_out(family, value),
        "InOut" => match family {
            "Back" => {
                const C1: f64 = 1.70158;
                let c2 = C1 * 1.525;
                if value < 0.5 {
                    let doubled = 2.0 * value;
                    doubled * doubled * ((c2 + 1.0) * doubled - c2) / 2.0
                } else {
                    let shifted = 2.0 * value - 2.0;
                    (shifted * shifted * ((c2 + 1.0) * shifted + c2) + 2.0) / 2.0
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
            _ if value < 0.5 => ease_in(family, value * 2.0) / 2.0,
            _ => ease_out(family, value * 2.0 - 1.0) / 2.0 + 0.5,
        },
        "OutIn" => {
            if value < 0.5 {
                ease_out(family, value * 2.0) / 2.0
            } else {
                ease_in(family, value * 2.0 - 1.0) / 2.0 + 0.5
            }
        }
        _ => unreachable!("direction validated by caller"),
    }
}

#[cfg(test)]
mod easing_tests {
    use super::{ease_curve, is_supported_easing, DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    const FAMILIES: [&str; 9] = [
        "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
    ];
    const DIRECTIONS: [&str; 4] = ["In", "Out", "InOut", "OutIn"];

    fn reference_in(family: &str, x: f64) -> f64 {
        let pi = std::f64::consts::PI;
        match family {
            "Sine" => 1.0 - (x * pi / 2.0).cos(),
            "Quad" => x * x,
            "Cubic" => x * x * x,
            "Quart" => x.powi(4),
            "Quint" => x.powi(5),
            "Expo" => {
                if x == 0.0 {
                    0.0
                } else {
                    (2.0_f64).powf(10.0 * x - 10.0)
                }
            }
            "Circ" => 1.0 - (1.0 - x * x).sqrt(),
            "Back" => {
                const C1: f64 = 1.70158;
                (C1 + 1.0) * x * x * x - C1 * x * x
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    -((2.0_f64).powf(10.0 * x - 10.0)
                        * ((10.0 * x - 10.75) * (2.0 * pi / 3.0)).sin())
                }
            }
            _ => unreachable!(),
        }
    }

    fn reference_out(family: &str, x: f64) -> f64 {
        let pi = std::f64::consts::PI;
        match family {
            "Sine" => (x * pi / 2.0).sin(),
            "Quad" => 1.0 - (1.0 - x) * (1.0 - x),
            "Cubic" => 1.0 - (1.0 - x).powi(3),
            "Quart" => 1.0 - (1.0 - x).powi(4),
            "Quint" => 1.0 - (1.0 - x).powi(5),
            "Expo" => {
                if x == 1.0 {
                    1.0
                } else {
                    1.0 - (2.0_f64).powf(-10.0 * x)
                }
            }
            "Circ" => (1.0 - (x - 1.0) * (x - 1.0)).sqrt(),
            "Back" => {
                const C1: f64 = 1.70158;
                1.0 + (C1 + 1.0) * (x - 1.0).powi(3) + C1 * (x - 1.0).powi(2)
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    (2.0_f64).powf(-10.0 * x) * ((10.0 * x - 0.75) * (2.0 * pi / 3.0)).sin() + 1.0
                }
            }
            _ => unreachable!(),
        }
    }

    fn reference_in_out(family: &str, x: f64) -> f64 {
        let pi = std::f64::consts::PI;
        match family {
            "Sine" => -((pi * x).cos() - 1.0) / 2.0,
            "Quad" => {
                if x < 0.5 {
                    2.0 * x * x
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(2) / 2.0
                }
            }
            "Cubic" => {
                if x < 0.5 {
                    4.0 * x.powi(3)
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
                }
            }
            "Quart" => {
                if x < 0.5 {
                    8.0 * x.powi(4)
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(4) / 2.0
                }
            }
            "Quint" => {
                if x < 0.5 {
                    16.0 * x.powi(5)
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(5) / 2.0
                }
            }
            "Expo" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else if x < 0.5 {
                    (2.0_f64).powf(20.0 * x - 10.0) / 2.0
                } else {
                    (2.0 - (2.0_f64).powf(-20.0 * x + 10.0)) / 2.0
                }
            }
            "Circ" => {
                if x < 0.5 {
                    (1.0 - (1.0 - (2.0 * x).powi(2)).sqrt()) / 2.0
                } else {
                    ((1.0 - (-2.0 * x + 2.0).powi(2)).sqrt() + 1.0) / 2.0
                }
            }
            "Back" => {
                const C1: f64 = 1.70158;
                let c2 = C1 * 1.525;
                if x < 0.5 {
                    (2.0 * x).powi(2) * ((c2 + 1.0) * 2.0 * x - c2) / 2.0
                } else {
                    ((2.0 * x - 2.0).powi(2) * ((c2 + 1.0) * (2.0 * x - 2.0) + c2) + 2.0) / 2.0
                }
            }
            "Elastic" => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    let c5 = 2.0 * pi / 4.5;
                    if x < 0.5 {
                        -((2.0_f64).powf(20.0 * x - 10.0) * ((20.0 * x - 11.125) * c5).sin()) / 2.0
                    } else {
                        ((2.0_f64).powf(-20.0 * x + 10.0) * ((20.0 * x - 11.125) * c5).sin()) / 2.0
                            + 1.0
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    fn reference_out_in(family: &str, x: f64) -> f64 {
        if x < 0.5 {
            reference_out(family, x * 2.0) / 2.0
        } else {
            reference_in(family, x * 2.0 - 1.0) / 2.0 + 0.5
        }
    }

    fn reference(family: &str, direction: &str, x: f64) -> f64 {
        match direction {
            "In" => reference_in(family, x),
            "Out" => reference_out(family, x),
            "InOut" => reference_in_out(family, x),
            // Sonolus lists OutIn but links its easing guide to a reference
            // that does not define that variant; derive it as Out then In.
            "OutIn" => reference_out_in(family, x),
            _ => unreachable!(),
        }
    }

    #[test]
    fn documented_easings_preserve_nan_instead_of_clamping() {
        for family in FAMILIES {
            for direction in DIRECTIONS {
                assert!(
                    ease_curve(family, direction, f64::NAN).is_nan(),
                    "{direction}{family}"
                );
            }
        }
    }

    #[test]
    fn all_36_documented_names_match_independent_easing_reference_vectors() {
        let samples = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0];
        let mut encoded_nodes = Vec::<Value>::new();
        let mut cases = Vec::new();
        for family in FAMILIES {
            for direction in DIRECTIONS {
                let name = format!("Ease{direction}{family}");
                assert!(
                    is_supported_easing(&name),
                    "catalog entry {name} is not dispatched"
                );
                for value in samples {
                    let input_node = encoded_nodes.len();
                    encoded_nodes.push(json!({"value": value}));
                    let function_node = encoded_nodes.len();
                    encoded_nodes.push(json!({"func": name, "args": [input_node]}));
                    cases.push((function_node, family, direction, value));
                }
            }
        }
        assert_eq!(cases.len(), 36 * samples.len());

        let nodes: Vec<EngineNode> = serde_json::from_value(Value::Array(encoded_nodes)).unwrap();
        let mut vm = WatchVm::new(&nodes);
        for (node, family, direction, input) in cases {
            let expected = f64::from(reference(family, direction, input) as f32);
            let actual = vm.execute(node).unwrap();
            assert!(
                actual == expected,
                "Ease{direction}{family}({input}) produced {actual}, binary32 reference gives {expected}"
            );
        }
    }

    #[test]
    fn every_easing_rejects_wrong_arity_before_evaluating_arguments() {
        for family in FAMILIES {
            for direction in DIRECTIONS {
                let name = format!("Ease{direction}{family}");
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0},
                    {"func": "DebugLog", "args": [0]},
                    {"value": 0.5},
                    {"func": name, "args": [1, 2]}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let error = vm.execute(3).unwrap_err();
                assert!(
                    format!("{error:#}").contains(&format!("{name} requires exactly one argument")),
                    "{name} returned unexpected arity error: {error:#}"
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{name} evaluated an operand before rejecting arity"
                );
            }
        }
    }

    #[test]
    fn every_easing_evaluates_its_single_argument_once() {
        for family in FAMILIES {
            for direction in DIRECTIONS {
                let name = format!("Ease{direction}{family}");
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 0.375},
                    {"func": "DebugLog", "args": [0]},
                    {"func": name, "args": [1]}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(2).unwrap();
                let expected = reference(family, direction, 0.0);
                assert_eq!(result, expected, "{name} result");
                assert!(
                    matches!(
                        vm.debug_events.as_slice(),
                        [DebugEvent::Log { value, .. }] if *value == 0.375
                    ),
                    "{name} did not evaluate its only argument exactly once"
                );
            }
        }
    }
}

/// Validate the required numeric level fields for Sonolus' automatic timing
/// archetypes before import defaults can turn absent fields into zeroes.
pub(crate) fn validate_standard_timing_entity_data(
    archetype: &str,
    data: &serde_json::Value,
    entity_index: usize,
) -> Result<()> {
    let required = match archetype {
        "#BPM_CHANGE" => &["#BEAT", "#BPM"][..],
        "#TIMESCALE_CHANGE" => &["#BEAT", "#TIMESCALE"][..],
        _ => return Ok(()),
    };
    let Some(data) = data.as_array() else {
        // The general level-data importer reports the invalid data shape.
        return Ok(());
    };
    for name in required {
        let value = data
            .iter()
            .find(|entry| entry.get("name").and_then(serde_json::Value::as_str) == Some(name))
            .and_then(|entry| entry.get("value"))
            .and_then(serde_json::Value::as_f64);
        if value.is_none() {
            bail!(
                "level entity {entity_index} ({archetype}) must provide numeric data field {name}"
            );
        }
    }
    Ok(())
}

/// Build the beat-keyed BPM map shared by the native and browser Watch hosts.
pub(crate) fn build_bpm_map(
    changes: impl IntoIterator<Item = (f64, f64, usize)>,
) -> Result<Vec<(f64, f64)>> {
    let mut changes = changes.into_iter().collect::<Vec<_>>();
    for (beat, bpm, entity_id) in &changes {
        if !beat.is_finite() || !bpm.is_finite() || *bpm <= 0.0 {
            bail!("#BPM_CHANGE entity {entity_id} has invalid beat/BPM ({beat}, {bpm})");
        }
    }
    changes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    Ok(changes
        .into_iter()
        .map(|(beat, bpm, _)| (beat, bpm))
        .collect())
}

impl VmContext {
    pub fn scaled_time(&self, time: f64) -> Result<f64> {
        let (anchor_time, anchor_scaled) = self
            .time_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .copied()
            .or_else(|| self.time_map.first().copied())
            .context("scaled-time conversion requires a configured time map")?;
        Ok(anchor_scaled + (time - anchor_time) * self.time_to_timescale(time)?)
    }
    pub fn time_to_timescale(&self, time: f64) -> Result<f64> {
        Ok(self
            .timescale_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .map(|(_, scale)| *scale)
            .unwrap_or(1.0))
    }
    fn time_to_starting_time(&self, time: f64) -> Result<f64> {
        Ok(self
            .timescale_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .map(|(at, _)| *at)
            .unwrap_or(0.0))
    }
    fn time_to_starting_scaled_time(&self, time: f64) -> Result<f64> {
        let starting_time = self
            .timescale_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .map(|(at, _)| *at)
            .unwrap_or(0.0);
        self.scaled_time(starting_time)
    }
    /// Build the time-keyed scale and integrated scaled-time maps from the
    /// standard beat-valued level entities. This transformation is shared by
    /// both Watch hosts so their timeline semantics cannot drift.
    pub(crate) fn build_timescale_maps_from_beats(
        &self,
        changes: impl IntoIterator<Item = (f64, f64, usize)>,
    ) -> Result<(Vec<(f64, f64)>, Vec<(f64, f64)>)> {
        let mut converted = Vec::new();
        for (beat, scale, entity_id) in changes {
            if !beat.is_finite() || !scale.is_finite() {
                bail!(
                    "#TIMESCALE_CHANGE entity {entity_id} has invalid beat/timescale ({beat}, {scale})"
                );
            }
            converted.push((self.beat_to_time(beat)?, scale, entity_id));
        }
        converted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        let timescale_map = converted
            .iter()
            .map(|(time, scale, _)| (*time, *scale))
            .collect::<Vec<_>>();

        // Scaled time is the integral of the active timescale from time zero.
        // Keep zero as an anchor so both positive and negative timestamps have
        // a defined, deterministic value.
        let scale_at_zero = timescale_map
            .iter()
            .rev()
            .find(|(time, _)| *time <= 0.0)
            .map(|(_, scale)| *scale)
            .unwrap_or(1.0);
        let mut points: Vec<(f64, f64)> = vec![(0.0, 0.0)];
        let mut cursor_time = 0.0;
        let mut cursor_scaled = 0.0;
        let mut scale = scale_at_zero;
        for (time, next_scale, _) in converted.iter().filter(|(time, _, _)| *time > 0.0) {
            cursor_scaled += (*time - cursor_time) * scale;
            points.push((*time, cursor_scaled));
            cursor_time = *time;
            scale = *next_scale;
        }
        cursor_time = 0.0;
        cursor_scaled = 0.0;
        for (time, scale_before, _) in converted.iter().rev().filter(|(time, _, _)| *time < 0.0) {
            cursor_scaled -= (cursor_time - *time) * *scale_before;
            points.push((*time, cursor_scaled));
            cursor_time = *time;
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok((points, timescale_map))
    }
    pub(crate) fn beat_to_time(&self, beat: f64) -> Result<f64> {
        if self.bpm_map.is_empty() {
            bail!("beat conversion requires a configured BPM map");
        }
        let mut elapsed = 0.0;
        let mut previous_beat = self.bpm_map[0].0;
        let mut bpm = self.bpm_map[0].1;
        for (next_beat, next_bpm) in self.bpm_map.iter().copied().skip(1) {
            if beat <= next_beat {
                return Ok(elapsed + (beat - previous_beat) * 60.0 / bpm);
            }
            elapsed += (next_beat - previous_beat) * 60.0 / bpm;
            previous_beat = next_beat;
            bpm = next_bpm;
        }
        Ok(elapsed + (beat - previous_beat) * 60.0 / bpm)
    }
    fn beat_to_starting_time(&self, beat: f64) -> Result<f64> {
        let starting_beat = self
            .bpm_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= beat)
            .or_else(|| self.bpm_map.first())
            .map(|(at, _)| *at)
            .context("beat conversion requires a configured BPM map")?;
        self.beat_to_time(starting_beat)
    }
    fn beat_to_starting_beat(&self, beat: f64) -> Result<f64> {
        self.bpm_map
            .iter()
            .rev()
            .find(|(at, _)| *at <= beat)
            .or_else(|| self.bpm_map.first())
            .map(|(at, _)| *at)
            .context("BPM query requires a configured BPM map")
    }
    fn bpm_at_beat(&self, beat: f64) -> Result<f64> {
        self.bpm_map
            .iter()
            .rev()
            .find(|(b, _)| *b <= beat)
            .map(|(_, v)| *v)
            .or_else(|| self.bpm_map.first().map(|(_, v)| *v))
            .context("BPM query requires a configured BPM map")
    }
}

pub(crate) fn temporary_memory_floor(nodes: &[crate::watch::EngineNode]) -> usize {
    fn constant_argument(
        nodes: &[crate::watch::EngineNode],
        node: &crate::watch::EngineNode,
        argument: usize,
    ) -> Option<f64> {
        let child = node.args.get(argument)?.as_u64()? as usize;
        nodes.get(child)?.value.as_ref()?.as_f64()
    }

    fn reserve_range(
        floor: &mut usize,
        block: Option<f64>,
        start: Option<f64>,
        count: Option<f64>,
    ) {
        let Some(block) = block else {
            *floor = TEMPORARY_MEMORY_SLOTS;
            return;
        };
        if block != TEMPORARY_MEMORY_BLOCK as f64 {
            return;
        }
        let Some(start) =
            start.filter(|value| value.is_finite() && value.fract() == 0.0 && *value >= 0.0)
        else {
            *floor = TEMPORARY_MEMORY_SLOTS;
            return;
        };
        let Some(count) =
            count.filter(|value| value.is_finite() && value.fract() == 0.0 && *value >= 0.0)
        else {
            *floor = TEMPORARY_MEMORY_SLOTS;
            return;
        };
        let end = (start as usize)
            .saturating_add(count as usize)
            .min(TEMPORARY_MEMORY_SLOTS);
        *floor = (*floor).max(end);
    }

    let mut floor = 0;
    for node in nodes {
        let Some(name) = node.func.as_deref() else {
            continue;
        };
        match name {
            "Get" | "GetPointed" => {
                if name == "GetPointed" {
                    floor = TEMPORARY_MEMORY_SLOTS;
                } else {
                    reserve_range(
                        &mut floor,
                        constant_argument(nodes, node, 0),
                        constant_argument(nodes, node, 1),
                        Some(1.0),
                    );
                }
            }
            "Set" | "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod"
            | "SetRem" | "SetPower" | "IncrementPost" | "IncrementPre" | "DecrementPost"
            | "DecrementPre" => reserve_range(
                &mut floor,
                constant_argument(nodes, node, 0),
                constant_argument(nodes, node, 1),
                Some(1.0),
            ),
            "GetShifted" => {
                let slot = match (
                    constant_argument(nodes, node, 1),
                    constant_argument(nodes, node, 2),
                    constant_argument(nodes, node, 3),
                ) {
                    (Some(x), Some(y), Some(stride)) => Some(shifted_index(x, y, stride)),
                    _ => None,
                };
                reserve_range(
                    &mut floor,
                    constant_argument(nodes, node, 0),
                    slot,
                    Some(1.0),
                );
            }
            "SetShifted" | "SetAddShifted" | "SetSubtractShifted" | "SetMultiplyShifted"
            | "SetDivideShifted" | "SetModShifted" | "SetRemShifted" | "SetPowerShifted" => {
                let slot = match (
                    constant_argument(nodes, node, 1),
                    constant_argument(nodes, node, 2),
                    constant_argument(nodes, node, 3),
                ) {
                    (Some(x), Some(y), Some(stride)) => Some(shifted_index(x, y, stride)),
                    _ => None,
                };
                reserve_range(
                    &mut floor,
                    constant_argument(nodes, node, 0),
                    slot,
                    Some(1.0),
                );
            }
            "SetPointed"
            | "SetAddPointed"
            | "SetSubtractPointed"
            | "SetMultiplyPointed"
            | "SetDividePointed"
            | "SetModPointed"
            | "SetRemPointed"
            | "SetPowerPointed"
            | "IncrementPostPointed"
            | "IncrementPrePointed"
            | "DecrementPostPointed"
            | "DecrementPrePointed" => {
                floor = TEMPORARY_MEMORY_SLOTS;
            }
            "Copy" => {
                reserve_range(
                    &mut floor,
                    constant_argument(nodes, node, 0),
                    constant_argument(nodes, node, 1),
                    constant_argument(nodes, node, 4),
                );
                reserve_range(
                    &mut floor,
                    constant_argument(nodes, node, 2),
                    constant_argument(nodes, node, 3),
                    constant_argument(nodes, node, 4),
                );
            }
            _ => {}
        }
    }
    floor.min(TEMPORARY_MEMORY_SLOTS)
}

fn stack_integer(value: f64) -> i32 {
    // The inspected Sonolus interpreter stores Stack values as binary32 and
    // converts them with ARM FCVTZS. That instruction truncates toward zero;
    // invalid/out-of-range inputs produce the signed integer indefinite value.
    let value = value as f32;
    if !value.is_finite() || value < i32::MIN as f32 || value >= 2_147_483_648.0_f32 {
        i32::MIN
    } else {
        value.trunc() as i32
    }
}

fn approximate_operation_warning(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "Random" | "RandomInteger" => Some((
            "random",
            "Compatibility warning: This engine uses Random/RandomInteger. Sono-Renderer matches Sonolus v1.1.5 Unity.Mathematics.Random xorshift32 stepping, but uses a deterministic renderer seed instead of UnityEngine.Random.value.",
        )),
        "StackInit"
        | "StackEnter"
        | "StackLeave"
        | "StackGrow"
        | "StackPush"
        | "StackPop"
        | "StackGet"
        | "StackSet"
        | "StackGetFrame"
        | "StackSetFrame"
        | "StackGetPointer"
        | "StackSetPointer"
        | "StackGetFramePointer"
        | "StackSetFramePointer" => Some((
            "stack",
            "Compatibility warning: This engine uses stack operations. Sono-Renderer follows the archived Sonolus Android 1.1.4 Temporary Memory pointer ABI and bounds stack data to memory reserved for runtime use; other Sonolus versions and invalid memory accesses may differ.",
        )),
        _ => None,
    }
}

fn stream_value(events: &[(f64, f64)], key: f64) -> f64 {
    if events.is_empty() {
        return 0.0;
    }
    if key <= events[0].0 {
        return events[0].1;
    }
    for pair in events.windows(2) {
        let (left_key, left_value) = pair[0];
        let (right_key, right_value) = pair[1];
        if key <= right_key {
            return left_value
                + (right_value - left_value) * ((key - left_key) / (right_key - left_key));
        }
    }
    events.last().map(|(_, value)| *value).unwrap_or(0.0)
}

fn truth(value: bool) -> f64 {
    if value {
        1.0
    } else {
        0.0
    }
}

fn trace_value(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else if value == f64::INFINITY {
        "+Infinity".to_owned()
    } else if value == f64::NEG_INFINITY {
        "-Infinity".to_owned()
    } else {
        value.to_string()
    }
}

fn memory_origin_key(
    entity_id: Option<usize>,
    block: i64,
    slot: usize,
) -> (Option<usize>, i64, usize) {
    let owner = matches!(block, 4000 | 4001 | 4002)
        .then_some(entity_id)
        .flatten();
    (owner, block, slot)
}

#[cfg(test)]
mod background_transform_tests {
    use super::transfer_runtime_background_transform;

    #[test]
    fn transfers_watch_rotation_and_pivot_to_a_different_background_quad() {
        let reference = [[-2.0, -1.0], [-2.0, 1.0], [2.0, 1.0], [2.0, -1.0]];
        let transformed = reference.map(|[x, y]| [1.0 - (y + 2.0), -2.0 + (x - 1.0)]);
        let mv = [[0.0, 0.0], [0.0, 2.0], [4.0, 2.0], [4.0, 0.0]];

        assert_eq!(
            transfer_runtime_background_transform(reference, transformed, mv).unwrap(),
            [[-1.0, -3.0], [-3.0, -3.0], [-3.0, 1.0], [-1.0, 1.0]],
        );
        assert_eq!(
            transfer_runtime_background_transform(reference, reference, mv).unwrap(),
            mv,
        );
    }

    #[test]
    fn rejects_non_affine_runtime_background_geometry() {
        let reference = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
        let mut perspective = reference;
        perspective[2][0] += 0.1;
        assert!(transfer_runtime_background_transform(reference, perspective, reference).is_err());
    }

    #[test]
    fn ignores_nonrotational_background_quad_updates_for_rotation_following() {
        let reference = [[-2.0, -1.0], [-2.0, 1.0], [2.0, 1.0], [2.0, -1.0]];
        let transformed = reference.map(|[x, y]| [x * 1.2 + 0.3, y * 1.2 - 0.4]);
        let target = [[0.0, 0.0], [0.0, 2.0], [4.0, 2.0], [4.0, 0.0]];

        assert_eq!(
            transfer_runtime_background_transform(reference, transformed, target).unwrap(),
            target,
        );
    }
}

#[cfg(test)]
#[path = "legacy_memory_oracle.rs"]
mod legacy_memory_oracle;

#[cfg(test)]
mod memory_partition_tests {
    use super::Memory;

    #[test]
    fn callback_temp_mask_hides_snapshot_and_allows_local_loop_state() {
        let mut global = Memory::new();
        global.set(20, 3, 7.5);
        global.set(10000, 3, 99.0);
        let mut entity = Memory::new();
        entity.set(4000, 2, -4.5);

        let mut callback = Memory::callback_view(&global, &entity);
        callback.retain_other_than(10000);
        assert_eq!(callback.get(10000, 3), 0.0);
        assert_eq!(callback.get(20, 3), 7.5);
        assert_eq!(callback.get(4000, 2), -4.5);

        callback.set(10000, 3, 1.0);
        assert_eq!(callback.get(10000, 3), 1.0);
        callback.set(10000, 3, callback.get(10000, 3) + 1.0);
        assert_eq!(callback.get(10000, 3), 2.0);

        let (next_global, next_entity) = callback.into_watch_entity_parts(4000, &[10000]);
        assert_eq!(next_global.get(20, 3), 7.5);
        assert_eq!(next_global.get(10000, 3), 0.0);
        assert_eq!(next_entity.get(4000, 2), -4.5);
    }

    #[test]
    fn entity_commit_split_matches_previous_clone_and_filter_rules() {
        let mut input = Memory::new();
        for block in [3999, 4000, 4001, 4002, 4003, 9999, 10000, 10001] {
            input.set(block, 3, block as f64 + 0.25);
        }
        input.set(4000, 7, -4.5);

        let mut expected_global = input.clone();
        for excluded in [4000, 4001, 4002, 10000] {
            expected_global.retain_other_than(excluded);
        }
        let mut expected_entity = input.clone();
        expected_entity.retain_only(4000);

        let (actual_global, actual_entity) =
            input.into_watch_entity_parts(4000, &[4001, 4002, 10000]);
        assert_eq!(actual_global.materialize(), expected_global.materialize());
        assert_eq!(actual_entity.materialize(), expected_entity.materialize());
    }

    #[test]
    fn entity_mem_boundary_slots_and_sparse_fallback() {
        let mut mem = Memory::new();
        mem.set(4000, 0, 1.25);
        mem.set(4000, 4095, -2.5);
        mem.set(4000, 4096, 9.0);
        mem.set(4000, 5000, 11.0);
        assert_eq!(mem.entity_mem.as_ref().unwrap().len(), 4096);
        assert!(!mem.values.contains_key(&(4000, 0)));
        assert!(!mem.values.contains_key(&(4000, 4095)));
        assert_eq!(mem.values.get(&(4000, 4096)), Some(&9.0));
        assert_eq!(mem.values.get(&(4000, 5000)), Some(&11.0));
        assert_eq!(mem.get(4000, 0), 1.25);
        assert_eq!(mem.get(4000, 4095), -2.5);
        assert_eq!(mem.get(4000, 4096), 9.0);
        assert_eq!(mem.get(4000, 5000), 11.0);
        assert_eq!(
            mem.entries_for_block(4000),
            vec![(0, 1.25), (4095, -2.5), (4096, 9.0), (5000, 11.0)]
        );
    }

    #[test]
    fn entity_mem_preserves_negative_zero_and_skips_positive_zero_alloc() {
        let mut mem = Memory::new();
        mem.set(4000, 3, 0.0);
        assert!(mem.entity_mem.is_none());
        assert_eq!(mem.get(4000, 3).to_bits(), 0.0_f64.to_bits());

        mem.set(4000, 3, -0.0);
        assert!(mem.entity_mem.is_some());
        assert_eq!(mem.get(4000, 3).to_bits(), (-0.0_f64).to_bits());
        assert!(mem.contains(4000, 3));
        assert_eq!(mem.block_len(4000), 1);

        mem.set(4000, 3, 0.0);
        assert_eq!(mem.get(4000, 3).to_bits(), 0.0_f64.to_bits());
        assert!(!mem.contains(4000, 3));
        assert!(mem.entries_for_block(4000).is_empty());
        assert_eq!(mem.block_len(4000), 0);

        mem.set(4000, 0, 1.0);
        let len_before = mem.entity_mem.as_ref().unwrap().len();
        mem.set(4000, 100, 0.0);
        assert_eq!(mem.entity_mem.as_ref().unwrap().len(), len_before);
    }

    #[test]
    fn callback_view_owned_mutates_entity_mem_in_place_without_cow_copy() {
        let mut global = Memory::new();
        global.set(20, 0, 1.0);
        let mut entity = Memory::new();
        entity.set(4000, 0, 2.0);

        let mut view = Memory::callback_view_owned(&global, entity);
        view.set(4000, 0, 9.0);
        view.set(4000, 5, 10.0);
        assert_eq!(view.copied_entries(), 0);
        assert_eq!(view.get(4000, 0), 9.0);
        assert_eq!(view.get(4000, 5), 10.0);
        assert_eq!(view.get(20, 0), 1.0);

        let mut shared_entity = Memory::new();
        shared_entity.set(4000, 0, 2.0);
        let mut shared_view = Memory::callback_view(&global, &shared_entity);
        shared_view.set(4000, 0, 99.0);
        assert!(shared_view.copied_entries() > 0);
        assert_eq!(shared_entity.get(4000, 0), 2.0);
    }

    #[test]
    fn into_watch_entity_parts_fast_and_mixed_paths() {
        let mut global = Memory::new();
        global.set(20, 0, 1.0);
        let mut entity = Memory::new();
        entity.set(4000, 0, 2.0);

        let mut view = Memory::callback_view_owned(&global, entity);
        view.set(4000, 1, 4.0);
        assert!(!view.values_dirty);
        let (next_global, next_entity) = view.into_watch_entity_parts(4000, &[10000]);
        assert!(next_entity.entity_mem.is_some());
        assert!(next_entity.values.is_empty());
        assert_eq!(next_entity.get(4000, 1), 4.0);
        assert_eq!(next_global.get(4000, 1), 0.0);
        assert_eq!(next_global.get(20, 0), 1.0);

        let mut mixed = Memory::callback_view_owned(&global, next_entity);
        mixed.set(4000, 1, 5.0);
        mixed.set(4000, 4096, 8.0);
        mixed.set(20, 2, 3.0);
        mixed.set(10000, 0, 99.0);
        assert!(mixed.values_dirty);
        let (mg, me) = mixed.into_watch_entity_parts(4000, &[10000]);
        assert!(me.entity_mem.is_some());
        assert_eq!(me.get(4000, 1), 5.0);
        assert_eq!(me.get(4000, 4096), 8.0);
        assert_eq!(me.get(20, 2), 0.0);
        assert_eq!(mg.get(20, 2), 3.0);
        assert_eq!(mg.get(10000, 0), 0.0);
        assert_eq!(mg.get(4000, 1), 0.0);
    }

    #[test]
    fn differs_outside_overlay_short_circuits_for_block_4000_only() {
        let mut global = Memory::new();
        global.set(20, 0, 1.0);
        let mut entity = Memory::new();
        entity.set(4000, 0, 2.0);

        let mut view = Memory::callback_view(&global, &entity);
        view.set(4000, 0, 42.0);
        assert!(!view.values_dirty);
        assert!(!view.differs_outside_overlay(&entity, &[4000, 10000]));

        view.set(20, 0, 77.0);
        assert!(view.values_dirty);
        assert!(view.differs_outside_overlay(&entity, &[4000, 10000]));

        let mut sparse_view = Memory::callback_view(&global, &entity);
        sparse_view.set(4000, 4096, 5.0);
        assert!(sparse_view.values_dirty);
        assert!(!sparse_view.differs_outside_overlay(&entity, &[4000, 10000]));
    }

    #[test]
    fn compact_if_deep_preserves_entity_mem_values() {
        let mut mem = Memory::new();
        mem.set(4000, 0, 1.5);
        mem.set(4000, 4095, -3.25);
        mem.set(4000, 4096, 6.0);
        mem.set(20, 1, 8.0);
        for step in 0..17 {
            let mut layer = Memory::fork(&mem);
            layer.set(20, 2, step as f64);
            mem = layer.into_global_memory(&[]);
        }
        assert!(mem.base.is_none());
        assert_eq!(mem.get(4000, 0), 1.5);
        assert_eq!(mem.get(4000, 4095), -3.25);
        assert_eq!(mem.get(4000, 4096), 6.0);
        assert_eq!(mem.get(20, 1), 8.0);
    }

    #[test]
    fn entity_mem_isolation_and_checkpoint_cow_pinning() {
        let global = Memory::new();
        let mut e1 = Memory::new();
        let e2 = Memory::new();
        e1.set(4000, 0, 1.0);
        let mut v1 = Memory::callback_view(&global, &e1);
        v1.set(4000, 0, 2.0);
        let (next_global, _) = v1.into_watch_entity_parts(4000, &[10000]);
        assert_eq!(next_global.get(4000, 0), 0.0);
        assert_eq!(e2.get(4000, 0), 0.0);

        let mut live = Memory::new();
        live.set(4000, 0, 1.0);
        let checkpoint = live.clone();
        live.set(4000, 0, 2.0);
        let copied_after_first_write = live.copied_entries();
        assert!(copied_after_first_write > 0);
        assert_eq!(checkpoint.get(4000, 0), 1.0);
        assert_eq!(live.get(4000, 0), 2.0);
        live.set(4000, 0, 3.0);
        assert_eq!(live.copied_entries(), copied_after_first_write);
        assert_eq!(checkpoint.get(4000, 0), 1.0);
    }

    #[test]
    fn disabling_vm_accounting_keeps_evaluation_result_and_omits_operation_map() {
        let nodes: Vec<crate::watch::EngineNode> = serde_json::from_value(serde_json::json!([
            {"value": 4}, {"value": 6}, {"func": "Add", "args": [0, 1]}
        ]))
        .unwrap();
        let mut vm = super::WatchVm::new(&nodes);
        assert_eq!(vm.execute(2).unwrap(), 10.0);
        assert_eq!(vm.function_counts.get("Add"), Some(&1));

        vm.function_counts.clear();
        vm.set_accounting(false);
        assert_eq!(vm.execute(2).unwrap(), 10.0);
        assert!(vm.function_counts.is_empty());
    }
}

#[cfg(test)]
mod approximate_watch_operation_tests {
    use super::{
        random_integer_bound, DebugEvent, WatchCompatibilityPolicy, WatchOperationImplementation,
        WatchVm, STACK_DATA_END_SLOT, STACK_FRAME_POINTER_SLOT, STACK_POINTER_SLOT,
        TEMPORARY_MEMORY_BLOCK,
    };
    use crate::watch::EngineNode;
    use serde_json::json;
    use std::sync::{atomic::AtomicU64, Arc};

    fn call(nodes: &mut Vec<EngineNode>, name: &str, values: &[f64]) -> usize {
        let mut args = Vec::new();
        for value in values {
            args.push(nodes.len());
            nodes.push(serde_json::from_value(json!({"value": value})).unwrap());
        }
        let index = nodes.len();
        nodes.push(serde_json::from_value(json!({"func": name, "args": args})).unwrap());
        index
    }

    fn vm_with_seed(nodes: &[EngineNode], seed: u64) -> WatchVm<'_> {
        let mut vm = WatchVm::new(nodes);
        vm.context.random_state = Arc::new(AtomicU64::new(seed));
        vm
    }

    fn error_chain(error: anyhow::Error) -> String {
        format!("{error:#}")
    }

    fn effectful_value(nodes: &mut Vec<EngineNode>, value: f64) -> usize {
        let input = nodes.len();
        nodes.push(serde_json::from_value(json!({"value": value})).unwrap());
        let logged = nodes.len();
        nodes.push(serde_json::from_value(json!({"func": "DebugLog", "args": [input]})).unwrap());
        let result = nodes.len();
        nodes.push(serde_json::from_value(json!({"value": value})).unwrap());
        let execute = nodes.len();
        nodes.push(
            serde_json::from_value(json!({"func": "Execute", "args": [logged, result]})).unwrap(),
        );
        execute
    }

    #[test]
    fn every_stack_operation_uses_the_inspected_temporary_memory_abi() {
        let mut nodes = Vec::new();
        let init = call(&mut nodes, "StackInit", &[]);
        let pointer = call(&mut nodes, "StackGetPointer", &[]);
        let push = call(&mut nodes, "StackPush", &[17.0]);
        let get = call(&mut nodes, "StackGet", &[0.0]);
        let set = call(&mut nodes, "StackSet", &[0.0, 18.0]);
        let pop = call(&mut nodes, "StackPop", &[]);
        let grow_size = effectful_value(&mut nodes, 2.0);
        let grow = nodes.len();
        nodes.push(
            serde_json::from_value(json!({"func": "StackGrow", "args": [grow_size]})).unwrap(),
        );
        let set_pointer = call(&mut nodes, "StackSetPointer", &[5.75]);
        let enter = call(&mut nodes, "StackEnter", &[3.0]);
        let frame_pointer = call(&mut nodes, "StackGetFramePointer", &[]);
        let set_frame = call(&mut nodes, "StackSetFrame", &[1.0, 42.0]);
        let get_frame = call(&mut nodes, "StackGetFrame", &[1.0]);
        let nested_enter = call(&mut nodes, "StackEnter", &[1.0]);
        let nested_leave = call(&mut nodes, "StackLeave", &[]);
        let leave = call(&mut nodes, "StackLeave", &[]);
        let set_frame_pointer = call(&mut nodes, "StackSetFramePointer", &[2.75]);
        let frame_pointer_after_set = call(&mut nodes, "StackGetFramePointer", &[]);
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(init).unwrap(), 0.0);
        assert_eq!(vm.execute(pointer).unwrap(), -1.0);
        assert_eq!(vm.execute(push).unwrap(), 0.0);
        assert_eq!(
            vm.memory.get(TEMPORARY_MEMORY_BLOCK, STACK_DATA_END_SLOT),
            17.0
        );
        assert_eq!(vm.execute(get).unwrap(), 17.0);
        assert_eq!(vm.execute(set).unwrap(), 0.0);
        assert_eq!(vm.execute(pop).unwrap(), 18.0);
        assert_eq!(vm.execute(pop).unwrap(), -1.0);
        assert_eq!(vm.execute(pointer).unwrap(), -2.0);
        assert_eq!(vm.execute(grow).unwrap(), 0.0);
        assert_eq!(vm.debug_events.len(), 1, "StackGrow evaluates size once");
        assert_eq!(vm.execute(set_pointer).unwrap(), 0.0);
        assert_eq!(vm.execute(enter).unwrap(), 0.0);
        assert_eq!(vm.execute(frame_pointer).unwrap(), 6.0);
        assert_eq!(vm.execute(set_frame).unwrap(), 0.0);
        assert_eq!(vm.execute(get_frame).unwrap(), 42.0);
        assert_eq!(vm.execute(nested_enter).unwrap(), 0.0);
        assert_eq!(vm.execute(nested_leave).unwrap(), 0.0);
        assert_eq!(vm.execute(leave).unwrap(), 0.0);
        assert_eq!(vm.execute(pointer).unwrap(), 5.0);
        assert_eq!(vm.execute(set_frame_pointer).unwrap(), 0.0);
        assert_eq!(vm.execute(frame_pointer_after_set).unwrap(), 2.0);
        assert_eq!(
            vm.memory.get(TEMPORARY_MEMORY_BLOCK, STACK_POINTER_SLOT),
            5.0
        );
        assert_eq!(
            vm.memory
                .get(TEMPORARY_MEMORY_BLOCK, STACK_FRAME_POINTER_SLOT),
            2.0
        );
        assert!(vm.take_compatibility_warnings().contains_key("stack"));

        let mut collision_nodes = Vec::new();
        let set_temp = call(&mut collision_nodes, "Set", &[10000.0, 4093.0, 91.0]);
        let init = call(&mut collision_nodes, "StackInit", &[]);
        let push = call(&mut collision_nodes, "StackPush", &[2.0]);
        let mut collision = WatchVm::new(&collision_nodes);
        collision.execute(set_temp).unwrap();
        collision.execute(init).unwrap();
        assert!(collision
            .execute(push)
            .map_err(error_chain)
            .unwrap_err()
            .contains("outside bounded Temporary Memory stack storage"));
        assert_eq!(collision.memory.get(10000, STACK_DATA_END_SLOT), 91.0);
        assert_eq!(
            super::watch_operation_implementation("StackSetFramePointer"),
            WatchOperationImplementation::Approximate
        );
    }

    #[test]
    fn stack_operations_reject_wrong_arity_before_operand_effects() {
        let cases: &[(&str, &[usize])] = &[
            ("StackInit", &[1]),
            ("StackEnter", &[0, 2]),
            ("StackLeave", &[1]),
            ("StackGrow", &[0, 2]),
            ("StackPush", &[0, 2]),
            ("StackPop", &[1]),
            ("StackGet", &[0, 2]),
            ("StackGetFrame", &[0, 2]),
            ("StackSet", &[1, 3]),
            ("StackSetFrame", &[1, 3]),
            ("StackGetPointer", &[1]),
            ("StackSetPointer", &[0, 2]),
            ("StackGetFramePointer", &[1]),
            ("StackSetFramePointer", &[0, 2]),
        ];

        for (name, invalid_counts) in cases {
            for &count in *invalid_counts {
                let mut nodes = Vec::new();
                let args: Vec<_> = (0..count)
                    .map(|operand| effectful_value(&mut nodes, operand as f64))
                    .collect();
                let operation = nodes.len();
                nodes.push(serde_json::from_value(json!({"func": name, "args": args})).unwrap());
                let mut vm = WatchVm::new(&nodes);

                assert!(
                    vm.execute(operation).is_err(),
                    "{name} must reject {count} operands"
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{name} must validate arity before evaluating {count} operands"
                );
                assert_eq!(
                    vm.stack_pointer(),
                    0,
                    "{name} must not change the stack pointer on invalid arity"
                );
                assert_eq!(
                    vm.memory.get(TEMPORARY_MEMORY_BLOCK, STACK_POINTER_SLOT),
                    0.0,
                    "{name} must not write stack memory on invalid arity"
                );
                assert_eq!(
                    vm.stack_frame_pointer(),
                    0,
                    "{name} must not change the frame pointer on invalid arity"
                );
            }
        }
    }

    #[test]
    fn stack_push_pop_match_documented_values_and_reject_wrong_arity_before_effects() {
        let mut nodes = Vec::new();
        let init = call(&mut nodes, "StackInit", &[]);
        let pointer_before = call(&mut nodes, "StackGetPointer", &[]);
        let pushed_value = effectful_value(&mut nodes, 23.5);
        let push = nodes.len();
        nodes.push(
            serde_json::from_value(json!({"func": "StackPush", "args": [pushed_value]})).unwrap(),
        );
        let pointer_after_push = call(&mut nodes, "StackGetPointer", &[]);
        let pop = call(&mut nodes, "StackPop", &[]);
        let pointer_after_pop = call(&mut nodes, "StackGetPointer", &[]);
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(init).unwrap(), 0.0);
        let initial_pointer = vm.execute(pointer_before).unwrap();
        assert_eq!(initial_pointer, -1.0);
        let pushed_pointer = vm.execute(push).unwrap();
        assert_eq!(pushed_pointer, 0.0);
        assert_eq!(pushed_pointer, vm.execute(pointer_after_push).unwrap());
        assert_eq!(vm.execute(pop).unwrap(), 23.5);
        assert_eq!(vm.execute(pointer_after_pop).unwrap(), initial_pointer);
        assert_eq!(
            vm.memory.get(TEMPORARY_MEMORY_BLOCK, STACK_DATA_END_SLOT),
            23.5
        );
        assert_eq!(vm.debug_events.len(), 1, "StackPush evaluates value once");

        for (name, count) in [("StackPush", 0), ("StackPush", 2), ("StackPop", 1)] {
            let mut malformed = Vec::new();
            let mut args = Vec::new();
            for operand in 0..count {
                args.push(effectful_value(&mut malformed, operand as f64));
            }
            let operation = malformed.len();
            malformed.push(serde_json::from_value(json!({"func": name, "args": args})).unwrap());
            let mut malformed_vm = WatchVm::new(&malformed);
            assert!(
                malformed_vm.execute(operation).is_err(),
                "{name} must reject {count} operands"
            );
            assert!(
                malformed_vm.debug_events.is_empty(),
                "{name} must reject malformed arity before evaluating operands"
            );
        }
    }

    #[test]
    fn stack_push_evaluates_its_value_before_incrementing_the_pointer() {
        let mut nodes = Vec::new();
        let init = call(&mut nodes, "StackInit", &[]);
        let pointer_value = call(&mut nodes, "StackGetPointer", &[]);
        let push = nodes.len();
        nodes.push(
            serde_json::from_value(json!({"func": "StackPush", "args": [pointer_value]})).unwrap(),
        );
        let pop = call(&mut nodes, "StackPop", &[]);
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(init).unwrap(), 0.0);
        assert_eq!(vm.execute(push).unwrap(), 0.0);
        assert_eq!(
            vm.memory.get(TEMPORARY_MEMORY_BLOCK, STACK_DATA_END_SLOT),
            -1.0
        );
        assert_eq!(vm.execute(pop).unwrap(), -1.0);
        assert_eq!(vm.stack_pointer(), -1);
    }

    #[test]
    fn stack_init_get_and_pointer_contracts_are_checked_in_shared_runtime() {
        let mut nodes = Vec::new();
        let init = call(&mut nodes, "StackInit", &[]);
        let pointer_before = call(&mut nodes, "StackGetPointer", &[]);
        let push_first = call(&mut nodes, "StackPush", &[10.0]);
        let push_second = call(&mut nodes, "StackPush", &[20.0]);
        let get_top_offset = effectful_value(&mut nodes, 0.0);
        let get_top = nodes.len();
        nodes.push(
            serde_json::from_value(json!({"func": "StackGet", "args": [get_top_offset]})).unwrap(),
        );
        let get_next = call(&mut nodes, "StackGet", &[-1.75]);
        let pointer_after_push = call(&mut nodes, "StackGetPointer", &[]);
        let enter = call(&mut nodes, "StackEnter", &[2.0]);
        let frame_pointer = call(&mut nodes, "StackGetFramePointer", &[]);
        let set_frame_offset = nodes.len();
        nodes.push(serde_json::from_value(json!({"value": 1.75})).unwrap());
        let set_frame_value = effectful_value(&mut nodes, 31.0);
        let set_frame = nodes.len();
        nodes.push(
            serde_json::from_value(
                json!({"func": "StackSetFrame", "args": [set_frame_offset, set_frame_value]}),
            )
            .unwrap(),
        );
        let get_frame_offset = effectful_value(&mut nodes, 1.25);
        let get_frame = nodes.len();
        nodes.push(
            serde_json::from_value(json!({"func": "StackGetFrame", "args": [get_frame_offset]}))
                .unwrap(),
        );
        let leave = call(&mut nodes, "StackLeave", &[]);
        let reset = call(&mut nodes, "StackInit", &[]);
        let pointer_after_reset = call(&mut nodes, "StackGetPointer", &[]);

        let mut vm = WatchVm::new(&nodes);
        assert_eq!(vm.execute(pointer_before).unwrap(), 0.0);
        assert_eq!(vm.execute(init).unwrap(), 0.0);
        assert_eq!(vm.execute(pointer_before).unwrap(), -1.0);
        assert_eq!(vm.execute(push_first).unwrap(), 0.0);
        assert_eq!(vm.execute(push_second).unwrap(), 1.0);
        assert_eq!(vm.execute(get_top).unwrap(), 20.0);
        assert_eq!(vm.execute(get_next).unwrap(), 10.0);
        assert_eq!(vm.execute(pointer_after_push).unwrap(), 1.0);
        assert_eq!(vm.execute(enter).unwrap(), 0.0);
        assert_eq!(vm.execute(frame_pointer).unwrap(), 2.0);
        assert_eq!(vm.execute(set_frame).unwrap(), 0.0);
        assert_eq!(vm.execute(get_frame).unwrap(), 31.0);
        assert_eq!(vm.execute(leave).unwrap(), 0.0);
        assert_eq!(vm.execute(reset).unwrap(), 0.0);
        assert_eq!(vm.execute(pointer_after_reset).unwrap(), -1.0);
        assert_eq!(
            vm.debug_events.len(),
            3,
            "read/write operands evaluate once"
        );

        for (name, count) in [
            ("StackInit", 1),
            ("StackGetPointer", 1),
            ("StackGet", 0),
            ("StackGet", 2),
            ("StackGetFrame", 0),
            ("StackGetFrame", 2),
        ] {
            let mut malformed = Vec::new();
            let mut args = Vec::new();
            for operand in 0..count {
                args.push(effectful_value(&mut malformed, operand as f64));
            }
            let operation = malformed.len();
            malformed.push(serde_json::from_value(json!({"func": name, "args": args})).unwrap());
            let mut malformed_vm = WatchVm::new(&malformed);
            assert!(
                malformed_vm.execute(operation).is_err(),
                "{name} must reject {count} operands"
            );
            assert!(
                malformed_vm.debug_events.is_empty(),
                "{name} must reject malformed arity before evaluating operands"
            );
        }
    }

    #[test]
    fn cached_stack_floor_preserves_the_graph_analysis_result() {
        let mut nodes = Vec::new();
        let _set = call(&mut nodes, "Set", &[10000.0, 73.0, 1.0]);
        let floor = super::temporary_memory_floor(&nodes);

        let scanned = WatchVm::new(&nodes);
        let cached = WatchVm::new_with_stack_floor(&nodes, floor);
        assert_eq!(floor, 74);
        assert_eq!(scanned.stack.stack_floor, cached.stack.stack_floor);
    }

    #[test]
    fn random_operations_are_seeded_bounded_and_family_warned_once() {
        let mut nodes = Vec::new();
        let random = call(&mut nodes, "Random", &[-3.5, 7.25]);
        let random_integer = call(&mut nodes, "RandomInteger", &[-5.0, 9.0]);
        let roots = [random, random_integer, random, random_integer];
        let mut first = vm_with_seed(&nodes, 1234);
        let mut second = vm_with_seed(&nodes, 1234);
        let first_values = roots.map(|root| first.execute(root).unwrap());
        let second_values = roots.map(|root| second.execute(root).unwrap());
        assert_eq!(first_values, second_values);
        assert!(first_values[0] >= -3.5 && first_values[0] <= 7.25);
        assert!(first_values[2] >= -3.5 && first_values[2] <= 7.25);
        assert!(first_values[1] >= -5.0 && first_values[1] < 9.0);
        assert_eq!(first_values[1].fract(), 0.0);
        assert!(first_values[3] >= -5.0 && first_values[3] < 9.0);
        assert_eq!(first.take_compatibility_warnings().len(), 1);

        // Sonolus v1.1.5 LevelWatchContext.GetRandomInteger (0x253a234) does
        // not reject min >= max; it computes uint range = (uint)(max - min) and
        // returns min + (int)(((ulong)state * (ulong)range) >> 32).
        let mut edge = Vec::new();
        let empty_integer = call(&mut edge, "RandomInteger", &[3.0, 3.0]);
        let wrapped_integer = call(&mut edge, "RandomInteger", &[5.0, 3.0]);
        let mut edge_vm = vm_with_seed(&edge, 0x1234_5678);
        assert_eq!(edge_vm.execute(empty_integer).unwrap(), 3.0);
        let expected_offset =
            ((u64::from(0x8798_5aa5_u32) * u64::from(3_u32.wrapping_sub(5_u32))) >> 32) as u32;
        assert_eq!(
            edge_vm.execute(wrapped_integer).unwrap(),
            f64::from(5_i32.wrapping_add(expected_offset as i32) as f32)
        );
        // Verify xorshift32 step matches exact ARM64 sequence in GetRandomInteger.
        let mut state_after_empty = 0x1234_5678_u32;
        state_after_empty ^= state_after_empty << 13;
        state_after_empty ^= state_after_empty >> 17;
        state_after_empty ^= state_after_empty << 5;
        assert_eq!(state_after_empty, 0x8798_5aa5_u32);

        let mut invalid = Vec::new();
        let reversed = call(&mut invalid, "Random", &[4.0, 3.0]);
        let mut invalid_vm = WatchVm::new(&invalid);
        assert!(error_chain(invalid_vm.execute(reversed).unwrap_err()).contains("ordered"));
    }

    #[test]
    fn random_functions_evaluate_bounds_once_in_order_and_reject_wrong_arity_before_evaluation() {
        fn effectful_value(nodes: &mut Vec<EngineNode>, value: f64) -> usize {
            let input = nodes.len();
            nodes.push(serde_json::from_value(json!({"value": value})).unwrap());
            let logged = nodes.len();
            nodes.push(
                serde_json::from_value(json!({"func": "DebugLog", "args": [input]})).unwrap(),
            );
            let result = nodes.len();
            nodes.push(serde_json::from_value(json!({"value": value})).unwrap());
            let execute = nodes.len();
            nodes.push(
                serde_json::from_value(json!({"func": "Execute", "args": [logged, result]}))
                    .unwrap(),
            );
            execute
        }

        for (name, minimum, maximum) in [("Random", -2.5, 8.25), ("RandomInteger", -2.0, 9.0)] {
            let mut nodes = Vec::new();
            let min = effectful_value(&mut nodes, minimum);
            let max = effectful_value(&mut nodes, maximum);
            let operation = nodes.len();
            nodes.push(serde_json::from_value(json!({"func": name, "args": [min, max]})).unwrap());

            let mut vm = vm_with_seed(&nodes, 0x1234_5678);
            let result = vm.execute(operation).unwrap();
            if name == "Random" {
                assert!(result >= minimum && result <= maximum);
            } else {
                assert!(result >= minimum && result < maximum);
                assert_eq!(result.fract(), 0.0);
            }
            assert!(matches!(
                vm.debug_events.as_slice(),
                [
                    DebugEvent::Log { value: actual_min, .. },
                    DebugEvent::Log { value: actual_max, .. }
                ] if *actual_min == minimum && *actual_max == maximum
            ));

            for count in [0, 1, 3] {
                let mut malformed = Vec::new();
                let mut args = Vec::new();
                for operand in 0..count {
                    args.push(effectful_value(&mut malformed, operand as f64));
                }
                let malformed_operation = malformed.len();
                malformed
                    .push(serde_json::from_value(json!({"func": name, "args": args})).unwrap());
                let mut malformed_vm = WatchVm::new(&malformed);
                let error = malformed_vm.execute(malformed_operation).unwrap_err();
                assert!(
                    error_chain(error).contains(&format!(
                        "{name} requires exactly two arguments, got {count}"
                    )),
                    "{name} must reject {count} operands"
                );
                assert!(
                    malformed_vm.debug_events.is_empty(),
                    "{name} must reject malformed arity before evaluating operands"
                );
            }
        }
    }

    #[test]
    fn random_functions_cover_singleton_and_unit_integer_ranges() {
        let mut nodes = Vec::new();
        let random_singleton = call(&mut nodes, "Random", &[-7.25, -7.25]);
        let integer_singleton = call(&mut nodes, "RandomInteger", &[11.0, 12.0]);
        let mut vm = vm_with_seed(&nodes, 0xfeed_beef);

        assert_eq!(vm.execute(random_singleton).unwrap(), -7.25);
        assert_eq!(vm.execute(integer_singleton).unwrap(), 11.0);
    }

    #[test]
    fn random_integer_bounds_match_sonolus_v1_1_5_arm64_fcvtzs_and_pos_inf_cast() {
        // Verified against Sonolus v1.1.5 ARM64 Instructions.RandomInteger.Interpret (0x2d4cfd0):
        // FCVTZS W9, S0; FCMP S0, +Inf; CSEL W1, 0x80000000, W9, EQ.
        assert_eq!(random_integer_bound(1.75), 1);
        assert_eq!(random_integer_bound(-1.75), -1);
        assert_eq!(random_integer_bound(2_147_483_648.0), i32::MAX);
        assert_eq!(random_integer_bound(-2_147_483_672.0), i32::MIN);
        assert_eq!(random_integer_bound(f64::INFINITY), i32::MIN);
        assert_eq!(random_integer_bound(f64::NEG_INFINITY), i32::MIN);
        assert_eq!(random_integer_bound(f64::NAN), 0);
    }

    #[test]
    fn random_integer_vm_uses_truncated_fractional_bounds() {
        let mut nodes = Vec::new();
        let positive = call(&mut nodes, "RandomInteger", &[1.75, 2.75]);
        let negative = call(&mut nodes, "RandomInteger", &[-1.75, -0.25]);
        let mut vm = vm_with_seed(&nodes, 0x3344_5566);

        assert_eq!(vm.execute(positive).unwrap(), 1.0);
        assert_eq!(vm.execute(negative).unwrap(), -1.0);
    }

    #[test]
    fn strict_policy_rejects_before_evaluating_approximate_arguments() {
        let mut nodes = Vec::new();
        let min = call(&mut nodes, "Add", &[0.0, 0.0]);
        let max = call(&mut nodes, "StackPush", &[88.0]);
        let random = nodes.len();
        nodes.push(serde_json::from_value(json!({"func":"Random", "args":[min, max]})).unwrap());
        let pointer = call(&mut nodes, "StackGetPointer", &[]);
        let mut vm = WatchVm::new(&nodes);
        vm.context.compatibility_policy = WatchCompatibilityPolicy::Strict;
        assert!(
            error_chain(vm.execute(random).unwrap_err()).contains("Random requires approximate")
        );
        assert_eq!(vm.stack_pointer(), 0);
        assert!(vm.take_compatibility_warnings().is_empty());

        let mut permissive = WatchVm::new(&nodes);
        assert!(permissive.execute(random).is_ok());
        assert_eq!(permissive.execute(pointer).unwrap(), 1.0);
    }

    #[test]
    fn export_value_evaluates_both_operands_returns_zero_and_validates_arity() {
        let mut nodes = Vec::new();
        let index = effectful_value(&mut nodes, 3.0);
        let value = effectful_value(&mut nodes, 9.5);
        let operation = nodes.len();
        nodes.push(
            serde_json::from_value(json!({"func":"ExportValue", "args":[index, value]})).unwrap(),
        );

        let mut vm = WatchVm::new(&nodes);
        assert_eq!(vm.execute(operation).unwrap(), 0.0);
        let logged_values = vm
            .debug_events
            .iter()
            .filter_map(|event| match event {
                DebugEvent::Log { value, .. } => Some(*value),
                DebugEvent::Pause { .. } => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(logged_values, vec![3.0, 9.5]);

        for argument_count in [1, 3] {
            let mut malformed_nodes = Vec::new();
            let arguments = (0..argument_count)
                .map(|arg| effectful_value(&mut malformed_nodes, arg as f64))
                .collect::<Vec<_>>();
            let malformed = malformed_nodes.len();
            malformed_nodes.push(
                serde_json::from_value(json!({"func":"ExportValue", "args":arguments})).unwrap(),
            );
            let mut malformed_vm = WatchVm::new(&malformed_nodes);
            assert!(error_chain(malformed_vm.execute(malformed).unwrap_err())
                .contains("requires exactly two arguments"));
            assert!(malformed_vm.debug_events.is_empty());
        }
    }

    #[test]
    fn stream_set_is_a_no_op_in_watch_mode_and_returns_zero() {
        // Verified against Sonolus v1.1.5 LevelWatchContext.StreamSet
        // (LevelWatchContext.txt:8577): single `Return` (no-op).
        let mut nodes = Vec::new();
        let set_late = call(&mut nodes, "StreamSet", &[7.0, 3.0, 30.0]);
        let set_early = call(&mut nodes, "StreamSet", &[7.0, 1.0, 10.0]);
        let set_duplicate = call(&mut nodes, "StreamSet", &[7.0, 1.0, 12.0]);
        let has = call(&mut nodes, "StreamHas", &[7.0, 1.0]);
        let value = call(&mut nodes, "StreamGetValue", &[7.0, 2.0]);
        let next = call(&mut nodes, "StreamGetNextKey", &[7.0, 1.0]);
        let mut vm = WatchVm::new(&nodes);
        assert_eq!(vm.execute(set_late).unwrap(), 0.0);
        assert_eq!(vm.execute(set_early).unwrap(), 0.0);
        assert_eq!(vm.execute(set_duplicate).unwrap(), 0.0);
        assert_eq!(vm.execute(has).unwrap(), 0.0);
        assert_eq!(vm.execute(value).unwrap(), 0.0);
        assert_eq!(vm.execute(next).unwrap(), 1.0);
        assert_eq!(
            vm.context
                .stream_entry_count
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
        assert!(vm.context.streams.read().unwrap().is_empty());
        assert!(vm.take_compatibility_warnings().is_empty());
    }

    #[test]
    fn stream_set_evaluates_each_operand_once_and_rejects_wrong_arity_before_effects() {
        let mut nodes = Vec::new();
        let id = effectful_value(&mut nodes, 7.0);
        let key = effectful_value(&mut nodes, 1.0);
        let value = effectful_value(&mut nodes, 12.0);
        let operation = nodes.len();
        nodes.push(
            serde_json::from_value(json!({"func":"StreamSet", "args":[id, key, value]})).unwrap(),
        );

        let mut vm = WatchVm::new(&nodes);
        assert_eq!(vm.execute(operation).unwrap(), 0.0);
        let mut logged_values = vm
            .debug_events
            .iter()
            .filter_map(|event| match event {
                DebugEvent::Log { value, .. } => Some(*value),
                DebugEvent::Pause { .. } => None,
            })
            .collect::<Vec<_>>();
        logged_values.sort_by(f64::total_cmp);
        assert_eq!(logged_values, vec![1.0, 7.0, 12.0]);

        for argument_count in [2, 4] {
            let mut malformed_nodes = Vec::new();
            let arguments = (0..argument_count)
                .map(|index| effectful_value(&mut malformed_nodes, index as f64))
                .collect::<Vec<_>>();
            let malformed = malformed_nodes.len();
            malformed_nodes.push(
                serde_json::from_value(json!({"func":"StreamSet", "args":arguments})).unwrap(),
            );
            let mut malformed_vm = WatchVm::new(&malformed_nodes);
            assert!(error_chain(malformed_vm.execute(malformed).unwrap_err())
                .contains("requires exactly three arguments"));
            assert!(malformed_vm.debug_events.is_empty());
        }
    }

    #[test]
    fn stream_queries_match_documented_lookup_cases_and_validate_arity() {
        let mut nodes = Vec::new();
        let has_exact = call(&mut nodes, "StreamHas", &[7.0, 1.0]);
        let has_missing = call(&mut nodes, "StreamHas", &[7.0, 2.5]);
        let value_before = call(&mut nodes, "StreamGetValue", &[7.0, 0.0]);
        let value_between = call(&mut nodes, "StreamGetValue", &[7.0, 2.5]);
        let value_after = call(&mut nodes, "StreamGetValue", &[7.0, 4.0]);
        let value_missing_stream = call(&mut nodes, "StreamGetValue", &[8.0, 2.0]);
        let next_before = call(&mut nodes, "StreamGetNextKey", &[7.0, 0.0]);
        let next_between = call(&mut nodes, "StreamGetNextKey", &[7.0, 2.5]);
        let next_after = call(&mut nodes, "StreamGetNextKey", &[7.0, 4.0]);
        let next_exact_first = call(&mut nodes, "StreamGetNextKey", &[7.0, 1.0]);
        let next_exact_middle = call(&mut nodes, "StreamGetNextKey", &[7.0, 2.0]);
        let next_exact_last = call(&mut nodes, "StreamGetNextKey", &[7.0, 3.0]);
        let previous_before = call(&mut nodes, "StreamGetPreviousKey", &[7.0, 0.0]);
        let previous_between = call(&mut nodes, "StreamGetPreviousKey", &[7.0, 2.5]);
        let previous_after = call(&mut nodes, "StreamGetPreviousKey", &[7.0, 4.0]);
        let previous_exact_first = call(&mut nodes, "StreamGetPreviousKey", &[7.0, 1.0]);
        let previous_exact_middle = call(&mut nodes, "StreamGetPreviousKey", &[7.0, 2.0]);
        let previous_exact_last = call(&mut nodes, "StreamGetPreviousKey", &[7.0, 3.0]);

        let mut vm = WatchVm::new(&nodes);
        vm.context
            .streams
            .write()
            .unwrap()
            .insert((7, 0), vec![(1.0, 10.0), (2.0, 20.0), (3.0, 30.0)]);
        assert_eq!(vm.execute(has_exact).unwrap(), 1.0);
        assert_eq!(vm.execute(has_missing).unwrap(), 0.0);
        assert_eq!(vm.execute(value_before).unwrap(), 10.0);
        assert_eq!(vm.execute(value_between).unwrap(), 25.0);
        assert_eq!(vm.execute(value_after).unwrap(), 30.0);
        assert_eq!(vm.execute(value_missing_stream).unwrap(), 0.0);
        assert_eq!(vm.execute(next_before).unwrap(), 1.0);
        assert_eq!(vm.execute(next_between).unwrap(), 3.0);
        assert_eq!(vm.execute(next_after).unwrap(), 4.0);
        assert_eq!(vm.execute(next_exact_first).unwrap(), 2.0);
        assert_eq!(vm.execute(next_exact_middle).unwrap(), 3.0);
        assert_eq!(vm.execute(next_exact_last).unwrap(), 3.0);
        assert_eq!(vm.execute(previous_before).unwrap(), 0.0);
        assert_eq!(vm.execute(previous_between).unwrap(), 2.0);
        assert_eq!(vm.execute(previous_after).unwrap(), 3.0);
        assert_eq!(vm.execute(previous_exact_first).unwrap(), 1.0);
        assert_eq!(vm.execute(previous_exact_middle).unwrap(), 1.0);
        assert_eq!(vm.execute(previous_exact_last).unwrap(), 2.0);

        for name in [
            "StreamHas",
            "StreamGetValue",
            "StreamGetPreviousKey",
            "StreamGetNextKey",
        ] {
            let mut effectful_nodes = Vec::new();
            let id = effectful_value(&mut effectful_nodes, 7.0);
            let key = effectful_value(&mut effectful_nodes, 2.0);
            let operation = effectful_nodes.len();
            effectful_nodes
                .push(serde_json::from_value(json!({"func":name, "args":[id, key]})).unwrap());
            let mut effectful_vm = WatchVm::new(&effectful_nodes);
            assert!(effectful_vm.execute(operation).is_ok());
            let mut logged_values = effectful_vm
                .debug_events
                .iter()
                .filter_map(|event| match event {
                    DebugEvent::Log { value, .. } => Some(*value),
                    DebugEvent::Pause { .. } => None,
                })
                .collect::<Vec<_>>();
            logged_values.sort_by(f64::total_cmp);
            assert_eq!(logged_values, vec![2.0, 7.0], "{name} operands");

            for argument_count in [1, 3] {
                let mut malformed_nodes = Vec::new();
                let arguments = (0..argument_count)
                    .map(|index| effectful_value(&mut malformed_nodes, index as f64))
                    .collect::<Vec<_>>();
                let malformed = malformed_nodes.len();
                malformed_nodes
                    .push(serde_json::from_value(json!({"func":name, "args":arguments})).unwrap());
                let mut malformed_vm = WatchVm::new(&malformed_nodes);
                assert!(error_chain(malformed_vm.execute(malformed).unwrap_err())
                    .contains("requires exactly two arguments"));
                assert!(malformed_vm.debug_events.is_empty());
            }
        }
    }

    #[test]
    fn stream_get_value_returns_stored_values_for_exact_keys_and_endpoints() {
        let mut nodes = Vec::new();
        let at_first = call(&mut nodes, "StreamGetValue", &[7.0, 1.0]);
        let at_exact_middle = call(&mut nodes, "StreamGetValue", &[7.0, 2.0]);
        let at_last = call(&mut nodes, "StreamGetValue", &[7.0, 3.0]);

        let mut vm = WatchVm::new(&nodes);
        vm.context
            .streams
            .write()
            .unwrap()
            .insert((7, 0), vec![(1.0, 10.0), (2.0, 20.0), (3.0, 30.0)]);
        assert_eq!(vm.execute(at_first).unwrap(), 10.0);
        assert_eq!(vm.execute(at_exact_middle).unwrap(), 20.0);
        assert_eq!(vm.execute(at_last).unwrap(), 30.0);
    }

    #[test]
    fn approximate_operations_are_not_compiled_into_sono_gcc_regions() {
        let mut nodes = Vec::new();
        for name in [
            "Random",
            "RandomInteger",
            "StreamSet",
            "StackInit",
            "StackEnter",
            "StackLeave",
            "StackGrow",
            "StackPush",
            "StackPop",
            "StackGet",
            "StackSet",
            "StackGetFrame",
            "StackSetFrame",
            "StackGetPointer",
            "StackSetPointer",
            "StackGetFramePointer",
            "StackSetFramePointer",
        ] {
            call(&mut nodes, name, &[]);
        }
        let coverage = crate::sono_gcc::inspect_operation_coverage(&nodes);
        assert!(coverage
            .iter()
            .enumerate()
            .filter(|(index, _)| nodes[*index].func.is_some())
            .all(|(_, eligible)| !eligible));
    }
}

#[cfg(test)]
mod watch_comparison_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    const COMPARISONS: [(&str, f64, f64, f64); 6] = [
        ("Equal", 2.0, 2.0, 1.0),
        ("NotEqual", 2.0, 2.0, 0.0),
        ("Greater", 3.0, 2.0, 1.0),
        ("GreaterOr", 3.0, 2.0, 1.0),
        ("Less", 2.0, 3.0, 1.0),
        ("LessOr", 2.0, 3.0, 1.0),
    ];

    fn execute_comparison(name: &str, lhs: f64, rhs: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": lhs},
            {"value": rhs},
            {"func": name, "args": [0, 1]}
        ]))
        .unwrap();
        WatchVm::new(&nodes).execute(2).unwrap()
    }

    #[test]
    fn comparisons_return_zero_or_one_for_ordered_finite_inputs() {
        for (name, lhs, rhs, expected) in COMPARISONS {
            assert_eq!(execute_comparison(name, lhs, rhs), expected, "{name}");
        }

        for (name, lhs, rhs, expected) in [
            ("Equal", 1.0, 2.0, 0.0),
            ("NotEqual", 1.0, 2.0, 1.0),
            ("Greater", 1.0, 2.0, 0.0),
            ("GreaterOr", 2.0, 2.0, 1.0),
            ("GreaterOr", 1.0, 2.0, 0.0),
            ("Less", 2.0, 1.0, 0.0),
            ("LessOr", 2.0, 2.0, 1.0),
            ("LessOr", 2.0, 1.0, 0.0),
        ] {
            assert_eq!(execute_comparison(name, lhs, rhs), expected, "{name}");
        }
    }

    #[test]
    fn comparisons_evaluate_each_argument_once_from_left_to_right() {
        for (name, _, _, expected) in [
            ("Equal", 0.0, 0.0, 1.0),
            ("NotEqual", 0.0, 0.0, 0.0),
            ("Greater", 0.0, 0.0, 0.0),
            ("GreaterOr", 0.0, 0.0, 1.0),
            ("Less", 0.0, 0.0, 0.0),
            ("LessOr", 0.0, 0.0, 1.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": -3.0},
                {"func": "DebugLog", "args": [0]},
                {"value": 4.0},
                {"func": "DebugLog", "args": [2]},
                {"func": name, "args": [1, 3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(4).unwrap(), expected, "{name}");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: lhs, .. },
                        DebugEvent::Log { value: rhs, .. }
                    ] if *lhs == -3.0 && *rhs == 4.0
                ),
                "{name} must evaluate lhs and rhs once in order"
            );
        }
    }

    #[test]
    fn comparisons_reject_arguments_other_than_the_two_documented_operands() {
        for name in [
            "Equal",
            "NotEqual",
            "Greater",
            "GreaterOr",
            "Less",
            "LessOr",
        ] {
            for args in [&[0][..], &[0, 1, 2][..]] {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0},
                    {"value": 2.0},
                    {"value": 3.0},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let error = WatchVm::new(&nodes).execute(3).unwrap_err();
                assert!(
                    format!("{error:#}")
                        .contains(&format!("{name} requires exactly two arguments")),
                    "{name} must reject {} operands",
                    args.len()
                );
            }
        }
    }

    #[test]
    fn comparison_results_for_signed_zero_infinities_and_nan_are_current_observations() {
        fn execute_with_memory(name: &str, lhs: f64, rhs: f64) -> f64 {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
                {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
                {"func": name, "args": [2, 5]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.memory.set(10000, 0, lhs);
            vm.memory.set(10000, 1, rhs);
            vm.execute(6).unwrap()
        }

        for (name, expected) in [
            ("Equal", 1.0),
            ("NotEqual", 0.0),
            ("Greater", 0.0),
            ("GreaterOr", 1.0),
            ("Less", 0.0),
            ("LessOr", 1.0),
        ] {
            assert_eq!(
                execute_with_memory(name, -0.0, 0.0),
                expected,
                "{name} zeros"
            );
        }

        assert_eq!(execute_with_memory("Greater", f64::INFINITY, 1.0), 1.0);
        assert_eq!(execute_with_memory("GreaterOr", f64::INFINITY, 1.0), 1.0);
        assert_eq!(execute_with_memory("Less", f64::NEG_INFINITY, 1.0), 1.0);
        assert_eq!(execute_with_memory("LessOr", f64::NEG_INFINITY, 1.0), 1.0);
        assert_eq!(execute_with_memory("Equal", f64::NAN, f64::NAN), 0.0);
        assert_eq!(execute_with_memory("NotEqual", f64::NAN, f64::NAN), 1.0);
        for name in ["Greater", "GreaterOr", "Less", "LessOr"] {
            assert_eq!(execute_with_memory(name, f64::NAN, 1.0), 0.0, "{name} NaN");
        }
    }
}

#[cfg(test)]
mod watch_min_max_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(name: &str, lhs: f64, rhs: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
            {"func": name, "args": [2, 5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, lhs);
        vm.memory.set(10000, 1, rhs);
        vm.execute(6).unwrap()
    }

    #[test]
    fn min_and_max_return_the_binary_extrema_for_finite_inputs() {
        assert_eq!(execute("Min", 3.0, -2.0), -2.0);
        assert_eq!(execute("Min", -2.0, 3.0), -2.0);
        assert_eq!(execute("Max", 3.0, -2.0), 3.0);
        assert_eq!(execute("Max", -2.0, 3.0), 3.0);
        assert_eq!(execute("Min", 2.0, 2.0), 2.0);
        assert_eq!(execute("Max", 2.0, 2.0), 2.0);
    }

    #[test]
    fn min_and_max_evaluate_both_operands_once_from_left_to_right() {
        for name in ["Min", "Max"] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": -3.0}, {"func": "DebugLog", "args": [0]},
                {"value": 4.0}, {"func": "DebugLog", "args": [2]},
                {"func": name, "args": [1, 3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(4).unwrap(), 0.0, "{name}");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: lhs, .. },
                        DebugEvent::Log { value: rhs, .. }
                    ] if *lhs == -3.0 && *rhs == 4.0
                ),
                "{name} must evaluate x and y once in order"
            );
        }
    }

    #[test]
    fn min_and_max_reject_arities_other_than_two() {
        for name in ["Min", "Max"] {
            for args in [&[][..], &[0][..], &[0, 1, 2][..]] {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let error = WatchVm::new(&nodes).execute(3).unwrap_err();
                assert!(
                    format!("{error:#}")
                        .contains(&format!("{name} requires exactly two arguments")),
                    "{name} must reject {} operands",
                    args.len()
                );
            }
        }
    }

    #[test]
    fn min_and_max_record_current_zero_infinity_and_nan_behavior() {
        // Current min/max implementations select the right operand when the
        // numeric values tie, which is observable for signed zero.
        assert_eq!(execute("Min", -0.0, 0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(execute("Min", 0.0, -0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute("Max", -0.0, 0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(execute("Max", 0.0, -0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute("Min", f64::INFINITY, 1.0), 1.0);
        assert_eq!(execute("Max", f64::NEG_INFINITY, -1.0), -1.0);
        assert_eq!(execute("Min", f64::NAN, 3.0), 3.0);
        assert_eq!(execute("Max", f64::NAN, 3.0), 3.0);
        assert!(execute("Min", f64::NAN, f64::NAN).is_nan());
        assert!(execute("Max", f64::NAN, f64::NAN).is_nan());
    }
}

#[cfg(test)]
mod watch_angle_conversion_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    fn execute(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": input}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        WatchVm::new(&nodes).execute(1).unwrap()
    }

    #[test]
    fn degree_and_radian_convert_finite_values_in_both_directions() {
        for (name, input, _expected) in [
            ("Radian", 0.0, 0.0),
            ("Radian", 90.0, std::f64::consts::FRAC_PI_2),
            ("Radian", -180.0, -std::f64::consts::PI),
            ("Degree", 0.0, 0.0),
            ("Degree", std::f64::consts::FRAC_PI_2, 90.0),
            ("Degree", -std::f64::consts::PI, -180.0),
        ] {
            let single_input = f64::from(input as f32);
            let expected = if name == "Radian" {
                single_input.to_radians()
            } else {
                single_input.to_degrees()
            };
            assert_close(execute(name, input), expected, &format!("{name}({input})"));
        }
    }

    #[test]
    fn degree_and_radian_evaluate_their_operand_once() {
        for (name, input, _expected) in [
            ("Radian", 90.0, std::f64::consts::FRAC_PI_2),
            ("Degree", std::f64::consts::PI, 180.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": input}, {"func": "DebugLog", "args": [0]},
                {"value": input}, {"func": "Execute", "args": [1, 2]},
                {"func": name, "args": [3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            let single_input = f64::from(input as f32);
            let expected = if name == "Radian" {
                single_input.to_radians()
            } else {
                single_input.to_degrees()
            };
            assert_close(vm.execute(4).unwrap(), expected, name);
            assert!(matches!(
                vm.debug_events.as_slice(),
                [DebugEvent::Log { value, .. }] if *value == f64::from(input as f32)
            ));
        }
    }

    #[test]
    fn degree_and_radian_record_current_zero_and_non_finite_observations() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Degree", "args": [2]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [4, 5]},
            {"func": "Radian", "args": [6]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [8, 9]},
            {"func": "Degree", "args": [10]},
            {"value": 10000.0}, {"value": 3.0}, {"func": "Get", "args": [12, 13]},
            {"func": "Radian", "args": [14]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, -0.0);
        vm.memory.set(10000, 1, f64::INFINITY);
        vm.memory.set(10000, 2, f64::NAN);
        vm.memory.set(10000, 3, f64::NEG_INFINITY);

        // Exceptional-value behavior is observed here, not stated by the
        // official function pages.
        assert_eq!(vm.execute(3).unwrap().to_bits(), (-0.0_f64).to_bits());
        assert_eq!(vm.execute(7).unwrap(), f64::INFINITY);
        assert!(vm.execute(11).unwrap().is_nan());
        assert_eq!(vm.execute(15).unwrap(), f64::NEG_INFINITY);
    }
}

#[cfg(test)]
mod watch_frac_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn frac_returns_fractional_parts_for_positive_and_negative_finite_values() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 3.75}, {"func": "Frac", "args": [0]},
            {"value": 4.0}, {"func": "Frac", "args": [2]},
            {"value": -3.75}, {"func": "Frac", "args": [4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(1).unwrap(), 0.75);
        assert_eq!(vm.execute(3).unwrap(), 0.0);
        // The versionless official page does not define the sign convention
        // for negative inputs; this records the current truncation-based result.
        assert_eq!(vm.execute(5).unwrap(), -0.75);
    }

    #[test]
    fn frac_evaluates_its_operand_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -3.75}, {"func": "DebugLog", "args": [0]},
            {"value": -3.75}, {"func": "Execute", "args": [1, 2]},
            {"func": "Frac", "args": [3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(4).unwrap(), -0.75);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -3.75
        ));
    }

    #[test]
    fn frac_records_current_zero_and_non_finite_observations() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Frac", "args": [2]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [4, 5]},
            {"func": "Frac", "args": [6]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [8, 9]},
            {"func": "Frac", "args": [10]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, -0.0);
        vm.memory.set(10000, 1, f64::INFINITY);
        vm.memory.set(10000, 2, f64::NAN);

        // These IEEE-754 cases are observations of the implementation, not
        // behavior specified by the official Frac page.
        assert_eq!(vm.execute(3).unwrap().to_bits(), 0.0_f64.to_bits());
        assert!(vm.execute(7).unwrap().is_nan());
        assert!(vm.execute(11).unwrap().is_nan());
    }
}

#[cfg(test)]
mod watch_trigonometric_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    fn execute(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": input}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        WatchVm::new(&nodes).execute(1).unwrap()
    }

    fn execute_memory(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": name, "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, input);
        vm.execute(3).unwrap()
    }

    #[test]
    fn trigonometric_functions_match_current_radian_reference_vectors() {
        for (name, input, expected) in [
            ("Sin", 0.0, 0.0),
            ("Sin", std::f64::consts::FRAC_PI_6, 0.5),
            ("Sin", -std::f64::consts::FRAC_PI_2, -1.0),
            ("Cos", 0.0, 1.0),
            ("Cos", std::f64::consts::FRAC_PI_3, 0.5),
            ("Cos", std::f64::consts::PI, -1.0),
            ("Tan", 0.0, 0.0),
            ("Tan", std::f64::consts::FRAC_PI_4, 1.0),
            ("Tan", -std::f64::consts::FRAC_PI_4, -1.0),
            ("Arctan", -3.0_f64.sqrt(), -std::f64::consts::FRAC_PI_3),
            ("Arctan", -1.0, -std::f64::consts::FRAC_PI_4),
            ("Arctan", 1.0, std::f64::consts::FRAC_PI_4),
            ("Arctan", 3.0_f64.sqrt(), std::f64::consts::FRAC_PI_3),
        ] {
            let single_input = f64::from(input as f32);
            let single_expected = match name {
                "Sin" => single_input.sin(),
                "Cos" => single_input.cos(),
                "Tan" => single_input.tan(),
                "Arctan" => single_input.atan(),
                _ => unreachable!(),
            };
            assert_close(
                execute(name, input),
                single_expected,
                &format!("{name}({input}; mathematical={expected})"),
            );
        }
    }

    #[test]
    fn trigonometric_functions_evaluate_their_operand_once() {
        for (name, input, _expected) in [
            ("Sin", std::f64::consts::FRAC_PI_6, 0.5),
            ("Cos", std::f64::consts::FRAC_PI_3, 0.5),
            ("Tan", std::f64::consts::FRAC_PI_4, 1.0),
            ("Arctan", 1.0, std::f64::consts::FRAC_PI_4),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": input}, {"func": "DebugLog", "args": [0]},
                {"value": input}, {"func": "Execute", "args": [1, 2]},
                {"func": name, "args": [3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            let single_input = f64::from(input as f32);
            let single_expected = match name {
                "Sin" => single_input.sin(),
                "Cos" => single_input.cos(),
                "Tan" => single_input.tan(),
                "Arctan" => single_input.atan(),
                _ => unreachable!(),
            };
            assert_close(vm.execute(4).unwrap(), single_expected, name);
            assert!(matches!(
                vm.debug_events.as_slice(),
                [DebugEvent::Log { value, .. }] if *value == f64::from(input as f32)
            ));
        }
    }

    #[test]
    fn trigonometric_functions_record_current_zero_and_non_finite_observations() {
        assert_eq!(execute("Sin", -0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute("Cos", -0.0), 1.0);
        assert_eq!(execute("Tan", -0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute("Arctan", -0.0).to_bits(), (-0.0_f64).to_bits());

        for name in ["Sin", "Cos", "Tan"] {
            assert!(
                execute_memory(name, f64::INFINITY).is_nan(),
                "{name}(infinity)"
            );
            assert!(execute_memory(name, f64::NAN).is_nan(), "{name}(NaN)");
        }
        assert_close(
            execute_memory("Arctan", f64::INFINITY),
            std::f64::consts::FRAC_PI_2,
            "atan(infinity)",
        );
        assert_close(
            execute_memory("Arctan", f64::NEG_INFINITY),
            -std::f64::consts::FRAC_PI_2,
            "atan(-infinity)",
        );
        assert!(execute_memory("Arctan", f64::NAN).is_nan());
    }
}

#[cfg(test)]
mod watch_arctan2_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(y: f64, x: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
            {"func": "Arctan2", "args": [2, 5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, y);
        vm.memory.set(10000, 1, x);
        vm.execute(6).unwrap()
    }

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn arctan2_uses_y_then_x_and_covers_quadrants_axes_and_zero_signs() {
        for (y, x, expected) in [
            (1.0, 1.0, std::f64::consts::FRAC_PI_4),
            (1.0, -1.0, 3.0 * std::f64::consts::FRAC_PI_4),
            (-1.0, -1.0, -3.0 * std::f64::consts::FRAC_PI_4),
            (-1.0, 1.0, -std::f64::consts::FRAC_PI_4),
            (1.0, 0.0, std::f64::consts::FRAC_PI_2),
            (-1.0, 0.0, -std::f64::consts::FRAC_PI_2),
            (0.0, 1.0, 0.0),
            (0.0, -1.0, std::f64::consts::PI),
            (0.0, 0.0, 0.0),
        ] {
            assert_close(execute(y, x), expected, &format!("atan2({y}, {x})"));
        }

        assert_eq!(execute(-0.0, 1.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute(-0.0, 0.0).to_bits(), (-0.0_f64).to_bits());
        assert_close(execute(0.0, -0.0), std::f64::consts::PI, "atan2(+0, -0)");
        assert_close(execute(-0.0, -0.0), -std::f64::consts::PI, "atan2(-0, -0)");
    }

    #[test]
    fn arctan2_matches_infinity_and_nan_reference_cases() {
        for (y, x, expected) in [
            (f64::INFINITY, f64::INFINITY, std::f64::consts::FRAC_PI_4),
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                3.0 * std::f64::consts::FRAC_PI_4,
            ),
            (
                f64::NEG_INFINITY,
                f64::INFINITY,
                -std::f64::consts::FRAC_PI_4,
            ),
            (
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
                -3.0 * std::f64::consts::FRAC_PI_4,
            ),
            (f64::INFINITY, 1.0, std::f64::consts::FRAC_PI_2),
            (f64::NEG_INFINITY, 1.0, -std::f64::consts::FRAC_PI_2),
            (1.0, f64::INFINITY, 0.0),
            (-1.0, f64::INFINITY, -0.0),
            (1.0, f64::NEG_INFINITY, std::f64::consts::PI),
            (-1.0, f64::NEG_INFINITY, -std::f64::consts::PI),
        ] {
            let actual = execute(y, x);
            if expected == 0.0 {
                assert_eq!(actual.to_bits(), expected.to_bits(), "atan2({y}, {x})");
            } else {
                assert_close(actual, expected, &format!("atan2({y}, {x})"));
            }
        }
        assert!(execute(f64::NAN, 1.0).is_nan());
        assert!(execute(1.0, f64::NAN).is_nan());
    }

    #[test]
    fn arctan2_evaluates_each_operand_once_from_y_to_x() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"func": "DebugLog", "args": [0]},
            {"value": -1.0}, {"func": "DebugLog", "args": [2]},
            {"func": "Arctan2", "args": [1, 3]},
            {"func": "DebugLog", "args": [4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(5).unwrap(), 0.0);
        let logged: Vec<f64> = vm
            .debug_events
            .iter()
            .filter_map(|event| match event {
                DebugEvent::Log { value, .. } => Some(*value),
                DebugEvent::Pause { .. } => None,
            })
            .collect();
        assert_eq!(logged, [1.0, -1.0, 0.0]);
    }

    #[test]
    fn arctan2_rejects_any_arity_other_than_two() {
        for args in [&[][..], &[0][..], &[0, 1, 2][..]] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                {"func": "Arctan2", "args": args}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(3).unwrap_err();
            assert!(
                format!("{error:#}").contains("Arctan2 requires exactly two arguments"),
                "Arctan2 must reject {} arguments",
                args.len()
            );
        }
    }
}

#[cfg(test)]
mod watch_beat_time_conversion_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    const BPM_MAP: [(f64, f64); 3] = [(0.0, 120.0), (4.0, 60.0), (8.0, 180.0)];

    fn execute(name: &str, beat: f64) -> anyhow::Result<f64> {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": beat}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.bpm_map = BPM_MAP.to_vec();
        vm.execute(1)
    }

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn beat_to_time_integrates_piecewise_constant_bpm_across_boundaries() {
        for (beat, expected) in [
            (-2.0, -1.0),
            (0.0, 0.0),
            (2.0, 1.0),
            (4.0, 2.0),
            (6.0, 4.0),
            (8.0, 6.0),
            (9.0, 6.0 + 1.0 / 3.0),
        ] {
            assert_close(
                execute("BeatToTime", beat).unwrap(),
                expected,
                &format!("BeatToTime({beat})"),
            );
        }
    }

    #[test]
    fn beat_queries_select_the_active_bpm_segment_and_its_anchor() {
        for (beat, expected) in [
            (-2.0, 120.0),
            (0.0, 120.0),
            (3.999, 120.0),
            (4.0, 60.0),
            (7.999, 60.0),
            (8.0, 180.0),
            (9.0, 180.0),
        ] {
            assert_eq!(
                execute("BeatToBPM", beat).unwrap(),
                expected,
                "BeatToBPM({beat})"
            );
        }

        for (beat, expected_beat, expected_time) in [
            (-2.0, 0.0, 0.0),
            (3.999, 0.0, 0.0),
            (4.0, 4.0, 2.0),
            (6.0, 4.0, 2.0),
            (8.0, 8.0, 6.0),
            (9.0, 8.0, 6.0),
        ] {
            assert_eq!(
                execute("BeatToStartingBeat", beat).unwrap(),
                expected_beat,
                "BeatToStartingBeat({beat})"
            );
            assert_eq!(
                execute("BeatToStartingTime", beat).unwrap(),
                expected_time,
                "BeatToStartingTime({beat})"
            );
        }
    }

    #[test]
    fn beat_conversion_functions_evaluate_their_argument_once() {
        for (name, expected) in [
            ("BeatToTime", 0.0),
            ("BeatToStartingTime", 0.0),
            ("BeatToStartingBeat", 0.0),
            ("BeatToBPM", 120.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 2.0}, {"func": "DebugLog", "args": [0]},
                {"func": name, "args": [1]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.context.bpm_map = BPM_MAP.to_vec();

            assert_eq!(vm.execute(2).unwrap(), expected, "{name}");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [DebugEvent::Log { value, .. }] if *value == 2.0
                ),
                "{name} must evaluate its beat argument once"
            );
        }
    }

    #[test]
    fn beat_conversion_functions_reject_missing_or_extra_arguments() {
        for name in [
            "BeatToTime",
            "BeatToStartingTime",
            "BeatToStartingBeat",
            "BeatToBPM",
        ] {
            for args in [&[][..], &[0, 1][..]] {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0}, {"value": 2.0},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let error = WatchVm::new(&nodes).execute(2).unwrap_err();
                assert!(
                    format!("{error:#}").contains(&format!("{name} requires exactly one argument")),
                    "{name} must reject {} arguments",
                    args.len()
                );
            }
        }
    }

    #[test]
    fn beat_conversion_functions_report_a_missing_bpm_map() {
        for name in [
            "BeatToTime",
            "BeatToStartingTime",
            "BeatToStartingBeat",
            "BeatToBPM",
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"func": name, "args": [0]}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(1).unwrap_err();
            assert!(
                format!("{error:#}").contains("BPM map"),
                "{name} must explain that the BPM map is required"
            );
        }
    }
}

#[cfg(test)]
mod watch_time_scale_conversion_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    const TIMESCALE_MAP: [(f64, f64); 3] = [(-4.0, 2.0), (2.0, 0.5), (6.0, 3.0)];
    // Exact integral of the piecewise-constant TIMESCALE_MAP, anchored at 0.
    const SCALED_TIME_MAP: [(f64, f64); 4] = [(-4.0, -8.0), (0.0, 0.0), (2.0, 4.0), (6.0, 6.0)];
    const FUNCTIONS: [&str; 4] = [
        "TimeToScaledTime",
        "TimeToStartingScaledTime",
        "TimeToStartingTime",
        "TimeToTimeScale",
    ];

    fn execute(name: &str, time: f64) -> anyhow::Result<f64> {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": time}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.timescale_map = TIMESCALE_MAP.to_vec();
        vm.context.time_map = SCALED_TIME_MAP.to_vec();
        vm.execute(1)
    }

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn time_scale_queries_select_active_changes_at_boundaries() {
        for (time, expected) in [
            (-5.0, 1.0),
            (-4.0, 2.0),
            (0.0, 2.0),
            (1.999, 2.0),
            (2.0, 0.5),
            (5.999, 0.5),
            (6.0, 3.0),
            (7.0, 3.0),
        ] {
            assert_eq!(
                execute("TimeToTimeScale", time).unwrap(),
                expected,
                "TimeToTimeScale({time})"
            );
        }

        for (time, expected) in [
            (-5.0, 0.0),
            (-4.0, -4.0),
            (0.0, -4.0),
            (1.999, -4.0),
            (2.0, 2.0),
            (5.999, 2.0),
            (6.0, 6.0),
            (7.0, 6.0),
        ] {
            assert_eq!(
                execute("TimeToStartingTime", time).unwrap(),
                expected,
                "TimeToStartingTime({time})"
            );
        }
    }

    #[test]
    fn scaled_time_integrates_each_active_timescale_across_positive_and_negative_ranges() {
        for (time, expected) in [
            (-5.0, -9.0),
            (-4.0, -8.0),
            (-1.0, -2.0),
            (0.0, 0.0),
            (1.0, 2.0),
            (2.0, 4.0),
            (4.0, 5.0),
            (6.0, 6.0),
            (7.0, 9.0),
        ] {
            assert_close(
                execute("TimeToScaledTime", time).unwrap(),
                expected,
                &format!("TimeToScaledTime({time})"),
            );
        }

        for (time, expected) in [
            (-5.0, 0.0),
            (-4.0, -8.0),
            (0.0, -8.0),
            (1.999, -8.0),
            (2.0, 4.0),
            (5.999, 4.0),
            (6.0, 6.0),
            (7.0, 6.0),
        ] {
            assert_close(
                execute("TimeToStartingScaledTime", time).unwrap(),
                expected,
                &format!("TimeToStartingScaledTime({time})"),
            );
        }
    }

    #[test]
    fn time_scale_conversion_functions_evaluate_their_argument_once() {
        for (name, expected) in [
            ("TimeToScaledTime", 0.0),
            ("TimeToStartingScaledTime", -8.0),
            ("TimeToStartingTime", -4.0),
            ("TimeToTimeScale", 2.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 2.0}, {"func": "DebugLog", "args": [0]},
                {"func": name, "args": [1]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.context.timescale_map = TIMESCALE_MAP.to_vec();
            vm.context.time_map = SCALED_TIME_MAP.to_vec();

            assert_eq!(vm.execute(2).unwrap(), expected, "{name}");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [DebugEvent::Log { value, .. }] if *value == 2.0
                ),
                "{name} must evaluate its time argument once"
            );
        }
    }

    #[test]
    fn time_scale_conversion_functions_reject_missing_or_extra_arguments_before_effects() {
        for name in FUNCTIONS {
            for args in [&[][..], &[1, 1][..]] {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 2.0}, {"func": "DebugLog", "args": [0]},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                vm.context.timescale_map = TIMESCALE_MAP.to_vec();
                vm.context.time_map = SCALED_TIME_MAP.to_vec();

                let error = vm.execute(2).unwrap_err();
                assert!(
                    format!("{error:#}").contains(&format!("{name} requires exactly one argument")),
                    "{name} must reject {} arguments",
                    args.len()
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{name} must reject invalid arity before evaluating argument nodes"
                );
            }
        }
    }
}

#[cfg(test)]
mod watch_arccos_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn arccos_matches_principal_value_reference_vectors() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -1.0}, {"func": "Arccos", "args": [0]},
            {"value": 0.0}, {"func": "Arccos", "args": [2]},
            {"value": 1.0}, {"func": "Arccos", "args": [4]},
            {"value": std::f64::consts::FRAC_1_SQRT_2}, {"func": "Arccos", "args": [6]},
            {"value": -0.0}, {"func": "Arccos", "args": [8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        for (node, expected, context) in [
            (1, std::f64::consts::PI, "acos(-1)"),
            (3, std::f64::consts::FRAC_PI_2, "acos(0)"),
            (5, 0.0, "acos(1)"),
            (
                7,
                f64::from(f64::from(std::f64::consts::FRAC_1_SQRT_2 as f32).acos() as f32),
                "acos(sqrt(1/2))",
            ),
            (9, std::f64::consts::FRAC_PI_2, "acos(-0)"),
        ] {
            assert_close(vm.execute(node).unwrap(), expected, context);
        }
    }

    #[test]
    fn arccos_evaluates_its_operand_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 0.5}, {"func": "DebugLog", "args": [0]},
            {"value": 0.5}, {"func": "Execute", "args": [1, 2]},
            {"func": "Arccos", "args": [3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_close(
            vm.execute(4).unwrap(),
            std::f64::consts::FRAC_PI_3,
            "acos(0.5)",
        );
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 0.5
        ));
    }

    #[test]
    fn arccos_records_current_out_of_domain_and_non_finite_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Arccos", "args": [2]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [4, 5]},
            {"func": "Arccos", "args": [6]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [8, 9]},
            {"func": "Arccos", "args": [10]},
            {"value": 10000.0}, {"value": 3.0}, {"func": "Get", "args": [12, 13]},
            {"func": "Arccos", "args": [14]},
            {"value": 10000.0}, {"value": 4.0}, {"func": "Get", "args": [16, 17]},
            {"func": "Arccos", "args": [18]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 1.000_001);
        vm.memory.set(10000, 1, -1.000_001);
        vm.memory.set(10000, 2, f64::INFINITY);
        vm.memory.set(10000, 3, f64::NEG_INFINITY);
        vm.memory.set(10000, 4, f64::NAN);

        for node in [3, 7, 11, 15, 19] {
            assert!(vm.execute(node).unwrap().is_nan(), "Arccos node {node}");
        }
    }
}

#[cfg(test)]
mod watch_arcsin_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    #[test]
    fn arcsin_matches_principal_value_reference_vectors() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -1.0}, {"func": "Arcsin", "args": [0]},
            {"value": -std::f64::consts::FRAC_1_SQRT_2}, {"func": "Arcsin", "args": [2]},
            {"value": -0.0}, {"func": "Arcsin", "args": [4]},
            {"value": 0.0}, {"func": "Arcsin", "args": [6]},
            {"value": 0.5}, {"func": "Arcsin", "args": [8]},
            {"value": 1.0}, {"func": "Arcsin", "args": [10]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        for (node, expected, context) in [
            (1, -std::f64::consts::FRAC_PI_2, "asin(-1)"),
            (
                3,
                f64::from(f64::from(-(std::f64::consts::FRAC_1_SQRT_2 as f32)).asin() as f32),
                "asin(-sqrt(1/2))",
            ),
            (7, 0.0, "asin(0)"),
            (9, std::f64::consts::FRAC_PI_6, "asin(0.5)"),
            (11, std::f64::consts::FRAC_PI_2, "asin(1)"),
        ] {
            assert_close(vm.execute(node).unwrap(), expected, context);
        }
        assert_eq!(
            vm.execute(5).unwrap().to_bits(),
            (-0.0_f64).to_bits(),
            "asin(-0) preserves the current signed-zero result"
        );
    }

    #[test]
    fn arcsin_evaluates_its_operand_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 0.5}, {"func": "DebugLog", "args": [0]},
            {"value": 0.5}, {"func": "Execute", "args": [1, 2]},
            {"func": "Arcsin", "args": [3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_close(
            vm.execute(4).unwrap(),
            std::f64::consts::FRAC_PI_6,
            "asin(0.5)",
        );
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 0.5
        ));
    }

    #[test]
    fn arcsin_records_current_out_of_domain_and_non_finite_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Arcsin", "args": [2]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [4, 5]},
            {"func": "Arcsin", "args": [6]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [8, 9]},
            {"func": "Arcsin", "args": [10]},
            {"value": 10000.0}, {"value": 3.0}, {"func": "Get", "args": [12, 13]},
            {"func": "Arcsin", "args": [14]},
            {"value": 10000.0}, {"value": 4.0}, {"func": "Get", "args": [16, 17]},
            {"func": "Arcsin", "args": [18]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 1.000_001);
        vm.memory.set(10000, 1, -1.000_001);
        vm.memory.set(10000, 2, f64::INFINITY);
        vm.memory.set(10000, 3, f64::NEG_INFINITY);
        vm.memory.set(10000, 4, f64::NAN);

        for node in [3, 7, 11, 15, 19] {
            assert!(vm.execute(node).unwrap().is_nan(), "Arcsin node {node}");
        }
    }
}

#[cfg(test)]
mod watch_hyperbolic_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn assert_close(actual: f64, expected: f64, context: &str) {
        let expected = f64::from(expected as f32);
        assert!(
            actual.to_bits() == expected.to_bits(),
            "{context}: got {actual}, expected binary32 result {expected}"
        );
    }

    fn execute(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": input}, {"func": name, "args": [0]}
        ]))
        .unwrap();
        WatchVm::new(&nodes).execute(1).unwrap()
    }

    fn execute_memory(name: &str, input: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": name, "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, input);
        vm.execute(3).unwrap()
    }

    #[test]
    fn hyperbolic_functions_match_current_finite_reference_vectors() {
        for (name, input, expected) in [
            ("Cosh", 0.0, 1.0),
            ("Cosh", 1.0, 1.5430806348152437),
            ("Cosh", -1.0, 1.5430806348152437),
            ("Sinh", 0.0, 0.0),
            ("Sinh", 1.0, 1.1752011936438014),
            ("Sinh", -1.0, -1.1752011936438014),
            ("Tanh", 0.0, 0.0),
            ("Tanh", 1.0, 0.7615941559557649),
            ("Tanh", -1.0, -0.7615941559557649),
        ] {
            assert_close(execute(name, input), expected, &format!("{name}({input})"));
        }
    }

    #[test]
    fn hyperbolic_functions_evaluate_their_operand_once() {
        for (name, input, expected) in [
            ("Cosh", 1.0, 1.5430806348152437),
            ("Sinh", 1.0, 1.1752011936438014),
            ("Tanh", 1.0, 0.7615941559557649),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": input}, {"func": "DebugLog", "args": [0]},
                {"value": input}, {"func": "Execute", "args": [1, 2]},
                {"func": name, "args": [3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_close(vm.execute(4).unwrap(), expected, name);
            assert!(matches!(
                vm.debug_events.as_slice(),
                [DebugEvent::Log { value, .. }] if *value == input
            ));
        }
    }

    #[test]
    fn hyperbolic_functions_record_current_zero_and_non_finite_observations() {
        assert_eq!(execute("Cosh", -0.0), 1.0);
        assert_eq!(execute("Sinh", -0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(execute("Tanh", -0.0).to_bits(), (-0.0_f64).to_bits());

        assert_eq!(execute_memory("Cosh", f64::INFINITY), f64::INFINITY);
        assert_eq!(execute_memory("Cosh", f64::NEG_INFINITY), f64::INFINITY);
        assert_eq!(execute_memory("Sinh", f64::INFINITY), f64::INFINITY);
        assert_eq!(execute_memory("Sinh", f64::NEG_INFINITY), f64::NEG_INFINITY);
        assert_eq!(execute_memory("Tanh", f64::INFINITY), 1.0);
        assert_eq!(execute_memory("Tanh", f64::NEG_INFINITY), -1.0);

        for name in ["Cosh", "Sinh", "Tanh"] {
            assert!(execute_memory(name, f64::NAN).is_nan(), "{name}(NaN)");
        }
    }
}

#[cfg(test)]
mod watch_abs_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn abs_returns_the_absolute_value_for_finite_inputs() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -3.5},
            {"func": "Abs", "args": [0]},
            {"value": 4.25},
            {"func": "Abs", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(1).unwrap(), 3.5);
        assert_eq!(vm.execute(3).unwrap(), 4.25);
    }

    #[test]
    fn abs_preserves_observed_ieee_classes_for_edge_inputs() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000}, {"value": 0}, {"func": "Get", "args": [0, 1]},
            {"func": "Abs", "args": [2]},
            {"value": 1}, {"func": "Get", "args": [0, 4]},
            {"func": "Abs", "args": [5]},
            {"value": 2}, {"func": "Get", "args": [0, 7]},
            {"func": "Abs", "args": [8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, -0.0);
        vm.memory.set(10000, 1, f64::NEG_INFINITY);
        vm.memory.set(10000, 2, f64::NAN);

        assert_eq!(vm.execute(3).unwrap().to_bits(), 0.0_f64.to_bits());
        assert_eq!(vm.execute(6).unwrap(), f64::INFINITY);
        assert!(vm.execute(9).unwrap().is_nan());
    }

    #[test]
    fn abs_evaluates_its_argument_side_effect_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Abs", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), 0.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_sign_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn sign_returns_expected_sign_for_finite_nonzero_values() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -3.5}, {"func": "Sign", "args": [0]},
            {"value": 4.25}, {"func": "Sign", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(1).unwrap(), -1.0);
        assert_eq!(vm.execute(3).unwrap(), 1.0);
    }

    #[test]
    fn sign_records_current_zero_and_non_finite_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000}, {"value": 0}, {"func": "Get", "args": [0, 1]},
            {"func": "Sign", "args": [2]},
            {"value": 1}, {"func": "Get", "args": [0, 4]},
            {"func": "Sign", "args": [5]},
            {"value": 2}, {"func": "Get", "args": [0, 7]},
            {"func": "Sign", "args": [8]},
            {"value": 3}, {"func": "Get", "args": [0, 10]},
            {"func": "Sign", "args": [11]},
            {"value": 4}, {"func": "Get", "args": [0, 13]},
            {"func": "Sign", "args": [14]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, -0.0);
        vm.memory.set(10000, 1, f64::INFINITY);
        vm.memory.set(10000, 2, f64::NEG_INFINITY);
        vm.memory.set(10000, 3, f64::NAN);
        vm.memory.set(10000, 4, 0.0);

        assert_eq!(vm.execute(3).unwrap(), -1.0);
        assert_eq!(vm.execute(6).unwrap(), 1.0);
        assert_eq!(vm.execute(9).unwrap(), -1.0);
        assert!(vm.execute(12).unwrap().is_nan());
        assert_eq!(vm.execute(15).unwrap(), 1.0);
    }

    #[test]
    fn sign_evaluates_its_argument_side_effect_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Sign", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), 1.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_negate_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute_with_memory(value: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"func": "Get", "args": [0, 1]},
            {"func": "Negate", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, value);
        vm.execute(3).unwrap()
    }

    #[test]
    fn negate_returns_the_negated_value_for_finite_inputs() {
        assert_eq!(execute_with_memory(-3.5), 3.5);
        assert_eq!(execute_with_memory(4.25), -4.25);
        let smallest_single = f64::from(f32::from_bits(1));
        assert_eq!(execute_with_memory(smallest_single), -smallest_single);
    }

    #[test]
    fn negate_flips_zero_and_infinity_signs() {
        assert_eq!(execute_with_memory(0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(execute_with_memory(-0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(execute_with_memory(f64::INFINITY), f64::NEG_INFINITY);
        assert_eq!(execute_with_memory(f64::NEG_INFINITY), f64::INFINITY);
        assert!(execute_with_memory(f64::NAN).is_nan());
    }

    #[test]
    fn negate_evaluates_its_operand_side_effect_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Negate", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap().to_bits(), (-0.0f64).to_bits());
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_log_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(value: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"func": "Get", "args": [0, 1]},
            {"func": "Log", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, value);
        vm.execute(3).unwrap()
    }

    fn assert_close(actual: f64, expected: f64) {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "expected {expected:?}"
        );
    }

    #[test]
    fn log_returns_the_natural_log_for_positive_finite_inputs() {
        assert_eq!(execute(1.0), 0.0);
        for input in [std::f64::consts::E, 0.5, f64::from(f32::from_bits(1))] {
            assert_close(execute(input), f64::from((input as f32).ln()));
        }
    }

    #[test]
    fn log_records_current_zero_negative_and_non_finite_behavior() {
        assert_eq!(execute(0.0), f64::NEG_INFINITY);
        assert_eq!(execute(-0.0), f64::NEG_INFINITY);
        assert!(execute(-1.0).is_nan());
        assert_eq!(execute(f64::INFINITY), f64::INFINITY);
        assert!(execute(f64::NAN).is_nan());
    }

    #[test]
    fn log_evaluates_its_operand_side_effect_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Log", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), f64::NEG_INFINITY);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_not_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute_with_memory(value: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"func": "Not", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, value);
        vm.execute(3).unwrap()
    }

    #[test]
    fn not_returns_one_only_for_positive_or_negative_zero() {
        assert_eq!(execute_with_memory(0.0), 1.0);
        assert_eq!(execute_with_memory(-0.0), 1.0);
        assert_eq!(execute_with_memory(1.0), 0.0);
        assert_eq!(execute_with_memory(-1.0), 0.0);

        // The official rule says only that zero returns 1 and all other values
        // return 0; these exceptional inputs confirm that implementation path.
        assert_eq!(execute_with_memory(f64::INFINITY), 0.0);
        assert_eq!(execute_with_memory(f64::NEG_INFINITY), 0.0);
        assert_eq!(execute_with_memory(f64::NAN), 0.0);
    }

    #[test]
    fn not_evaluates_its_operand_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -7.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Not", "args": [1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), 1.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == -7.0
        ));
    }
}

#[cfg(test)]
mod watch_unary_arity_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    const FIXED_UNARY_FUNCTIONS: [&str; 28] = [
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
        "BeatToBPM",
        "BeatToStartingBeat",
        "BeatToStartingTime",
        "BeatToTime",
        "HasEffectClip",
        "HasParticleEffect",
        "HasSkinSprite",
    ];

    #[test]
    fn fixed_unary_functions_reject_missing_and_extra_arguments() {
        for name in FIXED_UNARY_FUNCTIONS {
            for args in [&[][..], &[0, 1][..]] {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": 1.0},
                    {"value": 2.0},
                    {"func": name, "args": args}
                ]))
                .unwrap();
                let error = WatchVm::new(&nodes).execute(2).unwrap_err();
                assert!(
                    format!("{error:#}").contains(&format!("{name} requires exactly one argument")),
                    "{name} must reject {} arguments",
                    args.len()
                );
            }
        }
    }

    #[test]
    fn other_unary_dispatches_keep_their_own_arities() {
        for (name, args, expected_error) in [
            ("If", &[][..], "If requires exactly three arguments"),
            ("If", &[0, 1][..], "If requires exactly three arguments"),
            (
                "If",
                &[0, 1, 2, 3][..],
                "If requires exactly three arguments",
            ),
            ("Block", &[][..], "Block requires exactly one argument"),
            ("Block", &[0, 1][..], "Block requires exactly one argument"),
            (
                "EaseInSine",
                &[][..],
                "EaseInSine requires exactly one argument",
            ),
            (
                "EaseInSine",
                &[0, 1][..],
                "EaseInSine requires exactly one argument",
            ),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0},
                {"value": 2.0},
                {"value": 3.0},
                {"value": 4.0},
                {"func": name, "args": args}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(4).unwrap_err();
            assert!(
                format!("{error:#}").contains(expected_error),
                "{name} with {} arguments should fail with `{expected_error}`",
                args.len()
            );
        }
    }

    #[test]
    fn if_preserves_three_argument_short_circuit_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"value": 17.0},
            {"value": -7.0},
            {"func": "DebugLog", "args": [2]},
            {"func": "If", "args": [0, 1, 3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(4).unwrap(), 17.0);
        assert!(
            vm.debug_events.is_empty(),
            "If must not evaluate the unselected branch"
        );
    }

    #[test]
    fn block_preserves_its_single_argument_behavior() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 9.0},
            {"func": "Block", "args": [0]}
        ]))
        .unwrap();

        assert_eq!(WatchVm::new(&nodes).execute(1).unwrap(), 9.0);
    }
}

#[cfg(test)]
mod watch_resource_availability_tests {
    use super::{
        watch_operation_implementation, DebugEvent, WatchOperationImplementation, WatchVm,
    };
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn availability_functions_check_the_selected_resource_and_evaluate_id_once() {
        for (function, add_id) in [
            ("HasEffectClip", 41),
            ("HasParticleEffect", 42),
            ("HasSkinSprite", 43),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": add_id as f64},
                {"func": "DebugLog", "args": [0]},
                {"value": add_id as f64},
                {"func": "Execute", "args": [1, 2]},
                {"func": function, "args": [3]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            match function {
                "HasEffectClip" => {
                    vm.context.effect_clips.insert(add_id);
                }
                "HasParticleEffect" => {
                    vm.context.particle_effects.insert(add_id);
                }
                "HasSkinSprite" => {
                    vm.context.skin_sprites.insert(add_id);
                }
                _ => unreachable!(),
            }

            assert_eq!(vm.execute(4).unwrap(), 1.0, "{function} loaded resource");
            assert_eq!(
                vm.skin_checks.len(),
                usize::from(function == "HasSkinSprite")
            );
            assert_eq!(
                vm.debug_events,
                [DebugEvent::Log {
                    value: add_id as f64,
                    value_text: DebugEvent::display_value(add_id as f64),
                    entity_id: None,
                    archetype: None,
                    callback: None,
                    callback_node: None,
                    node: 1,
                }],
                "{function} evaluates its id expression once"
            );

            let absent_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": (add_id + 100) as f64},
                {"func": function, "args": [0]}
            ]))
            .unwrap();
            let mut absent_vm = WatchVm::new(&absent_nodes);
            match function {
                "HasEffectClip" => {
                    absent_vm.context.effect_clips.insert(add_id);
                }
                "HasParticleEffect" => {
                    absent_vm.context.particle_effects.insert(add_id);
                }
                "HasSkinSprite" => {
                    absent_vm.context.skin_sprites.insert(add_id);
                }
                _ => unreachable!(),
            }
            assert_eq!(
                absent_vm.execute(1).unwrap(),
                0.0,
                "{function} absent resource"
            );
            assert_eq!(
                watch_operation_implementation(function),
                WatchOperationImplementation::Supported
            );
        }
    }
}

#[cfg(test)]
mod watch_draw_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn draw_maps_documented_corner_order_alpha_return_and_optional_depths() {
        let base = [
            17.0, // sprite id
            1.0, 2.0, // bottom-left
            3.0, 4.0, // top-left
            5.0, 6.0, // top-right
            7.0, 8.0,  // bottom-right
            9.0,  // z1
            0.25, // alpha
        ];

        for (values, expected_z) in [
            (base.to_vec(), [9.0; 4]),
            (
                [base.as_slice(), &[10.0, 11.0, 12.0]].concat(),
                [9.0, 10.0, 11.0, 12.0],
            ),
        ] {
            let mut raw_nodes = values
                .iter()
                .map(|value| json!({"value": value}))
                .collect::<Vec<_>>();
            raw_nodes.push(json!({
                "func": "Draw",
                "args": (0..values.len()).collect::<Vec<_>>()
            }));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(values.len()).unwrap(), 0.0);
            assert_eq!(vm.display_list.sprites.len(), 1);
            let draw = &vm.display_list.sprites[0];
            assert_eq!(draw.sprite_id, 17);
            assert_eq!(
                draw.corners,
                [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0], [7.0, 8.0]]
            );
            assert_eq!(draw.z, expected_z);
            assert_eq!(draw.alpha, 0.25);
            assert_eq!(draw.source_uv, [0.0, 0.0, 1.0, 1.0]);
        }
    }

    #[test]
    fn draw_evaluates_valid_arguments_once_from_left_to_right() {
        let argument_values = (1..=11).map(f64::from).collect::<Vec<_>>();
        let mut raw_nodes = Vec::new();
        let mut args = Vec::new();
        for value in &argument_values {
            let value_node = raw_nodes.len();
            raw_nodes.push(json!({"value": value}));
            let log_node = raw_nodes.len();
            raw_nodes.push(json!({"func": "DebugLog", "args": [value_node]}));
            args.push(log_node);
        }
        let draw_node = raw_nodes.len();
        raw_nodes.push(json!({"func": "Draw", "args": args}));
        let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(draw_node).unwrap(), 0.0);
        let logged = vm
            .debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                DebugEvent::Pause { .. } => panic!("Draw emitted an unexpected pause"),
            })
            .collect::<Vec<_>>();
        assert_eq!(logged, argument_values);
        assert_eq!(vm.display_list.sprites.len(), 1);
    }

    fn assert_invalid_arity_has_no_operand_effects(function: &str, argument_count: usize) {
        let mut raw_nodes = Vec::new();
        let mut args = Vec::new();
        for ordinal in 0..argument_count {
            let value_node = raw_nodes.len();
            raw_nodes.push(json!({"value": ordinal as f64 + 1.0}));
            let log_node = raw_nodes.len();
            raw_nodes.push(json!({"func": "DebugLog", "args": [value_node]}));
            args.push(log_node);
        }
        let draw_node = raw_nodes.len();
        raw_nodes.push(json!({"func": function, "args": args}));
        let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert!(
            vm.execute(draw_node).is_err(),
            "{function} accepted {argument_count} arguments"
        );
        assert!(
            vm.debug_events.is_empty(),
            "{function} evaluated operands before rejecting {argument_count} arguments"
        );
        assert!(vm.display_list.sprites.is_empty());
    }

    #[test]
    fn malformed_draw_arities_are_rejected_before_operand_evaluation() {
        let operations = [
            ("Draw", 11, 14),
            ("DrawCurvedB", 14, 17),
            ("DrawCurvedBT", 16, 19),
            ("DrawCurvedL", 14, 17),
            ("DrawCurvedLR", 16, 19),
            ("DrawCurvedR", 14, 17),
            ("DrawCurvedT", 14, 17),
        ];
        for (function, minimum, maximum) in operations {
            for invalid_count in [minimum - 1, minimum + 1, maximum + 1] {
                assert_invalid_arity_has_no_operand_effects(function, invalid_count);
            }
        }
    }
}

#[cfg(test)]
mod watch_switch_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    fn append_value(nodes: &mut Vec<Value>, value: f64) -> usize {
        let index = nodes.len();
        nodes.push(json!({"value": value}));
        index
    }

    fn append_logged_value(nodes: &mut Vec<Value>, value: f64) -> usize {
        let value_node = append_value(nodes, value);
        let log_node = nodes.len();
        nodes.push(json!({"func": "DebugLog", "args": [value_node]}));
        let execute_node = nodes.len();
        nodes.push(json!({"func": "Execute", "args": [log_node, value_node]}));
        execute_node
    }

    fn event_values(vm: &WatchVm<'_>) -> Vec<f64> {
        vm.debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                other => panic!("unexpected debug event: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn explicit_switches_test_in_order_and_evaluate_only_the_selected_consequent() {
        for (function, has_default) in [("Switch", false), ("SwitchWithDefault", true)] {
            let mut nodes = vec![json!({"value": 42.0})];
            let test_0 = append_logged_value(&mut nodes, 10.0);
            let consequent_0 = append_logged_value(&mut nodes, 100.0);
            let test_1 = append_logged_value(&mut nodes, 42.0);
            let consequent_1 = append_logged_value(&mut nodes, 101.0);
            let test_2 = append_logged_value(&mut nodes, 30.0);
            let consequent_2 = append_logged_value(&mut nodes, 102.0);
            let default = append_logged_value(&mut nodes, 103.0);

            let mut args = vec![
                0,
                test_0,
                consequent_0,
                test_1,
                consequent_1,
                test_2,
                consequent_2,
            ];
            if has_default {
                args.push(default);
            }
            let root = nodes.len();
            nodes.push(json!({"func": function, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(root).unwrap(), 101.0, "{function}");
            assert_eq!(event_values(&vm), [10.0, 42.0, 101.0], "{function}");
        }
    }

    #[test]
    fn integer_switches_select_one_branch_or_the_documented_fallback() {
        for function in ["SwitchInteger", "SwitchIntegerWithDefault"] {
            let mut nodes = vec![];
            let discriminant = append_logged_value(&mut nodes, 1.0);
            let branch_0 = nodes.len();
            nodes.push(json!({"func": "UnselectedSwitchBranchMustRemainLazy"}));
            let branch_1 = append_logged_value(&mut nodes, 20.0);
            let branch_2 = nodes.len();
            nodes.push(json!({"func": "AnotherUnselectedSwitchBranchMustRemainLazy"}));
            let mut args = vec![discriminant, branch_0, branch_1, branch_2];
            if function == "SwitchIntegerWithDefault" {
                args.push(append_logged_value(&mut nodes, 99.0));
            }
            let root = nodes.len();
            nodes.push(json!({"func": function, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(root).unwrap(), 20.0, "{function}");
            assert_eq!(event_values(&vm), [1.0, 20.0], "{function}");

            let mut nodes = vec![];
            let discriminant = append_logged_value(&mut nodes, 4.5);
            let branch_0 = nodes.len();
            nodes.push(json!({"func": "UnmatchedSwitchBranchMustRemainLazy"}));
            let branch_1 = nodes.len();
            nodes.push(json!({"func": "AnotherUnmatchedSwitchBranchMustRemainLazy"}));
            let branch_2 = nodes.len();
            nodes.push(json!({"func": "ThirdUnmatchedSwitchBranchMustRemainLazy"}));
            let mut args = vec![discriminant, branch_0, branch_1, branch_2];
            if function == "SwitchIntegerWithDefault" {
                args.push(append_logged_value(&mut nodes, 99.0));
            }
            let root = nodes.len();
            nodes.push(json!({"func": function, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            let expected = if function == "SwitchIntegerWithDefault" {
                99.0
            } else {
                0.0
            };
            assert_eq!(vm.execute(root).unwrap(), expected, "{function} fallback");
            let expected_events = if function == "SwitchIntegerWithDefault" {
                vec![4.5, 99.0]
            } else {
                vec![4.5]
            };
            assert_eq!(event_values(&vm), expected_events, "{function} fallback");
        }
    }

    #[test]
    fn switch_functions_reject_missing_discriminants_and_malformed_pair_shapes() {
        for (function, args) in [
            ("Switch", vec![]),
            ("Switch", vec![0, 1]),
            ("SwitchWithDefault", vec![]),
            ("SwitchWithDefault", vec![0]),
            ("SwitchWithDefault", vec![0, 1, 2]),
            ("SwitchInteger", vec![]),
            ("SwitchIntegerWithDefault", vec![]),
            ("SwitchIntegerWithDefault", vec![0]),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 7.0}, {"value": 9.0}, {"value": 11.0},
                {"func": function, "args": args}
            ]))
            .unwrap();

            assert!(
                WatchVm::new(&nodes).execute(3).is_err(),
                "{function} must reject argument shape {args:?}"
            );
        }
    }
}

#[cfg(test)]
mod watch_execute_function_tests {
    use super::{
        watch_operation_implementation, DebugEvent, WatchOperationImplementation, WatchVm,
    };
    use crate::watch::EngineNode;
    use serde_json::json;

    fn event_values(vm: &WatchVm<'_>) -> Vec<f64> {
        vm.debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                other => panic!("unexpected debug event: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn execute_runs_each_argument_once_in_order_and_returns_the_last_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 4.0}, {"func": "DebugLog", "args": [0]},
            {"value": 9.0}, {"func": "DebugLog", "args": [2]},
            {"value": 7.0}, {"func": "Execute", "args": [1, 3, 4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(5).unwrap(), 7.0);
        assert_eq!(event_values(&vm), [4.0, 9.0]);
    }

    #[test]
    fn execute0_runs_each_argument_once_in_order_and_returns_zero() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 4.0}, {"func": "DebugLog", "args": [0]},
            {"value": 9.0}, {"func": "DebugLog", "args": [2]},
            {"value": 7.0}, {"func": "Execute0", "args": [1, 3, 4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(5).unwrap(), 0.0);
        assert_eq!(event_values(&vm), [4.0, 9.0]);
    }

    #[test]
    fn execute0_accepts_zero_arguments_and_is_reported_as_implemented() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"func": "Execute0", "args": []}
        ]))
        .unwrap();

        assert_eq!(WatchVm::new(&nodes).execute(0).unwrap(), 0.0);
        assert_eq!(
            watch_operation_implementation("Execute0"),
            WatchOperationImplementation::Supported
        );
    }

    #[test]
    fn execute0_propagates_break_before_evaluating_later_arguments() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 42.0}, {"func": "Break", "args": [0, 1]},
            {"value": 9.0}, {"func": "DebugLog", "args": [3]},
            {"func": "Execute0", "args": [2, 4]}, {"func": "Block", "args": [5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(6).unwrap(), 42.0);
        assert!(vm.debug_events.is_empty());
    }
}

#[cfg(test)]
mod watch_single_precision_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn numeric_watch_constants_are_represented_as_binary32_values() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 16_777_217.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "Execute", "args": [1, 0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(2).unwrap(), 16_777_216.0);
        assert!(matches!(
            &vm.debug_events[..],
            [DebugEvent::Log { value, .. }] if *value == 16_777_216.0
        ));
    }

    #[test]
    fn each_watch_addition_rounds_its_result_to_binary32() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 16_777_216.0},
            {"value": 1.0},
            {"value": -16_777_216.0},
            {"func": "Add", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(3).unwrap(), 0.0);
    }

    #[test]
    fn watch_memory_stores_binary32_values() {
        let mut memory = super::Memory::new();
        memory.set(10000, 0, 1.000_000_059_604_644_8);

        assert_eq!(memory.get(10000, 0), f64::from(1.0f32));
    }
}

#[cfg(test)]
mod watch_rounding_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn floor_ceil_round_and_trunc_follow_documented_cases() {
        for (name, input, expected) in [
            ("Floor", -1.25, -2.0),
            ("Floor", 1.25, 1.0),
            ("Ceil", -1.25, -1.0),
            ("Ceil", 1.25, 2.0),
            ("Round", -2.6, -3.0),
            ("Round", -2.4, -2.0),
            ("Round", 2.4, 2.0),
            ("Round", 2.6, 3.0),
            ("Trunc", -1.75, -1.0),
            ("Trunc", 1.75, 1.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": input},
                {"func": name, "args": [0]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            assert_eq!(vm.execute(1).unwrap(), expected, "{name}({input})");
        }
    }

    #[test]
    fn round_evaluates_its_single_argument_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.4}, {"func": "DebugLog", "args": [0]},
            {"func": "Execute", "args": [1, 0]}, {"func": "Round", "args": [2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(3).unwrap(), 2.0);
        let logged_values = vm
            .debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                other => panic!("unexpected debug event: {other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(logged_values, [f64::from(2.4f32)]);
    }
}

#[cfg(test)]
mod watch_clamp_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(x: f64, minimum: f64, maximum: f64) -> f64 {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [6, 7]},
            {"func": "Clamp", "args": [2, 5, 8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, x);
        vm.memory.set(10000, 1, minimum);
        vm.memory.set(10000, 2, maximum);
        vm.execute(9).unwrap()
    }

    #[test]
    fn clamp_matches_documented_value_minimum_maximum_order() {
        for (x, expected) in [
            (-1.0, 0.0),
            (0.0, 0.0),
            (5.0, 5.0),
            (10.0, 10.0),
            (11.0, 10.0),
        ] {
            assert_eq!(execute(x, 0.0, 10.0), expected, "Clamp({x}, 0, 10)");
        }
    }

    #[test]
    fn clamp_evaluates_each_argument_once_in_order() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.5}, {"func": "DebugLog", "args": [0]},
            {"value": 2.5}, {"func": "Execute", "args": [1, 2]},
            {"value": -1.0}, {"func": "DebugLog", "args": [4]},
            {"value": -1.0}, {"func": "Execute", "args": [5, 6]},
            {"value": 4.0}, {"func": "DebugLog", "args": [8]},
            {"value": 4.0}, {"func": "Execute", "args": [9, 10]},
            {"func": "Clamp", "args": [3, 7, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(12).unwrap(), 2.5);
        let values = vm
            .debug_events
            .iter()
            .map(|event| match event {
                DebugEvent::Log { value, .. } => *value,
                other => panic!("unexpected debug event: {other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(values, [2.5, -1.0, 4.0]);
    }

    #[test]
    fn clamp_rejects_argument_counts_other_than_three() {
        for args in [&[][..], &[0, 1][..], &[0, 1, 2, 3][..]] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"func": "DebugLog", "args": [0]},
                {"value": 2.0}, {"func": "DebugLog", "args": [2]},
                {"value": 3.0}, {"func": "DebugLog", "args": [4]},
                {"value": 4.0}, {"func": "DebugLog", "args": [6]},
                {"func": "Clamp", "args": args.iter().map(|index| match index {
                    0 => 1,
                    1 => 3,
                    2 => 5,
                    _ => 7,
                }).collect::<Vec<_>>()}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            let error = vm.execute(8).unwrap_err();
            assert!(
                format!("{error:#}").contains("Clamp requires exactly three arguments"),
                "Clamp must reject {} arguments",
                args.len()
            );
            assert!(
                vm.debug_events.is_empty(),
                "Clamp must reject {} arguments before evaluating side-effecting operands",
                args.len()
            );
        }
    }

    #[test]
    fn clamp_uses_documented_branch_order_for_reversed_and_non_finite_values() {
        assert_eq!(execute(f64::NEG_INFINITY, 0.0, 10.0), 0.0);
        assert_eq!(execute(f64::INFINITY, 0.0, 10.0), 10.0);
        assert!(execute(f64::NAN, 0.0, 10.0).is_nan());

        for (x, minimum, maximum, expected) in [
            (5.0, 10.0, 0.0, 10.0),
            (15.0, 10.0, 0.0, 0.0),
            (5.0, f64::NAN, 10.0, 5.0),
            (15.0, f64::NAN, 10.0, 10.0),
            (5.0, 0.0, f64::NAN, 5.0),
        ] {
            assert_eq!(
                execute(x, minimum, maximum),
                expected,
                "Clamp({x:?}, {minimum:?}, {maximum:?})"
            );
        }
    }
}

#[cfg(test)]
mod watch_variadic_arithmetic_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn add_preserves_single_negative_zero() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -0.0},
            {"func": "Add", "args": [0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(1).unwrap().to_bits(), (-0.0_f64).to_bits());
    }

    #[test]
    fn add_and_multiply_fold_arguments_from_first_to_last() {
        let add_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0e16},
            {"value": -1.0e16},
            {"value": 1.0},
            {"func": "Add", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut add_vm = WatchVm::new(&add_nodes);
        assert_eq!(add_vm.execute(3).unwrap(), 1.0);

        let multiply_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0e308},
            {"value": 1.0e308},
            {"value": 0.0},
            {"func": "Multiply", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut multiply_vm = WatchVm::new(&multiply_nodes);
        assert!(multiply_vm.execute(3).unwrap().is_nan());
    }

    #[test]
    fn divide_folds_arguments_from_first_to_last_and_accepts_a_single_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 120.0},
            {"value": 4.0},
            {"value": 3.0},
            {"func": "Divide", "args": [0, 1, 2]},
            {"func": "Divide", "args": [0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        // The documented first-to-last fold is (120 / 4) / 3 = 10.
        assert_eq!(vm.execute(3).unwrap(), 10.0);
        assert_eq!(vm.execute(4).unwrap(), 120.0);
    }
}

#[cfg(test)]
mod watch_power_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn memory_power_nodes() -> Vec<EngineNode> {
        serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [0, 1]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [3, 4]},
            {"value": 10000.0}, {"value": 2.0}, {"func": "Get", "args": [6, 7]},
            {"func": "Power", "args": [2, 5, 8]},
            {"func": "Power", "args": [2, 5]},
            {"func": "Power", "args": [2]},
            {"func": "Power", "args": []}
        ]))
        .unwrap()
    }

    #[test]
    fn power_folds_values_from_first_to_last_and_accepts_one_value() {
        let nodes = memory_power_nodes();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 2.0);
        vm.memory.set(10000, 1, 3.0);
        vm.memory.set(10000, 2, 2.0);

        // The official fold rule gives (2 ^ 3) ^ 2 = 64, not 2 ^ (3 ^ 2).
        assert_eq!(vm.execute(9).unwrap(), 64.0);
        assert_eq!(vm.execute(10).unwrap(), 8.0);
        assert_eq!(vm.execute(11).unwrap(), 2.0);

        vm.memory.set(10000, 0, -0.0);
        assert_eq!(vm.execute(11).unwrap().to_bits(), (-0.0_f64).to_bits());
        assert!(format!("{:#}", vm.execute(12).unwrap_err())
            .contains("variadic function requires an argument"));
    }

    #[test]
    fn power_evaluates_each_operand_once_from_left_to_right() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0}, {"func": "DebugLog", "args": [0]},
            {"value": 2.0}, {"func": "Execute", "args": [1, 2]},
            {"value": 3.0}, {"func": "DebugLog", "args": [4]},
            {"value": 3.0}, {"func": "Execute", "args": [5, 6]},
            {"value": 2.0}, {"func": "DebugLog", "args": [8]},
            {"value": 2.0}, {"func": "Execute", "args": [9, 10]},
            {"func": "Power", "args": [3, 7, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(12).unwrap(), 64.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [
                DebugEvent::Log { value: first, .. },
                DebugEvent::Log { value: second, .. },
                DebugEvent::Log { value: third, .. }
            ] if *first == 2.0 && *second == 3.0 && *third == 2.0
        ));
    }

    #[test]
    fn power_records_current_ieee_observations() {
        let nodes = memory_power_nodes();
        let mut vm = WatchVm::new(&nodes);

        vm.memory.set(10000, 0, 0.0);
        vm.memory.set(10000, 1, 0.0);
        assert_eq!(vm.execute(10).unwrap(), 1.0);

        vm.memory.set(10000, 0, -2.0);
        vm.memory.set(10000, 1, 0.5);
        assert!(vm.execute(10).unwrap().is_nan());

        vm.memory.set(10000, 0, 2.0);
        vm.memory.set(10000, 1, 1024.0);
        assert_eq!(vm.execute(10).unwrap(), f64::INFINITY);

        vm.memory.set(10000, 0, 0.0);
        vm.memory.set(10000, 1, -1.0);
        assert_eq!(vm.execute(10).unwrap(), f64::INFINITY);
    }
}

#[cfg(test)]
mod watch_subtract_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn subtract_folds_values_from_first_to_last_and_accepts_one_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 20.0},
            {"value": 3.0},
            {"value": 2.0},
            {"func": "Subtract", "args": [0, 1, 2]},
            {"value": 20.0},
            {"func": "Subtract", "args": [4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        // Official Return text specifies subtracting each following value
        // from the first to the last: (20 - 3) - 2 = 15.
        assert_eq!(vm.execute(3).unwrap(), 15.0);
        assert_eq!(vm.execute(5).unwrap(), 20.0);
    }

    #[test]
    fn subtract_evaluates_each_operand_once_from_left_to_right() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10.0}, {"func": "DebugLog", "args": [0]},
            {"value": 10.0}, {"func": "Execute", "args": [1, 2]},
            {"value": 3.0}, {"func": "DebugLog", "args": [4]},
            {"value": 3.0}, {"func": "Execute", "args": [5, 6]},
            {"value": 2.0}, {"func": "DebugLog", "args": [8]},
            {"value": 2.0}, {"func": "Execute", "args": [9, 10]},
            {"func": "Subtract", "args": [3, 7, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(12).unwrap(), 5.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [
                DebugEvent::Log { value: first, .. },
                DebugEvent::Log { value: second, .. },
                DebugEvent::Log { value: third, .. }
            ] if *first == 10.0 && *second == 3.0 && *third == 2.0
        ));
    }

    #[test]
    fn subtract_records_current_signed_zero_and_infinity_observations() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": -0.0}, {"value": 0.0}, {"func": "Subtract", "args": [0, 1]},
            {"value": 0.0}, {"value": -0.0}, {"func": "Subtract", "args": [3, 4]},
            {"value": 10000.0}, {"value": 0.0}, {"func": "Get", "args": [6, 7]},
            {"value": 10000.0}, {"value": 1.0}, {"func": "Get", "args": [9, 10]},
            {"func": "Subtract", "args": [8, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, f64::INFINITY);
        vm.memory.set(10000, 1, f64::INFINITY);

        // The official page does not specify exceptional-value behavior.
        assert_eq!(vm.execute(2).unwrap().to_bits(), (-0.0_f64).to_bits());
        assert_eq!(vm.execute(5).unwrap().to_bits(), 0.0_f64.to_bits());
        assert!(vm.execute(12).unwrap().is_nan());
    }
}

#[cfg(test)]
mod watch_set_subtract_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn set_subtract_matches_documented_expansion_and_preserves_neighbor() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 7.0}, {"value": 3.0},
            {"func": "SetSubtract", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 7, 9.0);
        vm.memory.set(10000, 6, 71.0);

        // Official SetSubtract is Set(id,index,Subtract(Get(id,index),value)).
        assert_eq!(vm.execute(3).unwrap(), 6.0);
        assert_eq!(vm.memory.get(10000, 7), 6.0);
        assert_eq!(vm.memory.get(10000, 6), 71.0);
    }

    #[test]
    fn set_subtract_evaluates_block_index_and_value_once_in_order() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"func": "DebugLog", "args": [0]},
            {"value": 10000.0}, {"func": "Execute", "args": [1, 2]},
            {"value": 7.0}, {"func": "DebugLog", "args": [4]},
            {"value": 7.0}, {"func": "Execute", "args": [5, 6]},
            {"value": 3.0}, {"func": "DebugLog", "args": [8]},
            {"value": 3.0}, {"func": "Execute", "args": [9, 10]},
            {"func": "SetSubtract", "args": [3, 7, 11]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 7, 9.0);

        assert_eq!(vm.execute(12).unwrap(), 6.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [
                DebugEvent::Log { value: block, .. },
                DebugEvent::Log { value: index, .. },
                DebugEvent::Log { value: operand, .. }
            ] if *block == 10000.0 && *index == 7.0 && *operand == 3.0
        ));
    }
}

#[cfg(test)]
mod watch_set_arithmetic_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn direct_set_arithmetic_matches_documented_expansions() {
        for (name, old, operand, expected) in [
            ("SetAdd", 9.0, 3.0, 12.0),
            ("SetDivide", 12.0, 3.0, 4.0),
            ("SetMultiply", 9.0, 3.0, 27.0),
            ("SetPower", 3.0, 2.0, 9.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 7.0}, {"value": operand},
                {"func": name, "args": [0, 1, 2]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.memory.set(10000, 7, old);
            vm.memory.set(10000, 6, 71.0);

            assert_eq!(vm.execute(3).unwrap(), expected, "{name} return");
            assert_eq!(vm.memory.get(10000, 7), expected, "{name} target write");
            assert_eq!(vm.memory.get(10000, 6), 71.0, "{name} preserves neighbor");
        }
    }

    #[test]
    fn direct_set_arithmetic_evaluates_each_argument_once_in_order() {
        for (name, expected) in [
            ("SetAdd", 12.0),
            ("SetDivide", 3.0),
            ("SetMultiply", 27.0),
            ("SetPower", 729.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"func": "DebugLog", "args": [0]},
                {"value": 10000.0}, {"func": "Execute", "args": [1, 2]},
                {"value": 7.0}, {"func": "DebugLog", "args": [4]},
                {"value": 7.0}, {"func": "Execute", "args": [5, 6]},
                {"value": 3.0}, {"func": "DebugLog", "args": [8]},
                {"value": 3.0}, {"func": "Execute", "args": [9, 10]},
                {"func": name, "args": [3, 7, 11]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.memory.set(10000, 7, 9.0);

            assert_eq!(vm.execute(12).unwrap(), expected, "{name} result");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: block, .. },
                        DebugEvent::Log { value: index, .. },
                        DebugEvent::Log { value: operand, .. }
                    ] if *block == 10000.0 && *index == 7.0 && *operand == 3.0
                ),
                "{name} argument effects must occur once from left to right"
            );
        }
    }

    #[test]
    fn direct_set_read_modify_write_matches_expansion_with_mutating_operand() {
        for (direct, arithmetic) in [
            ("SetAdd", "Add"),
            ("SetDivide", "Divide"),
            ("SetMod", "Mod"),
            ("SetMultiply", "Multiply"),
            ("SetPower", "Power"),
            ("SetRem", "Rem"),
            ("SetSubtract", "Subtract"),
        ] {
            let direct_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 7.0},
                {"value": 10000.0}, {"value": 7.0}, {"value": 14.0},
                {"func": "Set", "args": [2, 3, 4]},
                {"func": direct, "args": [0, 1, 5]}
            ]))
            .unwrap();
            let mut direct_vm = WatchVm::new(&direct_nodes);
            direct_vm.memory.set(10000, 7, 9.0);
            let direct_result = direct_vm.execute(6).unwrap();

            // Each official page defines the direct operation as an expansion
            // whose Get reads the old value before its value expression runs.
            let expansion_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 7.0},
                {"func": "Get", "args": [0, 1]},
                {"value": 10000.0}, {"value": 7.0}, {"value": 14.0},
                {"func": "Set", "args": [3, 4, 5]},
                {"func": arithmetic, "args": [2, 6]},
                {"func": "Set", "args": [0, 1, 7]}
            ]))
            .unwrap();
            let mut expansion_vm = WatchVm::new(&expansion_nodes);
            expansion_vm.memory.set(10000, 7, 9.0);
            let expansion_result = expansion_vm.execute(8).unwrap();

            assert_eq!(direct_result, expansion_result, "{direct} return");
            assert_eq!(
                direct_vm.memory.get(10000, 7),
                expansion_vm.memory.get(10000, 7),
                "{direct} final memory"
            );
        }
    }

    #[test]
    fn shifted_set_read_modify_write_matches_expansion_with_mutating_operand() {
        for (direct, arithmetic) in [
            ("SetAddShifted", "Add"),
            ("SetDivideShifted", "Divide"),
            ("SetModShifted", "Mod"),
            ("SetMultiplyShifted", "Multiply"),
            ("SetPowerShifted", "Power"),
            ("SetRemShifted", "Rem"),
            ("SetSubtractShifted", "Subtract"),
        ] {
            let direct_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                {"value": 10000.0}, {"value": 7.0}, {"value": 14.0},
                {"func": "Set", "args": [4, 5, 6]},
                {"func": direct, "args": [0, 1, 2, 3, 7]}
            ]))
            .unwrap();
            let mut direct_vm = WatchVm::new(&direct_nodes);
            direct_vm.memory.set(10000, 7, 9.0);
            let direct_result = direct_vm.execute(8).unwrap();

            // GetShifted in the official expansion reads the original cell
            // before the side-effecting value expression runs.
            let expansion_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                {"func": "GetShifted", "args": [0, 1, 2, 3]},
                {"value": 10000.0}, {"value": 7.0}, {"value": 14.0},
                {"func": "Set", "args": [5, 6, 7]},
                {"func": arithmetic, "args": [4, 8]},
                {"func": "SetShifted", "args": [0, 1, 2, 3, 9]}
            ]))
            .unwrap();
            let mut expansion_vm = WatchVm::new(&expansion_nodes);
            expansion_vm.memory.set(10000, 7, 9.0);
            let expansion_result = expansion_vm.execute(10).unwrap();

            assert_eq!(direct_result, expansion_result, "{direct} return");
            assert_eq!(
                direct_vm.memory.get(10000, 7),
                expansion_vm.memory.get(10000, 7),
                "{direct} final memory"
            );
        }
    }

    #[test]
    fn pointed_set_read_modify_write_matches_expansion_with_mutating_operand() {
        for (direct, arithmetic) in [
            ("SetAddPointed", "Add"),
            ("SetDividePointed", "Divide"),
            ("SetModPointed", "Mod"),
            ("SetMultiplyPointed", "Multiply"),
            ("SetPowerPointed", "Power"),
            ("SetRemPointed", "Rem"),
            ("SetSubtractPointed", "Subtract"),
        ] {
            let direct_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 0.0}, {"value": 2.0},
                {"value": 10000.0}, {"value": 6.0}, {"value": 14.0},
                {"func": "Set", "args": [3, 4, 5]},
                {"func": direct, "args": [0, 1, 2, 6]}
            ]))
            .unwrap();
            let mut direct_vm = WatchVm::new(&direct_nodes);
            direct_vm.memory.set(10000, 0, 10000.0);
            direct_vm.memory.set(10000, 1, 4.0);
            direct_vm.memory.set(10000, 6, 9.0);
            let direct_result = direct_vm.execute(7).unwrap();

            // GetPointed in the official expansion reads the original cell
            // before the side-effecting value expression runs.
            let expansion_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 0.0}, {"value": 2.0},
                {"func": "GetPointed", "args": [0, 1, 2]},
                {"value": 10000.0}, {"value": 6.0}, {"value": 14.0},
                {"func": "Set", "args": [4, 5, 6]},
                {"func": arithmetic, "args": [3, 7]},
                {"func": "SetPointed", "args": [0, 1, 2, 8]}
            ]))
            .unwrap();
            let mut expansion_vm = WatchVm::new(&expansion_nodes);
            expansion_vm.memory.set(10000, 0, 10000.0);
            expansion_vm.memory.set(10000, 1, 4.0);
            expansion_vm.memory.set(10000, 6, 9.0);
            let expansion_result = expansion_vm.execute(9).unwrap();

            assert_eq!(direct_result, expansion_result, "{direct} return");
            assert_eq!(
                direct_vm.memory.get(10000, 6),
                expansion_vm.memory.get(10000, 6),
                "{direct} final memory"
            );
        }
    }

    #[test]
    fn plain_pointed_set_evaluates_pointer_before_value_expression() {
        let direct_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"value": 0.0},
            {"value": 10000.0}, {"value": 1.0}, {"value": 7.0},
            {"func": "Set", "args": [3, 4, 5]},
            {"func": "SetPointed", "args": [0, 1, 2, 6]}
        ]))
        .unwrap();
        let mut direct_vm = WatchVm::new(&direct_nodes);
        direct_vm.memory.set(10000, 0, 10000.0);
        direct_vm.memory.set(10000, 1, 5.0);
        direct_vm.memory.set(10000, 5, 9.0);
        direct_vm.memory.set(10000, 7, 71.0);
        let direct_result = direct_vm.execute(7).unwrap();

        // SetPointed is specified as Set(Get(id,index), Get(id,index+1)+offset, value).
        // The expansion resolves both pointer cells before evaluating `value`.
        let expansion_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0},
            {"func": "Get", "args": [0, 1]},
            {"value": 1.0}, {"func": "Add", "args": [1, 3]},
            {"func": "Get", "args": [0, 4]},
            {"value": 0.0}, {"func": "Add", "args": [5, 6]},
            {"value": 10000.0}, {"value": 1.0}, {"value": 7.0},
            {"func": "Set", "args": [8, 9, 10]},
            {"func": "Set", "args": [2, 7, 11]}
        ]))
        .unwrap();
        let mut expansion_vm = WatchVm::new(&expansion_nodes);
        expansion_vm.memory.set(10000, 0, 10000.0);
        expansion_vm.memory.set(10000, 1, 5.0);
        expansion_vm.memory.set(10000, 5, 9.0);
        expansion_vm.memory.set(10000, 7, 71.0);
        let expansion_result = expansion_vm.execute(12).unwrap();

        assert_eq!(direct_result, expansion_result, "SetPointed return");
        assert_eq!(
            direct_vm.memory.get(10000, 1),
            expansion_vm.memory.get(10000, 1)
        );
        assert_eq!(
            direct_vm.memory.get(10000, 5),
            expansion_vm.memory.get(10000, 5)
        );
        assert_eq!(
            direct_vm.memory.get(10000, 7),
            expansion_vm.memory.get(10000, 7)
        );
    }

    #[test]
    fn plain_pointed_set_resolves_pointer_before_offset_expression() {
        let direct_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0},
            {"value": 10000.0}, {"value": 1.0}, {"value": 7.0},
            {"func": "Set", "args": [2, 3, 4]},
            {"value": 99.0}, {"func": "SetPointed", "args": [0, 1, 5, 6]}
        ]))
        .unwrap();
        let mut direct_vm = WatchVm::new(&direct_nodes);
        direct_vm.memory.set(10000, 0, 10000.0);
        direct_vm.memory.set(10000, 1, 4.0);
        direct_vm.memory.set(10000, 11, 71.0);
        direct_vm.memory.set(10000, 14, 72.0);
        let direct_result = direct_vm.execute(7).unwrap();

        // The SetPointed expansion computes its block and index arguments
        // before evaluating the offset expression.
        let expansion_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0},
            {"func": "Get", "args": [0, 1]},
            {"value": 1.0}, {"func": "Add", "args": [1, 3]},
            {"func": "Get", "args": [0, 4]},
            {"value": 10000.0}, {"value": 1.0}, {"value": 7.0},
            {"func": "Set", "args": [6, 7, 8]},
            {"func": "Add", "args": [5, 9]},
            {"value": 99.0}, {"func": "Set", "args": [2, 10, 11]}
        ]))
        .unwrap();
        let mut expansion_vm = WatchVm::new(&expansion_nodes);
        expansion_vm.memory.set(10000, 0, 10000.0);
        expansion_vm.memory.set(10000, 1, 4.0);
        expansion_vm.memory.set(10000, 11, 71.0);
        expansion_vm.memory.set(10000, 14, 72.0);
        let expansion_result = expansion_vm.execute(12).unwrap();

        assert_eq!(direct_result, expansion_result, "SetPointed return");
        assert_eq!(
            direct_vm.memory.get(10000, 1),
            expansion_vm.memory.get(10000, 1)
        );
        assert_eq!(
            direct_vm.memory.get(10000, 11),
            expansion_vm.memory.get(10000, 11)
        );
        assert_eq!(
            direct_vm.memory.get(10000, 14),
            expansion_vm.memory.get(10000, 14)
        );
    }
}

#[cfg(test)]
mod watch_get_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn get_evaluates_block_then_index_once_each() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2000.0}, {"func": "DebugLog", "args": [0]},
            {"value": 2000.0}, {"func": "Add", "args": [1, 2]},
            {"value": 5.0}, {"func": "DebugLog", "args": [4]},
            {"value": 5.0}, {"func": "Add", "args": [5, 6]},
            {"func": "Get", "args": [3, 7]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(2000, 5, 77.0);

        assert_eq!(vm.execute(8).unwrap(), 77.0);
        let evaluated_arguments: Vec<f64> = vm
            .debug_events
            .iter()
            .filter_map(|event| match event {
                DebugEvent::Log { value, .. } => Some(*value),
                DebugEvent::Pause { .. } => None,
            })
            .collect();
        assert_eq!(evaluated_arguments, [2000.0, 5.0]);
    }

    #[test]
    fn get_returns_documented_values_or_zero_for_selected_block_backends() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1004.0}, {"value": 2.0}, {"func": "Get", "args": [0, 1]},
            {"value": 1004.0}, {"value": 8.0}, {"func": "Get", "args": [3, 4]},
            {"value": 3000.0}, {"value": 1.0}, {"func": "Get", "args": [6, 7]},
            {"value": 3000.0}, {"value": 2.0}, {"func": "Get", "args": [9, 10]},
            {"value": 4001.0}, {"value": 1.0}, {"func": "Get", "args": [12, 13]},
            {"value": 4001.0}, {"value": 2.0}, {"func": "Get", "args": [15, 16]},
            {"value": 4101.0}, {"value": 2.0}, {"func": "Get", "args": [18, 19]},
            {"value": 4101.0}, {"value": 4.0}, {"func": "Get", "args": [21, 22]},
            {"value": 2000.0}, {"value": 0.0}, {"func": "Get", "args": [24, 25]},
            {"value": 2000.0}, {"value": 1.0}, {"func": "Get", "args": [27, 28]},
            {"value": 9999.0}, {"value": 0.0}, {"func": "Get", "args": [30, 31]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.runtime_background.write().unwrap()[2] = 13.5;
        vm.context.engine_rom = Arc::new(vec![31.0, 32.0]);
        vm.context.entity_data_array =
            Arc::new(std::sync::RwLock::new(vec![10.0, 11.0, 20.0, 21.0]));
        vm.context.entity_data_length = Some(2);
        vm.context.entity_id = Some(1);
        vm.context.has_entity_data = true;
        vm.memory.set(2000, 0, 42.0);

        for (node, expected) in [
            (2, 13.5),  // Runtime Background, in range
            (5, 0.0),   // Runtime Background, out of range
            (8, 32.0),  // Engine ROM, in range
            (11, 0.0),  // Engine ROM, out of range
            (14, 21.0), // Entity Data row for entity 1
            (17, 0.0),  // Entity Data, beyond the declared row length
            (20, 20.0), // Entity Data Array, direct flattened index
            (23, 0.0),  // Entity Data Array, out of range
            (26, 42.0), // Renderer memory block, present
            (29, 0.0),  // Renderer memory block, absent cell
            (32, 0.0),  // Missing block
        ] {
            assert_eq!(vm.execute(node).unwrap(), expected, "Get node {node}");
        }
    }

    #[test]
    fn get_reads_every_currently_mapped_watch_block_backend() {
        use serde_json::Value;

        // These IDs are the Watch block families currently represented by the
        // shared VM. Specialized host-backed blocks use their host storage;
        // the remaining blocks use sparse callback memory.
        let cases: &[(i64, usize, usize, f64)] = &[
            (1000, 2, 3, 1000.25),
            (1001, 2, 3, 1001.25),
            (1002, 2, 3, 1002.25),
            (1003, 2, 3, 1003.25),
            (1004, 2, 8, 1004.25),
            (1005, 2, 3, 1005.25),
            (1007, 2, 3, 1007.25),
            (2000, 2, 3, 2000.25),
            (2001, 2, 3, 2001.25),
            (2002, 2, 3, 2002.25),
            (2003, 2, 3, 2003.25),
            (2004, 2, 3, 2004.25),
            (2005, 2, 3, 2005.25),
            (3000, 1, 2, 3000.25),
            (4000, 2, 5, 4000.25),
            (4001, 1, 2, 4001.25),
            (4002, 1, 2, 4002.25),
            (4003, 2, 3, 4003.25),
            (4004, 2, 3, 4004.25),
            (4005, 2, 3, 4005.25),
            (4006, 2, 3, 4006.25),
            (4101, 2, 4, 4101.25),
            (4102, 2, 4, 4102.25),
            (4103, 2, 3, 4103.25),
            (4104, 2, 3, 4104.25),
            (4105, 2, 3, 4105.25),
            (5000, 2, 3, 5000.25),
            (5001, 2, 3, 5001.25),
            (10000, 2, 3, 10000.25),
        ];

        let mut encoded_nodes = Vec::new();
        let mut get_nodes = Vec::new();
        for &(block, index, missing_index, _) in cases {
            for requested_index in [index, missing_index] {
                let block_node = encoded_nodes.len();
                encoded_nodes.push(json!({"value": block}));
                let index_node = encoded_nodes.len();
                encoded_nodes.push(json!({"value": requested_index}));
                let get_node = encoded_nodes.len();
                encoded_nodes.push(json!({"func": "Get", "args": [block_node, index_node]}));
                get_nodes.push(get_node);
            }
        }

        let nodes: Vec<EngineNode> = serde_json::from_value(Value::Array(encoded_nodes)).unwrap();
        let mut vm = WatchVm::new(&nodes);
        for &(block, index, _, expected) in cases {
            if block != 1004
                && block != 3000
                && !(4001..=4003).contains(&block)
                && block != 4101
                && block != 4102
                && block != 4103
            {
                vm.memory.set(block, index, expected);
            }
        }

        vm.context.runtime_background.write().unwrap()[2] = 1004.25;
        vm.context.engine_rom = Arc::new(vec![0.0, 3000.25]);
        vm.context.entity_data_array =
            Arc::new(std::sync::RwLock::new(vec![0.0, 0.0, 4101.25, 4001.25]));
        vm.context.entity_data_length = Some(2);
        vm.context.entity_shared_memory_array =
            Arc::new(std::sync::RwLock::new(vec![0.0, 0.0, 4102.25, 4002.25]));
        vm.context.entity_shared_memory_length = Some(2);
        vm.context.entity_info = Some([4003.0, 4003.1, 4003.25]);
        vm.context.entity_info_array =
            Arc::new(std::sync::RwLock::new(vec![4103.0, 4103.1, 4103.25]));
        vm.context.entity_id = Some(1);
        vm.context.has_entity_data = true;
        vm.context.has_entity_shared_memory = true;
        vm.context.entity_memory_length = Some(5);
        for (case_index, &(block, index, missing_index, expected)) in cases.iter().enumerate() {
            assert_eq!(
                vm.execute(get_nodes[case_index * 2]).unwrap(),
                expected,
                "Get({block}, {index})"
            );
            assert_eq!(
                vm.execute(get_nodes[case_index * 2 + 1]).unwrap(),
                0.0,
                "Get({block}, {missing_index}) for an absent/out-of-range value"
            );
        }
    }
}

#[cfg(test)]
mod watch_set_block_access_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use crate::watch_block_policy::watch_block_write_allowed;
    use crate::watch_runtime::LifecycleStage as Stage;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn set_enforces_official_block_permissions_before_any_write_for_every_stage() {
        let blocks = [
            1000, 1001, 1002, 1003, 1004, 1005, 1007, 2000, 2001, 2002, 2003, 2004, 2005, 3000,
            4000, 4001, 4002, 4003, 4004, 4005, 4006, 4101, 4102, 4103, 4104, 4105, 5000, 5001,
            10000,
        ];
        let stages = [
            Stage::Preprocess,
            Stage::SpawnTime,
            Stage::DespawnTime,
            Stage::UpdateSpawn,
            Stage::Initialize,
            Stage::UpdateSequential,
            Stage::UpdateParallel,
            Stage::Terminate,
        ];
        const VALUE: f64 = 17.25;
        const BEFORE: f64 = -9.5;

        for block in blocks {
            for stage in stages {
                let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                    {"value": block}, {"value": 0.0}, {"value": VALUE},
                    {"func": "Set", "args": [0, 1, 2]}
                ]))
                .unwrap();
                let mut vm = WatchVm::new(&nodes);
                vm.context.lifecycle_stage = Some(stage as u8);
                vm.context.entity_id = Some(0);
                vm.context.entity_memory_length = Some(1);
                vm.context.entity_data_length = Some(1);
                vm.context.entity_shared_memory_length = Some(1);
                vm.context.has_entity_data = true;
                vm.context.has_entity_shared_memory = true;
                vm.context.entity_data_array_writable = true;
                vm.context.runtime_background.write().unwrap()[0] = BEFORE;
                vm.context.engine_rom = Arc::new(vec![BEFORE]);
                vm.context.entity_data_array = Arc::new(std::sync::RwLock::new(vec![BEFORE]));
                vm.context.entity_shared_memory_array =
                    Arc::new(std::sync::RwLock::new(vec![BEFORE]));
                vm.context.entity_info = Some([BEFORE; 3]);
                vm.context.entity_info_array = Arc::new(std::sync::RwLock::new(vec![BEFORE]));
                vm.memory.set(block, 0, BEFORE);

                let old_value = vm.memory_get_untraced(block, 0);
                let allowed = watch_block_write_allowed(block, Some(stage as u8))
                    .expect("each official Watch block has a permission entry");
                let result = vm.execute(3);

                if allowed {
                    assert_eq!(
                        result.unwrap(),
                        VALUE,
                        "Set return for block {block} during {stage:?}"
                    );
                    assert_eq!(
                        vm.memory_get_untraced(block, 0),
                        VALUE,
                        "Set storage for block {block} during {stage:?}"
                    );
                } else {
                    // Verified against Sonolus v1.1.5 ARM64 Instructions.Set.Execute (0x2d8a5b8)
                    // and LevelWatchContext.GetBlockWritableRange (0x253ab70): a denied write
                    // skips BlockWrite without throwing and still returns `value`.
                    assert_eq!(
                        result.unwrap(),
                        VALUE,
                        "denied Set return for block {block} during {stage:?}"
                    );
                    assert_eq!(
                        vm.memory_get_untraced(block, 0),
                        old_value,
                        "denied Set mutated block {block} during {stage:?}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod watch_pointed_evaluation_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn get_pointed_resolves_pointer_before_offset_expression() {
        let direct_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0},
            {"value": 10000.0}, {"value": 1.0}, {"value": 7.0},
            {"func": "Set", "args": [2, 3, 4]},
            {"func": "GetPointed", "args": [0, 1, 5]}
        ]))
        .unwrap();
        let mut direct_vm = WatchVm::new(&direct_nodes);
        direct_vm.memory.set(10000, 0, 10000.0);
        direct_vm.memory.set(10000, 1, 4.0);
        direct_vm.memory.set(10000, 11, 111.0);
        direct_vm.memory.set(10000, 14, 114.0);
        let direct_result = direct_vm.execute(6).unwrap();

        // GetPointed is specified as Get(Get(id,index), Get(id,index+1)+offset).
        // The pointer pair is read before the side-effecting offset expression.
        let expansion_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0},
            {"func": "Get", "args": [0, 1]},
            {"value": 1.0}, {"func": "Add", "args": [1, 3]},
            {"func": "Get", "args": [0, 4]},
            {"value": 10000.0}, {"value": 1.0}, {"value": 7.0},
            {"func": "Set", "args": [6, 7, 8]},
            {"func": "Add", "args": [5, 9]},
            {"func": "Get", "args": [2, 10]}
        ]))
        .unwrap();
        let mut expansion_vm = WatchVm::new(&expansion_nodes);
        expansion_vm.memory.set(10000, 0, 10000.0);
        expansion_vm.memory.set(10000, 1, 4.0);
        expansion_vm.memory.set(10000, 11, 111.0);
        expansion_vm.memory.set(10000, 14, 114.0);
        let expansion_result = expansion_vm.execute(11).unwrap();

        assert_eq!(direct_result, expansion_result, "GetPointed result");
        assert_eq!(
            direct_vm.memory.get(10000, 1),
            expansion_vm.memory.get(10000, 1)
        );
    }
}

#[cfg(test)]
mod watch_counter_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    #[test]
    fn direct_counters_return_the_named_state_and_update_only_the_target() {
        for (name, returned, stored) in [
            ("IncrementPre", 40.0, 41.0),
            ("IncrementPost", 41.0, 41.0),
            ("DecrementPre", 40.0, 39.0),
            ("DecrementPost", 39.0, 39.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"value": 0.0},
                {"func": name, "args": [0, 1]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.memory.set(10000, 0, 40.0);
            vm.memory.set(10000, 1, 71.0);

            assert_eq!(vm.execute(2).unwrap(), returned, "{name} return");
            assert_eq!(vm.memory.get(10000, 0), stored, "{name} target");
            assert_eq!(vm.memory.get(10000, 1), 71.0, "{name} neighbor");
        }
    }

    #[test]
    fn direct_counters_evaluate_block_and_index_once_from_left_to_right() {
        for name in [
            "IncrementPre",
            "IncrementPost",
            "DecrementPre",
            "DecrementPost",
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10000.0}, {"func": "DebugLog", "args": [0]},
                {"value": 10000.0}, {"func": "Execute", "args": [1, 2]},
                {"value": 0.0}, {"func": "DebugLog", "args": [4]},
                {"value": 0.0}, {"func": "Execute", "args": [5, 6]},
                {"func": name, "args": [3, 7]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.memory.set(10000, 0, 12.0);

            vm.execute(8).unwrap();
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: block, .. },
                        DebugEvent::Log { value: index, .. }
                    ] if *block == 10000.0 && *index == 0.0
                ),
                "{name} must evaluate each address operand once from left to right"
            );
        }
    }

    #[test]
    fn all_counter_variants_reject_missing_or_extra_operands_before_evaluation() {
        for (name, required) in [
            ("IncrementPre", 2),
            ("IncrementPost", 2),
            ("DecrementPre", 2),
            ("DecrementPost", 2),
            ("IncrementPrePointed", 3),
            ("IncrementPostPointed", 3),
            ("DecrementPrePointed", 3),
            ("DecrementPostPointed", 3),
            ("IncrementPreShifted", 4),
            ("IncrementPostShifted", 4),
            ("DecrementPreShifted", 4),
            ("DecrementPostShifted", 4),
        ] {
            for count in [required - 1, required + 1] {
                let mut node_json = Vec::<Value>::new();
                let mut args = Vec::new();
                for operand in 0..count {
                    let value = match operand {
                        0 => 10000.0,
                        1 => 0.0,
                        _ => 1.0,
                    };
                    let constant = node_json.len();
                    node_json.push(json!({"value": value}));
                    let logged = node_json.len();
                    node_json.push(json!({"func": "DebugLog", "args": [constant]}));
                    let result = node_json.len();
                    node_json.push(json!({"value": value}));
                    let execute = node_json.len();
                    node_json.push(json!({"func": "Execute", "args": [logged, result]}));
                    args.push(execute);
                }
                let entry = node_json.len();
                node_json.push(json!({"func": name, "args": args}));
                let nodes: Vec<EngineNode> =
                    serde_json::from_value(Value::Array(node_json)).unwrap();
                let mut vm = WatchVm::new(&nodes);
                let error = vm.execute(entry).unwrap_err();

                assert!(
                    format!("{error:#}").contains(&format!(
                        "{name} requires exactly {required} arguments, got {count}"
                    )),
                    "{name} with {count} arguments should report its fixed arity"
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{name} must reject malformed arity before evaluating operands"
                );
            }
        }
    }
}

#[cfg(test)]
mod watch_interpolation_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    #[test]
    fn lerp_family_matches_linear_interpolation_and_clamped_weight() {
        for (name, weight, expected) in [
            ("Lerp", -0.5, 5.0),
            ("Lerp", 0.0, 10.0),
            ("Lerp", 0.25, 12.5),
            ("Lerp", 1.0, 20.0),
            ("Lerp", 1.5, 25.0),
            ("LerpClamped", -0.5, 10.0),
            ("LerpClamped", 0.0, 10.0),
            ("LerpClamped", 0.25, 12.5),
            ("LerpClamped", 1.0, 20.0),
            ("LerpClamped", 1.5, 20.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10.0}, {"value": 20.0}, {"value": weight},
                {"func": name, "args": [0, 1, 2]}
            ]))
            .unwrap();

            assert_eq!(
                WatchVm::new(&nodes).execute(3).unwrap(),
                expected,
                "{name}({weight})"
            );
        }
    }

    #[test]
    fn lerp_family_evaluates_arguments_once_from_left_to_right() {
        for name in ["Lerp", "LerpClamped"] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10.0}, {"func": "DebugLog", "args": [0]},
                {"value": 10.0}, {"func": "Execute", "args": [1, 2]},
                {"value": 20.0}, {"func": "DebugLog", "args": [4]},
                {"value": 20.0}, {"func": "Execute", "args": [5, 6]},
                {"value": 0.75}, {"func": "DebugLog", "args": [8]},
                {"value": 0.75}, {"func": "Execute", "args": [9, 10]},
                {"func": name, "args": [3, 7, 11]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(12).unwrap(), 17.5, "{name} result");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: x, .. },
                        DebugEvent::Log { value: y, .. },
                        DebugEvent::Log { value: s, .. }
                    ] if *x == 10.0 && *y == 20.0 && *s == 0.75
                ),
                "{name} must evaluate x, y, and s once in order"
            );
        }
    }

    #[test]
    fn lerp_family_rejects_wrong_arity_before_evaluating_operands() {
        for name in ["Lerp", "LerpClamped"] {
            for count in [2, 4] {
                let mut node_json = Vec::<Value>::new();
                let mut args = Vec::new();
                for operand in 0..count {
                    let value = 10.0 + operand as f64;
                    let constant = node_json.len();
                    node_json.push(json!({"value": value}));
                    let logged = node_json.len();
                    node_json.push(json!({"func": "DebugLog", "args": [constant]}));
                    let result = node_json.len();
                    node_json.push(json!({"value": value}));
                    let execute = node_json.len();
                    node_json.push(json!({"func": "Execute", "args": [logged, result]}));
                    args.push(execute);
                }
                let entry = node_json.len();
                node_json.push(json!({"func": name, "args": args}));
                let nodes: Vec<EngineNode> =
                    serde_json::from_value(Value::Array(node_json)).unwrap();
                let mut vm = WatchVm::new(&nodes);
                let error = vm.execute(entry).unwrap_err();

                assert!(
                    format!("{error:#}")
                        .contains(&format!("{name} requires exactly 3 arguments, got {count}")),
                    "{name} should reject {count} operands"
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{name} should validate arity before evaluating operands"
                );
            }
        }
    }
}

#[cfg(test)]
mod watch_unlerp_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    #[test]
    fn unlerp_family_returns_normalized_progress_and_clamps_it() {
        for (name, minimum, maximum, value, expected) in [
            ("Unlerp", 10.0, 20.0, 10.0, 0.0),
            ("Unlerp", 10.0, 20.0, 15.0, 0.5),
            ("Unlerp", 10.0, 20.0, 20.0, 1.0),
            ("Unlerp", 10.0, 20.0, 5.0, -0.5),
            ("Unlerp", 10.0, 20.0, 25.0, 1.5),
            ("UnlerpClamped", 10.0, 20.0, 5.0, 0.0),
            ("UnlerpClamped", 10.0, 20.0, 25.0, 1.0),
            ("Unlerp", 20.0, 10.0, 15.0, 0.5),
            ("UnlerpClamped", 20.0, 10.0, 25.0, 0.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": minimum}, {"value": maximum}, {"value": value},
                {"func": name, "args": [0, 1, 2]}
            ]))
            .unwrap();

            assert_eq!(
                WatchVm::new(&nodes).execute(3).unwrap(),
                expected,
                "{name}({minimum}, {maximum}, {value})"
            );
        }
    }

    #[test]
    fn unlerp_family_evaluates_each_argument_once_from_left_to_right() {
        for name in ["Unlerp", "UnlerpClamped"] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 10.0}, {"func": "DebugLog", "args": [0]},
                {"value": 10.0}, {"func": "Execute", "args": [1, 2]},
                {"value": 20.0}, {"func": "DebugLog", "args": [4]},
                {"value": 20.0}, {"func": "Execute", "args": [5, 6]},
                {"value": 15.0}, {"func": "DebugLog", "args": [8]},
                {"value": 15.0}, {"func": "Execute", "args": [9, 10]},
                {"func": name, "args": [3, 7, 11]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(12).unwrap(), 0.5, "{name} result");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: a, .. },
                        DebugEvent::Log { value: b, .. },
                        DebugEvent::Log { value: x, .. }
                    ] if *a == 10.0 && *b == 20.0 && *x == 15.0
                ),
                "{name} must evaluate a, b, and x once in order"
            );
        }
    }

    #[test]
    fn unlerp_family_rejects_wrong_arity_before_evaluating_operands() {
        for name in ["Unlerp", "UnlerpClamped"] {
            for count in [2, 4] {
                let mut node_json = Vec::<Value>::new();
                let mut args = Vec::new();
                for operand in 0..count {
                    let value = 10.0 + operand as f64;
                    let constant = node_json.len();
                    node_json.push(json!({"value": value}));
                    let logged = node_json.len();
                    node_json.push(json!({"func": "DebugLog", "args": [constant]}));
                    let result = node_json.len();
                    node_json.push(json!({"value": value}));
                    let execute = node_json.len();
                    node_json.push(json!({"func": "Execute", "args": [logged, result]}));
                    args.push(execute);
                }
                let entry = node_json.len();
                node_json.push(json!({"func": name, "args": args}));
                let nodes: Vec<EngineNode> =
                    serde_json::from_value(Value::Array(node_json)).unwrap();
                let mut vm = WatchVm::new(&nodes);
                let error = vm.execute(entry).unwrap_err();

                assert!(
                    format!("{error:#}")
                        .contains(&format!("{name} requires exactly 3 arguments, got {count}")),
                    "{name} should reject {count} operands"
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{name} must validate arity before evaluating operands"
                );
            }
        }
    }
}

#[cfg(test)]
mod watch_remap_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::{json, Value};

    #[test]
    fn remap_family_maps_values_and_clamps_normalized_progress() {
        for (name, from_min, from_max, to_min, to_max, value, expected) in [
            ("Remap", 0.0, 10.0, 100.0, 200.0, 5.0, 150.0),
            ("Remap", 0.0, 10.0, 100.0, 200.0, -5.0, 50.0),
            ("Remap", 0.0, 10.0, 100.0, 200.0, 15.0, 250.0),
            ("RemapClamped", 0.0, 10.0, 100.0, 200.0, -5.0, 100.0),
            ("RemapClamped", 0.0, 10.0, 100.0, 200.0, 15.0, 200.0),
            ("Remap", 10.0, 0.0, 0.0, 100.0, 5.0, 50.0),
            ("RemapClamped", 10.0, 0.0, 0.0, 100.0, 15.0, 0.0),
            ("RemapClamped", 10.0, 0.0, 0.0, 100.0, -5.0, 100.0),
            ("Remap", 0.0, 10.0, 200.0, 100.0, 5.0, 150.0),
        ] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": from_min}, {"value": from_max}, {"value": to_min},
                {"value": to_max}, {"value": value},
                {"func": name, "args": [0, 1, 2, 3, 4]}
            ]))
            .unwrap();

            assert_eq!(
                WatchVm::new(&nodes).execute(5).unwrap(),
                expected,
                "{name}({from_min}, {from_max}, {to_min}, {to_max}, {value})"
            );
        }
    }

    #[test]
    fn remap_family_evaluates_each_argument_once_from_left_to_right() {
        for name in ["Remap", "RemapClamped"] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 0.0}, {"func": "DebugLog", "args": [0]},
                {"value": 0.0}, {"func": "Execute", "args": [1, 2]},
                {"value": 10.0}, {"func": "DebugLog", "args": [4]},
                {"value": 10.0}, {"func": "Execute", "args": [5, 6]},
                {"value": 100.0}, {"func": "DebugLog", "args": [8]},
                {"value": 100.0}, {"func": "Execute", "args": [9, 10]},
                {"value": 200.0}, {"func": "DebugLog", "args": [12]},
                {"value": 200.0}, {"func": "Execute", "args": [13, 14]},
                {"value": 5.0}, {"func": "DebugLog", "args": [16]},
                {"value": 5.0}, {"func": "Execute", "args": [17, 18]},
                {"func": name, "args": [3, 7, 11, 15, 19]}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(vm.execute(20).unwrap(), 150.0, "{name} result");
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    [
                        DebugEvent::Log { value: a, .. },
                        DebugEvent::Log { value: b, .. },
                        DebugEvent::Log { value: c, .. },
                        DebugEvent::Log { value: d, .. },
                        DebugEvent::Log { value: x, .. }
                    ] if *a == 0.0 && *b == 10.0 && *c == 100.0 && *d == 200.0 && *x == 5.0
                ),
                "{name} must evaluate a, b, c, d, and x once in order"
            );
        }
    }

    #[test]
    fn remap_family_rejects_wrong_arity_before_evaluating_operands() {
        for name in ["Remap", "RemapClamped"] {
            for count in [4, 6] {
                let mut node_json = Vec::<Value>::new();
                let mut args = Vec::new();
                for operand in 0..count {
                    let value = 10.0 + operand as f64;
                    let constant = node_json.len();
                    node_json.push(json!({"value": value}));
                    let logged = node_json.len();
                    node_json.push(json!({"func": "DebugLog", "args": [constant]}));
                    let result = node_json.len();
                    node_json.push(json!({"value": value}));
                    let execute = node_json.len();
                    node_json.push(json!({"func": "Execute", "args": [logged, result]}));
                    args.push(execute);
                }
                let entry = node_json.len();
                node_json.push(json!({"func": name, "args": args}));
                let nodes: Vec<EngineNode> =
                    serde_json::from_value(Value::Array(node_json)).unwrap();
                let mut vm = WatchVm::new(&nodes);
                let error = vm.execute(entry).unwrap_err();

                assert!(
                    format!("{error:#}")
                        .contains(&format!("{name} requires exactly 5 arguments, got {count}")),
                    "{name} should reject {count} operands"
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{name} must validate arity before evaluating operands"
                );
            }
        }
    }
}

#[cfg(test)]
mod watch_control_flow_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn if_evaluates_only_the_selected_branch() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"func": "DebugPause", "args": []},
            {"value": 10.0},
            {"func": "Execute", "args": [1, 2]},
            {"func": "DebugPause", "args": []},
            {"value": 20.0},
            {"func": "Execute", "args": [4, 5]},
            {"func": "If", "args": [0, 3, 6]},
            {"value": 0.0},
            {"func": "If", "args": [8, 3, 6]}
        ]))
        .unwrap();

        let mut true_vm = WatchVm::new(&nodes);
        assert_eq!(true_vm.execute(7).unwrap(), 10.0);
        assert_eq!(true_vm.debug_events.len(), 1);

        let mut false_vm = WatchVm::new(&nodes);
        assert_eq!(false_vm.execute(9).unwrap(), 20.0);
        assert_eq!(false_vm.debug_events.len(), 1);
    }

    #[test]
    fn and_stops_at_zero_and_returns_the_last_nonzero_value() {
        let short_circuit_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 0.0},
            {"func": "DebugPause", "args": []},
            {"value": 7.0},
            {"func": "And", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut short_circuit_vm = WatchVm::new(&short_circuit_nodes);
        assert_eq!(short_circuit_vm.execute(3).unwrap(), 0.0);
        assert!(short_circuit_vm.debug_events.is_empty());

        let result_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0},
            {"value": -3.0},
            {"func": "And", "args": [0, 1]}
        ]))
        .unwrap();
        let mut result_vm = WatchVm::new(&result_nodes);
        assert_eq!(result_vm.execute(2).unwrap(), -3.0);
    }

    #[test]
    fn or_stops_at_first_nonzero_and_returns_that_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0},
            {"func": "DebugPause", "args": []},
            {"value": -3.0},
            {"func": "Or", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(3).unwrap(), 2.0);
        assert!(vm.debug_events.is_empty());

        let negative_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 0.0},
            {"value": -3.0},
            {"func": "DebugPause", "args": []},
            {"func": "Or", "args": [0, 1, 2]}
        ]))
        .unwrap();
        let mut negative_vm = WatchVm::new(&negative_nodes);

        assert_eq!(negative_vm.execute(3).unwrap(), -3.0);
        assert!(negative_vm.debug_events.is_empty());
    }

    #[test]
    fn while_single_body_repeats_until_break_and_preserves_break_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"value": 1.0}, {"value": 3.0},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "Get", "args": [0, 1]},
            {"func": "GreaterOr", "args": [5, 3]},
            {"value": 1.0}, {"value": 99.0},
            {"func": "Break", "args": [7, 8]},
            {"func": "DebugLog", "args": [5]},
            {"func": "If", "args": [6, 9, 10]},
            {"func": "Execute", "args": [4, 11]},
            {"func": "While", "args": [12]},
            {"func": "Get", "args": [0, 1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(13).unwrap(), 99.0);
        assert_eq!(vm.memory.get(10000, 0), 3.0);
        assert_eq!(vm.execute(14).unwrap(), 3.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value: first, .. }, DebugEvent::Log { value: second, .. }]
                if *first == 1.0 && *second == 2.0
        ));
    }

    #[test]
    fn while_condition_body_repeats_until_false_and_returns_zero() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"value": 1.0}, {"value": 3.0},
            {"func": "Get", "args": [0, 1]},
            {"func": "Less", "args": [4, 3]},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "While", "args": [5, 6]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(7).unwrap(), 0.0);
        assert_eq!(vm.memory.get(10000, 0), 3.0);
        vm.memory.set(10000, 0, 3.0);
        assert_eq!(vm.execute(7).unwrap(), 0.0);
        assert_eq!(vm.memory.get(10000, 0), 3.0);
    }

    #[test]
    fn while_condition_body_preserves_break_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 1.0}, {"value": 73.0},
            {"func": "Break", "args": [1, 2]},
            {"func": "While", "args": [0, 3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(4).unwrap(), 73.0);
    }

    #[test]
    fn while_rejects_other_arities_before_evaluating_operands() {
        for count in [0, 3] {
            let mut nodes = Vec::new();
            let mut args = Vec::new();
            for operand in 0..count {
                let value = nodes.len();
                nodes.push(serde_json::from_value(json!({"value": operand})).unwrap());
                let log = nodes.len();
                nodes.push(
                    serde_json::from_value(json!({"func": "DebugLog", "args": [value]})).unwrap(),
                );
                args.push(log);
            }
            let operation = nodes.len();
            nodes.push(serde_json::from_value(json!({"func": "While", "args": args})).unwrap());
            let mut vm = WatchVm::new(&nodes);

            assert!(
                vm.execute(operation).is_err(),
                "While must reject {count} operands"
            );
            assert!(
                vm.debug_events.is_empty(),
                "While must validate arity before evaluating operands"
            );
        }
    }

    #[test]
    fn do_while_executes_body_before_test_and_returns_zero() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"value": 1.0},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "Get", "args": [0, 1]},
            {"func": "DebugLog", "args": [4]},
            {"func": "DoWhile", "args": [3, 5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(6).unwrap(), 0.0);
        assert_eq!(vm.memory.get(10000, 0), 1.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 1.0
        ));
    }

    #[test]
    fn do_while_repeats_body_while_test_is_truthy() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": 0.0},
            {"value": 1.0},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "Get", "args": [0, 1]},
            {"value": 3.0},
            {"func": "Less", "args": [4, 5]},
            {"func": "DoWhile", "args": [3, 6]},
            {"func": "Get", "args": [0, 1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(7).unwrap(), 0.0);
        assert_eq!(vm.execute(8).unwrap(), 3.0);
    }
}

#[cfg(test)]
mod watch_scheduled_life_tests {
    use super::{ScheduledLifeChange, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn add_life_scheduled_returns_zero_and_records_ordered_operands_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":5000.0}, {"value":0.0}, {"value":1.0},
            {"func":"Set","args":[0,1,2]},
            {"value":2.0}, {"func":"SetAdd","args":[0,1,4]},
            {"func":"AddLifeScheduled","args":[3,5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(0);
        vm.context.time = 2.0;

        assert_eq!(vm.execute(6).unwrap(), 0.0);
        assert_eq!(vm.memory.get(5000, 0), 3.0);
        assert_eq!(
            vm.scheduled_life_changes,
            vec![ScheduledLifeChange {
                value: 1.0,
                time: 3.0,
                requested_at: 2.0,
            }]
        );
    }

    #[test]
    fn add_life_scheduled_checks_arity_and_preprocess_stage_before_operands() {
        for args in [vec![], vec![3], vec![3, 3, 3]] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value":5000.0}, {"value":0.0}, {"value":9.0},
                {"func":"Set","args":[0,1,2]},
                {"func":"AddLifeScheduled","args":args}
            ]))
            .unwrap();
            let mut vm = WatchVm::new(&nodes);
            vm.context.lifecycle_stage = Some(0);
            assert!(vm.execute(4).is_err());
            assert_eq!(vm.memory.get(5000, 0), 0.0);
            assert!(vm.scheduled_life_changes.is_empty());
        }

        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value":5000.0}, {"value":0.0}, {"value":9.0},
            {"func":"Set","args":[0,1,2]}, {"value":10.0},
            {"func":"AddLifeScheduled","args":[3,4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(4);
        assert!(format!("{:#}", vm.execute(5).unwrap_err()).contains("preprocessing"));
        assert_eq!(vm.memory.get(5000, 0), 0.0);
        assert!(vm.scheduled_life_changes.is_empty());
    }
}

#[cfg(test)]
mod watch_particle_host_arity_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn particle_host_functions_reject_wrong_arity_before_operand_effects() {
        for (name, wrong_arity) in [
            ("SpawnParticleEffect", 10),
            ("MoveParticleEffect", 8),
            ("DestroyParticleEffect", 2),
        ] {
            let mut nodes_value = Vec::new();
            let mut args = Vec::new();
            for index in 0..wrong_arity {
                let value_index = nodes_value.len();
                nodes_value.push(json!({"value": index}));
                let log_index = nodes_value.len();
                nodes_value.push(json!({"func":"DebugLog","args":[value_index]}));
                args.push(log_index);
            }
            let function_index = nodes_value.len();
            nodes_value.push(json!({"func":name,"args":args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes_value)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert!(
                vm.execute(function_index).is_err(),
                "accepted wrong arity for {name}"
            );
            assert!(
                vm.debug_events.is_empty(),
                "{name} evaluated operand side effects before rejecting malformed arity"
            );
            assert!(
                vm.particle_events.is_empty(),
                "{name} emitted particle events after malformed arity"
            );
            assert!(vm
                .context
                .particle_instances
                .read()
                .unwrap()
                .instances()
                .is_empty());
        }
    }
}

#[cfg(test)]
mod watch_debug_function_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn debug_log_and_pause_return_zero_and_capture_ordered_callback_context() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 5000.0},
            {"value": 0.0},
            {"value": 1.0},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "DebugLog", "args": [3]},
            {"func": "DebugPause", "args": []}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.entity_id = Some(17);
        vm.context.entity_archetype = Some("DebugProbe".to_owned());
        vm.context.callback_name = Some("UpdateSequential".to_owned());
        vm.context.callback_node = Some(42);

        assert_eq!(vm.execute(4).unwrap(), 0.0);
        assert_eq!(vm.memory.get(5000, 0), 1.0);
        assert_eq!(vm.execute(5).unwrap(), 0.0);
        assert_eq!(
            vm.debug_events,
            vec![
                DebugEvent::Log {
                    value: 1.0,
                    value_text: "1".to_owned(),
                    entity_id: Some(17),
                    archetype: Some("DebugProbe".to_owned()),
                    callback: Some("UpdateSequential".to_owned()),
                    callback_node: Some(42),
                    node: 4,
                },
                DebugEvent::Pause {
                    entity_id: Some(17),
                    archetype: Some("DebugProbe".to_owned()),
                    callback: Some("UpdateSequential".to_owned()),
                    callback_node: Some(42),
                    node: 5,
                }
            ]
        );
    }

    #[test]
    fn debug_functions_reject_argument_counts_outside_the_documented_contract() {
        let cases: [(serde_json::Value, usize); 3] = [
            (json!([{"func": "DebugLog", "args": []}]), 0),
            (
                json!([{"value": 1.0}, {"func": "DebugLog", "args": [0, 0]}]),
                1,
            ),
            (
                json!([{"value": 1.0}, {"func": "DebugPause", "args": [0]}]),
                1,
            ),
        ];

        for (nodes, entry) in cases {
            let nodes: Vec<EngineNode> = serde_json::from_value(nodes).unwrap();
            let mut vm = WatchVm::new(&nodes);
            assert!(vm.execute(entry).is_err());
            assert!(vm.debug_events.is_empty());
        }
    }
}

#[cfg(test)]
mod watch_judge_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute(name: &str, values: &[f64]) -> anyhow::Result<f64> {
        let mut nodes = values
            .iter()
            .map(|value| json!({"value": value}))
            .collect::<Vec<_>>();
        let args = (0..values.len()).collect::<Vec<_>>();
        nodes.push(json!({"func": name, "args": args}));
        let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes))?;
        WatchVm::new(&nodes).execute(values.len())
    }

    #[test]
    fn judge_uses_signed_distance_and_returns_the_first_matching_grade() {
        let bounds = [-1.0, 1.0, -2.0, 2.0, -3.0, 3.0];
        for (distance, expected) in [
            (-3.1, 0.0),
            (-3.0, 3.0),
            (-2.1, 3.0),
            (-2.0, 2.0),
            (-1.1, 2.0),
            (-1.0, 1.0),
            (0.0, 1.0),
            (1.0, 1.0),
            (1.1, 2.0),
            (2.0, 2.0),
            (2.1, 3.0),
            (3.0, 3.0),
            (3.1, 0.0),
        ] {
            let mut args = vec![100.0 + distance, 100.0];
            args.extend(bounds);
            assert_eq!(
                execute("Judge", &args).unwrap(),
                expected,
                "distance {distance}"
            );
        }
    }

    #[test]
    fn judge_simple_matches_judge_with_symmetric_windows() {
        for (distance, expected) in [
            (-3.1, 0.0),
            (-3.0, 3.0),
            (-2.0, 2.0),
            (-1.0, 1.0),
            (0.0, 1.0),
            (1.0, 1.0),
            (2.0, 2.0),
            (3.0, 3.0),
            (3.1, 0.0),
        ] {
            assert_eq!(
                execute("JudgeSimple", &[distance, 0.0, 1.0, 2.0, 3.0]).unwrap(),
                expected
            );
            assert_eq!(
                execute("Judge", &[distance, 0.0, -1.0, 1.0, -2.0, 2.0, -3.0, 3.0]).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn judgment_functions_evaluate_each_argument_once_from_left_to_right() {
        for (name, argument_count) in [("Judge", 8), ("JudgeSimple", 5)] {
            let mut nodes = Vec::new();
            for value in 0..argument_count {
                nodes.push(json!({"value": value as f64}));
                nodes.push(json!({"func": "DebugLog", "args": [nodes.len() - 1]}));
            }
            let args = (0..argument_count)
                .map(|value| value * 2 + 1)
                .collect::<Vec<_>>();
            nodes.push(json!({"func": name, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            vm.execute(nodes.len() - 1).unwrap();
            assert!(
                matches!(
                    vm.debug_events.as_slice(),
                    events if events.len() == argument_count
                        && events.iter().enumerate().all(|(index, event)| matches!(
                            event,
                            DebugEvent::Log { value, .. } if *value == index as f64
                        ))
                ),
                "{name} must evaluate each argument once from left to right"
            );
        }
    }

    #[test]
    fn judgment_functions_reject_missing_or_extra_arguments() {
        for (name, expected_count) in [("Judge", 8), ("JudgeSimple", 5)] {
            for actual_count in [expected_count - 1, expected_count + 1] {
                let values = vec![0.0; actual_count];
                let error = format!("{:#}", execute(name, &values).unwrap_err());
                assert!(
                    error.contains(&format!(
                        "{name} requires exactly {expected_count} arguments"
                    )),
                    "{error}"
                );
            }
        }
    }
}

#[cfg(test)]
mod watch_jump_loop_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn unmatched_branch_results_return_zero_without_running_another_branch() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.5}, {"value": 42.0}, {"func": "DebugLog", "args": [1]},
            {"value": 123.0}, {"func": "JumpLoop", "args": [0, 2, 3]},
            {"value": 0.0}, {"func": "Divide", "args": [5, 5]},
            {"func": "JumpLoop", "args": [6, 2, 3]},
            {"value": 1.0}, {"func": "Divide", "args": [8, 5]},
            {"func": "JumpLoop", "args": [9, 2, 3]},
            {"value": -1.0}, {"func": "Divide", "args": [11, 5]},
            {"func": "JumpLoop", "args": [12, 2, 3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        for entry in [4, 7, 10, 13] {
            assert_eq!(vm.execute(entry).unwrap(), 0.0, "entry {entry}");
            assert!(
                vm.debug_events.is_empty(),
                "an unmatched branch result must not execute the following branch"
            );
        }
    }
}

#[cfg(test)]
mod watch_block_break_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn block_returns_body_value_and_break_unwinds_one_nested_block() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 7.0},
            {"func": "Break", "args": [0, 1]},
            {"func": "Block", "args": [2]},
            {"value": 2.0}, {"func": "Add", "args": [3, 4]},
            {"func": "Block", "args": [5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(6).unwrap(), 9.0);
    }

    #[test]
    fn break_count_unwinds_requested_nested_blocks_and_skips_later_operands() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0}, {"value": 77.0},
            {"func": "Break", "args": [0, 1]},
            {"func": "Block", "args": [2]},
            {"value": 99.0}, {"func": "DebugLog", "args": [4]},
            {"func": "Add", "args": [3, 5]},
            {"func": "Block", "args": [6]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(7).unwrap(), 77.0);
        assert!(
            vm.debug_events.is_empty(),
            "Break must stop evaluation of later arguments before the target block unwinds"
        );
    }

    #[test]
    fn break_aborts_side_effects_in_the_function_it_unwinds_through() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2000.0}, {"value": 0.0},
            {"value": 1.0}, {"value": 11.0},
            {"func": "Break", "args": [2, 3]},
            {"func": "Set", "args": [0, 1, 4]},
            {"func": "Block", "args": [5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(2000, 0, 5.0);

        assert_eq!(vm.execute(6).unwrap(), 11.0);
        assert_eq!(
            vm.memory.get(2000, 0),
            5.0,
            "Set must not commit after Break aborts its value argument"
        );
    }

    #[test]
    fn break_unwinds_through_jump_loop_and_restores_loop_trace() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 55.0},
            {"func": "Break", "args": [0, 1]},
            {"func": "JumpLoop", "args": [2]},
            {"func": "Block", "args": [3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(4).unwrap(), 55.0);
        assert!(
            vm.loop_trace.is_empty(),
            "Break must pop the JumpLoop frame"
        );
    }

    #[test]
    fn while_and_do_while_catch_breaks_from_their_conditions_or_bodies() {
        let while_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 31.0}, {"func": "Break", "args": [0, 1]},
            {"func": "DebugPause", "args": []},
            {"func": "While", "args": [2, 3]}
        ]))
        .unwrap();
        let mut while_vm = WatchVm::new(&while_nodes);

        assert_eq!(while_vm.execute(4).unwrap(), 31.0);
        assert!(while_vm.debug_events.is_empty());

        let do_while_nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 47.0}, {"func": "Break", "args": [0, 1]},
            {"func": "DebugLog", "args": [1]},
            {"func": "DoWhile", "args": [3, 2]}
        ]))
        .unwrap();
        let mut do_while_vm = WatchVm::new(&do_while_nodes);

        assert_eq!(do_while_vm.execute(4).unwrap(), 47.0);
        assert!(matches!(
            do_while_vm.debug_events.as_slice(),
            [DebugEvent::Log { value, .. }] if *value == 47.0
        ));
    }

    #[test]
    fn block_restores_depth_when_its_body_returns_an_error() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"func": "Break", "args": [0]},
            {"func": "Block", "args": [1]},
            {"value": 1.0}, {"value": 42.0},
            {"func": "Break", "args": [3, 4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert!(vm.execute(2).is_err(), "the malformed body must fail");
        let error = vm.execute(5).unwrap_err();
        assert!(
            format!("{error:#}").contains("Break executed outside a Block"),
            "a failed Block body must not leak its active depth: {error:#}"
        );
    }

    #[test]
    fn break_evaluates_count_then_value_once() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0}, {"value": 10.0}, {"func": "DebugLog", "args": [1]},
            {"func": "Add", "args": [0, 2]},
            {"value": 42.0}, {"value": 99.0}, {"func": "DebugLog", "args": [5]},
            {"func": "Add", "args": [4, 6]},
            {"func": "Break", "args": [3, 7]},
            {"func": "Block", "args": [8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(9).unwrap(), 42.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [
                DebugEvent::Log { value: first, .. },
                DebugEvent::Log { value: second, .. }
            ] if *first == 10.0 && *second == 99.0
        ));
    }

    #[test]
    fn break_rejects_missing_or_extra_arguments() {
        for args in [&[][..], &[0][..], &[0, 1, 2][..]] {
            let nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 1.0}, {"value": 2.0}, {"value": 3.0},
                {"func": "Break", "args": args}
            ]))
            .unwrap();
            let error = WatchVm::new(&nodes).execute(3).unwrap_err();
            assert!(
                format!("{error:#}").contains("Break requires a block count and return value"),
                "Break must reject {} arguments",
                args.len()
            );
        }
    }
}

#[cfg(test)]
mod watch_copy_tests {
    use super::{DebugEvent, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    fn execute_copy(source_index: usize, destination_index: usize) -> (f64, Vec<f64>) {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0},
            {"value": source_index as f64},
            {"value": 10000.0},
            {"value": destination_index as f64},
            {"value": 4.0},
            {"func": "Copy", "args": [0, 1, 2, 3, 4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        for (index, value) in [10.0, 20.0, 30.0, 40.0, 50.0].into_iter().enumerate() {
            vm.memory.set(10000, index, value);
        }

        let result = vm.execute(5).unwrap();
        let memory = (0..5).map(|index| vm.memory.get(10000, index)).collect();
        (result, memory)
    }

    #[test]
    fn copy_preserves_source_values_when_ranges_overlap_in_either_direction() {
        // Copy [1, 5) to [0, 4).
        let (result, memory) = execute_copy(1, 0);
        assert_eq!(result, 0.0);
        assert_eq!(memory, [20.0, 30.0, 40.0, 50.0, 50.0]);

        // Copy [0, 4) to [1, 5).
        let (result, memory) = execute_copy(0, 1);
        assert_eq!(result, 0.0);
        assert_eq!(memory, [10.0, 10.0, 20.0, 30.0, 40.0]);
    }

    #[test]
    fn copy_evaluates_each_argument_once_in_order_and_checks_arity_before_effects() {
        let mut raw_nodes = Vec::new();
        let mut args = Vec::new();
        for (logged_value, argument_value) in [
            (11.0, 10000.0),
            (22.0, 0.0),
            (33.0, 10000.0),
            (44.0, 2.0),
            (55.0, 1.0),
        ] {
            let value_node = raw_nodes.len();
            raw_nodes.push(json!({"value": logged_value}));
            let log_node = raw_nodes.len();
            raw_nodes.push(json!({"func": "DebugLog", "args": [value_node]}));
            let constant_node = raw_nodes.len();
            raw_nodes.push(json!({"value": argument_value}));
            let argument_node = raw_nodes.len();
            raw_nodes.push(json!({"func": "Add", "args": [log_node, constant_node]}));
            args.push(argument_node);
        }
        let copy_node = raw_nodes.len();
        raw_nodes.push(json!({"func": "Copy", "args": args}));

        let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 77.0);
        assert_eq!(vm.execute(copy_node).unwrap(), 0.0);
        assert_eq!(vm.memory.get(10000, 2), 77.0);
        let logged: Vec<f64> = vm
            .debug_events
            .iter()
            .filter_map(|event| match event {
                DebugEvent::Log { value, .. } => Some(*value),
                DebugEvent::Pause { .. } => None,
            })
            .collect();
        assert_eq!(logged, [11.0, 22.0, 33.0, 44.0, 55.0]);

        for argument_count in [4, 6] {
            let mut raw_nodes = Vec::new();
            let mut args = Vec::new();
            for value in [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] {
                let value_node = raw_nodes.len();
                raw_nodes.push(json!({"value": value}));
                let log_node = raw_nodes.len();
                raw_nodes.push(json!({"func": "DebugLog", "args": [value_node]}));
                args.push(log_node);
            }
            raw_nodes.push(json!({
                "func": "Copy",
                "args": args.into_iter().take(argument_count).collect::<Vec<_>>()
            }));
            let entry = raw_nodes.len() - 1;
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);
            assert!(vm.execute(entry).is_err());
            assert!(vm.debug_events.is_empty());
        }
    }
}

#[cfg(test)]
mod watch_audio_function_tests {
    use super::{
        AudioEffectEvent, ScheduledEffect, ScheduledLoopedEffect, ScheduledLoopedEffectStop,
        WatchVm,
    };
    use crate::watch::EngineNode;
    use serde_json::json;

    fn invoke_audio_function(
        name: &str,
        increments: &[f64],
    ) -> (
        f64,
        f64,
        Vec<AudioEffectEvent>,
        Vec<ScheduledEffect>,
        Vec<ScheduledLoopedEffect>,
        Vec<ScheduledLoopedEffectStop>,
    ) {
        let mut raw_nodes = vec![json!({"value": 5000.0}), json!({"value": 0.0})];
        let args = increments
            .iter()
            .map(|increment| {
                let value_node = raw_nodes.len();
                raw_nodes.push(json!({"value": increment}));
                let add_node = raw_nodes.len();
                raw_nodes.push(json!({"func": "SetAdd", "args": [0, 1, value_node]}));
                add_node
            })
            .collect::<Vec<_>>();
        let entry = raw_nodes.len();
        raw_nodes.push(json!({"func": name, "args": args}));

        let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.time = 10.0;
        let result = vm.execute(entry).unwrap();

        (
            result,
            vm.memory.get(5000, 0),
            vm.audio_events,
            vm.scheduled_effects,
            vm.scheduled_looped_effects,
            vm.scheduled_looped_effect_stops,
        )
    }

    #[test]
    fn audio_functions_preserve_documented_arguments_returns_order_and_timing() {
        let (result, side_effect_total, events, scheduled, loop_starts, loop_stops) =
            invoke_audio_function("Play", &[7.0, 0.25]);
        assert_eq!(result, 0.0);
        assert_eq!(side_effect_total, 7.25);
        assert_eq!(
            events,
            [AudioEffectEvent::Play {
                clip_id: 7,
                minimum_distance: 7.25,
                requested_at: 10.0,
            }]
        );
        assert!(scheduled.is_empty() && loop_starts.is_empty() && loop_stops.is_empty());

        let (handle, side_effect_total, events, scheduled, loop_starts, loop_stops) =
            invoke_audio_function("PlayLooped", &[8.0]);
        assert_eq!(side_effect_total, 8.0);
        assert_eq!(handle, handle.trunc());
        assert_eq!(
            events,
            [AudioEffectEvent::StartLoop {
                instance_id: handle as i64,
                clip_id: 8,
                requested_at: 10.0,
            }]
        );
        assert!(scheduled.is_empty() && loop_starts.is_empty() && loop_stops.is_empty());

        let (result, side_effect_total, events, scheduled, loop_starts, loop_stops) =
            invoke_audio_function("StopLooped", &[12.0]);
        assert_eq!(result, 0.0);
        assert_eq!(side_effect_total, 12.0);
        assert_eq!(
            events,
            [AudioEffectEvent::StopLoop {
                instance_id: 12,
                requested_at: 10.0,
            }]
        );
        assert!(scheduled.is_empty() && loop_starts.is_empty() && loop_stops.is_empty());

        let (result, side_effect_total, events, scheduled, loop_starts, loop_stops) =
            invoke_audio_function("PlayScheduled", &[9.0, 1.5, 0.125]);
        assert_eq!(result, 0.0);
        assert_eq!(side_effect_total, 10.625);
        assert!(events.is_empty() && loop_starts.is_empty() && loop_stops.is_empty());
        assert_eq!(
            scheduled,
            [ScheduledEffect {
                clip_id: 9,
                time: 10.5,
                minimum_distance: 10.625,
                requested_at: 10.0,
                has_required_lead_time: true,
            }]
        );

        let (handle, side_effect_total, events, scheduled, loop_starts, loop_stops) =
            invoke_audio_function("PlayLoopedScheduled", &[10.0, 0.5]);
        assert_eq!(side_effect_total, 10.5);
        assert_eq!(handle, handle.trunc());
        assert!(events.is_empty() && scheduled.is_empty() && loop_stops.is_empty());
        assert_eq!(
            loop_starts,
            [ScheduledLoopedEffect {
                instance_id: handle as i64,
                clip_id: 10,
                start_time: 10.5,
                requested_at: 10.0,
                has_required_lead_time: true,
            }]
        );

        let (result, side_effect_total, events, scheduled, loop_starts, loop_stops) =
            invoke_audio_function("StopLoopedScheduled", &[10.0, 0.5]);
        assert_eq!(result, 0.0);
        assert_eq!(side_effect_total, 10.5);
        assert!(events.is_empty() && scheduled.is_empty() && loop_starts.is_empty());
        assert_eq!(
            loop_stops,
            [ScheduledLoopedEffectStop {
                instance_id: 10,
                end_time: 10.5,
                requested_at: 10.0,
                has_required_lead_time: true,
            }]
        );
    }

    #[test]
    fn audio_functions_reject_invalid_arities_before_argument_side_effects() {
        for (function, expected_count) in [
            ("Play", 2),
            ("PlayLooped", 1),
            ("StopLooped", 1),
            ("PlayScheduled", 3),
            ("PlayLoopedScheduled", 2),
            ("StopLoopedScheduled", 2),
        ] {
            for count in (0..=expected_count + 1).filter(|count| *count != expected_count) {
                let mut raw_nodes = Vec::new();
                let mut arguments = Vec::new();
                for argument in 0..count {
                    let value = raw_nodes.len();
                    raw_nodes.push(json!({"value": argument as f64 + 1.0}));
                    let log = raw_nodes.len();
                    raw_nodes.push(json!({"func": "DebugLog", "args": [value]}));
                    arguments.push(log);
                }
                let root = raw_nodes.len();
                raw_nodes.push(json!({"func": function, "args": arguments}));

                let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
                let mut vm = WatchVm::new(&nodes);
                let error = vm.execute(root).unwrap_err();
                assert!(
                    error.to_string().contains(function),
                    "{function} with {count} operands should report its arity error: {error:#}"
                );
                assert!(
                    vm.debug_events.is_empty(),
                    "{function} with {count} operands evaluated an argument before rejecting its arity"
                );
                assert!(vm.audio_events.is_empty());
                assert!(vm.scheduled_effects.is_empty());
                assert!(vm.scheduled_looped_effects.is_empty());
                assert!(vm.scheduled_looped_effect_stops.is_empty());
            }
        }
    }

    #[test]
    fn looped_play_operations_allocate_distinct_handles() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 2.0},
            {"func": "PlayLooped", "args": [0]},
            {"value": 3.0},
            {"func": "PlayLoopedScheduled", "args": [2, 0]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.time = 10.0;

        let immediate = vm.execute(1).unwrap();
        let scheduled = vm.execute(3).unwrap();

        assert_eq!(immediate, immediate.trunc());
        assert_eq!(scheduled, scheduled.trunc());
        assert_ne!(immediate, scheduled);
        let handles = vm
            .audio_events
            .iter()
            .filter_map(|event| match event {
                AudioEffectEvent::StartLoop { instance_id, .. } => Some(*instance_id),
                AudioEffectEvent::Play { .. } | AudioEffectEvent::StopLoop { .. } => None,
            })
            .chain(
                vm.scheduled_looped_effects
                    .iter()
                    .map(|event| event.instance_id),
            )
            .collect::<Vec<_>>();
        assert_eq!(handles, [immediate as i64, scheduled as i64]);
    }
}

#[cfg(test)]
mod watch_mode_function_scope_tests {
    use super::{watch_operation_implementation, WatchOperationImplementation, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn preview_and_tutorial_only_functions_are_not_accepted_by_watch() {
        for (name, argument_count) in [("Paint", 7), ("Print", 14)] {
            let mut raw_nodes = (0..argument_count)
                .map(|value| json!({"value": value}))
                .collect::<Vec<_>>();
            let args = (0..argument_count).collect::<Vec<_>>();
            let entry = raw_nodes.len();
            raw_nodes.push(json!({"func": name, "args": args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
            let mut vm = WatchVm::new(&nodes);

            assert_eq!(
                watch_operation_implementation(name),
                WatchOperationImplementation::Unknown
            );
            let error = vm.execute(entry).unwrap_err();
            assert!(format!("{error:#}").contains("unsupported Watch function"));
        }
    }
}

#[cfg(test)]
mod watch_spawn_function_tests {
    use super::{SpawnRequest, WatchVm};
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn spawn_returns_zero_and_queues_ordered_data_once() {
        let mut raw_nodes = vec![json!({"value": 5000.0}), json!({"value": 0.0})];
        let args = [3.0, 0.5, 0.25]
            .into_iter()
            .map(|increment| {
                let value_node = raw_nodes.len();
                raw_nodes.push(json!({"value": increment}));
                let add_node = raw_nodes.len();
                raw_nodes.push(json!({"func": "SetAdd", "args": [0, 1, value_node]}));
                add_node
            })
            .collect::<Vec<_>>();
        let entry = raw_nodes.len();
        raw_nodes.push(json!({"func": "Spawn", "args": args}));

        let nodes: Vec<EngineNode> = serde_json::from_value(json!(raw_nodes)).unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert_eq!(vm.execute(entry).unwrap(), 0.0);
        assert_eq!(vm.memory.get(5000, 0), 3.75);
        assert_eq!(
            vm.spawn_queue,
            [SpawnRequest {
                archetype_id: 3,
                data: vec![3.5, 3.75],
            }]
        );
    }

    #[test]
    fn spawn_without_an_archetype_does_not_evaluate_side_effects() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 5000.0},
            {"value": 0.0},
            {"value": 1.0},
            {"func": "SetAdd", "args": [0, 1, 2]},
            {"func": "Spawn", "args": []}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        assert!(vm.execute(4).is_err());
        assert_eq!(vm.memory.get(5000, 0), 0.0);
        assert!(vm.spawn_queue.is_empty());
    }

    #[test]
    fn eval_compiled_matches_authoritative_interpreter_on_adversarial_ops() {
        use crate::runtime::CompiledWatchGraph;
        let raw_cases = vec![
            // Divide by zero -> +inf
            json!([{"value": 1.0}, {"value": 0.0}, {"func": "Divide", "args": [0, 1]}]),
            // 0 / 0 -> NaN
            json!([{"value": 0.0}, {"value": 0.0}, {"func": "Divide", "args": [0, 1]}]),
            // Negative zero signedness in Add
            json!([{"value": -0.0}, {"value": -0.0}, {"func": "Add", "args": [0, 1]}]),
            // Mod and Rem on negative operands
            json!([{"value": -5.0}, {"value": 3.0}, {"func": "Mod", "args": [0, 1]}]),
            json!([{"value": -5.0}, {"value": 3.0}, {"func": "Rem", "args": [0, 1]}]),
            // And with -0.0 and non-zero
            json!([{"value": -0.0}, {"value": 2.0}, {"func": "And", "args": [0, 1]}]),
            json!([{"value": 1.0}, {"value": -0.0}, {"func": "And", "args": [0, 1]}]),
            // Or with 0.0 and 3.0
            json!([{"value": 0.0}, {"value": 3.0}, {"func": "Or", "args": [0, 1]}]),
            // If with NaN truthiness
            json!([
                {"value": 0.0},
                {"value": 0.0},
                {"func": "Divide", "args": [0, 1]},
                {"value": 42.0},
                {"value": 99.0},
                {"func": "If", "args": [2, 3, 4]}
            ]),
            // Set / Get memory roundtrip (block 5000 = temp)
            json!([
                {"value": 5000.0},
                {"value": 2.0},
                {"value": 12.5},
                {"func": "Set", "args": [0, 1, 2]},
                {"func": "Get", "args": [0, 1]},
                {"func": "Execute", "args": [3, 4]}
            ]),
        ];

        for (case_idx, raw) in raw_cases.into_iter().enumerate() {
            let nodes: Vec<EngineNode> = serde_json::from_value(raw).unwrap();
            let entry = nodes.len() - 1;
            let compiled_graph = CompiledWatchGraph::compile(&nodes);

            // Authoritative non-compiled interpreter oracle.
            let mut ref_vm = WatchVm::new(&nodes);
            ref_vm.compiled_graph = None;
            let ref_res = ref_vm.execute(entry);
            let ref_evals = ref_vm.evaluation_count();
            let ref_mem = ref_vm.memory.get(5000, 2);

            // Compiled fast-path interpreter (`eval_compiled`).
            let mut fast_vm = WatchVm::new(&nodes);
            fast_vm.compiled_graph = Some(&compiled_graph);
            let fast_res = fast_vm.execute(entry);
            let fast_evals = fast_vm.evaluation_count();
            let fast_mem = fast_vm.memory.get(5000, 2);

            assert_eq!(
                fast_evals, ref_evals,
                "case {case_idx}: evaluation count mismatch"
            );
            assert_eq!(
                fast_mem.to_bits(),
                ref_mem.to_bits(),
                "case {case_idx}: memory state mismatch"
            );
            match (ref_res, fast_res) {
                (Ok(expected), Ok(actual)) => {
                    if expected.is_nan() {
                        assert!(
                            actual.is_nan(),
                            "case {case_idx}: expected NaN, got {actual}"
                        );
                    } else {
                        assert_eq!(
                            actual.to_bits(),
                            expected.to_bits(),
                            "case {case_idx}: bit mismatch expected={expected} actual={actual}"
                        );
                    }
                }
                (Err(_), Err(_)) => {}
                (ref_r, fast_r) => {
                    panic!("case {case_idx}: result kind mismatch ref={ref_r:?} fast={fast_r:?}")
                }
            }
        }

        // Evaluation limit overflow parity.
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"value": 2.0},
            {"func": "Add", "args": [0, 1]}
        ]))
        .unwrap();
        let compiled_graph = CompiledWatchGraph::compile(&nodes);
        let mut ref_vm = WatchVm::new(&nodes);
        ref_vm.compiled_graph = None;
        ref_vm.max_evaluations = 2;
        let mut fast_vm = WatchVm::new(&nodes);
        fast_vm.compiled_graph = Some(&compiled_graph);
        fast_vm.max_evaluations = 2;
        assert!(ref_vm.execute(2).is_err());
        assert!(fast_vm.execute(2).is_err());
    }

    #[test]
    fn differential_eval_compiled_randomized_seeded_graphs() {
        use crate::runtime::CompiledWatchGraph;
        use serde_json::json;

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
                    extra: Default::default(),
                });
                idx
            }
            fn call(&mut self, func: &str, args: &[usize]) -> usize {
                let idx = self.nodes.len();
                self.nodes.push(EngineNode {
                    func: Some(func.to_owned()),
                    args: args.iter().map(|&a| json!(a)).collect(),
                    value: None,
                    extra: Default::default(),
                });
                idx
            }
            fn special(&mut self, rng: &mut Rng) -> usize {
                match rng.usize(5) {
                    0 => {
                        let z = self.val(0.0);
                        self.call("Divide", &[z, z]) // NaN
                    }
                    1 => {
                        let o = self.val(1.0);
                        let z = self.val(0.0);
                        self.call("Divide", &[o, z]) // +Inf
                    }
                    2 => {
                        let n = self.val(-1.0);
                        let z = self.val(0.0);
                        self.call("Divide", &[n, z]) // -Inf
                    }
                    3 => self.val(-0.0),
                    _ => self.val(0.0),
                }
            }
        }

        fn gen_expr(g: &mut Graph, rng: &mut Rng, depth: usize, in_block: bool) -> usize {
            const CONSTS: &[f64] = &[-3.0, -1.0, -0.5, -0.0, 0.0, 0.5, 1.0, 2.0, 3.5];
            const BLOCKS: &[f64] = &[4000.0, 5000.0, 10000.0];
            const SLOTS: &[f64] = &[0.0, 1.0, 2.0, 3.0];

            if depth == 0 {
                return match rng.usize(4) {
                    0 => g.val(*rng.choice(CONSTS)),
                    1 => g.special(rng),
                    _ => {
                        let b = g.val(*rng.choice(BLOCKS));
                        let s = g.val(*rng.choice(SLOTS));
                        g.call("Get", &[b, s])
                    }
                };
            }

            match rng.usize(12) {
                0 => {
                    let op = *rng.choice(&["Add", "Subtract", "Multiply", "Divide", "Mod", "Rem"]);
                    let a = gen_expr(g, rng, depth - 1, in_block);
                    let b = gen_expr(g, rng, depth - 1, in_block);
                    g.call(op, &[a, b])
                }
                1 => {
                    let op = *rng.choice(&[
                        "Min",
                        "Max",
                        "Equal",
                        "NotEqual",
                        "Greater",
                        "GreaterOr",
                        "Less",
                        "LessOr",
                    ]);
                    let a = gen_expr(g, rng, depth - 1, in_block);
                    let b = gen_expr(g, rng, depth - 1, in_block);
                    g.call(op, &[a, b])
                }
                2 => {
                    let op = *rng.choice(&["Negate", "Abs", "Floor", "Ceil", "Not"]);
                    let a = gen_expr(g, rng, depth - 1, in_block);
                    g.call(op, &[a])
                }
                3 => {
                    let c = gen_expr(g, rng, depth - 1, in_block);
                    let t = gen_expr(g, rng, depth - 1, in_block);
                    let f = gen_expr(g, rng, depth - 1, in_block);
                    g.call("If", &[c, t, f])
                }
                4 => {
                    let op = *rng.choice(&["And", "Or"]);
                    let a = gen_expr(g, rng, depth - 1, in_block);
                    let b = gen_expr(g, rng, depth - 1, in_block);
                    g.call(op, &[a, b])
                }
                5 => {
                    let b = g.val(*rng.choice(BLOCKS));
                    let s = g.val(*rng.choice(SLOTS));
                    let v = gen_expr(g, rng, depth - 1, in_block);
                    g.call("Set", &[b, s, v])
                }
                6 => {
                    let op = *rng.choice(&["SetAdd", "SetSubtract"]);
                    let b = g.val(*rng.choice(BLOCKS));
                    let s = g.val(*rng.choice(SLOTS));
                    let v = gen_expr(g, rng, depth - 1, in_block);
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
                    let a = gen_expr(g, rng, depth - 1, in_block);
                    let b = gen_expr(g, rng, depth - 1, in_block);
                    g.call("Execute", &[a, b])
                }
                9 => {
                    let body = gen_expr(g, rng, depth - 1, true);
                    g.call("Block", &[body])
                }
                10 if in_block => {
                    let levels = g.val(1.0);
                    let val = gen_expr(g, rng, depth - 1, in_block);
                    g.call("Break", &[levels, val])
                }
                _ => g.special(rng),
            }
        }

        const SEEDS: &[u64] = &[
            0x1234_5678,
            0xDEAD_BEEF,
            0xCAFE_BABE,
            0x0BAD_F00D,
            0xFEED_FACE,
        ];
        const WATCHED_BLOCKS: &[i64] = &[4000, 5000, 10000];
        const INIT_MEM: &[(i64, usize, f64)] = &[(4000, 0, 1.0), (5000, 1, -2.0), (10000, 2, 3.0)];

        for &seed in SEEDS {
            let mut rng = Rng(seed);
            for case_idx in 0..50 {
                let mut g = Graph::new();
                let entry = gen_expr(&mut g, &mut rng, 3, false);
                let compiled_graph = CompiledWatchGraph::compile(&g.nodes);

                let mut ref_vm = WatchVm::new(&g.nodes);
                ref_vm.compiled_graph = None;
                let mut fast_vm = WatchVm::new(&g.nodes);
                fast_vm.compiled_graph = Some(&compiled_graph);
                for &(b, s, v) in INIT_MEM {
                    ref_vm.memory.set(b, s, v);
                    fast_vm.memory.set(b, s, v);
                }

                let ref_res = ref_vm.execute(entry);
                let fast_res = fast_vm.execute(entry);

                match (&ref_res, &fast_res) {
                    (Ok(expected), Ok(actual)) => {
                        if expected.is_nan() {
                            assert!(
                                actual.is_nan(),
                                "seed=0x{seed:016x} case={case_idx}: expected NaN, got {actual}"
                            );
                        } else {
                            assert_eq!(
                                actual.to_bits(),
                                expected.to_bits(),
                                "seed=0x{seed:016x} case={case_idx}: bit mismatch expected={expected} [0x{:016x}] actual={actual} [0x{:016x}]",
                                expected.to_bits(),
                                actual.to_bits()
                            );
                        }
                    }
                    (Err(_), Err(_)) => {}
                    _ => panic!(
                        "seed=0x{seed:016x} case={case_idx}: Ok/Err mismatch ref={ref_res:?} fast={fast_res:?}"
                    ),
                }

                for &b in WATCHED_BLOCKS {
                    for s in 0..4_usize {
                        let expected = ref_vm.memory.get(b, s);
                        let actual = fast_vm.memory.get(b, s);
                        if expected.is_nan() {
                            assert!(
                                actual.is_nan(),
                                "seed=0x{seed:016x} case={case_idx} mem[{b},{s}]: expected NaN, got {actual}"
                            );
                        } else {
                            assert_eq!(
                                actual.to_bits(),
                                expected.to_bits(),
                                "seed=0x{seed:016x} case={case_idx} mem[{b},{s}]: bit mismatch expected={expected} actual={actual}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn eval_compiled_break_unwind_and_limit_error_preserve_reusability() {
        use crate::runtime::CompiledWatchGraph;

        // Node graph:
        //   0: 1.0
        //   1: 2.0
        //   2: 42.0
        //   3: Break(1, 42)        -- unmatched outside Block
        //   4: Add(1, 2)           -- simple clean expression (3.0)
        //   5: Block(Add(1, 2))    -- clean Block (3.0)
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"value": 2.0},
            {"value": 42.0},
            {"func": "Break", "args": [0, 2]},
            {"func": "Add", "args": [0, 1]},
            {"func": "Block", "args": [4]}
        ]))
        .unwrap();
        let compiled_graph = CompiledWatchGraph::compile(&nodes);

        // 1. After an unmatched Break unwind error, reusing the same WatchVm executes cleanly.
        let mut ref_vm = WatchVm::new(&nodes);
        ref_vm.compiled_graph = None;
        let mut fast_vm = WatchVm::new(&nodes);
        fast_vm.compiled_graph = Some(&compiled_graph);

        assert!(ref_vm.execute(3).is_err());
        assert!(fast_vm.execute(3).is_err());

        let ref_after_break = ref_vm.execute(5).unwrap();
        let fast_after_break = fast_vm.execute(5).unwrap();
        assert_eq!(fast_after_break.to_bits(), ref_after_break.to_bits());
        assert_eq!(fast_after_break, 3.0);

        // 2. After a max_evaluations overflow, restoring the limit and reusing the same WatchVm matches eval.
        ref_vm.max_evaluations = 2;
        fast_vm.max_evaluations = 2;
        assert!(ref_vm.execute(4).is_err());
        assert!(fast_vm.execute(4).is_err());

        ref_vm.max_evaluations = 1000;
        fast_vm.max_evaluations = 1000;
        let ref_after_limit = ref_vm.execute(4).unwrap();
        let fast_after_limit = fast_vm.execute(4).unwrap();
        assert_eq!(fast_after_limit.to_bits(), ref_after_limit.to_bits());
        assert_eq!(fast_after_limit, 3.0);
    }
}
