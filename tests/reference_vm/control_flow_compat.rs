//! Adversarial control-flow expectations for the Sonolus 1.1.5 Testing VM, from compatibility
//! research. Expected values are stated literally and never taken from production code.

use super::*;

/// Runs `entry` on a fresh Testing VM and returns the result bits with slot 0 of block 10000.
fn run(g: &Graph, entry: usize) -> (u64, f64) {
    let mut vm = RefVm::new(&g.nodes);
    let value = vm.execute(entry).expect("RefVm must succeed");
    let slot = vm.memory.get(&(TEMP_BLOCK, 0)).copied().unwrap_or(0.0);
    (value.to_bits(), slot)
}

fn bits(v: f64) -> u64 {
    v.to_bits()
}

/// `-0.0` computed by the graph, so that it is not a literal.
fn negative_zero(g: &mut Graph) -> usize {
    let block = g.val(10000.0);
    let unused = g.val(900.0);
    let zero = g.call("Get", &[block, unused]);
    g.call("Negate", &[zero])
}

/// Writes `value` to slot 0 of block 10000.
fn mark(g: &mut Graph, value: f64) -> usize {
    let block = g.val(10000.0);
    let slot = g.val(0.0);
    let v = g.val(value);
    g.call("Set", &[block, slot, v])
}

#[test]
fn and_or_yield_the_deciding_operand_value() {
    let mut g = Graph::new();
    let nz = negative_zero(&mut g);
    let pz = g.val(0.0);
    let one = g.val(1.0);
    let and_first = g.call("And", &[nz, one]);
    let and_last = g.call("And", &[one, nz]);
    let or_all_zero = g.call("Or", &[pz, nz]);
    let or_hit = g.call("Or", &[nz, one]);
    assert_eq!(run(&g, and_first).0, bits(-0.0));
    assert_eq!(run(&g, and_last).0, bits(-0.0));
    assert_eq!(run(&g, or_all_zero).0, bits(-0.0));
    assert_eq!(run(&g, or_hit).0, bits(1.0));
}

#[test]
fn and_or_treat_nan_as_true_and_skip_later_operands() {
    let mut g = Graph::new();
    let zero = g.val(0.0);
    let nan = g.call("Divide", &[zero, zero]);
    let five = g.val(5.0);
    let written = mark(&mut g, 9.0);
    let and_nan = g.call("And", &[nan, five]);
    let and_stops = g.call("And", &[zero, written]);
    let or_stops = g.call("Or", &[five, written]);
    assert_eq!(run(&g, and_nan).0, bits(5.0));
    assert_eq!(run(&g, and_stops), (bits(0.0), 0.0));
    assert_eq!(run(&g, or_stops), (bits(5.0), 0.0));
}

#[test]
fn loops_yield_the_zero_condition_value() {
    let mut g = Graph::new();
    let nz = negative_zero(&mut g);
    let body = mark(&mut g, 3.0);
    let while_n = g.call("While", &[nz, body]);
    let do_while = g.call("DoWhile", &[body, nz]);
    assert_eq!(run(&g, while_n), (bits(-0.0), 0.0));
    assert_eq!(run(&g, do_while), (bits(-0.0), 3.0));
}

#[test]
fn break_counts_blocks_only_and_ignores_out_of_range_counts() {
    // Each case is Block(Execute(Break(count, 5), 7)): 5 when the Block is left, else 7.
    for (count, expected) in [
        (1.0, 5.0),
        (1.9, 5.0),
        (0.9, 7.0),
        (0.0, 7.0),
        (-1.0, 7.0),
        (2.0, 7.0),
        (1.0e20, 7.0),
    ] {
        let mut g = Graph::new();
        let c = g.val(count);
        let five = g.val(5.0);
        let seven = g.val(7.0);
        let brk = g.call("Break", &[c, five]);
        let seq = g.call("Execute", &[brk, seven]);
        let block = g.call("Block", &[seq]);
        assert_eq!(run(&g, block).0, bits(expected), "count {count}");
    }
}

#[test]
fn break_ignores_nan_and_infinite_counts() {
    for numerator in [0.0, 1.0, -1.0] {
        let mut g = Graph::new();
        let n = g.val(numerator);
        let zero = g.val(0.0);
        let count = g.call("Divide", &[n, zero]);
        let five = g.val(5.0);
        let seven = g.val(7.0);
        let brk = g.call("Break", &[count, five]);
        let seq = g.call("Execute", &[brk, seven]);
        let block = g.call("Block", &[seq]);
        assert_eq!(run(&g, block).0, bits(7.0), "numerator {numerator}");
    }
}

#[test]
fn break_evaluates_count_before_value_even_when_ignored() {
    let mut g = Graph::new();
    let count = mark(&mut g, 0.0);
    let value = mark(&mut g, 4.0);
    let brk = g.call("Break", &[count, value]);
    assert_eq!(run(&g, brk), (bits(4.0), 4.0));
}

#[test]
fn requests_a_stage_may_not_make_are_dropped_after_their_operands_run() {
    let mut g = Graph::new();
    let store = mark(&mut g, 4.0);
    let time = g.val(1.0);
    let distance = g.val(0.0);
    let sound = g.call("PlayScheduled", &[store, time, distance]);
    let spawn = g.call("Spawn", &[time]);
    for (entry, stage, recorded) in [
        (sound, RefStage::Preprocess, true),
        (sound, RefStage::UpdateSpawn, false),
        (spawn, RefStage::Preprocess, true),
        (spawn, RefStage::UpdateSequential, false),
    ] {
        let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(stage);
        vm.effect_clips.insert(4); // the clip operand is the marker value
        assert_eq!(vm.execute(entry), Ok(0.0));
        let requested = vm
            .effects
            .iter()
            .any(|effect| matches!(effect, RefEffect::Play { .. } | RefEffect::Spawn { .. }));
        assert_eq!(requested, recorded, "{stage:?}");
        if entry == sound {
            assert_eq!(vm.memory.get(&(TEMP_BLOCK, 0)), Some(&4.0), "{stage:?}");
        }
    }
}

#[test]
fn debug_pause_arguments_never_run() {
    let mut g = Graph::new();
    let store = mark(&mut g, 4.0);
    let entry = g.call("DebugPause", &[store]);
    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(entry), Ok(0.0));
    assert_eq!(vm.memory.get(&(TEMP_BLOCK, 0)), None);
}

#[test]
fn spawn_ignores_ids_that_name_no_archetype() {
    for (id, count, spawned) in [
        (0.0, None, true),
        (-1.0, None, false),
        (1.5, None, false),
        (3e9, None, false),
        (2.0, Some(3), true),
        (3.0, Some(3), false),
    ] {
        let mut g = Graph::new();
        let id_node = g.val(id);
        let entry = g.call("Spawn", &[id_node]);
        let mut vm = RefVm::new(&g.nodes);
        vm.archetype_count = count;
        assert_eq!(vm.execute(entry), Ok(0.0), "Spawn({id})");
        assert_eq!(!vm.effects.is_empty(), spawned, "Spawn({id})");
    }
}

#[test]
fn debug_calls_need_debug_mode() {
    let mut g = Graph::new();
    let value = g.val(1.0);
    let log = g.call("DebugLog", &[value]);
    let pause = g.call("DebugPause", &[]);
    let entry = g.call("Execute", &[log, pause]);
    let mut vm = RefVm::new(&g.nodes);
    vm.debug_enabled = false;
    assert_eq!(vm.execute(entry), Ok(0.0));
    assert!(vm.effects.is_empty());
}

/// Runs `name` on constant operands plus a surplus operand that writes a mark, and reports
/// whether the mark was written.
fn surplus_ran(name: &str, operands: &[f64]) -> bool {
    let mut g = Graph::new();
    let mut args: Vec<usize> = operands.iter().map(|&value| g.val(value)).collect();
    let block = g.val(10000.0);
    let slot = g.val(500.0);
    let one = g.val(1.0);
    args.push(g.call("Set", &[block, slot, one]));
    let entry = g.call(name, &args);
    let mut vm = RefVm::new(&g.nodes);
    vm.effect_clips.insert(0);
    vm.execute(entry).expect(name);
    vm.memory.get(&(10000, 500)) == Some(&1.0)
}

#[test]
fn surplus_operands_run_only_when_constants_show_the_call_does_nothing() {
    assert!(surplus_ran("Set", &[3000.0, 0.0, 1.0]));
    assert!(surplus_ran("Set", &[12345.0, 0.0, 1.0]));
    assert!(!surplus_ran("Set", &[10000.0, 0.0, 1.0]));
    assert!(surplus_ran("Break", &[0.0, 5.0]));
    assert!(!surplus_ran("Break", &[0.5, 5.0]));
    assert!(surplus_ran("Play", &[5.0, 0.0]));
    assert!(!surplus_ran("Play", &[0.0, 0.0]));
    assert!(surplus_ran("PlayScheduled", &[5.0, 0.0, 0.0]));
    assert!(!surplus_ran("PlayScheduled", &[0.0, 0.0, 0.0]));
    assert!(!surplus_ran("Abs", &[1.0]));
}

#[test]
fn switches_ignore_an_unpaired_operand() {
    let run = |name: &str, values: &[f64]| {
        let mut g = Graph::new();
        let args: Vec<usize> = values.iter().map(|&value| g.val(value)).collect();
        let entry = g.call(name, &args);
        RefVm::new(&g.nodes).execute(entry).expect(name)
    };
    assert_eq!(run("Switch", &[3.0, 1.0, 11.0, 3.0]), 0.0);
    assert_eq!(run("SwitchWithDefault", &[2.0, 1.0, 11.0, 2.0, 13.0]), 13.0);
    assert_eq!(run("SwitchWithDefault", &[9.0, 1.0, 11.0]), 11.0);
}

#[test]
fn constant_reads_of_non_blocks_and_rom_are_constants() {
    for (block, negative) in [(12345.0, false), (3000.0, false), (10000.0, true)] {
        let mut g = Graph::new();
        let block_node = g.val(block);
        let slot = g.val(900.0);
        let read = g.call("Get", &[block_node, slot]);
        let entry = g.call("Negate", &[read]);
        let value = RefVm::new(&g.nodes).execute(entry).unwrap();
        assert_eq!(value.is_sign_negative(), negative, "block {block}");
    }
}

#[test]
fn a_write_that_does_nothing_returns_its_last_operand() {
    let mut g = Graph::new();
    let args: Vec<usize> = [3000.0, 0.0, 7.0, 9.0].iter().map(|&v| g.val(v)).collect();
    let entry = g.call("Set", &args);
    assert_eq!(RefVm::new(&g.nodes).execute(entry).unwrap(), 9.0);
}
