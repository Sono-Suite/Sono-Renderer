use serde::{Deserialize, Serialize};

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

pub(super) fn is_supported_easing(name: &str) -> bool {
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

/// The operand count of a function that takes a fixed number of them.
fn fixed_operand_count(name: &str) -> Option<usize> {
    Some(match name {
        "StackInit" | "StackLeave" | "StackPop" | "StackGetPointer" | "StackGetFramePointer" => 0,
        "Abs"
        | "Arccos"
        | "Arcsin"
        | "Arctan"
        | "BeatToBPM"
        | "BeatToStartingBeat"
        | "BeatToStartingScaledTime"
        | "BeatToStartingTime"
        | "BeatToTime"
        | "BeatToTimeScale"
        | "Block"
        | "Ceil"
        | "Cos"
        | "Cosh"
        | "Degree"
        | "DestroyParticleEffect"
        | "Floor"
        | "Frac"
        | "HasEffectClip"
        | "HasParticleEffect"
        | "HasSkinSprite"
        | "Log"
        | "Negate"
        | "Not"
        | "PlayLooped"
        | "Radian"
        | "Round"
        | "Sign"
        | "Sin"
        | "Sinh"
        | "StackEnter"
        | "StackGet"
        | "StackGetFrame"
        | "StackGrow"
        | "StackPush"
        | "StackSetFramePointer"
        | "StackSetPointer"
        | "StopLooped"
        | "Tan"
        | "Tanh"
        | "TimeToScaledTime"
        | "TimeToStartingScaledTime"
        | "TimeToStartingTime"
        | "TimeToTimeScale"
        | "Trunc" => 1,
        name if name.starts_with("Ease") => 1,
        "AddLifeScheduled"
        | "Arctan2"
        | "Break"
        | "DecrementPost"
        | "DecrementPre"
        | "DoWhile"
        | "Equal"
        | "ExportValue"
        | "Get"
        | "Greater"
        | "GreaterOr"
        | "IncrementPost"
        | "IncrementPre"
        | "Less"
        | "LessOr"
        | "Max"
        | "Min"
        | "NotEqual"
        | "Play"
        | "PlayLoopedScheduled"
        | "Random"
        | "RandomInteger"
        | "StackSet"
        | "StackSetFrame"
        | "StopLoopedScheduled"
        | "StreamGetNextKey"
        | "StreamGetPreviousKey"
        | "StreamGetValue"
        | "StreamHas"
        | "While" => 2,
        "Clamp"
        | "DecrementPostPointed"
        | "DecrementPrePointed"
        | "GetPointed"
        | "If"
        | "IncrementPostPointed"
        | "IncrementPrePointed"
        | "Lerp"
        | "LerpClamped"
        | "PlayScheduled"
        | "Set"
        | "SetAdd"
        | "SetDivide"
        | "SetMod"
        | "SetMultiply"
        | "SetPower"
        | "SetRem"
        | "SetSubtract"
        | "StreamSet"
        | "Unlerp"
        | "UnlerpClamped" => 3,
        "DecrementPostShifted"
        | "DecrementPreShifted"
        | "GetShifted"
        | "IncrementPostShifted"
        | "IncrementPreShifted"
        | "SetAddPointed"
        | "SetDividePointed"
        | "SetModPointed"
        | "SetMultiplyPointed"
        | "SetPointed"
        | "SetPowerPointed"
        | "SetRemPointed"
        | "SetSubtractPointed" => 4,
        "Copy" | "JudgeSimple" | "Remap" | "RemapClamped" | "SetAddShifted"
        | "SetDivideShifted" | "SetModShifted" | "SetMultiplyShifted" | "SetPowerShifted"
        | "SetRemShifted" | "SetShifted" | "SetSubtractShifted" => 5,
        "Judge" => 8,
        "MoveParticleEffect" => 9,
        "SpawnParticleEffect" => 11,
        _ => return None,
    })
}

/// How many of a node's `given` operands the function uses. Sonolus 1.1.5 never
/// runs the ones past a fixed count (compatibility research). `DebugLog` runs
/// all of its operands, and variadic functions use every operand.
pub(crate) fn operand_count(name: &str, given: usize) -> usize {
    fixed_operand_count(name).map_or(given, |fixed| fixed.min(given))
}
