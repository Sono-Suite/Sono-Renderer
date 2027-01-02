use super::super::*;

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
        // Official StackSet page: returns the assigned value.
        assert_eq!(vm.execute(set).unwrap(), 18.0);
        assert_eq!(vm.execute(pop).unwrap(), 18.0);
        assert_eq!(vm.execute(pop).unwrap(), -1.0);
        assert_eq!(vm.execute(pointer).unwrap(), -2.0);
        assert_eq!(vm.execute(grow).unwrap(), 0.0);
        assert_eq!(vm.debug_events.len(), 1, "StackGrow evaluates size once");
        // The setters yield their operand; only the stored pointer is truncated.
        assert_eq!(vm.execute(set_pointer).unwrap(), 5.75);
        assert_eq!(vm.execute(enter).unwrap(), 0.0);
        assert_eq!(vm.execute(frame_pointer).unwrap(), 6.0);
        // Official StackSetFrame page: returns the assigned value.
        assert_eq!(vm.execute(set_frame).unwrap(), 42.0);
        assert_eq!(vm.execute(get_frame).unwrap(), 42.0);
        assert_eq!(vm.execute(nested_enter).unwrap(), 0.0);
        assert_eq!(vm.execute(nested_leave).unwrap(), 0.0);
        assert_eq!(vm.execute(leave).unwrap(), 0.0);
        assert_eq!(vm.execute(pointer).unwrap(), 5.0);
        assert_eq!(vm.execute(set_frame_pointer).unwrap(), 2.75);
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
        // The stack has no separate floor: it is a view of Temporary Memory.
        assert_eq!(collision.execute(push).unwrap(), 0.0);
        assert_eq!(collision.memory.get(10000, STACK_DATA_END_SLOT), 2.0);
        assert_eq!(
            super::watch_operation_implementation("StackSetFramePointer"),
            WatchOperationImplementation::Approximate
        );
    }

    #[test]
    fn stack_operations_reject_too_few_operands_and_ignore_surplus_operands() {
        // (operation, fixed operand count)
        let cases: &[(&str, usize)] = &[
            ("StackInit", 0),
            ("StackEnter", 1),
            ("StackLeave", 0),
            ("StackGrow", 1),
            ("StackPush", 1),
            ("StackPop", 0),
            ("StackGet", 1),
            ("StackGetFrame", 1),
            ("StackSet", 2),
            ("StackSetFrame", 2),
            ("StackGetPointer", 0),
            ("StackSetPointer", 1),
            ("StackGetFramePointer", 0),
            ("StackSetFramePointer", 1),
        ];

        for &(name, fixed) in cases {
            if fixed > 0 {
                let count = fixed - 1;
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

            // One surplus operand (a logging Execute) never runs: the result, the log
            // and the stack state match the exact-count call.
            let run = |count: usize| {
                let mut nodes = Vec::new();
                let args: Vec<_> = (0..count)
                    .map(|operand| effectful_value(&mut nodes, operand as f64))
                    .collect();
                let operation = nodes.len();
                nodes.push(serde_json::from_value(json!({"func": name, "args": args})).unwrap());
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(operation).map_err(|error| format!("{error:#}"));
                (
                    result,
                    vm.debug_events.len(),
                    vm.stack_pointer(),
                    vm.stack_frame_pointer(),
                )
            };
            assert_eq!(run(fixed + 1), run(fixed), "{name} surplus operand");
        }
    }

    #[test]
    fn stack_push_pop_match_documented_values_and_reject_too_few_operands_before_effects() {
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

        // Surplus operands of StackPush and StackPop are covered by
        // stack_operations_reject_too_few_operands_and_ignore_surplus_operands.
        for (name, count) in [("StackPush", 0)] {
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
        assert_eq!(vm.execute(set_frame).unwrap(), 31.0);
        assert_eq!(vm.execute(get_frame).unwrap(), 31.0);
        assert_eq!(vm.execute(leave).unwrap(), 0.0);
        assert_eq!(vm.execute(reset).unwrap(), 0.0);
        assert_eq!(vm.execute(pointer_after_reset).unwrap(), -1.0);
        assert_eq!(
            vm.debug_events.len(),
            3,
            "read/write operands evaluate once"
        );

        // Surplus operands are covered by stack_operations_reject_too_few_operands_and_ignore_surplus_operands.
        for (name, count) in [("StackGet", 0), ("StackGetFrame", 0)] {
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

        // Sonolus v1.1.5 `RandomInteger` does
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
        // Verify xorshift32 step matches the verified sequence in RandomInteger.
        let mut state_after_empty = 0x1234_5678_u32;
        state_after_empty ^= state_after_empty << 13;
        state_after_empty ^= state_after_empty >> 17;
        state_after_empty ^= state_after_empty << 5;
        assert_eq!(state_after_empty, 0x8798_5aa5_u32);

        let mut invalid = Vec::new();
        let reversed = call(&mut invalid, "Random", &[4.0, 3.0]);
        let mut invalid_vm = WatchVm::new(&invalid);
        // Reversed bounds are not checked.
        let value = invalid_vm.execute(reversed).unwrap();
        assert!((3.0..=4.0).contains(&value));
    }

    #[test]
    fn random_functions_evaluate_bounds_once_in_order_and_reject_too_few_arguments_before_evaluation(
    ) {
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

            for count in [0, 1] {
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

            // A surplus third operand (a logging Execute) never runs: the result and
            // the two logs match the exact two-operand call.
            let mut surplus = Vec::new();
            let min = effectful_value(&mut surplus, minimum);
            let max = effectful_value(&mut surplus, maximum);
            let extra = effectful_value(&mut surplus, 0.0);
            let surplus_operation = surplus.len();
            surplus.push(
                serde_json::from_value(json!({"func": name, "args": [min, max, extra]})).unwrap(),
            );
            let mut surplus_vm = vm_with_seed(&surplus, 0x1234_5678);
            assert_eq!(surplus_vm.execute(surplus_operation).unwrap(), result);
            assert_eq!(surplus_vm.debug_events.len(), 2);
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
    fn random_integer_bounds_truncate_and_saturate_like_sonolus_v1_1_5() {
        // Verified against Sonolus v1.1.5 RandomInteger bound conversion:
        // truncation toward zero, saturated to 32 bits.
        assert_eq!(random_integer_bound(1.75), 1);
        assert_eq!(random_integer_bound(-1.75), -1);
        assert_eq!(random_integer_bound(2_147_483_648.0), i32::MAX);
        assert_eq!(random_integer_bound(-2_147_483_672.0), i32::MIN);
        assert_eq!(random_integer_bound(f64::INFINITY), i32::MAX);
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
    fn export_value_evaluates_both_operands_returns_zero_and_rejects_too_few_arguments() {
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

        for argument_count in [1] {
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

        // A surplus third operand never runs: the result and the two logs match
        // the exact two-operand call.
        let mut surplus_nodes = Vec::new();
        let index = effectful_value(&mut surplus_nodes, 3.0);
        let value = effectful_value(&mut surplus_nodes, 9.5);
        let extra = effectful_value(&mut surplus_nodes, 2.0);
        let surplus = surplus_nodes.len();
        surplus_nodes.push(
            serde_json::from_value(json!({"func":"ExportValue", "args":[index, value, extra]}))
                .unwrap(),
        );
        let mut surplus_vm = WatchVm::new(&surplus_nodes);
        assert_eq!(surplus_vm.execute(surplus).unwrap(), 0.0);
        let surplus_logged = surplus_vm
            .debug_events
            .iter()
            .filter_map(|event| match event {
                DebugEvent::Log { value, .. } => Some(*value),
                DebugEvent::Pause { .. } => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(surplus_logged, vec![3.0, 9.5]);
    }

    #[test]
    fn stream_set_is_a_no_op_in_watch_mode_and_returns_zero() {
        // Verified against Sonolus v1.1.5 `StreamSet` semantics
        // (no-op).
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
    fn stream_set_evaluates_each_operand_once_and_rejects_too_few_arguments_before_effects() {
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

        for argument_count in [2] {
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

        // A surplus fourth operand (a logging Execute) never runs: the result and
        // the three logs match the exact three-operand call.
        let mut surplus_nodes = Vec::new();
        let id = effectful_value(&mut surplus_nodes, 7.0);
        let key = effectful_value(&mut surplus_nodes, 1.0);
        let value = effectful_value(&mut surplus_nodes, 12.0);
        let extra = effectful_value(&mut surplus_nodes, 5.0);
        let surplus = surplus_nodes.len();
        surplus_nodes.push(
            serde_json::from_value(json!({"func":"StreamSet", "args":[id, key, value, extra]}))
                .unwrap(),
        );
        let mut surplus_vm = WatchVm::new(&surplus_nodes);
        assert_eq!(surplus_vm.execute(surplus).unwrap(), 0.0);
        let mut surplus_logged = surplus_vm
            .debug_events
            .iter()
            .filter_map(|event| match event {
                DebugEvent::Log { value, .. } => Some(*value),
                DebugEvent::Pause { .. } => None,
            })
            .collect::<Vec<_>>();
        surplus_logged.sort_by(f64::total_cmp);
        assert_eq!(surplus_logged, vec![1.0, 7.0, 12.0]);
    }

    #[test]
    fn stream_queries_match_documented_lookup_cases_and_reject_too_few_arguments() {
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
        vm.context.streams.write().unwrap().insert(
            crate::runtime::stream_table_key(7.0),
            vec![(1.0, 10.0), (2.0, 20.0), (3.0, 30.0)],
        );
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
            let exact_result = effectful_vm.execute(operation).unwrap();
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

            // A surplus third operand (a logging Execute) never runs: the result and
            // the two logs match the exact two-operand call.
            let mut surplus_nodes = Vec::new();
            let id = effectful_value(&mut surplus_nodes, 7.0);
            let key = effectful_value(&mut surplus_nodes, 2.0);
            let extra = effectful_value(&mut surplus_nodes, 5.0);
            let surplus = surplus_nodes.len();
            surplus_nodes.push(
                serde_json::from_value(json!({"func":name, "args":[id, key, extra]})).unwrap(),
            );
            let mut surplus_vm = WatchVm::new(&surplus_nodes);
            assert_eq!(
                surplus_vm.execute(surplus).unwrap(),
                exact_result,
                "{name} surplus"
            );
            let mut surplus_logged = surplus_vm
                .debug_events
                .iter()
                .filter_map(|event| match event {
                    DebugEvent::Log { value, .. } => Some(*value),
                    DebugEvent::Pause { .. } => None,
                })
                .collect::<Vec<_>>();
            surplus_logged.sort_by(f64::total_cmp);
            assert_eq!(
                surplus_logged,
                vec![2.0, 7.0],
                "{name} must not run a surplus operand"
            );

            for argument_count in [1] {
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

    // Table and results as in the Testing VM (tests/reference_vm/streams_loops.rs).
    #[test]
    fn stream_queries_search_unsorted_keys_and_take_any_binary32_id() {
        let mut nodes = Vec::new();
        let next = call(&mut nodes, "StreamGetNextKey", &[2.5, -7.0]);
        let value = call(&mut nodes, "StreamGetValue", &[2.5, -7.0]);
        let has = call(&mut nodes, "StreamHas", &[2.5, -7.0]);
        let previous = call(&mut nodes, "StreamGetPreviousKey", &[2.5, 2.0]);
        let other_id = call(&mut nodes, "StreamHas", &[2.0, 5.0]);

        let mut vm = WatchVm::new(&nodes);
        vm.context.streams.write().unwrap().insert(
            crate::runtime::stream_table_key(2.5),
            vec![(5.0, 1.0), (2.0, 2.0), (3.0, 3.0), (-7.0, 4.0)],
        );
        assert_eq!(vm.execute(next).unwrap(), 5.0);
        assert_eq!(vm.execute(value).unwrap(), 1.0);
        assert_eq!(vm.execute(has).unwrap(), 0.0);
        assert_eq!(vm.execute(previous).unwrap(), 2.0);
        assert_eq!(vm.execute(other_id).unwrap(), 0.0);
    }

    #[test]
    fn stream_get_value_returns_stored_values_for_exact_keys_and_endpoints() {
        let mut nodes = Vec::new();
        let at_first = call(&mut nodes, "StreamGetValue", &[7.0, 1.0]);
        let at_exact_middle = call(&mut nodes, "StreamGetValue", &[7.0, 2.0]);
        let at_last = call(&mut nodes, "StreamGetValue", &[7.0, 3.0]);

        let mut vm = WatchVm::new(&nodes);
        vm.context.streams.write().unwrap().insert(
            crate::runtime::stream_table_key(7.0),
            vec![(1.0, 10.0), (2.0, 20.0), (3.0, 30.0)],
        );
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
    fn direct_set_read_modify_write_reads_memory_after_the_value_operand() {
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

            // Every operand runs before memory is read, so the old value is the
            // 14 the value operand has just stored.
            let literal_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 14.0}, {"func": arithmetic, "args": [0, 0]}
            ]))
            .unwrap();
            let expected = WatchVm::new(&literal_nodes).execute(1).unwrap();

            assert_eq!(direct_result, expected, "{direct} return");
            assert_eq!(
                direct_vm.memory.get(10000, 7),
                expected,
                "{direct} final memory"
            );
        }
    }

    #[test]
    fn shifted_set_read_modify_write_reads_memory_after_the_value_operand() {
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

            // Every operand runs before memory is read, so the old value is the
            // 14 the value operand has just stored.
            let literal_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 14.0}, {"func": arithmetic, "args": [0, 0]}
            ]))
            .unwrap();
            let expected = WatchVm::new(&literal_nodes).execute(1).unwrap();

            assert_eq!(direct_result, expected, "{direct} return");
            assert_eq!(
                direct_vm.memory.get(10000, 7),
                expected,
                "{direct} final memory"
            );
        }
    }

    #[test]
    fn pointed_set_read_modify_write_reads_memory_after_the_value_operand() {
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

            // Every operand runs before memory is read, so the old value is the
            // 14 the value operand has just stored.
            let literal_nodes: Vec<EngineNode> = serde_json::from_value(json!([
                {"value": 14.0}, {"func": arithmetic, "args": [0, 0]}
            ]))
            .unwrap();
            let expected = WatchVm::new(&literal_nodes).execute(1).unwrap();

            assert_eq!(direct_result, expected, "{direct} return");
            assert_eq!(
                direct_vm.memory.get(10000, 6),
                expected,
                "{direct} final memory"
            );
        }
    }

    #[test]
    fn plain_pointed_set_reads_the_pointer_after_its_value_operand() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0}, {"value": 0.0},
            {"value": 10000.0}, {"value": 1.0}, {"value": 7.0},
            {"func": "Set", "args": [3, 4, 5]},
            {"func": "SetPointed", "args": [0, 1, 2, 6]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 10000.0);
        vm.memory.set(10000, 1, 5.0);
        vm.memory.set(10000, 5, 9.0);

        assert_eq!(vm.execute(7).unwrap(), 7.0);
        assert_eq!(vm.memory.get(10000, 5), 9.0);
        assert_eq!(vm.memory.get(10000, 7), 7.0);
    }

    #[test]
    fn plain_pointed_set_reads_the_pointer_after_its_offset_operand() {
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 10000.0}, {"value": 0.0},
            {"value": 10000.0}, {"value": 1.0}, {"value": 7.0},
            {"func": "Set", "args": [2, 3, 4]},
            {"value": 99.0}, {"func": "SetPointed", "args": [0, 1, 5, 6]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 10000.0);
        vm.memory.set(10000, 1, 4.0);
        vm.memory.set(10000, 11, 71.0);

        assert_eq!(vm.execute(7).unwrap(), 99.0);
        assert_eq!(vm.memory.get(10000, 11), 71.0);
        assert_eq!(vm.memory.get(10000, 14), 99.0);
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
            (1006, 2, 3, 1006.25),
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
            (4005, 0, 3, 4005.25),
            (4006, 2, 3, 4006.25),
            (4101, 2, 4, 4101.25),
            (4102, 2, 4, 4102.25),
            (4103, 2, 3, 4103.25),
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
                // Entity Score and Life are entity 1's slots of their arrays.
                let (block, index) = match block {
                    4005 => (4105, 1 + index),
                    4006 => (4106, 4 + index),
                    _ => (block, index),
                };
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
            1000, 1001, 1002, 1003, 1004, 1005, 1006, 2000, 2001, 2002, 2003, 2004, 2005, 3000,
            4000, 4001, 4002, 4003, 4004, 4005, 4006, 4101, 4102, 4103, 4105, 5000, 5001, 10000,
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
                    // Verified against Sonolus v1.1.5 Watch semantics for denied writes
                    // (write-access table): a denied write
                    // skips the write without throwing and still returns `value`.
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
    fn get_pointed_reads_the_pointer_after_its_offset_operand() {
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

        // The offset operand runs first and stores 7 in the base slot.
        assert_eq!(direct_result, 114.0, "GetPointed result");
        assert_eq!(direct_vm.memory.get(10000, 1), 7.0);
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
    fn all_counter_variants_reject_too_few_operands_and_ignore_surplus_operands() {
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
            // Builds the call with `count` operands; each operand logs once.
            let build = |count: usize| -> (Vec<EngineNode>, usize) {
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
                (nodes, entry)
            };

            let count = required - 1;
            let (nodes, entry) = build(count);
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
                "{name} must reject missing operands before evaluating operands"
            );

            // The surplus operand never runs: the result and the log match the
            // exact-count call.
            let run = |count: usize| {
                let (nodes, entry) = build(count);
                let mut vm = WatchVm::new(&nodes);
                let result = vm.execute(entry).unwrap();
                (result, vm.debug_events.len())
            };
            assert_eq!(run(required + 1), run(required), "{name} surplus operand");
            assert_eq!(
                run(required + 1).1,
                required,
                "{name} must not run a surplus operand"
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

        for argument_count in [4] {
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

        // A surplus sixth operand (a logging Add) never runs: the result, the copied
        // memory and the five logs match the exact five-operand call.
        let mut raw_nodes = Vec::new();
        let mut args = Vec::new();
        for (logged_value, argument_value) in [
            (11.0, 10000.0),
            (22.0, 0.0),
            (33.0, 10000.0),
            (44.0, 2.0),
            (55.0, 1.0),
            (66.0, 1.0),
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
