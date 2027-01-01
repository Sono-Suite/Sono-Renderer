//! Testing VM: Sonolus 1.1.5 Watch memory addressing (compatibility research).
//! Block ids must be exact, indices truncate toward zero, an address that names nothing
//! reads 0 and ignores writes, and every operand runs before memory is accessed.

use super::*;

const TEMP: f64 = 10000.0;

fn run(
    build: impl FnOnce(&mut Graph) -> usize,
    cells: &[(usize, f64)],
) -> (f64, Vec<(usize, f64)>) {
    let mut g = Graph::new();
    let entry = build(&mut g);
    let mut vm = RefVm::new(&g.nodes);
    for (slot, value) in cells {
        vm.set_mem(TEMP_BLOCK, *slot, *value);
    }
    let result = vm.execute(entry).expect("memory instruction");
    let memory = vm
        .memory
        .iter()
        .filter(|((block, _), _)| *block == TEMP_BLOCK)
        .map(|((_, slot), value)| (*slot, *value))
        .collect();
    (result, memory)
}

fn call(g: &mut Graph, name: &str, values: &[f64]) -> usize {
    // Non-finite values cannot be literals; they are computed by the graph.
    let nodes: Vec<usize> = values
        .iter()
        .map(|value| {
            if value.is_finite() {
                return g.val(*value);
            }
            let sign = g.val(if value.is_nan() { 0.0 } else { value.signum() });
            let zero = g.val(0.0);
            g.call("Divide", &[sign, zero])
        })
        .collect();
    g.call(name, &nodes)
}

fn get(block: f64, index: f64) -> f64 {
    run(|g| call(g, "Get", &[block, index]), &[(0, 3.0), (2, 5.0)]).0
}

#[test]
fn indices_truncate_toward_zero_and_positive_infinity_is_out_of_range() {
    assert_eq!(get(TEMP, 2.9), 5.0);
    assert_eq!(get(TEMP, -0.9), 3.0);
    assert_eq!(get(TEMP, -0.0), 3.0);
    assert_eq!(get(TEMP, f64::NAN), 3.0);
    assert_eq!(get(TEMP, -1.0), 0.0);
    assert_eq!(get(TEMP, f64::INFINITY), 0.0);
    assert_eq!(get(TEMP, f64::NEG_INFINITY), 0.0);
    assert_eq!(get(TEMP, 4096.0), 0.0);
}

#[test]
fn block_ids_must_be_exact() {
    for block in [
        10000.5,
        9999.0,
        1007.0,
        4100.0,
        4104.0,
        f64::NAN,
        f64::INFINITY,
        -10000.0,
    ] {
        let (result, memory) = run(|g| call(g, "Set", &[block, 0.0, 9.0]), &[]);
        assert_eq!((result, memory), (9.0, vec![]), "Set to {block}");
        assert_eq!(get(block, 0.0), 0.0, "Get from {block}");
    }
}

#[test]
fn skipped_writes_still_yield_the_value() {
    for index in [-1.0, 4096.0, f64::INFINITY] {
        let (result, memory) = run(|g| call(g, "Set", &[TEMP, index, 9.0]), &[]);
        assert_eq!((result, memory), (9.0, vec![]), "index {index}");
        let (result, memory) = run(|g| call(g, "IncrementPost", &[TEMP, index]), &[]);
        assert_eq!((result, memory), (1.0, vec![]), "index {index}");
    }
}

#[test]
fn shifted_operands_truncate_separately() {
    // 1 + 1 * 2 = 3, not trunc(1.9 + 1.9 * 2.9) = 7.
    let (result, _) = run(
        |g| call(g, "GetShifted", &[TEMP, 1.9, 1.9, 2.9]),
        &[(3, 4.0), (7, 8.0)],
    );
    assert_eq!(result, 4.0);
}

#[test]
fn pointed_addresses_truncate_the_base_and_offset_separately() {
    // base trunc(2.9) + offset trunc(1.9) = 3, not trunc(4.8) = 4.
    let cells = [(0, TEMP), (1, 2.9), (3, 6.0), (4, 8.0)];
    let (result, _) = run(|g| call(g, "GetPointed", &[TEMP, 0.0, 1.9]), &cells);
    assert_eq!(result, 6.0);
}

#[test]
fn every_operand_runs_before_memory_is_read() {
    // The value operand stores 5 in the same slot: SetAdd then adds 5 to it.
    let (result, memory) = run(
        |g| {
            let store = call(g, "Set", &[TEMP, 0.0, 5.0]);
            let block = g.val(TEMP);
            let index = g.val(0.0);
            g.call("SetAdd", &[block, index, store])
        },
        &[(0, 1.0)],
    );
    assert_eq!((result, memory), (10.0, vec![(0, 10.0)]));
    // The pointer is read after the value operand has replaced its base index.
    let (_, memory) = run(
        |g| {
            let retarget = call(g, "Set", &[TEMP, 1.0, 3.0]);
            let block = g.val(TEMP);
            let pointer = g.val(0.0);
            let offset = g.val(0.0);
            g.call("SetPointed", &[block, pointer, offset, retarget])
        },
        &[(0, TEMP), (1, 2.0)],
    );
    assert_eq!(memory, vec![(0, TEMP), (1, 3.0), (3, 3.0)]);
}

#[test]
fn copy_moves_overlapping_ranges_and_clips_to_the_destination() {
    let cells = [(0, 1.0), (1, 2.0), (2, 3.0)];
    let copy = |args: [f64; 5]| run(|g| call(g, "Copy", &args), &cells).1;
    assert_eq!(
        copy([TEMP, 0.0, TEMP, 1.0, 3.0]),
        vec![(0, 1.0), (1, 1.0), (2, 2.0), (3, 3.0)]
    );
    assert_eq!(
        copy([TEMP, 1.0, TEMP, 0.0, 2.0]),
        vec![(0, 2.0), (1, 3.0), (2, 3.0)]
    );
    // Destination slots -1 and 4096 are dropped; the source stays aligned.
    assert_eq!(
        copy([TEMP, 0.0, TEMP, -1.0, 2.0]),
        vec![(0, 2.0), (1, 2.0), (2, 3.0)]
    );
    assert_eq!(
        copy([TEMP, 0.0, TEMP, 4095.0, 2.0]),
        vec![(0, 1.0), (1, 2.0), (2, 3.0), (4095, 1.0)]
    );
    for count in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            copy([TEMP, 0.0, TEMP, 5.0, count]),
            cells.to_vec(),
            "count {count}"
        );
    }
}

#[test]
fn stack_addresses_outside_the_block_read_zero_and_ignore_writes() {
    // StackInit leaves the pointer at -1, so offset 1 is logical index 0 (slot 4093).
    for (offset, slot) in [
        (1.9, Some(4093)),
        (0.0, Some(4094)),
        (-1.0, Some(4095)),
        (5000.0, None),
        (-2.0, None),
        (f64::INFINITY, None),
    ] {
        let (result, memory) = run(
            |g| {
                let init = g.call("StackInit", &[]);
                let set = call(g, "StackSet", &[offset, 9.0]);
                g.call("Execute", &[init, set])
            },
            &[],
        );
        assert_eq!(result, 9.0, "offset {offset}");
        let written: Vec<usize> = memory
            .iter()
            .filter(|(_, value)| *value == 9.0)
            .map(|(cell, _)| *cell)
            .collect();
        assert_eq!(
            written,
            slot.into_iter().collect::<Vec<_>>(),
            "offset {offset}"
        );
    }
    let (popped, _) = run(
        |g| {
            let init = g.call("StackInit", &[]);
            let pop = g.call("StackPop", &[]);
            let far = call(g, "StackSetPointer", &[10000.0]);
            let get = call(g, "StackGet", &[0.0]);
            g.call("Execute", &[init, far, pop, get])
        },
        &[],
    );
    assert_eq!(popped, 0.0);
}

#[test]
fn stack_pointer_setters_yield_their_operand() {
    for (func, getter) in [
        ("StackSetPointer", "StackGetPointer"),
        ("StackSetFramePointer", "StackGetFramePointer"),
    ] {
        let mut g = Graph::new();
        let operand = g.val(3.7);
        let set = g.call(func, &[operand]);
        let get = g.call(getter, &[]);
        let mut vm = RefVm::new(&g.nodes);
        assert_eq!(vm.execute(set), Ok(f64::from(3.7_f32)), "{func}");
        assert_eq!(vm.execute(get), Ok(3.0), "{getter}");
    }
}

#[test]
fn copy_end_and_source_offset_wrap_in_32_bits() {
    // destinationIndex + count = -1 + i32::MIN wraps to i32::MAX, so the copy still runs to
    // the end of the block: slot n takes source slot n + 1.
    let (_, memory) = run(
        |g| {
            let from = call(g, "Set", &[10000.0, 1.0, 7.0]);
            let copy = call(g, "Copy", &[10000.0, 0.0, 10000.0, -1.0, -2_147_483_648.0]);
            g.call("Execute", &[from, copy])
        },
        &[],
    );
    let written: Vec<usize> = memory
        .iter()
        .filter(|(_, value)| *value == 7.0)
        .map(|(cell, _)| *cell)
        .collect();
    // Slot 0 takes the 7 from slot 1; slot 1 then takes the empty slot 2.
    assert_eq!(written, vec![0]);
}

#[test]
fn entity_blocks_are_slices_of_the_entity_arrays_for_a_set_entity() {
    let mut g = Graph::new();
    let (own, array, value) = (g.val(4001.0), g.val(4101.0), g.val(9.0));
    let (slot, in_array) = (g.val(2.0), g.val(34.0));
    let write = g.call("Set", &[own, slot, value]);
    let read = g.call("Get", &[array, in_array]);
    let mut vm = RefVm::new(&g.nodes);
    vm.entity_index = Some(1);
    vm.execute(write).unwrap();
    assert_eq!(
        vm.execute(read).unwrap(),
        9.0,
        "entity 1, slot 2 is array slot 34"
    );
    let mut separate = RefVm::new(&g.nodes);
    separate.execute(write).unwrap();
    assert_eq!(separate.execute(read).unwrap(), 0.0, "no entity index");
}
