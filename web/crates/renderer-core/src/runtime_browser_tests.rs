#[cfg(test)]
mod watch_block_write_tests {
    use crate::runtime::WatchVm;
    use crate::watch::EngineNode;
    use crate::watch_runtime::LifecycleStage;

    #[test]
    fn denied_block_writes_do_not_commit_in_the_browser_vm() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":1001},{"value":0},{"value":88},{"func":"Set","args":[0,1,2]},
            {"value":4000},{"value":0},{"value":99},{"func":"Set","args":[4,5,6]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        // Verified against Sonolus v1.1.5 Watch semantics for denied writes
        // (write-access table): a denied write
        // skips the write without throwing and returns the assigned value.
        vm.memory.set(1001, 0, 7.0);
        vm.context.lifecycle_stage = Some(LifecycleStage::UpdateSequential as u8);
        assert_eq!(vm.execute(3).unwrap(), 88.0);
        assert_eq!(vm.memory.get(1001, 0), 7.0);

        vm.memory.set(4000, 0, 11.0);
        vm.context.lifecycle_stage = Some(LifecycleStage::UpdateSpawn as u8);
        assert_eq!(vm.execute(7).unwrap(), 99.0);
        assert_eq!(vm.memory.get(4000, 0), 11.0);
    }

    #[test]
    fn entity_input_writes_follow_the_official_stage_table_in_the_browser_vm() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":4004},{"value":0},{"value":5.5},{"func":"Set","args":[0,1,2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);

        // Entity Input is writable in every callback stage except updateSpawn.
        vm.memory.set(4004, 0, -1.0);
        vm.context.lifecycle_stage = Some(LifecycleStage::UpdateSequential as u8);
        assert_eq!(vm.execute(3).unwrap(), 5.5);
        assert_eq!(vm.memory.get(4004, 0), 5.5);

        vm.memory.set(4004, 0, -1.0);
        vm.context.lifecycle_stage = Some(LifecycleStage::UpdateSpawn as u8);
        assert_eq!(vm.execute(3).unwrap(), 5.5);
        assert_eq!(vm.memory.get(4004, 0), -1.0);
    }
}

#[cfg(test)]
mod watch_get_tests {
    use crate::runtime::WatchVm;
    use crate::watch::EngineNode;

    #[test]
    fn get_returns_zero_for_missing_blocks_and_out_of_range_indices() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":9999}, {"value":0}, {"func":"Get","args":[0,1]},
            {"value":4000}, {"value":0}, {"value":1},
            {"func":"Get","args":[3,5]}, {"func":"Get","args":[3,4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.entity_memory_length = Some(1);
        vm.memory.set(4000, 0, 42.0);

        assert_eq!(vm.execute(2).unwrap(), 0.0);
        assert_eq!(vm.execute(6).unwrap(), 0.0);
        assert_eq!(vm.execute(7).unwrap(), 42.0);
    }

    #[test]
    fn get_pointed_returns_zero_for_an_out_of_range_resolved_index() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":0}, {"value":-5},
            {"func":"GetPointed","args":[0,1,2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 0, 2000.0);
        vm.memory.set(10000, 1, 4.0);
        vm.memory.set(2000, 3, 77.0);

        // GetPointed is specified as Get(Get(id,index), Get(id,index+1)+offset).
        // The resolved final address is -1, so the nested Get returns zero.
        assert_eq!(vm.execute(3).unwrap(), 0.0);
        assert_eq!(vm.memory.get(2000, 3), 77.0);
    }

    #[test]
    fn get_shifted_uses_documented_index_and_zero_for_out_of_range() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":1}, {"value":2}, {"value":3},
            {"func":"GetShifted","args":[0,1,2,3]},
            {"value":10000}, {"value":0}, {"value":1}, {"value":-1},
            {"func":"GetShifted","args":[5,6,7,8]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.memory.set(10000, 7, 42.0);
        vm.memory.set(10000, 0, 73.0);

        // GetShifted is specified as Get(id, x + y * s).
        assert_eq!(vm.execute(4).unwrap(), 42.0); // 1 + 2 * 3 = 7
        assert_eq!(vm.execute(9).unwrap(), 0.0); // 0 + 1 * -1 is out of range
        assert_eq!(vm.memory.get(10000, 0), 73.0);
    }
}

#[cfg(test)]
mod watch_set_tests {
    use crate::runtime::WatchVm;
    use crate::watch::EngineNode;
    use crate::watch_runtime::LifecycleStage;

    #[test]
    fn set_returns_written_value_and_updates_memory() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":4000}, {"value":0}, {"value":42},
            {"func":"Set","args":[0,1,2]}, {"func":"Get","args":[0,1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(LifecycleStage::Initialize as u8);
        vm.context.entity_memory_length = Some(1);

        assert_eq!(vm.execute(3).unwrap(), 42.0);
        assert_eq!(vm.memory.get(4000, 0), 42.0);
        assert_eq!(vm.execute(4).unwrap(), 42.0);
    }

    #[test]
    fn set_pointed_uses_documented_pointer_pair_and_returns_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":0}, {"value":2}, {"value":91},
            {"func":"SetPointed","args":[0,1,2,3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(LifecycleStage::Initialize as u8);
        vm.memory.set(10000, 0, 10000.0);
        vm.memory.set(10000, 1, 4.0);
        vm.memory.set(10000, 6, 11.0);

        // SetPointed is specified as Set(Get(id,index), Get(id,index+1)+offset, value).
        assert_eq!(vm.execute(4).unwrap(), 91.0);
        assert_eq!(vm.memory.get(10000, 6), 91.0);
    }

    fn assert_set_pointed_operation(name: &str, old: f64, operand: f64, expected: f64) {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":0}, {"value":2}, {"value":operand},
            {"func":name,"args":[0,1,2,3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(LifecycleStage::Initialize as u8);
        vm.memory.set(10000, 0, 10000.0);
        vm.memory.set(10000, 1, 4.0);
        vm.memory.set(10000, 5, 71.0);
        vm.memory.set(10000, 6, old);

        assert_eq!(vm.execute(4).unwrap(), expected, "{name} return value");
        assert_eq!(vm.memory.get(10000, 6), expected, "{name} pointed write");
        assert_eq!(vm.memory.get(10000, 5), 71.0, "{name} preserves neighbor");
    }

    #[test]
    fn set_add_pointed_matches_documented_expansion() {
        assert_set_pointed_operation("SetAddPointed", 9.0, 3.0, 12.0);
    }

    #[test]
    fn set_subtract_pointed_matches_documented_expansion() {
        assert_set_pointed_operation("SetSubtractPointed", 9.0, 3.0, 6.0);
    }

    #[test]
    fn set_multiply_pointed_matches_documented_expansion() {
        assert_set_pointed_operation("SetMultiplyPointed", 9.0, 3.0, 27.0);
    }

    #[test]
    fn set_divide_pointed_matches_documented_expansion() {
        assert_set_pointed_operation("SetDividePointed", 12.0, 3.0, 4.0);
    }

    #[test]
    fn set_mod_pointed_matches_documented_expansion_for_positive_values() {
        assert_set_pointed_operation("SetModPointed", 11.0, 4.0, 3.0);
    }

    #[test]
    fn set_rem_pointed_matches_documented_expansion_for_positive_values() {
        assert_set_pointed_operation("SetRemPointed", 11.0, 4.0, 3.0);
    }

    #[test]
    fn set_power_pointed_matches_documented_expansion() {
        assert_set_pointed_operation("SetPowerPointed", 3.0, 2.0, 9.0);
    }

    fn assert_pointed_counter(name: &str, old: f64, returned: f64, stored: f64) {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":0}, {"value":2},
            {"func":name,"args":[0,1,2]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(LifecycleStage::Initialize as u8);
        vm.memory.set(10000, 0, 10000.0);
        vm.memory.set(10000, 1, 4.0);
        vm.memory.set(10000, 5, 71.0);
        vm.memory.set(10000, 6, old);

        assert_eq!(vm.execute(3).unwrap(), returned, "{name} return value");
        assert_eq!(vm.memory.get(10000, 6), stored, "{name} pointed write");
        assert_eq!(vm.memory.get(10000, 5), 71.0, "{name} preserves neighbor");
    }

    #[test]
    fn increment_pre_pointed_returns_before_and_writes_incremented_value() {
        assert_pointed_counter("IncrementPrePointed", 40.0, 40.0, 41.0);
    }

    #[test]
    fn increment_post_pointed_returns_incremented_value() {
        assert_pointed_counter("IncrementPostPointed", 40.0, 41.0, 41.0);
    }

    #[test]
    fn decrement_pre_pointed_returns_before_and_writes_decremented_value() {
        assert_pointed_counter("DecrementPrePointed", 40.0, 40.0, 39.0);
    }

    #[test]
    fn decrement_post_pointed_returns_decremented_value() {
        assert_pointed_counter("DecrementPostPointed", 40.0, 39.0, 39.0);
    }

    #[test]
    fn set_shifted_uses_documented_index_and_returns_value() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":1}, {"value":2}, {"value":3}, {"value":91},
            {"func":"SetShifted","args":[0,1,2,3,4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(LifecycleStage::Initialize as u8);
        vm.memory.set(10000, 7, 11.0);

        // SetShifted is specified as Set(id, x + y * s, value).
        assert_eq!(vm.execute(5).unwrap(), 91.0); // 1 + 2 * 3 = 7
        assert_eq!(vm.memory.get(10000, 7), 91.0);
    }

    fn assert_set_shifted_operation(name: &str, old: f64, operand: f64, expected: f64) {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":1}, {"value":2}, {"value":3}, {"value":operand},
            {"func":name,"args":[0,1,2,3,4]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(LifecycleStage::Initialize as u8);
        vm.memory.set(10000, 6, 71.0);
        vm.memory.set(10000, 7, old);

        assert_eq!(vm.execute(5).unwrap(), expected, "{name} return value");
        assert_eq!(vm.memory.get(10000, 7), expected, "{name} target write");
        assert_eq!(vm.memory.get(10000, 6), 71.0, "{name} preserves neighbor");
    }

    #[test]
    fn set_add_shifted_matches_documented_expansion() {
        assert_set_shifted_operation("SetAddShifted", 9.0, 3.0, 12.0);
    }

    #[test]
    fn set_subtract_shifted_matches_documented_expansion() {
        assert_set_shifted_operation("SetSubtractShifted", 9.0, 3.0, 6.0);
    }

    #[test]
    fn set_multiply_shifted_matches_documented_expansion() {
        assert_set_shifted_operation("SetMultiplyShifted", 9.0, 3.0, 27.0);
    }

    #[test]
    fn set_divide_shifted_matches_documented_expansion() {
        assert_set_shifted_operation("SetDivideShifted", 12.0, 3.0, 4.0);
    }

    #[test]
    fn set_mod_shifted_matches_documented_expansion_for_positive_values() {
        assert_set_shifted_operation("SetModShifted", 11.0, 4.0, 3.0);
    }

    #[test]
    fn set_rem_shifted_matches_documented_expansion_for_positive_values() {
        assert_set_shifted_operation("SetRemShifted", 11.0, 4.0, 3.0);
    }

    #[test]
    fn set_mod_pointed_uses_mathematical_modulo_for_negative_dividend() {
        assert_set_pointed_operation("SetModPointed", -7.0, 3.0, 2.0);
    }

    #[test]
    fn set_rem_pointed_uses_remainder_for_negative_dividend() {
        assert_set_pointed_operation("SetRemPointed", -7.0, 3.0, -1.0);
    }

    #[test]
    fn set_mod_shifted_uses_mathematical_modulo_for_negative_dividend() {
        assert_set_shifted_operation("SetModShifted", -7.0, 3.0, 2.0);
    }

    #[test]
    fn set_rem_shifted_uses_remainder_for_negative_dividend() {
        assert_set_shifted_operation("SetRemShifted", -7.0, 3.0, -1.0);
    }

    #[test]
    fn mod_and_rem_distinguish_negative_dividends_and_preserve_large_modulus_precision() {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":0}, {"value":3}, {"func":"SetMod","args":[0,1,2]},
            {"value":10000}, {"value":1}, {"value":3}, {"func":"SetRem","args":[4,5,6]},
            {"value":-7}, {"value":3}, {"func":"Mod","args":[8,9]},
            {"func":"Rem","args":[8,9]},
            {"value":1}, {"value":1e308}, {"func":"Mod","args":[12,13]},
            {"value":2}, {"func":"Mod","args":[8,9,15]}, {"func":"Rem","args":[8,9,15]},
            {"func":"Get","args":[0,1]}, {"func":"Get","args":[4,5]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(LifecycleStage::Initialize as u8);
        vm.memory.set(10000, 0, -7.0);
        vm.memory.set(10000, 1, -7.0);

        // Sonolus 0.6.0 changed Mod to mathematical modulo; Rem remains distinct.
        assert_eq!(vm.execute(3).unwrap(), 2.0);
        assert_eq!(vm.execute(7).unwrap(), -1.0);
        assert_eq!(vm.execute(10).unwrap(), 2.0);
        assert_eq!(vm.execute(11).unwrap(), -1.0);
        // Verified against Sonolus v1.1.5 `Mod` semantics:
        // fmodf(fmodf(lhs, rhs) + rhs, rhs). In binary32, 1e308 rounds to +Inf,
        // and fmodf(fmodf(1.0, +Inf) + +Inf, +Inf) returns NaN.
        assert!(vm.execute(14).unwrap().is_nan());
        // The official pages specify folding each value from first to last.
        assert_eq!(vm.execute(16).unwrap(), 0.0);
        assert_eq!(vm.execute(17).unwrap(), -1.0);
        assert_eq!(vm.execute(18).unwrap(), 2.0);
        assert_eq!(vm.execute(19).unwrap(), -1.0);
    }

    #[test]
    fn set_power_shifted_matches_documented_expansion() {
        assert_set_shifted_operation("SetPowerShifted", 3.0, 2.0, 9.0);
    }

    fn assert_shifted_counter(name: &str, old: f64, expected_return: f64, expected_stored: f64) {
        let nodes: Vec<EngineNode> = serde_json::from_value(serde_json::json!([
            {"value":10000}, {"value":1}, {"value":2}, {"value":3},
            {"func":name,"args":[0,1,2,3]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        vm.context.lifecycle_stage = Some(LifecycleStage::Initialize as u8);
        vm.memory.set(10000, 6, 71.0);
        vm.memory.set(10000, 7, old);

        assert_eq!(
            vm.execute(4).unwrap(),
            expected_return,
            "{name} return value"
        );
        assert_eq!(
            vm.memory.get(10000, 7),
            expected_stored,
            "{name} target write"
        );
        assert_eq!(vm.memory.get(10000, 6), 71.0, "{name} preserves neighbor");
    }

    #[test]
    fn increment_pre_shifted_returns_before_and_writes_incremented_value() {
        assert_shifted_counter("IncrementPreShifted", 40.0, 40.0, 41.0);
    }

    #[test]
    fn increment_post_shifted_returns_incremented_value() {
        assert_shifted_counter("IncrementPostShifted", 40.0, 41.0, 41.0);
    }

    #[test]
    fn decrement_pre_shifted_returns_before_and_writes_decremented_value() {
        assert_shifted_counter("DecrementPreShifted", 40.0, 40.0, 39.0);
    }

    #[test]
    fn decrement_post_shifted_returns_decremented_value() {
        assert_shifted_counter("DecrementPostShifted", 40.0, 39.0, 39.0);
    }
}
