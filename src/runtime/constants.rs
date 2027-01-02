//! Load-time rule for constant zeros (Sonolus 1.1.5): a constant equal to zero is
//! +0.0, including the result of a pure function of constants. Literals are
//! handled where they are read; this pass replaces the constant expressions that
//! would otherwise produce -0.0.

use super::{operand_count, WatchVm};
use crate::watch::EngineNode;
use crate::watch_memory_address::watch_block;

/// The engine ROM block: read-only, and unknown until a level is loaded.
const ROM_BLOCK: i64 = 3000;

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

/// The address operands of a read or compound write, which 1.1.5 treats as a
/// constant when they are all constant and name no block or the engine ROM.
fn address_operands(name: &str) -> Option<usize> {
    match name {
        "Get" => Some(2),
        "GetPointed" => Some(3),
        "GetShifted" => Some(4),
        _ => match name.strip_prefix("Set")? {
            "" | "Shifted" | "Pointed" => None,
            rest if rest.ends_with("Shifted") => Some(5),
            rest if rest.ends_with("Pointed") => Some(4),
            _ => Some(3),
        },
    }
}

/// The block a literal first operand names: `None` when it is not a literal.
fn literal_block(nodes: &[EngineNode], node: &EngineNode) -> Option<Option<i64>> {
    let first = usize::try_from(node.args.first()?.as_u64()?).ok()?;
    let value = nodes.get(first)?.value.as_ref()?.as_f64()?;
    Some(watch_block(f64::from(value as f32)))
}

fn argument_indices(node: &EngineNode) -> impl Iterator<Item = Option<usize>> + '_ {
    node.args
        .iter()
        .map(|arg| arg.as_u64().and_then(|index| usize::try_from(index).ok()))
}

/// Nodes examined before an expression is treated as not constant.
const MAX_CONSTANT_NODES: usize = 4096;

/// What a constant expression depends on.
#[derive(Clone, Copy, PartialEq)]
enum Constant {
    Operands,
    /// It reads the engine ROM, so its value is only known at run time.
    Rom,
}

fn constant_kind(nodes: &[EngineNode], index: usize) -> Option<Constant> {
    let mut stack = vec![index];
    let mut examined = 0;
    let mut kind = Constant::Operands;
    while let Some(index) = stack.pop() {
        examined += 1;
        let node = nodes.get(index)?;
        if node.value.is_some() {
            continue;
        }
        if examined > MAX_CONSTANT_NODES {
            return None;
        }
        let name = node.func.as_deref()?;
        let operands = if is_pure(name) {
            operand_count(name, node.args.len())
        } else {
            match (address_operands(name), literal_block(nodes, node)) {
                (Some(operands), Some(None)) => operands,
                (Some(operands), Some(Some(ROM_BLOCK))) => {
                    kind = Constant::Rom;
                    operands
                }
                _ => return None,
            }
        };
        for argument in argument_indices(node).take(operands) {
            stack.push(argument?);
        }
    }
    Some(kind)
}

/// Whether the node is a value, or an expression 1.1.5 treats as a constant.
pub(super) fn is_constant_expression(nodes: &[EngineNode], index: usize) -> bool {
    constant_kind(nodes, index).is_some()
}

/// Whether surplus operands of this call may run: 1.1.5 replaces a call that
/// constants show to do nothing by all of its operands. Only the interpreter
/// decides it, since it depends on the callback and the loaded resources.
pub fn surplus_may_run(nodes: &[EngineNode], index: usize) -> bool {
    let Some(node) = nodes.get(index) else {
        return false;
    };
    node.func.as_deref().is_some_and(|name| {
        matches!(
            name,
            "Break"
                | "Play"
                | "PlayLoopedScheduled"
                | "PlayScheduled"
                | "Set"
                | "SetPointed"
                | "SetShifted"
                | "SpawnParticleEffect"
                | "Draw"
                | "DrawCurvedB"
                | "DrawCurvedT"
                | "DrawCurvedL"
                | "DrawCurvedR"
                | "DrawCurvedBT"
                | "DrawCurvedLR"
        ) && operand_count(name, node.args.len()) < node.args.len()
            && argument_indices(node)
                .next()
                .flatten()
                .is_some_and(|first| is_constant_expression(nodes, first))
    })
}

/// Replace every constant expression that evaluates to zero with the literal 0,
/// for the backends that work from the graph alone. An expression over the engine
/// ROM has no value yet; adding +0.0 to it turns a -0.0 result into +0.0.
pub fn normalize_constant_zeros(nodes: &mut Vec<EngineNode>) {
    for index in 0..nodes.len() {
        if nodes[index].value.is_some() {
            continue;
        }
        match constant_kind(nodes, index) {
            None => {}
            Some(Constant::Operands) => {
                if WatchVm::new(nodes)
                    .execute(index)
                    .is_ok_and(|value| value == 0.0)
                {
                    nodes[index] = literal_zero();
                }
            }
            // A bare read keeps its shape; only arithmetic can produce -0.0 here.
            Some(Constant::Rom) if nodes[index].func.as_deref().is_some_and(is_pure) => {
                let inner = nodes.len();
                nodes.push(nodes[index].clone());
                nodes.push(literal_zero());
                let node = &mut nodes[index];
                node.func = Some("Add".to_owned());
                node.args = vec![inner.into(), (inner + 1).into()];
            }
            Some(Constant::Rom) => {}
        }
    }
}

fn literal_zero() -> EngineNode {
    EngineNode {
        func: None,
        args: Vec::new(),
        value: Some(serde_json::Value::from(0.0)),
        extra: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_constant_expression_over_rom_keeps_its_read_and_drops_a_negative_zero() {
        let mut nodes: Vec<EngineNode> = serde_json::from_str(
            r#"[{"value":3000},{"value":0},{"func":"Get","args":[0,1]},{"func":"Negate","args":[2]}]"#,
        )
        .unwrap();
        normalize_constant_zeros(&mut nodes);
        assert_eq!(nodes[3].func.as_deref(), Some("Add"));
        // An unloaded ROM reads 0, so the expression is zero here.
        let value = WatchVm::new(&nodes).execute(3).unwrap();
        assert_eq!(value.to_bits(), 0.0_f64.to_bits());
        assert_eq!(nodes[2].func.as_deref(), Some("Get"));
    }
}
