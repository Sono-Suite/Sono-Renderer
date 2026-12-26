use super::*;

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
