use super::super::*;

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
            // A missing z2, z3 or z4 is 0.
            (base.to_vec(), [9.0, 0.0, 0.0, 0.0]),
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
            vm.context.skin_sprites.insert(values[0] as u32);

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
        // `DebugLog` yields 0, so the draw names sprite 0.
        vm.context.skin_sprites.insert(0);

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
            ("Draw", 11),
            ("DrawCurvedB", 14),
            ("DrawCurvedBT", 16),
            ("DrawCurvedL", 14),
            ("DrawCurvedLR", 16),
            ("DrawCurvedR", 14),
            ("DrawCurvedT", 14),
        ];
        for (function, minimum) in operations {
            // Any count from the minimum up is accepted.
            assert_invalid_arity_has_no_operand_effects(function, minimum - 1);
        }
    }
}

#[cfg(test)]
mod watch_particle_host_arity_tests {
    use super::WatchVm;
    use crate::watch::EngineNode;
    use serde_json::json;

    #[test]
    fn particle_host_functions_reject_too_few_operands_before_operand_effects() {
        for (name, too_few) in [
            ("SpawnParticleEffect", 10),
            ("MoveParticleEffect", 8),
            ("DestroyParticleEffect", 0),
        ] {
            let mut nodes_value = Vec::new();
            let mut args = Vec::new();
            for index in 0..too_few {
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

    #[test]
    fn destroy_particle_effect_ignores_surplus_operands() {
        // DestroyParticleEffect takes one operand. The surplus DebugLog past that
        // count never runs, so the result and the log match the exact-count call.
        let run = |argument_count: usize| {
            let mut nodes_value =
                vec![json!({"value": 0.0}), json!({"func":"DebugLog","args":[0]})];
            let args = [1, 1][..argument_count].to_vec();
            nodes_value.push(json!({"func":"DestroyParticleEffect","args":args}));
            let nodes: Vec<EngineNode> = serde_json::from_value(json!(nodes_value)).unwrap();
            let mut vm = WatchVm::new(&nodes);
            let result = vm.execute(2).unwrap();
            (result, vm.debug_events.len(), vm.particle_events.len())
        };
        assert_eq!(run(2), run(1));
        assert_eq!(run(2).1, 1);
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
    fn debug_functions_reject_missing_operands_and_run_surplus_operands() {
        // DebugLog with no operands is an error.
        let nodes: Vec<EngineNode> =
            serde_json::from_value(json!([{"func": "DebugLog", "args": []}])).unwrap();
        let mut vm = WatchVm::new(&nodes);
        assert!(vm.execute(0).is_err());
        assert!(vm.debug_events.is_empty());

        // DebugLog runs every operand, surplus ones included. It still returns 0 and
        // logs only its first operand: node 2 logs its first operand (1.0), and its
        // surplus operand (node 1) logs 1.0 before that.
        let nodes: Vec<EngineNode> = serde_json::from_value(json!([
            {"value": 1.0},
            {"func": "DebugLog", "args": [0]},
            {"func": "DebugLog", "args": [0, 1]}
        ]))
        .unwrap();
        let mut vm = WatchVm::new(&nodes);
        assert_eq!(vm.execute(2).unwrap(), 0.0);
        assert!(matches!(
            vm.debug_events.as_slice(),
            [
                DebugEvent::Log { value: surplus, .. },
                DebugEvent::Log { value: first, .. }
            ] if *surplus == 1.0 && *first == 1.0
        ));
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
        vm.context.effect_clips.insert(9);
        vm.context.effect_clips.insert(10);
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
        // Watch ignores immediate and looped playback; the operands still run.
        assert!(events.is_empty() && scheduled.is_empty());
        assert!(loop_starts.is_empty() && loop_stops.is_empty());

        for (name, operands, total) in [("PlayLooped", [8.0], 8.0), ("StopLooped", [12.0], 12.0)] {
            let (result, side_effect_total, events, scheduled, loop_starts, loop_stops) =
                invoke_audio_function(name, &operands);
            assert_eq!(result, 0.0);
            assert_eq!(side_effect_total, total);
            assert!(events.is_empty() && scheduled.is_empty());
            assert!(loop_starts.is_empty() && loop_stops.is_empty());
        }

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
        // The handle is a random Single in [1, 2); the host knows it by its bits.
        assert!((1.0..2.0).contains(&handle));
        assert!(events.is_empty() && scheduled.is_empty() && loop_stops.is_empty());
        assert_eq!(
            loop_starts,
            [ScheduledLoopedEffect {
                instance_id: i64::from((handle as f32).to_bits()),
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
                instance_id: i64::from(10.0_f32.to_bits()),
                end_time: 10.5,
                requested_at: 10.0,
                has_required_lead_time: true,
            }]
        );
    }

    #[test]
    fn audio_functions_reject_too_few_operands_before_argument_side_effects() {
        for (function, expected_count) in [
            ("Play", 2),
            ("PlayLooped", 1),
            ("StopLooped", 1),
            ("PlayScheduled", 3),
            ("PlayLoopedScheduled", 2),
            ("StopLoopedScheduled", 2),
        ] {
            for count in 0..expected_count {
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

            // Surplus operands are never run: each DebugLog past the count stays
            // unevaluated, so the result and every effect match the exact-count call.
            let run = |count: usize| {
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
                let result = vm.execute(root).unwrap();
                (
                    result,
                    vm.debug_events.len(),
                    vm.audio_events.len(),
                    vm.scheduled_effects.len(),
                    vm.scheduled_looped_effects.len(),
                    vm.scheduled_looped_effect_stops.len(),
                )
            };
            assert_eq!(
                run(expected_count + 1),
                run(expected_count),
                "{function} must ignore surplus operands"
            );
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
        vm.context.effect_clips.insert(3);

        assert_eq!(vm.execute(1).unwrap(), 0.0);
        let first = vm.execute(3).unwrap();
        let second = vm.execute(3).unwrap();

        assert_ne!(first, second);
        assert!(vm.audio_events.is_empty());
        let handles = vm
            .scheduled_looped_effects
            .iter()
            .map(|event| event.instance_id)
            .collect::<Vec<_>>();
        assert_eq!(
            handles,
            [first, second].map(|handle| i64::from((handle as f32).to_bits()))
        );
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
    fn eval_compiled_matches_interpreter_consistency_on_adversarial_ops() {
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

            // Production consistency reference: non-compiled interpreter (not a semantic authority).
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
        //   3: Break(1, 42)        -- outside Block, ignored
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

        // 1. After an unmatched Break, reusing the same WatchVm executes cleanly.
        let mut ref_vm = WatchVm::new(&nodes);
        ref_vm.compiled_graph = None;
        let mut fast_vm = WatchVm::new(&nodes);
        fast_vm.compiled_graph = Some(&compiled_graph);

        // A Break with no enclosing Block leaves nothing and yields its value.
        assert_eq!(ref_vm.execute(3).unwrap(), 42.0);
        assert_eq!(fast_vm.execute(3).unwrap(), 42.0);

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
