use super::*;

#[derive(Debug)]
pub(super) struct CompileUnit {
    pub(super) root: usize,
    pub(super) expression: String,
    pub(super) cut_nodes: Vec<usize>,
    pub(super) cut_depths: Vec<usize>,
    pub(super) metrics: RegionMetrics,
    pub(super) function_counts: Vec<(u8, u64)>,
    pub(super) function_dispatch_count: u64,
    pub(super) compiled_nodes: Vec<usize>,
}

pub(super) fn is_numeric(node: &EngineNode) -> bool {
    node.value
        .as_ref()
        .and_then(serde_json::Value::as_f64)
        .is_some()
}

pub(super) fn child_indices(node: &EngineNode, owner: usize) -> Result<Vec<usize>> {
    node.args
        .iter()
        .map(|arg| {
            arg.as_u64()
                .map(|value| value as usize)
                .with_context(|| format!("invalid child index in Watch node {owner}"))
        })
        .collect()
}

pub(super) fn used_children(name: &str, children: &[usize]) -> Result<Vec<usize>> {
    let count = match name {
        "Add" | "Multiply" | "Mod" | "Rem" | "Subtract" | "Divide" | "Power" => {
            if children.is_empty() {
                bail!("{name} requires at least one argument");
            }
            children.len()
        }
        "Equal" | "NotEqual" | "Greater" | "GreaterOr" | "Less" | "LessOr" => {
            if children.len() < 2 {
                bail!("{name} requires at least two arguments");
            }
            2
        }
        "Arctan2" | "Min" | "Max" => {
            if children.len() != 2 {
                bail!("{name} requires exactly two arguments");
            }
            2
        }
        "Clamp" | "Unlerp" | "UnlerpClamped" => {
            if children.len() != 3 {
                bail!("{name} requires exactly three arguments for native compilation");
            }
            3
        }
        "Lerp" | "LerpClamped" => {
            if children.len() != 3 {
                bail!("{name} requires exactly three arguments for native compilation");
            }
            3
        }
        "Remap" | "RemapClamped" => {
            if children.len() != 5 {
                bail!("{name} requires exactly five arguments for native compilation");
            }
            5
        }
        "Abs" | "Arctan" | "Ceil" | "Cos" | "Floor" | "Log" | "Negate" | "Not" | "Round"
        | "Sin" | "Trunc" | "Frac" | "Sign" | "Radian" | "Degree" | "Arcsin" | "Arccos" | "Tan"
        | "Cosh" | "Sinh" | "Tanh" => {
            if children.is_empty() {
                bail!("{name} requires an argument");
            }
            1
        }
        _ if ease_parts(name).is_some() => {
            if children.len() != 1 {
                bail!("{name} requires exactly one argument");
            }
            1
        }
        _ => bail!("{name} is not a Sono-GCC pure scalar operation"),
    };
    Ok(children[..count].to_vec())
}

// These nodes stay in WatchVm. Their scalar results cross the same ordered
// input boundary as Get values, so native parents can use authoritative
// runtime, control-flow, memory, and effect results without reimplementing
// those operations in the generated DLL.
pub(super) const VM_CUT_FUNCTIONS: &[&str] = &[
    "And",
    "BeatToBPM",
    "BeatToStartingBeat",
    "BeatToStartingTime",
    "BeatToTime",
    "Block",
    "Break",
    "Copy",
    "DebugLog",
    "DebugPause",
    "DecrementPost",
    "DecrementPostPointed",
    "DecrementPostShifted",
    "DecrementPre",
    "DecrementPrePointed",
    "DecrementPreShifted",
    "DestroyParticleEffect",
    "DoWhile",
    "Draw",
    "Execute",
    "Execute0",
    "Get",
    "GetPointed",
    "GetShifted",
    "HasEffectClip",
    "HasParticleEffect",
    "HasSkinSprite",
    "If",
    "IncrementPost",
    "IncrementPostPointed",
    "IncrementPostShifted",
    "IncrementPre",
    "IncrementPrePointed",
    "IncrementPreShifted",
    "JumpLoop",
    "MoveParticleEffect",
    "Or",
    "Play",
    "PlayLooped",
    "PlayLoopedScheduled",
    "PlayScheduled",
    "Set",
    "SetAdd",
    "SetAddPointed",
    "SetAddShifted",
    "SetDivide",
    "SetDividePointed",
    "SetDivideShifted",
    "SetMod",
    "SetModPointed",
    "SetModShifted",
    "SetMultiply",
    "SetMultiplyPointed",
    "SetMultiplyShifted",
    "SetPointed",
    "SetPower",
    "SetPowerPointed",
    "SetPowerShifted",
    "SetRem",
    "SetRemPointed",
    "SetRemShifted",
    "SetShifted",
    "SetSubtract",
    "SetSubtractPointed",
    "SetSubtractShifted",
    "Spawn",
    "SpawnParticleEffect",
    "StopLooped",
    "StopLoopedScheduled",
    "StreamGetNextKey",
    "StreamGetPreviousKey",
    "StreamGetValue",
    "StreamHas",
    "Switch",
    "SwitchInteger",
    "SwitchIntegerWithDefault",
    "SwitchWithDefault",
    "TimeToScaledTime",
    "TimeToStartingScaledTime",
    "TimeToStartingTime",
    "TimeToTimeScale",
    "While",
];

pub(super) fn is_vm_cut_function(name: &str) -> bool {
    VM_CUT_FUNCTIONS.contains(&name)
}

pub(super) fn ease_parts(name: &str) -> Option<(&'static str, &'static str)> {
    let suffix = name.strip_prefix("Ease")?;
    let (direction, family) =
        ["InOut", "OutIn", "In", "Out"]
            .into_iter()
            .find_map(|direction| {
                suffix
                    .strip_prefix(direction)
                    .map(|family| (direction, family))
            })?;
    let family = match family {
        "Sine" => "Sine",
        "Quad" => "Quad",
        "Cubic" => "Cubic",
        "Quart" => "Quart",
        "Quint" => "Quint",
        "Expo" => "Expo",
        "Circ" => "Circ",
        "Back" => "Back",
        "Elastic" => "Elastic",
        _ => return None,
    };
    Some((direction, family))
}

pub(super) fn eligible_operation_count(nodes: &[EngineNode]) -> u64 {
    let mut states = vec![0; nodes.len()];
    nodes
        .iter()
        .enumerate()
        .filter(|(index, node)| {
            !is_numeric(node)
                && node
                    .func
                    .as_deref()
                    .is_some_and(|name| !is_vm_cut_function(name))
                && eligible(nodes, *index, &mut states, 0)
        })
        .count() as u64
}

#[derive(Clone, Copy)]
struct StaticVmMetrics {
    evaluations: usize,
    max_depth: usize,
}

fn static_vm_metrics(
    nodes: &[EngineNode],
    index: usize,
    active: &mut HashSet<usize>,
    depth: usize,
) -> Option<StaticVmMetrics> {
    if depth >= MAX_REGION_DEPTH || !active.insert(index) {
        return None;
    }
    let node = nodes.get(index)?;
    let result = if is_numeric(node) {
        Some(StaticVmMetrics {
            evaluations: 1,
            max_depth: depth,
        })
    } else {
        let name = node.func.as_deref()?;
        let all = child_indices(node, index).ok()?;
        let children = used_children(name, &all)
            .or_else(|_| {
                is_vm_cut_function(name)
                    .then_some(all)
                    .ok_or_else(|| anyhow::anyhow!("not a native node or VM cut"))
            })
            .ok()?;
        let mut evaluations = 1usize;
        let mut max_depth = depth;
        for child in children {
            let metrics = static_vm_metrics(nodes, child, active, depth + 1)?;
            evaluations = evaluations.checked_add(metrics.evaluations)?;
            max_depth = max_depth.max(metrics.max_depth);
            if evaluations > MAX_REGION_EVALUATIONS {
                active.remove(&index);
                return None;
            }
        }
        Some(StaticVmMetrics {
            evaluations,
            max_depth,
        })
    };
    active.remove(&index);
    result
}

fn vm_cut_metrics(
    nodes: &[EngineNode],
    index: usize,
    node: &EngineNode,
) -> Option<StaticVmMetrics> {
    if !node.func.as_deref().is_some_and(is_vm_cut_function) || nodes.get(index).is_none() {
        return None;
    }
    static_vm_metrics(nodes, index, &mut HashSet::new(), 0)
}

pub(super) fn is_vm_cut(nodes: &[EngineNode], index: usize, node: &EngineNode) -> bool {
    vm_cut_metrics(nodes, index, node).is_some()
}

pub(super) fn eligible(
    nodes: &[EngineNode],
    index: usize,
    states: &mut [u8],
    depth: usize,
) -> bool {
    if depth >= MAX_REGION_DEPTH {
        return false;
    }
    let Some(node) = nodes.get(index) else {
        return false;
    };
    if is_numeric(node) {
        return true;
    }
    if is_vm_cut(nodes, index, node) {
        return true;
    }
    match states[index] {
        1 => return false,
        2 => return true,
        3 => return false,
        _ => {}
    }
    states[index] = 1;
    let result = node
        .func
        .as_deref()
        .and_then(|name| {
            let children = child_indices(node, index).ok()?;
            let used = used_children(name, &children).ok()?;
            Some(
                used.into_iter()
                    .all(|child| eligible(nodes, child, states, depth + 1)),
            )
        })
        .unwrap_or(false);
    states[index] = if result { 2 } else { 3 };
    result
}

struct Codegen<'a> {
    nodes: &'a [EngineNode],
    active: HashSet<usize>,
    cut_nodes: Vec<usize>,
    cut_depths: Vec<usize>,
    evaluations: usize,
    compiled_evaluations: usize,
    max_depth: usize,
    function_counts: BTreeMap<String, u64>,
    compiled_nodes: HashSet<usize>,
}

impl<'a> Codegen<'a> {
    fn expression(&mut self, index: usize, function_depth: usize) -> Result<String> {
        self.evaluations += 1;
        self.max_depth = self.max_depth.max(function_depth);
        if self.evaluations > MAX_REGION_EVALUATIONS {
            bail!("pure region exceeds {MAX_REGION_EVALUATIONS} VM evaluations");
        }
        let node = self
            .nodes
            .get(index)
            .with_context(|| format!("Watch node index {index} is out of bounds"))?;
        if let Some(value) = node.value.as_ref().and_then(serde_json::Value::as_f64) {
            self.compiled_evaluations += 1;
            return Ok(format!(
                "watch_single(f64::from_bits(0x{:016x}))",
                value.to_bits()
            ));
        }
        if is_vm_cut(self.nodes, index, node) {
            // The operation, including any effect or lazy control behavior,
            // remains in WatchVm. Only its scalar result crosses the native
            // boundary, in VM argument-evaluation order.
            let metrics = vm_cut_metrics(self.nodes, index, node)
                .context("safe WatchVm cut lost its static evaluation metrics")?;
            self.evaluations = self
                .evaluations
                .saturating_add(metrics.evaluations.saturating_sub(1));
            if self.evaluations > MAX_REGION_EVALUATIONS {
                bail!("pure region exceeds {MAX_REGION_EVALUATIONS} VM evaluations");
            }
            let cut_depth = function_depth.saturating_add(metrics.max_depth);
            if cut_depth >= MAX_REGION_DEPTH {
                bail!("pure region exceeds the safe native nesting depth");
            }
            self.max_depth = self.max_depth.max(cut_depth);
            let slot = self.cut_nodes.len();
            self.cut_nodes.push(index);
            self.cut_depths.push(function_depth);
            return Ok(format!("watch_single(inputs[{slot}])"));
        }
        if !self.active.insert(index) {
            bail!("cyclic Watch graph at node {index}");
        }
        let result = (|| {
            let name = node
                .func
                .as_deref()
                .with_context(|| format!("Watch node {index} has no numeric value or function"))?;
            if function_depth >= MAX_REGION_DEPTH {
                bail!("pure region exceeds the safe native nesting depth");
            }
            self.max_depth = self.max_depth.max(function_depth);
            self.compiled_evaluations += 1;
            *self.function_counts.entry(name.to_owned()).or_default() += 1;
            self.compiled_nodes.insert(index);
            let children = child_indices(node, index)?;
            let used = used_children(name, &children)?;
            let values = used
                .iter()
                .map(|child| self.expression(*child, function_depth + 1))
                .collect::<Result<Vec<_>>>()?;
            self.apply(name, &values)
                .map(|expression| format!("watch_single({expression})"))
                .with_context(|| format!("compiling Watch function {name} at node {index}"))
        })();
        self.active.remove(&index);
        result
    }

    fn apply(&self, name: &str, args: &[String]) -> Result<String> {
        apply_pure_op(name, args)
    }
}

pub(super) fn apply_pure_op(name: &str, args: &[String]) -> Result<String> {
    let fold = |initial: Option<&str>, operator: &str| -> Result<String> {
        let first = args
            .first()
            .context("variadic operation requires an argument")?;
        let mut result =
            initial.map_or_else(|| first.clone(), |start| format!("({start} + {first})"));
        for value in &args[1..] {
            result = match operator {
                "+" | "*" | "-" | "/" | "%" => {
                    format!("watch_single({result} {operator} {value})")
                }
                "powf" => format!("watch_single(({result}).powf({value}))"),
                "min" | "max" => {
                    format!("watch_single(({result}).{operator}({value}))")
                }
                _ => unreachable!(),
            };
        }
        Ok(result)
    };
    match name {
            "Add" => fold(None, "+"),
            "Multiply" => {
                let mut result = args
                    .first()
                    .context("variadic operation requires an argument")?
                    .clone();
                for value in &args[1..] {
                    result = format!("watch_single({result} * {value})");
                }
                Ok(result)
            }
            "Min" => Ok(format!("({}).min({})", args[0], args[1])),
            "Max" => Ok(format!("({}).max({})", args[0], args[1])),
            "Mod" => {
                let mut result = format!("watch_single({})", args[0]);
                for value in &args[1..] {
                    result = format!(
                        "{{ let lhs = ({result}) as f32; let rhs = (watch_single({value})) as f32; watch_single(f64::from(((lhs % rhs) + rhs) % rhs)) }}"
                    );
                }
                Ok(result)
            }
            "Rem" => fold(None, "%"),
            "Subtract" => fold(None, "-"),
            "Divide" => fold(None, "/"),
            "Power" => fold(None, "powf"),
            "Equal" | "NotEqual" | "Greater" | "GreaterOr" | "Less" | "LessOr" => {
                let operator = match name {
                    "Equal" => "==",
                    "NotEqual" => "!=",
                    "Greater" => ">",
                    "GreaterOr" => ">=",
                    "Less" => "<",
                    "LessOr" => "<=",
                    _ => unreachable!(),
                };
                Ok(format!(
                    "if {} {operator} {} {{ 1.0_f64 }} else {{ 0.0_f64 }}",
                    args[0], args[1]
                ))
            }
            "Arctan2" => Ok(format!("({}).atan2({})", args[0], args[1])),
            "Abs" => Ok(format!("({}).abs()", args[0])),
            "Arctan" => Ok(format!("({}).atan()", args[0])),
            "Ceil" => Ok(format!("({}).ceil()", args[0])),
            "Cos" => Ok(format!("({}).cos()", args[0])),
            "Floor" => Ok(format!("({}).floor()", args[0])),
            "Log" => Ok(format!("({}).ln()", args[0])),
            "Negate" => Ok(format!("-({})", args[0])),
            "Not" => Ok(format!(
                "if ({}) == 0.0 {{ 1.0_f64 }} else {{ 0.0_f64 }}",
                args[0]
            )),
            "Round" => Ok(format!("({}).round()", args[0])),
            "Sin" => Ok(format!("({}).sin()", args[0])),
            "Trunc" => Ok(format!("({}).trunc()", args[0])),
            // Sonolus 1.1.5 Frac is x - floor(x); Sign is (x > 0) - (x < 0).
            "Frac" => Ok(format!(
                "{{ let value = {}; value - value.floor() }}",
                args[0]
            )),
            "Sign" => Ok(format!(
                "{{ let value = {}; if value > 0.0 {{ 1.0_f64 }} else if value < 0.0 {{ -1.0_f64 }} else {{ 0.0_f64 }} }}",
                args[0]
            )),
            "Radian" => Ok(format!("({}).to_radians()", args[0])),
            "Degree" => Ok(format!("({}).to_degrees()", args[0])),
            "Arcsin" => Ok(format!("({}).asin()", args[0])),
            "Arccos" => Ok(format!("({}).acos()", args[0])),
            "Tan" => Ok(format!("({}).tan()", args[0])),
            "Cosh" => Ok(format!("({}).cosh()", args[0])),
            "Sinh" => Ok(format!("({}).sinh()", args[0])),
            "Tanh" => Ok(format!("({}).tanh()", args[0])),
            "Clamp" => Ok(format!(
                "{{ let x = {}; let a = {}; let b = {}; if x < a {{ a }} else if x > b {{ b }} else {{ x }} }}",
                args[0], args[1], args[2]
            )),
            "Lerp" | "LerpClamped" => Ok(format!(
                "{{ let x = {}; let a = {}; let mut t = {}; {} let delta = watch_single(a - x); let scaled = watch_single(delta * t); watch_single(x + scaled) }}",
                args[0],
                args[1],
                args[2],
                if name == "LerpClamped" {
                    "t = t.clamp(0.0, 1.0);"
                } else {
                    ""
                },
            )),
            "Unlerp" | "UnlerpClamped" => Ok(format!(
                "{{ let min = {}; let max = {}; let value = {}; let numerator = watch_single(value - min); let denominator = watch_single(max - min); let t = watch_single(numerator / denominator); {} }}",
                args[0],
                args[1],
                args[2],
                if name == "UnlerpClamped" {
                    "t.clamp(0.0, 1.0)"
                } else {
                    "t"
                }
            )),
            "Remap" | "RemapClamped" => Ok(format!(
                "{{ let from_min = {}; let from_max = {}; let to_min = {}; let to_max = {}; let value = {}; let numerator = watch_single(value - from_min); let denominator = watch_single(from_max - from_min); let t = watch_single(numerator / denominator); let t = {}; let delta = watch_single(to_max - to_min); watch_single(to_min + watch_single(delta * t)) }}",
                args[0],
                args[1],
                args[2],
                args[3],
                args[4],
                if name == "RemapClamped" {
                    "t.clamp(0.0, 1.0)"
                } else {
                    "t"
                }
            )),
            _ if ease_parts(name).is_some() => ease_expression(name, &args[0])
                .context("building native easing expression"),
            _ => bail!("{name} is not a Sono-GCC pure scalar operation"),
        }
}

fn ease_expression(name: &str, value: &str) -> Option<String> {
    let (direction, family) = ease_parts(name)?;
    let input = "x";
    let ease_in = match family {
        "Sine" => format!("1.0 - ({input} * std::f64::consts::FRAC_PI_2).cos()"),
        "Quad" => format!("{input} * {input}"),
        "Cubic" => format!("{input} * {input} * {input}"),
        "Quart" => format!("{input} * {input} * {input} * {input}"),
        "Quint" => format!("{input} * {input} * {input} * {input} * {input}"),
        "Expo" => format!("if {input} == 0.0 {{ 0.0 }} else {{ (10.0 * {input} - 10.0).exp2() }}"),
        "Circ" => format!("1.0 - (1.0 - {input} * {input}).sqrt()"),
        "Back" => format!("{{ const C1: f64 = 1.70158; const C3: f64 = C1 + 1.0; C3 * {input} * {input} * {input} - C1 * {input} * {input} }}"),
        "Elastic" => format!("if {input} == 0.0 {{ 0.0 }} else if {input} == 1.0 {{ 1.0 }} else {{ -(10.0 * {input} - 10.0).exp2() * (({input} * 10.0 - 10.75) * (2.0 * std::f64::consts::PI / 3.0)).sin() }}"),
        _ => return None,
    };
    let ease_out = match family {
        "Sine" => format!("({input} * std::f64::consts::FRAC_PI_2).sin()"),
        "Quad" => format!("1.0 - (1.0 - {input}) * (1.0 - {input})"),
        "Cubic" => format!("{{ let t = 1.0 - {input}; 1.0 - t * t * t }}"),
        "Quart" => format!("{{ let t = 1.0 - {input}; 1.0 - t * t * t * t }}"),
        "Quint" => format!("{{ let t = 1.0 - {input}; 1.0 - t * t * t * t * t }}"),
        "Expo" => format!("if {input} == 1.0 {{ 1.0 }} else {{ -((-10.0 * {input}) * std::f64::consts::LN_2).exp_m1() }}"),
        "Circ" => format!("(1.0 - ({input} - 1.0) * ({input} - 1.0)).sqrt()"),
        "Back" => format!("{{ const C1: f64 = 1.70158; const C3: f64 = C1 + 1.0; let t = {input} - 1.0; 1.0 + C3 * t * t * t + C1 * t * t }}"),
        "Elastic" => format!("if {input} == 0.0 {{ 0.0 }} else if {input} == 1.0 {{ 1.0 }} else {{ (-10.0 * {input}).exp2() * (({input} * 10.0 - 0.75) * (2.0 * std::f64::consts::PI / 3.0)).sin() + 1.0 }}"),
        _ => return None,
    };
    let direction = match direction {
        "In" => "ease_in(value)".to_owned(),
        "Out" => "ease_out(value)".to_owned(),
        "InOut" => match family {
            "Back" => "{ const C1: f64 = 1.70158; let c2 = C1 * 1.525; if value < 0.5 { let doubled = 2.0 * value; doubled * doubled * ((c2 + 1.0) * doubled - c2) / 2.0 } else { let shifted = 2.0 * value - 2.0; (shifted * shifted * ((c2 + 1.0) * shifted + c2) + 2.0) / 2.0 } }".to_owned(),
            "Elastic" => "if value == 0.0 { 0.0 } else if value == 1.0 { 1.0 } else { let c5 = 2.0 * std::f64::consts::PI / 4.5; if value < 0.5 { -((20.0 * value - 10.0).exp2() * ((20.0 * value - 11.125) * c5).sin()) / 2.0 } else { (((-20.0 * value + 10.0).exp2()) * ((20.0 * value - 11.125) * c5).sin()) / 2.0 + 1.0 } }".to_owned(),
            _ => "if value < 0.5 { ease_in(value * 2.0) / 2.0 } else { ease_out(value * 2.0 - 1.0) / 2.0 + 0.5 }".to_owned(),
        },
        "OutIn" => "if value < 0.5 { ease_out(value * 2.0) / 2.0 } else { ease_in(value * 2.0 - 1.0) / 2.0 + 0.5 }".to_owned(),
        _ => return None,
    };
    Some(format!(
        "{{ let value = {value}; let ease_in = |x: f64| -> f64 {{ {ease_in} }}; let ease_out = |x: f64| -> f64 {{ {ease_out} }}; {direction} }}"
    ))
}

pub(super) fn compile_units(nodes: &[EngineNode]) -> Result<Vec<CompileUnit>> {
    let mut states = vec![0; nodes.len()];
    let candidates = (0..nodes.len())
        .map(|index| eligible(nodes, index, &mut states, 0))
        .collect::<Vec<_>>();
    let mut covered = vec![false; nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        if !candidates[index] || is_numeric(node) || is_vm_cut(nodes, index, node) {
            continue;
        }
        let Some(name) = node.func.as_deref() else {
            continue;
        };
        let children = child_indices(node, index)?;
        for child in used_children(name, &children)? {
            if candidates.get(child).copied().unwrap_or(false)
                && !is_numeric(&nodes[child])
                && !is_vm_cut(nodes, child, &nodes[child])
            {
                covered[child] = true;
            }
        }
    }
    let roots = (0..nodes.len())
        .filter(|&index| {
            candidates[index]
                && !covered[index]
                && !is_numeric(&nodes[index])
                && !is_vm_cut(nodes, index, &nodes[index])
        })
        .collect::<Vec<_>>();
    let units: Vec<CompileUnit> = roots
        .into_iter()
        .filter_map(|root| compile_unit(nodes, root))
        .collect();
    Ok(units)
}

pub(super) fn dispatchable_units(units: Vec<CompileUnit>) -> Vec<CompileUnit> {
    units
        .into_iter()
        .filter(|unit| unit.compiled_nodes.len() >= MIN_NATIVE_REGION_NODES)
        .collect()
}

fn compile_unit(nodes: &[EngineNode], root: usize) -> Option<CompileUnit> {
    let mut codegen = Codegen {
        nodes,
        active: HashSet::new(),
        cut_nodes: Vec::new(),
        cut_depths: Vec::new(),
        evaluations: 0,
        compiled_evaluations: 0,
        max_depth: 0,
        function_counts: BTreeMap::new(),
        compiled_nodes: HashSet::new(),
    };
    let Ok(expression) = codegen.expression(root, 0) else {
        return None;
    };
    if codegen.evaluations > MAX_REGION_EVALUATIONS || codegen.max_depth >= MAX_REGION_DEPTH {
        return None;
    }
    let mut compiled_nodes = codegen.compiled_nodes.into_iter().collect::<Vec<_>>();
    compiled_nodes.sort_unstable();
    let function_dispatch_count = codegen.function_counts.values().sum();
    let function_counts = compact_function_counts(&codegen.function_counts);
    Some(CompileUnit {
        root,
        expression,
        cut_nodes: codegen.cut_nodes,
        cut_depths: codegen.cut_depths,
        metrics: RegionMetrics {
            evaluations: codegen.evaluations,
            compiled_evaluations: codegen.compiled_evaluations,
            max_depth: codegen.max_depth,
        },
        function_counts,
        function_dispatch_count,
        compiled_nodes,
    })
}

#[cfg(windows)]
pub(super) struct NativeLibrary {
    handle: usize,
    pub(super) directory: std::path::PathBuf,
    pub(super) library_path: std::path::PathBuf,
    remove_directory: bool,
}

#[cfg(windows)]
impl Drop for NativeLibrary {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.handle as *mut std::ffi::c_void) };
        if self.remove_directory {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(filename: *const u16) -> *mut std::ffi::c_void;
    fn GetProcAddress(
        module: *mut std::ffi::c_void,
        name: *const std::ffi::c_char,
    ) -> *mut std::ffi::c_void;
    fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
    fn OpenProcess(access: u32, inherit_handle: i32, process_id: u32) -> *mut std::ffi::c_void;
    fn GetExitCodeProcess(process: *mut std::ffi::c_void, exit_code: *mut u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

/// Directory prefix for per-compile Sono-GCC libraries; the name is
/// `sono-renderer-gcc-<process id>-<sequence>`.
#[cfg(windows)]
const GCC_DIRECTORY_PREFIX: &str = "sono-renderer-gcc-";

/// Parses the owning process id from a Sono-GCC library directory name.
#[cfg(windows)]
pub(super) fn gcc_directory_owner(name: &str) -> Option<u32> {
    let rest = name.strip_prefix(GCC_DIRECTORY_PREFIX)?;
    let (pid, sequence) = rest.split_once('-')?;
    if pid.is_empty() || sequence.is_empty() {
        return None;
    }
    if !sequence.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    pid.parse::<u32>().ok()
}

/// Reports whether a process is still running. Unknown answers count as running.
#[cfg(windows)]
fn process_is_running(process_id: u32) -> bool {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if handle.is_null() {
        // Access denied means the process exists but cannot be queried.
        return std::io::Error::last_os_error().raw_os_error() == Some(5);
    }
    let mut exit_code = 0u32;
    let known = unsafe { GetExitCodeProcess(handle, &mut exit_code) } != 0;
    unsafe { CloseHandle(handle) };
    !known || exit_code == STILL_ACTIVE
}

/// Removes Sono-GCC library directories whose owning process has exited.
///
/// A loaded DLL keeps its directory locked, and a process that exits without
/// unloading the library never runs `NativeLibrary::drop`, so its directory is
/// left behind. Only directories with the exact `sono-renderer-gcc-<pid>-<n>`
/// name whose recorded process is not running are removed. The current process
/// and any process that still runs are never touched.
#[cfg(windows)]
pub(super) fn sweep_abandoned_directories(base: &std::path::Path) -> usize {
    let Ok(entries) = std::fs::read_dir(base) else {
        return 0;
    };
    let current = std::process::id();
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(owner) = gcc_directory_owner(name) else {
            continue;
        };
        let path = entry.path();
        if owner == current || process_is_running(owner) {
            continue;
        }
        let is_plain_directory = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
        if is_plain_directory && std::fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(windows)]
pub(super) fn compile_windows(
    nodes: &[EngineNode],
    started: Instant,
) -> Result<(SonoGccProgram, Duration, Duration, Duration)> {
    use std::{
        process::Command,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    let region_codegen_started = Instant::now();
    let (units, source) = compile_source(nodes)?;
    let region_codegen = region_codegen_started.elapsed();

    static SWEEP_ONCE: std::sync::Once = std::sync::Once::new();
    SWEEP_ONCE.call_once(|| {
        sweep_abandoned_directories(&std::env::temp_dir());
    });
    let directory = std::env::temp_dir().join(format!(
        "{}{}-{}",
        GCC_DIRECTORY_PREFIX,
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&directory).context("creating Sono-GCC temporary directory")?;
    let source_path = directory.join("compiled_regions.rs");
    let library_path = directory.join("compiled_regions.dll");
    std::fs::write(&source_path, source).context("writing generated Sono-GCC source")?;
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let rustc_started = Instant::now();
    let output = crate::export_control::hide_child_window(&mut Command::new(rustc))
        .arg("--edition=2021")
        .arg("--crate-type=cdylib")
        .arg("-Copt-level=3")
        .arg("-Ccodegen-units=16")
        .arg("-Awarnings")
        .arg(&source_path)
        .arg("-o")
        .arg(&library_path)
        .output()
        .context("starting rustc for Sono-GCC regions")?;
    let rustc_compile = rustc_started.elapsed();
    if !output.status.success() {
        let _ = std::fs::remove_dir_all(&directory);
        bail!(
            "rustc failed to compile Sono-GCC regions: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let (program, _) = load_windows_library(nodes.len(), units, &library_path, &directory, true)?;
    Ok((program, started.elapsed(), region_codegen, rustc_compile))
}

/// Places one generated `pub` function in its own module and re-exports it at the root.
///
/// rustc partitions codegen units by source module, so a crate whose functions all live in
/// one module is optimised by a single LLVM unit however high `-Ccodegen-units` is set. One
/// module per function lets the requested units run in parallel. Semantics are unchanged:
/// the module only changes codegen partitioning, not the functions or their order.
#[cfg(windows)]
fn module_per_function(name: &str, function_source: &str) -> String {
    format!("mod m_{name} {{ use super::*; {function_source} }}\nuse m_{name}::{name};\n")
}

#[cfg(windows)]
pub(super) fn compile_source(nodes: &[EngineNode]) -> Result<(Vec<CompileUnit>, String)> {
    let units = dispatchable_units(compile_units(nodes)?);
    if units.is_empty() {
        bail!("no compilable Watch regions were found");
    }
    let mut source = String::from(
        "#![allow(unused_variables, unused_parens, dead_code)]\n\
         type NativeRun = unsafe extern \"C\" fn(*const f64, usize) -> f64;\n\
         #[inline(always)]\nfn watch_single(value: f64) -> f64 { f64::from(value as f32) }\n",
    );
    let mut table_entries = String::new();
    for (function_index, unit) in units.iter().enumerate() {
        let run_fn = format!(
            "pub unsafe extern \"C\" fn sono_run_{function_index}(input_ptr: *const f64, input_len: usize) -> f64 {{\n\
             if input_len != {} || (input_len != 0 && input_ptr.is_null()) {{ return f64::NAN; }}\n\
             let inputs = std::slice::from_raw_parts(input_ptr, input_len);\n\
             {}\n}}\n",
            unit.cut_nodes.len(), unit.expression
        );
        source.push_str(&module_per_function(
            &format!("sono_run_{function_index}"),
            &run_fn,
        ));
        if function_index > 0 {
            table_entries.push_str(", ");
        }
        table_entries.push_str(&format!("sono_run_{function_index}"));
        if source.len() > MAX_NATIVE_SOURCE_BYTES {
            bail!(
                "Sono-GCC source size {} bytes exceeds the {} byte safety limit",
                source.len(),
                MAX_NATIVE_SOURCE_BYTES
            );
        }
    }
    source.push_str(&format!(
        "static SONO_RUN_TABLE: [NativeRun; {}] = [{table_entries}];\n\
         #[no_mangle]\n\
         pub unsafe extern \"C\" fn sono_get_table(out_len: *mut usize) -> *const NativeRun {{\n\
         if !out_len.is_null() {{ *out_len = SONO_RUN_TABLE.len(); }}\n\
         SONO_RUN_TABLE.as_ptr()\n}}\n",
        units.len()
    ));

    // Phase 3 / ABI v5: emit whole-callback CFG functions backed by flat WatchMemView slabs.
    let mut referenced = vec![false; nodes.len()];
    for (idx, node) in nodes.iter().enumerate() {
        if let Ok(children) = child_indices(node, idx) {
            for child in children {
                if let Some(flag) = referenced.get_mut(child) {
                    *flag = true;
                }
            }
        }
    }
    fn subtree_at_least(nodes: &[EngineNode], root: usize, target: usize) -> bool {
        let mut stack = vec![root];
        let mut visited = std::collections::HashSet::new();
        while let Some(idx) = stack.pop() {
            if !visited.insert(idx) {
                continue;
            }
            if visited.len() >= target {
                return true;
            }
            if let Some(node) = nodes.get(idx) {
                if let Ok(children) = child_indices(node, idx) {
                    stack.extend(children);
                }
            }
        }
        false
    }
    const MIN_CFG_CALLBACK_NODES: usize = 8;
    let callback_roots: Vec<usize> = (0..nodes.len())
        .filter(|&idx| {
            !referenced[idx]
                && !is_numeric(&nodes[idx])
                && nodes[idx].func.is_some()
                && subtree_at_least(nodes, idx, MIN_CFG_CALLBACK_NODES)
        })
        .collect();
    if !callback_roots.is_empty()
        && source.len() < MAX_NATIVE_SOURCE_BYTES.saturating_sub(64 * 1024)
    {
        source.push_str(CFG_CALLBACK_PREAMBLE);
        let mut cb_entries = String::new();
        let mut cb_count = 0usize;
        for &root in &callback_roots {
            let fn_name = format!("sono_cb_{cb_count}");
            if let Ok(cb_src) = emit_cfg_callback_source(nodes, root, &fn_name) {
                if source.len().saturating_add(cb_src.len())
                    > MAX_NATIVE_SOURCE_BYTES.saturating_sub(16 * 1024)
                {
                    break;
                }
                source.push_str(&module_per_function(&fn_name, &cb_src));
                if cb_count > 0 {
                    cb_entries.push_str(", ");
                }
                cb_entries.push_str(&format!(
                    "NativeCallbackEntry {{ node: {root}, run: {fn_name} }}"
                ));
                cb_count += 1;
            }
        }
        if cb_count > 0 {
            source.push_str(&format!(
                "static SONO_CALLBACK_TABLE: [NativeCallbackEntry; {cb_count}] = [{cb_entries}];\n\
                 #[no_mangle]\n\
                 pub unsafe extern \"C\" fn sono_get_callback_table(out_len: *mut usize) -> *const NativeCallbackEntry {{\n\
                 if !out_len.is_null() {{ *out_len = SONO_CALLBACK_TABLE.len(); }}\n\
                 SONO_CALLBACK_TABLE.as_ptr()\n}}\n"
            ));
        }
    }
    Ok((units, source))
}

#[cfg(windows)]
pub(super) fn load_windows_library(
    graph_nodes: usize,
    units: Vec<CompileUnit>,
    library_path: &std::path::Path,
    directory: &std::path::Path,
    remove_directory: bool,
) -> Result<(SonoGccProgram, Duration)> {
    use std::{ffi::CString, os::windows::ffi::OsStrExt};

    let native_load_started = Instant::now();
    let wide_path = library_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let handle = unsafe { LoadLibraryW(wide_path.as_ptr()) };
    if handle.is_null() {
        if remove_directory {
            let _ = std::fs::remove_dir_all(directory);
        }
        bail!(
            "Windows could not load the Sono-GCC DLL at {}",
            library_path.display()
        );
    }
    type GetTableFn = unsafe extern "C" fn(*mut usize) -> *const NativeRun;
    let table_symbol = CString::new("sono_get_table")?;
    let table_address = unsafe { GetProcAddress(handle, table_symbol.as_ptr()) };
    if table_address.is_null() {
        unsafe { FreeLibrary(handle) };
        if remove_directory {
            let _ = std::fs::remove_dir_all(directory);
        }
        bail!("Sono-GCC DLL is missing {table_symbol:?}");
    }
    let get_table =
        unsafe { std::mem::transmute::<*mut std::ffi::c_void, GetTableFn>(table_address) };
    let mut table_len = 0usize;
    let table_ptr = unsafe { get_table(&mut table_len) };
    if table_ptr.is_null() || table_len != units.len() {
        unsafe { FreeLibrary(handle) };
        if remove_directory {
            let _ = std::fs::remove_dir_all(directory);
        }
        bail!(
            "Sono-GCC function table mismatch: expected {} entries, got {table_len}",
            units.len()
        );
    }
    let table = unsafe { std::slice::from_raw_parts(table_ptr, table_len) };

    let mut region_by_node = vec![u32::MAX; graph_nodes];
    let mut regions = Vec::with_capacity(units.len());
    for (function_index, unit) in units.into_iter().enumerate() {
        let Ok(region_index) = u32::try_from(regions.len()) else {
            unsafe { FreeLibrary(handle) };
            if remove_directory {
                let _ = std::fs::remove_dir_all(directory);
            }
            bail!("Sono-GCC compiled-region index exceeds its 32-bit dispatch table");
        };
        if region_index == u32::MAX || unit.root >= graph_nodes {
            unsafe { FreeLibrary(handle) };
            if remove_directory {
                let _ = std::fs::remove_dir_all(directory);
            }
            bail!("Sono-GCC compiled-region root is outside its dispatch table");
        }
        let run = table[function_index];
        regions.push(std::sync::Arc::new(CompiledRegion {
            root: unit.root,
            run,
            cut_nodes: unit.cut_nodes,
            cut_depths: unit.cut_depths,
            metrics: unit.metrics,
            function_counts: unit.function_counts,
            function_dispatch_count: unit.function_dispatch_count,
            compiled_nodes: unit.compiled_nodes,
        }));
        region_by_node[unit.root] = region_index;
    }
    let mut callback_by_node = vec![u32::MAX; graph_nodes];
    let mut callbacks = Vec::new();
    type GetCallbackTableFn = unsafe extern "C" fn(*mut usize) -> *const NativeCallbackEntry;
    if let Ok(cb_symbol) = CString::new("sono_get_callback_table") {
        let cb_address = unsafe { GetProcAddress(handle, cb_symbol.as_ptr()) };
        if !cb_address.is_null() {
            let get_cb_table = unsafe {
                std::mem::transmute::<*mut std::ffi::c_void, GetCallbackTableFn>(cb_address)
            };
            let mut cb_len = 0usize;
            let cb_ptr = unsafe { get_cb_table(&mut cb_len) };
            if !cb_ptr.is_null() && cb_len > 0 {
                let cb_entries = unsafe { std::slice::from_raw_parts(cb_ptr, cb_len) };
                for entry in cb_entries {
                    if entry.node < graph_nodes {
                        if let Ok(idx) = u32::try_from(callbacks.len()) {
                            if idx != u32::MAX {
                                callbacks.push(entry.run);
                                callback_by_node[entry.node] = idx;
                            }
                        }
                    }
                }
            }
        }
    }
    let load_time = native_load_started.elapsed();
    let program = SonoGccProgram {
        region_by_node,
        regions,
        callback_by_node,
        callbacks,
        operation_counts: std::sync::OnceLock::new(),
        native_load_time: load_time,
        _library: NativeLibrary {
            handle: handle as usize,
            directory: directory.to_path_buf(),
            library_path: library_path.to_path_buf(),
            remove_directory,
        },
        _cache_lease: None,
    };
    Ok((program, load_time))
}
