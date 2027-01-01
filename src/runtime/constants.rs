//! Load-time rule for constant zeros (Sonolus 1.1.5): a constant equal to zero is
//! +0.0, including the result of a pure function of constants. Literals are
//! handled where they are read; this pass replaces the constant expressions that
//! would otherwise produce -0.0.

use super::WatchVm;
use crate::watch::EngineNode;

/// Functions whose result depends on their operands alone.
fn is_pure(name: &str) -> bool {
    name.starts_with("Ease")
        || matches!(
            name,
            "Abs"
                | "Add"
                | "And"
                | "Arccos"
                | "Arcsin"
                | "Arctan"
                | "Arctan2"
                | "Ceil"
                | "Clamp"
                | "Cos"
                | "Cosh"
                | "Degree"
                | "Divide"
                | "Equal"
                | "Execute"
                | "Execute0"
                | "Floor"
                | "Frac"
                | "Greater"
                | "GreaterOr"
                | "If"
                | "Judge"
                | "JudgeSimple"
                | "Lerp"
                | "LerpClamped"
                | "Less"
                | "LessOr"
                | "Log"
                | "Max"
                | "Min"
                | "Mod"
                | "Multiply"
                | "Negate"
                | "Not"
                | "NotEqual"
                | "Or"
                | "Power"
                | "Radian"
                | "Rem"
                | "Remap"
                | "RemapClamped"
                | "Round"
                | "Sign"
                | "Sin"
                | "Sinh"
                | "Subtract"
                | "Tan"
                | "Tanh"
                | "Trunc"
                | "Unlerp"
                | "UnlerpClamped"
        )
}

fn argument_indices(node: &EngineNode) -> impl Iterator<Item = Option<usize>> + '_ {
    node.args
        .iter()
        .map(|arg| arg.as_u64().and_then(|index| usize::try_from(index).ok()))
}

/// Nodes examined before an expression is treated as not constant.
const MAX_CONSTANT_NODES: usize = 4096;

/// Whether the node is a value, or a pure function whose arguments are all constant.
pub(super) fn is_constant_expression(nodes: &[EngineNode], index: usize) -> bool {
    let mut stack = vec![index];
    let mut examined = 0;
    while let Some(index) = stack.pop() {
        examined += 1;
        let Some(node) = nodes.get(index) else {
            return false;
        };
        if node.value.is_some() {
            continue;
        }
        if examined > MAX_CONSTANT_NODES || !node.func.as_deref().is_some_and(is_pure) {
            return false;
        }
        for argument in argument_indices(node) {
            let Some(argument) = argument else {
                return false;
            };
            stack.push(argument);
        }
    }
    true
}

/// Replace every constant expression that evaluates to zero with the literal 0,
/// for the backends that work from the graph alone.
pub fn normalize_constant_zeros(nodes: &mut [EngineNode]) {
    for index in 0..nodes.len() {
        if nodes[index].value.is_some() || !is_constant_expression(nodes, index) {
            continue;
        }
        if WatchVm::new(nodes)
            .execute(index)
            .is_ok_and(|value| value == 0.0)
        {
            let node = &mut nodes[index];
            node.func = None;
            node.args.clear();
            node.value = Some(serde_json::Value::from(0.0));
        }
    }
}
