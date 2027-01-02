use super::*;

#[cfg(test)]
mod ui_configuration_tests {
    use super::*;
    use crate::runtime::stream_table_key;

    #[test]
    fn callback_order_uses_single_precision_float_ordering_and_entity_id_ties() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [
                { "name": "Half", "updateSequential": { "index": 0, "order": 0.5 } },
                { "name": "NegQuarter", "updateSequential": { "index": 0, "order": -0.25 } },
                { "name": "NegZero", "updateSequential": { "index": 0, "order": -0.0 } },
                { "name": "PosZero", "updateSequential": { "index": 0, "order": 0.0 } },
                { "name": "Quarter", "updateSequential": { "index": 0, "order": 0.25 } },
                { "name": "IntOne", "updateSequential": { "index": 0, "order": 1 } }
            ],
            "nodes": [{ "value": 0 }]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "bgmOffset": 0,
            "entities": [
                { "archetype": "IntOne", "data": [] },
                { "archetype": "Half", "data": [] },
                { "archetype": "PosZero", "data": [] },
                { "archetype": "NegQuarter", "data": [] },
                { "archetype": "Quarter", "data": [] },
                { "archetype": "NegZero", "data": [] }
            ]
        }))
        .unwrap();

        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        let report = runtime.frame(0.0).unwrap();
        let update_order: Vec<usize> = report
            .callbacks
            .iter()
            .filter(|entry| entry.stage == LifecycleStage::UpdateSequential)
            .filter_map(|entry| entry.entity_id)
            .collect();
        // NegQuarter (-0.25), PosZero (id 2, 0.0), NegZero (id 5, -0.0),
        // Quarter (0.25), Half (0.5), IntOne (1.0).
        assert_eq!(update_order, vec![3, 2, 5, 4, 1, 0]);
        assert!(CallbackOrder(f32::NAN) < CallbackOrder(f32::NEG_INFINITY));
        assert_eq!(CallbackOrder(f32::NAN), CallbackOrder(f32::NAN));
        assert_eq!(CallbackOrder(-0.0), CallbackOrder(0.0));
    }

    #[test]
    fn active_update_orders_track_entity_spawn_and_despawn_boundaries() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[
                {
                    "name":"Early",
                    "spawnTime":{"index":0},
                    "despawnTime":{"index":1},
                    "updateSequential":{"index":2,"order":5},
                    "updateParallel":{"index":2,"order":5}
                },
                {
                    "name":"Later",
                    "spawnTime":{"index":3},
                    "despawnTime":{"index":4},
                    "updateSequential":{"index":2,"order":-1},
                    "updateParallel":{"index":2,"order":-1}
                }
            ],
            "nodes":[{"value":0.0},{"value":2.0},{"value":0.0},{"value":1.0},{"value":3.0}]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Early","data":[]},
                {"archetype":"Later","data":[]},
                {"archetype":"Early","data":[]}
            ]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();

        for (time, expected_active, expected_order) in [
            (0.0, vec![0, 2], vec![0, 2]),
            (1.0, vec![0, 1, 2], vec![1, 0, 2]),
            (2.0, vec![1], vec![1]),
            (1.0, vec![0, 1, 2], vec![1, 0, 2]),
        ] {
            let report = runtime.frame(time).unwrap();
            assert_eq!(report.active_entity_count, expected_active.len());
            assert_eq!(
                runtime
                    .active_entity_ids
                    .iter()
                    .copied()
                    .collect::<Vec<_>>(),
                expected_active
            );
            assert_eq!(runtime.active_update_sequential, expected_order);
            assert_eq!(runtime.active_update_parallel, expected_order);
            assert_eq!(
                runtime
                    .callback_log
                    .iter()
                    .filter(|record| record.stage == LifecycleStage::UpdateSequential)
                    .filter_map(|record| record.entity_id)
                    .collect::<Vec<_>>(),
                expected_order
            );
            let mut direct_seek = WatchRuntime::new(&watch, &level).unwrap();
            let sought = direct_seek.frame(time).unwrap();
            assert_eq!(
                direct_seek.active_entity_ids, runtime.active_entity_ids,
                "direct seek active entities at {time}"
            );
            assert_eq!(
                sought.active_entity_count, report.active_entity_count,
                "direct seek active count at {time}"
            );
            assert_eq!(
                direct_seek.active_update_sequential, runtime.active_update_sequential,
                "direct seek update order at {time}"
            );
        }
    }

    #[test]
    fn scheduled_life_changes_survive_frames_and_backward_seeks() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","preprocess":{"index":2}}],
            "nodes":[
                {"value":25.0}, {"value":4.0},
                {"func":"AddLifeScheduled","args":[0,1]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Worker","data":[]}]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();

        let first = runtime.frame(0.0).unwrap();
        assert_eq!(first.scheduled_life_changes.len(), 1);
        assert_eq!(first.scheduled_life_changes[0].value, 25.0);
        assert_eq!(first.scheduled_life_changes[0].time, 4.0);
        assert_eq!(first.scheduled_life_changes[0].requested_at, 0.0);

        let later = runtime.frame(8.0).unwrap();
        let seek_back = runtime.frame(1.0).unwrap();
        assert_eq!(later.scheduled_life_changes, first.scheduled_life_changes);
        assert_eq!(
            seek_back.scheduled_life_changes,
            first.scheduled_life_changes
        );
    }

    fn replay_gzip(json: &serde_json::Value) -> Vec<u8> {
        use std::io::Write;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder
            .write_all(&serde_json::to_vec(json).unwrap())
            .unwrap();
        encoder.finish().unwrap()
    }

    fn fixture(callback: usize, nodes: Value, entities: usize) -> (WatchData, LevelData) {
        let watch = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","updateParallel":{"index":callback}}],
            "nodes":nodes
        }))
        .unwrap();
        let level = serde_json::from_value(serde_json::json!({
            "entities":(0..entities).map(|_| serde_json::json!({
                "archetype":"Worker","data":[]
            })).collect::<Vec<_>>()
        }))
        .unwrap();
        (watch, level)
    }

    #[test]
    fn watch_memory_lengths_custom_drive_imports_strides_bounds_and_callback_persistence() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "entityMemoryLength": 3,
            "entityDataLength": 40,
            "entitySharedMemoryLength": 40,
            "archetypes":[{
                "name":"Worker",
                "imports":[{"name":"FAR","index":39}],
                "preprocess":{"index":31},
                "initialize":{"index":37}
            }],
            "nodes":[
                {"value":4003}, {"value":0}, {"func":"Get","args":[0,1]},
                {"value":4000}, {"value":2}, {"func":"Set","args":[3,4,2]},
                {"value":3}, {"value":999}, {"func":"Set","args":[3,6,7]},
                {"func":"Get","args":[3,6]},
                {"value":2001}, {"func":"Set","args":[10,2,9]},
                {"value":4001}, {"value":39}, {"func":"Get","args":[12,13]},
                {"value":2003}, {"func":"Set","args":[15,2,14]},
                {"value":4001}, {"value":40},
                {"func":"Set","args":[17,18,7]}, {"func":"Get","args":[17,18]},
                {"value":2004}, {"func":"Set","args":[21,2,20]},
                {"value":4002}, {"value":39}, {"func":"Set","args":[23,24,2]},
                {"value":40}, {"func":"Set","args":[23,26,7]},
                {"func":"Get","args":[23,26]}, {"value":2005},
                {"func":"Set","args":[29,2,28]},
                {"func":"Execute","args":[5,8,11,16,19,22,25,27,30]},
                {"value":4002}, {"value":39}, {"func":"Get","args":[32,33]},
                {"value":4000}, {"value":0}, {"func":"Set","args":[35,36,34]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Worker","data":[{"name":"FAR","value":11}]},
                {"archetype":"Worker","data":[{"name":"FAR","value":22}]}
            ]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        assert_eq!(runtime.context.entity_memory_length, Some(3));
        assert_eq!(runtime.context.entity_data_length, Some(40));
        assert_eq!(runtime.context.entity_shared_memory_length, Some(40));
        assert_eq!(runtime.context.entity_data_array.read().unwrap().len(), 80);
        assert_eq!(
            runtime
                .context
                .entity_shared_memory_array
                .read()
                .unwrap()
                .len(),
            80
        );
        assert_eq!(runtime.context.entity_data_array.read().unwrap()[39], 11.0);
        assert_eq!(runtime.context.entity_data_array.read().unwrap()[79], 22.0);

        runtime.preprocess().unwrap();
        let data = runtime.context.entity_data_array.read().unwrap();
        let shared = runtime.context.entity_shared_memory_array.read().unwrap();
        for entity_id in 0..2 {
            assert_eq!(data[entity_id * 40 + 39], [11.0, 22.0][entity_id]);
            assert_eq!(shared[entity_id * 40 + 39], entity_id as f64);
            assert!(shared[entity_id * 40..entity_id * 40 + 39]
                .iter()
                .all(|value| *value == 0.0));
            assert_eq!(
                runtime.entities[entity_id].memory.get(4000, 2),
                entity_id as f64
            );
            assert_eq!(runtime.entities[entity_id].memory.get(4000, 3), 0.0);
            assert_eq!(runtime.global_memory.get(2001, entity_id), 0.0);
            assert_eq!(runtime.global_memory.get(2004, entity_id), 0.0);
            assert_eq!(runtime.global_memory.get(2005, entity_id), 0.0);
            assert_eq!(
                runtime.global_memory.get(2003, entity_id),
                [11.0, 22.0][entity_id]
            );
        }
        drop(data);
        drop(shared);

        // Initialize reads the Shared Memory value written during preprocess
        // and persists it into Entity Memory across callback invocations.
        runtime.frame(0.0).unwrap();
        for entity_id in 0..2 {
            assert_eq!(
                runtime.entities[entity_id].memory.get(4000, 0),
                entity_id as f64
            );
            assert_eq!(
                runtime.entities[entity_id].memory.get(4000, 2),
                entity_id as f64
            );
        }
    }

    #[test]
    fn watch_memory_lengths_omitted_match_explicit_legacy_storage_sizes() {
        let mut omitted_json = serde_json::json!({
            "archetypes":[{"name":"Worker","imports":[{"name":"A","index":31}]}],
            "nodes":[]
        });
        let mut explicit_json = omitted_json.clone();
        explicit_json["entityMemoryLength"] = serde_json::json!(64);
        explicit_json["entityDataLength"] = serde_json::json!(32);
        explicit_json["entitySharedMemoryLength"] = serde_json::json!(32);
        let omitted: WatchData = serde_json::from_value(omitted_json.take()).unwrap();
        let explicit: WatchData = serde_json::from_value(explicit_json).unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Worker","data":[{"name":"A","value":7}]},
                {"archetype":"Worker","data":[{"name":"A","value":9}]}
            ]
        }))
        .unwrap();
        let omitted_runtime = WatchRuntime::new(&omitted, &level).unwrap();
        let explicit_runtime = WatchRuntime::new(&explicit, &level).unwrap();
        assert_eq!(omitted_runtime.context.entity_memory_length, Some(64));
        assert_eq!(omitted_runtime.context.entity_data_length, Some(32));
        assert_eq!(
            omitted_runtime.context.entity_shared_memory_length,
            Some(32)
        );
        assert_eq!(
            *omitted_runtime.context.entity_data_array.read().unwrap(),
            *explicit_runtime.context.entity_data_array.read().unwrap()
        );
        assert_eq!(
            *omitted_runtime
                .context
                .entity_shared_memory_array
                .read()
                .unwrap(),
            *explicit_runtime
                .context
                .entity_shared_memory_array
                .read()
                .unwrap()
        );
        assert_eq!(
            omitted_runtime.entities[0].entity_data,
            explicit_runtime.entities[0].entity_data
        );
        assert_eq!(
            omitted_runtime.entities[1].entity_data,
            explicit_runtime.entities[1].entity_data
        );
    }

    #[test]
    fn watch_memory_lengths_zero_are_empty_and_all_invalid_accesses_are_safe() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "entityMemoryLength": 0,
            "entityDataLength": 0,
            "entitySharedMemoryLength": 0,
            "archetypes":[{"name":"Worker","preprocess":{"index":19}}],
            "nodes":[
                {"value":4000}, {"value":0}, {"value":13}, {"func":"Set","args":[0,1,2]},
                {"func":"Get","args":[0,1]}, {"value":6000},
                {"value":4003}, {"func":"Get","args":[6,1]}, {"func":"Set","args":[5,7,4]},
                {"value":4001}, {"func":"Set","args":[9,1,2]},
                {"func":"Get","args":[9,1]}, {"value":6001}, {"func":"Set","args":[12,7,11]},
                {"value":4002}, {"func":"Set","args":[14,1,2]},
                {"func":"Get","args":[14,1]}, {"value":6002}, {"func":"Set","args":[17,7,16]},
                {"func":"Execute","args":[3,8,10,13,15,18]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Worker","data":[]}]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        assert!(runtime.context.entity_data_array.read().unwrap().is_empty());
        assert!(runtime
            .context
            .entity_shared_memory_array
            .read()
            .unwrap()
            .is_empty());
        runtime.preprocess().unwrap();
        assert_eq!(runtime.entities[0].memory.get(4000, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6000, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6001, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6002, 0), 0.0);
    }

    #[test]
    fn watch_memory_lengths_negative_indices_read_zero_and_ignore_writes() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "entityMemoryLength": 1,
            "entityDataLength": 1,
            "entitySharedMemoryLength": 1,
            "archetypes":[{"name":"Worker","preprocess":{"index":20}}],
            "nodes":[
                {"value":4000}, {"value":-1}, {"value":77}, {"func":"Set","args":[0,1,2]},
                {"func":"Get","args":[0,1]}, {"value":6000},
                {"value":4003}, {"value":0}, {"func":"Get","args":[6,7]},
                {"func":"Set","args":[5,8,4]},
                {"value":4001}, {"func":"Set","args":[10,1,2]},
                {"func":"Get","args":[10,1]}, {"value":6001}, {"func":"Set","args":[13,8,12]},
                {"value":4002}, {"func":"Set","args":[15,1,2]},
                {"func":"Get","args":[15,1]}, {"value":6002}, {"func":"Set","args":[18,8,17]},
                {"func":"Execute","args":[3,9,11,14,16,19]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Worker","data":[]}]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.preprocess().unwrap();
        assert_eq!(runtime.entities[0].memory.get(4000, 0), 0.0);
        assert_eq!(runtime.context.entity_data_array.read().unwrap()[0], 0.0);
        assert_eq!(
            runtime.context.entity_shared_memory_array.read().unwrap()[0],
            0.0
        );
        assert_eq!(runtime.global_memory.get(6000, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6001, 0), 0.0);
        assert_eq!(runtime.global_memory.get(6002, 0), 0.0);
    }

    #[test]
    fn watch_memory_lengths_reject_bad_imports_and_unsafe_array_sizes() {
        let bad_import: WatchData = serde_json::from_value(serde_json::json!({
            "entityDataLength": 40,
            "archetypes":[{"name":"Worker","imports":[{"name":"TOO_FAR","index":40}]}]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Worker","data":[]}]
        }))
        .unwrap();
        assert!(WatchRuntime::new(&bad_import, &level)
            .err()
            .unwrap()
            .to_string()
            .contains("import index 40"));

        let oversized: WatchData = serde_json::from_value(serde_json::json!({
            "entityDataLength": 2147483647
        }))
        .unwrap();
        assert!(WatchRuntime::new(&oversized, &level)
            .err()
            .unwrap()
            .to_string()
            .contains("renderer's 256 MiB safety limit"));
        assert!(checked_watch_memory_lengths(&bad_import, usize::MAX).is_err());
    }

    #[test]
    fn watch_memory_lengths_spawned_entity_prefix_is_configured() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "entityMemoryLength": 3,
            "entityDataLength": 0,
            "entitySharedMemoryLength": 0,
            "archetypes":[{"name":"Spawned"}],
            "updateSpawn":5,
            "nodes":[
                {"value":0}, {"value":10}, {"value":20}, {"value":30}, {"value":40},
                {"func":"Spawn","args":[0,1,2,3,4]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        let report = runtime.frame(0.0).unwrap();
        assert_eq!(report.spawned, vec![0]);
        assert!(runtime.entities[0].spawned);
        assert!(!runtime.entities[0].has_entity_data);
        assert!(!runtime.entities[0].has_shared_memory);
        assert_eq!(runtime.entities[0].memory.get(4000, 0), 10.0);
        assert_eq!(runtime.entities[0].memory.get(4000, 2), 30.0);
        assert_eq!(runtime.entities[0].memory.get(4000, 3), 0.0);
        assert!(runtime.context.entity_data_array.read().unwrap().is_empty());
        assert!(runtime
            .context
            .entity_shared_memory_array
            .read()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn replay_stream_decoder_accumulates_delta_keys_and_values() {
        let replay = replay_gzip(&serde_json::json!({
            "streams":[{"id":7,"keys":[1,2],"values":[10,20]}]
        }));
        let streams = WatchReplayStreams::from_gzip_json(&replay).unwrap();
        assert_eq!(streams.len(), 1);
        assert_eq!(
            streams.streams[&stream_table_key(7.0)],
            vec![(1.0, 10.0), (3.0, 30.0)]
        );
    }

    #[test]
    fn replay_stream_decoder_keeps_order_and_replaces_repeated_ids() {
        let replay = replay_gzip(&serde_json::json!({
            "streams":[
                {"id":2.5,"keys":[9],"values":[9]},
                {"id":2.5,"keys":[5,-3,1,-10],"values":[1,1,1,1]},
                {"id":-0.0,"keys":[16777216,1],"values":[0,0]}
            ]
        }));
        let streams = WatchReplayStreams::from_gzip_json(&replay).unwrap();
        assert_eq!(streams.len(), 2);
        assert_eq!(
            streams.streams[&stream_table_key(2.5)],
            vec![(5.0, 1.0), (2.0, 2.0), (3.0, 3.0), (-7.0, 4.0)]
        );
        // 16777216 + 1 rounds back down in binary32.
        assert_eq!(
            streams.streams[&stream_table_key(0.0)],
            vec![(16_777_216.0, 0.0), (16_777_216.0, 0.0)]
        );
    }

    #[test]
    fn replay_stream_decoder_rejects_malformed_or_ambiguous_streams() {
        let uncompressed = serde_json::to_vec(&serde_json::json!({"streams":[]})).unwrap();
        assert!(WatchReplayStreams::from_gzip_json(&uncompressed).is_err());

        for json in [
            serde_json::json!({"streams":[{"id":1,"keys":[1,2],"values":[10]}]}),
            serde_json::json!({"streams":[{"id":1,"keys":[1,1],"values":[1e308,1e308]}]}),
        ] {
            assert!(WatchReplayStreams::from_gzip_json(&replay_gzip(&json)).is_err());
        }
        assert!(checked_replay_entry_total(MAX_REPLAY_STREAM_ENTRIES, 1).is_err());
        assert_eq!(checked_replay_entry_total(10, 5).unwrap(), 15);
    }

    #[test]
    fn replay_streams_reach_watch_queries_through_the_runtime_host() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Probe","initialize":{"index":5}}],
            "nodes":[
                {"value":7}, {"value":2}, {"func":"StreamGetValue","args":[0,1]},
                {"value":4000}, {"value":0}, {"func":"Set","args":[3,4,2]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Probe","data":[]}]
        }))
        .unwrap();
        let replay = replay_gzip(&serde_json::json!({
            "streams":[{"id":7,"keys":[1,2],"values":[10,20]}]
        }));
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_replay_data_gzip(&replay).unwrap();
        runtime.frame(0.0).unwrap();
        assert_eq!(runtime.entities[0].memory.get(4000, 0), 20.0);
    }

    #[test]
    fn runtime_environment_replay_index_is_one_only_when_replay_data_is_attached() {
        let watch: WatchData =
            serde_json::from_value(serde_json::json!({"archetypes":[],"nodes":[]})).unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let replay_index =
            |runtime: &WatchRuntime<'_>| runtime.global_memory.get(RUNTIME_ENVIRONMENT, 4);

        // Negative: no Replay Data attached leaves index 4 untouched (unset, 0).
        let mut without = WatchRuntime::new(&watch, &level).unwrap();
        assert_eq!(replay_index(&without), 0.0);
        without.preprocess().unwrap();
        assert_eq!(replay_index(&without), 0.0);

        // Positive: an attached Replay Data resource is a replay session (1 = yes).
        let replay = replay_gzip(&serde_json::json!({
            "streams":[{"id":7,"keys":[1],"values":[10]}]
        }));
        let mut with = WatchRuntime::new(&watch, &level).unwrap();
        with.set_replay_data_gzip(&replay).unwrap();
        assert_eq!(replay_index(&with), 1.0);
        with.preprocess().unwrap();
        assert_eq!(replay_index(&with), 1.0);
    }

    #[test]
    fn replay_streams_must_be_attached_before_watch_execution() {
        let watch: WatchData =
            serde_json::from_value(serde_json::json!({"archetypes":[],"nodes":[]})).unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.preprocess().unwrap();
        assert!(runtime
            .set_replay_streams(WatchReplayStreams::default())
            .is_err());
    }

    #[test]
    fn approximate_watch_warnings_are_deduplicated_into_the_job_log() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","preprocess":{"index":9}}],
            "nodes":[
                {"value":7}, {"value":3}, {"value":30},
                {"func":"StreamSet","args":[0,1,2]},
                {"value":88}, {"func":"StackPush","args":[4]},
                {"value":0}, {"value":1}, {"func":"Random","args":[6,7]},
                {"func":"Execute","args":[3,5,8]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Worker","data":[]},
                {"archetype":"Worker","data":[]}
            ]
        }))
        .unwrap();
        struct RecordingHostControl {
            messages: Arc<std::sync::Mutex<Vec<String>>>,
            logged_once: Arc<std::sync::Mutex<BTreeMap<String, String>>>,
        }
        impl WatchHostControl for RecordingHostControl {
            fn check_cancelled(&self) -> anyhow::Result<()> {
                Ok(())
            }
            fn is_cancelled(&self) -> bool {
                false
            }
            fn log(&self, message: String) {
                self.messages.lock().unwrap().push(message);
            }
            fn log_once(&self, key: String, message: String) -> bool {
                let mut logged = self.logged_once.lock().unwrap();
                if logged.contains_key(&key) {
                    return false;
                }
                logged.insert(key, message.clone());
                drop(logged);
                self.log(message);
                true
            }
            fn logged_once_messages(&self) -> Vec<String> {
                self.logged_once.lock().unwrap().values().cloned().collect()
            }
        }
        let messages = Arc::new(std::sync::Mutex::new(Vec::new()));
        let control = Arc::new(RecordingHostControl {
            messages: messages.clone(),
            logged_once: Arc::new(std::sync::Mutex::new(BTreeMap::new())),
        });
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_host_control(control.clone());
        runtime.preprocess().unwrap();
        let messages = messages.lock().unwrap();
        // StreamSet is a proven no-op in Sonolus v1.1.5 Watch mode
        // and emits no approximation warning.
        assert_eq!(messages.len(), 2);
        assert!(messages
            .iter()
            .any(|message| message.contains("Random/RandomInteger")));
        assert!(messages
            .iter()
            .any(|message| message.contains("stack operations")));
        assert_eq!(control.logged_once_messages(), messages.as_slice());
    }

    #[test]
    fn callback_evaluation_budget_scales_with_level_size_and_has_a_ceiling() {
        // Setup does not scale with the level: its work grows faster than the
        // entity count, so it has its own cap.
        assert_eq!(
            callback_evaluation_limit(0, LifecycleStage::Preprocess),
            crate::runtime::MAX_PREPROCESS_EVALUATIONS
        );
        assert_eq!(
            callback_evaluation_limit(0, LifecycleStage::UpdateParallel),
            MIN_CALLBACK_EVALUATIONS
        );
        assert_eq!(
            callback_evaluation_limit(1_131, LifecycleStage::UpdateParallel),
            MIN_CALLBACK_EVALUATIONS
        );
        assert_eq!(
            callback_evaluation_limit(2_231, LifecycleStage::UpdateParallel),
            9_138_176
        );
        assert_eq!(
            callback_evaluation_limit(usize::MAX, LifecycleStage::UpdateParallel),
            MAX_CALLBACK_EVALUATIONS
        );
    }

    #[test]
    fn independent_preprocess_callbacks_run_in_parallel_and_commit_in_entity_order() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","preprocess":{"index":5}}],
            "nodes":[
                {"value":4000}, {"value":1}, {"value":4003}, {"value":0},
                {"func":"Get","args":[2,3]},
                {"func":"Set","args":[0,1,4]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":(0..256).map(|_| serde_json::json!({
                "archetype":"Worker","data":[]
            })).collect::<Vec<_>>()
        }))
        .unwrap();

        let mut serial = WatchRuntime::new(&watch, &level).unwrap();
        serial.set_parallel_updates(false, None).unwrap();
        serial.preprocess().unwrap();
        assert!(serial.parallel_workers.is_none());

        let mut parallel = WatchRuntime::new(&watch, &level).unwrap();
        parallel.set_parallel_updates(true, Some(4)).unwrap();
        parallel.set_profiling(true);
        parallel.preprocess().unwrap();

        assert_eq!(parallel.callback_log, serial.callback_log);
        assert_eq!(
            parallel.global_memory.get(4000, 1),
            serial.global_memory.get(4000, 1)
        );
        for id in 0..256 {
            assert_eq!(parallel.entities[id].memory.get(4000, 1), id as f64);
            assert_eq!(
                parallel.entities[id].memory.get(4000, 1),
                serial.entities[id].memory.get(4000, 1)
            );
        }
        assert_eq!(parallel.frame_profile.parallel_callbacks, 256);
        assert_eq!(parallel.frame_profile.parallel_batches, 1);
        assert!(parallel.parallel_workers.is_some());
    }

    #[test]
    fn preprocess_host_array_writes_remain_ordered() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","preprocess":{"index":3}}],
            "nodes":[
                {"value":4001}, {"value":0}, {"value":42},
                {"func":"Set","args":[0,1,2]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":[
                {"archetype":"Worker","data":[]},
                {"archetype":"Worker","data":[]},
                {"archetype":"Worker","data":[]}
            ]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_profiling(true);
        runtime.preprocess().unwrap();

        assert!(runtime.parallel_workers.is_none());
        assert_eq!(runtime.frame_profile.parallel_callbacks, 0);
        let array = runtime.context.entity_data_array.read().unwrap();
        for entity_id in 0..3 {
            assert_eq!(array[entity_id * 32], 42.0);
            assert!(array[entity_id * 32 + 1..entity_id * 32 + 32]
                .iter()
                .all(|value| *value == 0.0));
        }
    }

    #[test]
    fn parallel_initialize_error_preserves_committed_prefix_and_discards_suffix() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Worker","initialize":{"index":7}}],
            "nodes":[
                {"value":4003}, {"value":0}, {"func":"Get","args":[0,1]},
                {"value":128}, {"func":"Less","args":[2,3]},
                {"value":1}, {"func":"IntentionalTestFailure","args":[]},
                {"func":"If","args":[4,5,6]}
            ]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities":(0..256).map(|_| serde_json::json!({
                "archetype":"Worker","data":[]
            })).collect::<Vec<_>>()
        }))
        .unwrap();

        let mut serial = WatchRuntime::new(&watch, &level).unwrap();
        serial.set_parallel_updates(false, None).unwrap();
        let serial_error = serial.frame(0.0).unwrap_err().to_string();

        let mut parallel = WatchRuntime::new(&watch, &level).unwrap();
        parallel.set_parallel_updates(true, Some(4)).unwrap();
        let parallel_error = parallel.frame(0.0).unwrap_err().to_string();

        assert!(serial_error.contains("entity 128 (Worker) Initialize callback node 7"));
        assert!(parallel_error.contains("entity 128 (Worker) Initialize callback node 7"));
        for id in 0..256 {
            assert_eq!(serial.entities[id].initialized, id < 128);
            assert_eq!(parallel.entities[id].initialized, id < 128);
        }
    }

    #[test]
    fn binds_five_engine_visibility_pairs_to_runtime_ui_block() {
        let watch: WatchData =
            serde_json::from_value(serde_json::json!({"archetypes":[],"nodes":[]})).unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime
            .bind_engine_ui_configuration(&serde_json::json!({"ui":{
                "menuVisibility":{"scale":0.5,"alpha":0.2},
                "judgmentVisibility":{"scale":0.6,"alpha":0.3},
                "comboVisibility":{"scale":0.7,"alpha":0.4},
                "primaryMetricVisibility":{"scale":0.8,"alpha":0.5},
                "secondaryMetricVisibility":{"scale":0.9,"alpha":0.6}
            }}))
            .unwrap();
        assert_eq!(
            (0..10)
                .map(|i| runtime.global_memory.get(RUNTIME_UI_CONFIGURATION, i))
                .collect::<Vec<_>>(),
            [
                f64::from(0.5f32),
                f64::from(0.2f32),
                f64::from(0.6f32),
                f64::from(0.3f32),
                f64::from(0.7f32),
                f64::from(0.4f32),
                f64::from(0.8f32),
                f64::from(0.5f32),
                f64::from(0.9f32),
                f64::from(0.6f32),
            ]
        );
        assert!(runtime
            .bind_engine_ui_configuration(
                &serde_json::json!({"ui":{"menuVisibility":{"scale":"bad","alpha":1}}})
            )
            .is_err());

        // A host with its own HUD reports every element as hidden.
        runtime.hide_engine_drawn_ui();
        assert!(
            (0..10).all(|i| runtime.global_memory.get(RUNTIME_UI_CONFIGURATION, i) == 0.0),
            "scale and alpha must both be zero"
        );
    }

    #[test]
    fn parallel_update_matches_ordered_results_and_single_thread_opt_out_stays_lazy() {
        let (watch, level) = fixture(
            5,
            serde_json::json!([
                {"value":7},
                {"value":1},
                {"func":"Play","args":[0,1]},
                {"value":3},
                {"func":"DebugLog","args":[3]},
                {"func":"Execute","args":[2,4]}
            ]),
            256,
        );
        let mut serial = WatchRuntime::new(&watch, &level).unwrap();
        serial.set_parallel_updates(false, None).unwrap();
        serial.set_profiling(true);
        let serial_report = serial.frame(0.0).unwrap();
        assert!(serial.parallel_workers.is_none());

        let mut parallel = WatchRuntime::new(&watch, &level).unwrap();
        parallel.set_parallel_updates(true, Some(3)).unwrap();
        parallel.set_profiling(true);
        let parallel_report = parallel.frame(0.0).unwrap();

        assert_eq!(parallel_report.callbacks, serial_report.callbacks);
        assert_eq!(parallel_report.audio_events, serial_report.audio_events);
        assert_eq!(parallel_report.debug_events, serial_report.debug_events);
        assert_eq!(
            parallel_report.function_counts,
            serial_report.function_counts
        );
        assert_eq!(parallel_report.vm_evaluations, serial_report.vm_evaluations);
        assert_eq!(parallel_report.display_list, serial_report.display_list);
        assert_eq!(
            parallel_report.runtime_update_after_callbacks,
            serial_report.runtime_update_after_callbacks
        );
        assert!(parallel_report.runtime_profile.parallel_callbacks >= 8);
        assert!(parallel_report.runtime_profile.parallel_batches > 0);
        assert!(parallel_report.runtime_profile.parallel_worker_busy > Duration::ZERO);
        assert!(parallel_report.runtime_profile.parallel_worker_slots <= 3);
    }

    #[test]
    fn update_parallel_cannot_write_level_memory() {
        let (watch, level) = fixture(
            3,
            serde_json::json!([
                {"value":2000},
                {"value":0},
                {"value":1},
                {"func":"Set","args":[0,1,2]}
            ]),
            1,
        );
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_parallel_updates(true, Some(3)).unwrap();

        // Verified against Sonolus v1.1.5 Watch semantics for denied writes
        // (write-access table): a denied write
        // skips the write without throwing and leaves Level Memory untouched.
        assert!(runtime.frame(0.0).is_ok());
        assert_eq!(runtime.global_memory.get(2000, 0), 0.0);
    }

    #[test]
    fn shared_loop_ids_are_assigned_in_callback_order_without_a_worker_pool() {
        let (watch, level) = fixture(
            1,
            serde_json::json!([
                {"value":7},
                {"func":"PlayLoopedScheduled","args":[0,0]}
            ]),
            5,
        );
        // Handles are draws from the shared generator, so callback order alone
        // decides them: two runs agree and no two loops share one.
        let run = || {
            let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
            runtime.context.effect_clips.insert(7);
            runtime.set_profiling(true);
            let report = runtime.frame(0.0).unwrap();
            assert_eq!(report.runtime_profile.parallel_batches, 0);
            assert!(runtime.parallel_workers.is_none());
            report
                .scheduled_looped_effects
                .iter()
                .map(|effect| effect.instance_id)
                .collect::<Vec<_>>()
        };
        let ids = run();
        assert_eq!(ids.len(), 5);
        assert_eq!(
            ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
            5
        );
        assert_eq!(ids, run());
    }

    #[cfg(windows)]
    #[test]
    fn deferred_gcc_selection_uses_vm_when_background_program_is_not_ready() {
        let mut watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[],
            "nodes":[{"value":1},{"value":2},{"func":"Add","args":[0,1]},{"func":"Add","args":[2,1]}]
        }))
        .unwrap();
        Arc::make_mut(&mut watch.nodes).push(
            serde_json::from_value(serde_json::json!({
                "value": std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos() as f64
            }))
            .unwrap(),
        );
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities":[]})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_execution_mode_with_compile_policy(WatchExecutionMode::SonoGcc, false);
        if runtime
            .execution_mode_status()
            .contains("unsupported in renderer-core")
        {
            return;
        }
        assert!(runtime.sono_gcc_program.is_none());
        assert!(runtime.sono_gcc_pending.is_some());
        assert!(runtime
            .execution_mode_status()
            .contains("using Sono VM until it is ready"));

        crate::sono_gcc::precompile_with_progress(&watch, || {}).unwrap();
        runtime.set_execution_mode_with_compile_policy(WatchExecutionMode::SonoGcc, false);
        assert!(runtime.sono_gcc_program.is_some());
        assert!(runtime.sono_gcc_pending.is_none());
        assert_eq!(
            runtime.sono_gcc_cache_hit,
            crate::sono_gcc::CacheHit::Process
        );
    }
}

#[cfg(test)]
mod watch_single_precision_import_tests {
    use super::{map_imports, LevelData, WatchArchetype, WatchData, WatchRuntime};
    use std::collections::BTreeMap;

    #[test]
    fn entity_imports_defaults_and_runtime_background_use_binary32_values() {
        let archetype: WatchArchetype = serde_json::from_value(serde_json::json!({
            "name": "Worker",
            "imports": [
                {"name": "observed", "index": 0},
                {"name": "defaulted", "index": 1, "def": 1.0000000596046448}
            ]
        }))
        .unwrap();
        let imports = map_imports(
            &archetype,
            &serde_json::json!([{"name": "observed", "value": 16_777_217.0}]),
            &BTreeMap::new(),
            0,
            2,
        )
        .unwrap();
        assert_eq!(imports, [16_777_216.0, f64::from(1.0f32)]);

        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": []
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities": []})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime
            .set_runtime_background_quad([
                [1.0000000596046448, 0.0],
                [0.0, 1.0],
                [1.0, 1.0],
                [1.0, 0.0],
            ])
            .unwrap();
        assert_eq!(
            runtime.context.runtime_background.read().unwrap()[0],
            f64::from(1.0f32)
        );
    }
}

#[cfg(test)]
mod engine_rom_binding_tests {
    use super::*;

    #[test]
    fn engine_rom_binding_decodes_little_endian_f32_values_and_rejects_partial_values() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": []
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({"entities": []})).unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        let values = [
            f32::from_bits(0x3f80_0001),
            -0.0f32,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ];
        let bytes = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();

        runtime.bind_engine_rom(&bytes).unwrap();
        let bound = runtime.context.engine_rom.clone();
        assert_eq!(bound[0], f64::from(values[0]));
        assert_eq!(bound[1].to_bits(), (-0.0f64).to_bits());
        assert!(bound[2].is_infinite() && bound[2].is_sign_positive());
        assert!(bound[3].is_infinite() && bound[3].is_sign_negative());
        assert!(bound[4].is_nan());

        assert!(runtime.bind_engine_rom(&[1, 2, 3]).is_err());
        assert_eq!(runtime.context.engine_rom.len(), bound.len());
        assert!(
            runtime
                .context
                .engine_rom
                .iter()
                .zip(bound.iter())
                .all(|(actual, expected)| actual == expected
                    || (actual.is_nan() && expected.is_nan()))
        );
    }
}

#[cfg(test)]
mod standard_timescale_level_entity_tests {
    use super::*;

    fn level() -> LevelData {
        serde_json::from_value(serde_json::json!({
            "entities": [
                {"archetype":"#BPM_CHANGE","data":[
                    {"name":"#BEAT","value":0.0},
                    {"name":"#BPM","value":120.0}
                ]},
                {"archetype":"#BPM_CHANGE","data":[
                    {"name":"#BEAT","value":4.0},
                    {"name":"#BPM","value":60.0}
                ]},
                {"archetype":"#TIMESCALE_CHANGE","data":[
                    {"name":"#BEAT","value":-4.0},
                    {"name":"#TIMESCALE","value":0.5}
                ]},
                {"archetype":"#TIMESCALE_CHANGE","data":[
                    {"name":"#BEAT","value":2.0},
                    {"name":"#TIMESCALE","value":2.0}
                ]},
                {"archetype":"#TIMESCALE_CHANGE","data":[
                    {"name":"#BEAT","value":6.0},
                    {"name":"#TIMESCALE","value":0.25}
                ]}
            ]
        }))
        .unwrap()
    }

    fn assert_standard_maps(watch: &WatchData) {
        let level = level();
        let runtime = WatchRuntime::new(watch, &level).unwrap();
        assert_eq!(runtime.context.bpm_map, vec![(0.0, 120.0), (4.0, 60.0)]);
        assert_eq!(
            runtime.context.timescale_map,
            vec![(-2.0, 0.5), (1.0, 2.0), (4.0, 0.25)]
        );
        assert_eq!(
            runtime.context.time_map,
            vec![(-2.0, -2.0), (1.0, -0.5), (4.0, 5.5)]
        );
        assert_eq!(runtime.context.scaled_time(3.0).unwrap(), 3.5);
        assert_eq!(runtime.context.time_to_timescale(1.0).unwrap(), 2.0);
        assert_eq!(runtime.context.time_to_timescale(4.0).unwrap(), 0.25);
    }

    #[test]
    fn standard_level_entities_build_maps_without_watch_archetype_declarations() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": []
        }))
        .unwrap();
        assert_standard_maps(&watch);
    }

    #[test]
    fn standard_level_entities_resolve_reordered_watch_imports_by_name() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{
                "name":"#TIMESCALE_CHANGE",
                "imports":[
                    {"name":"#TIMESCALE","index":1},
                    {"name":"#BEAT","index":0}
                ]
            }],
            "nodes": []
        }))
        .unwrap();
        assert_standard_maps(&watch);
    }

    #[test]
    fn standard_timing_entities_reject_missing_or_nonnumeric_required_fields() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": []
        }))
        .unwrap();
        for (archetype, data, expected) in [
            (
                "#BPM_CHANGE",
                serde_json::json!([{"name":"#BPM","value":120.0}]),
                "#BEAT",
            ),
            (
                "#TIMESCALE_CHANGE",
                serde_json::json!([{"name":"#BEAT","value":2.0}]),
                "#TIMESCALE",
            ),
            (
                "#TIMESCALE_CHANGE",
                serde_json::json!([
                    {"name":"#BEAT","value":2.0},
                    {"name":"#TIMESCALE","ref":"Target"}
                ]),
                "numeric data field #TIMESCALE",
            ),
        ] {
            let level: LevelData = serde_json::from_value(serde_json::json!({
                "entities":[{"archetype":archetype,"data":data}]
            }))
            .unwrap();
            let error = WatchRuntime::new(&watch, &level).err().unwrap().to_string();
            assert!(error.contains(expected), "{archetype}: {error}");
        }
    }

    #[test]
    fn runtime_mode_activation_matrix_and_compiler_gating() {
        use crate::experimental_vm::RuntimeMode;

        let standard_watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{"func": "Add", "args": []}]
        }))
        .unwrap();
        let extended_watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{"func": "Fma", "args": []}]
        }))
        .unwrap();
        let empty_level: LevelData = serde_json::from_value(serde_json::json!({
            "entities": []
        }))
        .unwrap();

        let cases = [
            (false, false, false, RuntimeMode::Strict),
            (false, false, true, RuntimeMode::Strict),
            (false, true, false, RuntimeMode::Strict),
            (false, true, true, RuntimeMode::Strict),
            (true, false, false, RuntimeMode::Strict),
            (true, false, true, RuntimeMode::Additive),
            (true, true, false, RuntimeMode::FullExperimental),
            (true, true, true, RuntimeMode::FullExperimental),
        ];

        for (gui, env, is_extended, expected) in cases {
            let watch = if is_extended {
                &extended_watch
            } else {
                &standard_watch
            };
            let mut runtime = WatchRuntime::new(watch, &empty_level).unwrap();
            assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);

            runtime.set_experimental_mode_enabled_with_env(gui, env);
            assert_eq!(
                runtime.runtime_mode(),
                expected,
                "matrix mismatch for (gui={gui}, env={env}, ext={is_extended})"
            );

            // Standard engine in Additive toggle stays Strict and retains compiler eligibility.
            if expected == RuntimeMode::Strict {
                assert!(runtime.runtime_mode().allows_sono_gcc());
                runtime.set_execution_mode_with_compile_policy(WatchExecutionMode::SonoGcc, false);
                assert_eq!(runtime.execution_mode, WatchExecutionMode::SonoGcc);
            } else {
                // Extended engine in Additive mode and ANY engine in FullExperimental
                // must force Interpreter and cannot enter SonoGcc.
                assert!(!runtime.runtime_mode().allows_sono_gcc());
                runtime.set_execution_mode(WatchExecutionMode::SonoGcc);
                assert_eq!(runtime.execution_mode, WatchExecutionMode::Interpreter);
                assert!(runtime.sono_gcc_program.is_none());
            }
        }
    }

    #[test]
    fn strict_mode_keeps_experimental_memory_unallocated() {
        use crate::experimental_vm::RuntimeMode;

        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{"func": "Add", "args": []}]
        }))
        .unwrap();
        let empty_level: LevelData = serde_json::from_value(serde_json::json!({
            "entities": []
        }))
        .unwrap();

        let runtime = WatchRuntime::new(&watch, &empty_level).unwrap();
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(runtime.experimental_memory().is_none());

        let checkpoint = runtime.capture_checkpoint().unwrap();
        assert!(checkpoint.experimental_memory.is_none());
    }

    #[test]
    fn experimental_memory_checkpoint_restore_and_session_reset() {
        use crate::experimental_vm::RuntimeMode;

        let extended_watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{"func": "Fma", "args": []}]
        }))
        .unwrap();
        let empty_level: LevelData = serde_json::from_value(serde_json::json!({
            "entities": []
        }))
        .unwrap();

        let mut runtime = WatchRuntime::new(&extended_watch, &empty_level).unwrap();
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(runtime.experimental_memory().is_none());

        // Enter Additive mode (allocates ExperimentalMemory).
        runtime.set_experimental_mode_enabled_with_env(true, false);
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Additive);
        assert!(runtime.experimental_memory().is_some());

        let fp64_val: f64 = 1.0 + f64::EPSILON;
        let i64_val: i64 = -9_007_199_254_740_993; // -(2^53 + 1), loses precision if narrowed
        let u64_val: u64 = u64::MAX - 42;

        {
            let mem = runtime.experimental_memory_mut().unwrap();
            mem.set_f64(1, 0, fp64_val).unwrap();
            mem.set_f64(1, 1, -0.0).unwrap();
            mem.set_i64(2, 3, i64_val).unwrap();
            mem.set_u64(3, 7, u64_val).unwrap();
            mem.consume_fuel(17).unwrap();
        }

        let cp = runtime.capture_checkpoint().unwrap();
        assert!(cp.experimental_memory.is_some());

        // Mutate memory after checkpoint.
        {
            let mem = runtime.experimental_memory_mut().unwrap();
            mem.set_f64(1, 0, 99.5).unwrap();
            mem.set_f64(1, 1, 0.0).unwrap();
            mem.set_i64(2, 3, 123).unwrap();
            mem.set_u64(3, 7, 456).unwrap();
            mem.consume_fuel(100).unwrap();
        }

        // Restore checkpoint and verify exact bit-for-bit restoration.
        runtime.restore_checkpoint(&cp).unwrap();
        {
            let mem = runtime.experimental_memory().unwrap();
            assert_eq!(mem.get_f64(1, 0).to_bits(), fp64_val.to_bits());
            assert_eq!(mem.get_f64(1, 1).to_bits(), (-0.0_f64).to_bits());
            assert_eq!(mem.get_i64(2, 3), i64_val);
            assert_eq!(mem.get_u64(3, 7), u64_val);
            assert_eq!(mem.fuel_used, 17);
        }

        // Verify reset() clears all typed slots and fuel.
        runtime.experimental_memory_mut().unwrap().reset();
        {
            let mem = runtime.experimental_memory().unwrap();
            assert_eq!(mem.total_entries(), 0);
            assert_eq!(mem.get_f64(1, 0).to_bits(), 0.0_f64.to_bits());
            assert_eq!(mem.get_i64(2, 3), 0);
            assert_eq!(mem.get_u64(3, 7), 0);
            assert_eq!(mem.fuel_used, 0);
        }

        // Repopulate, then switch back to Strict and verify deallocation.
        runtime
            .experimental_memory_mut()
            .unwrap()
            .set_u64(0, 0, 777)
            .unwrap();
        runtime.set_experimental_mode_enabled_with_env(false, false);
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(runtime.experimental_memory().is_none());

        // Restoring a Strict checkpoint also clears ExperimentalMemory if present.
        let strict_cp = runtime.capture_checkpoint().unwrap();
        assert!(strict_cp.experimental_memory.is_none());
        runtime.set_experimental_mode_enabled_with_env(true, false);
        assert!(runtime.experimental_memory().is_some());
        assert_eq!(runtime.experimental_memory().unwrap().total_entries(), 0);
        assert_eq!(runtime.experimental_memory().unwrap().get_u64(0, 0), 0);
        runtime.restore_checkpoint(&strict_cp).unwrap();
        assert!(runtime.experimental_memory().is_none());
    }

    #[test]
    fn fp64_memory_opt_in_strict_additive_vs_full_experimental() {
        use crate::experimental_vm::RuntimeMode;
        let precise = 1.0_f64 + 1e-12;
        let narrowed = crate::watch_numeric::watch_single(precise);
        assert_eq!(narrowed, 1.0_f64);
        assert_ne!(precise.to_bits(), narrowed.to_bits());

        // Memory-level verification: Strict/default narrows via watch_single;
        // fp64_mode preserves full f64 across entity_mem, BTreeMap, and COW views.
        let mut strict_mem = Memory::new();
        assert!(!strict_mem.fp64_mode());
        strict_mem.set(ENTITY_MEMORY, 0, precise);
        strict_mem.set(2000, 1, precise);
        assert_eq!(
            strict_mem.get(ENTITY_MEMORY, 0).to_bits(),
            narrowed.to_bits()
        );
        assert_eq!(strict_mem.get(2000, 1).to_bits(), narrowed.to_bits());

        let mut fp64_global = Memory::new();
        fp64_global.set_fp64_mode(true);
        let mut fp64_entity = Memory::new();
        fp64_entity.set_fp64_mode(true);
        let mut view = Memory::callback_view(&fp64_global, &fp64_entity);
        assert!(view.fp64_mode());
        view.set(ENTITY_MEMORY, 0, precise);
        view.set(2000, 1, precise);
        assert_eq!(view.get(ENTITY_MEMORY, 0).to_bits(), precise.to_bits());
        assert_eq!(view.get(2000, 1).to_bits(), precise.to_bits());
        let (out_global, out_entity) = view.into_watch_entity_parts(ENTITY_MEMORY, &[]);
        assert!(out_global.fp64_mode());
        assert!(out_entity.fp64_mode());
        assert_eq!(
            out_entity.get(ENTITY_MEMORY, 0).to_bits(),
            precise.to_bits()
        );
        assert_eq!(out_global.get(2000, 1).to_bits(), precise.to_bits());

        // WatchRuntime mode matrix verification.
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{
                "name": "Test",
                "hasInput": false,
                "preprocess": {"index": 0},
                "spawnTime": {"index": 0},
                "spawnOrder": {"index": 0},
                "shouldSpawn": {"index": 0},
                "initialize": {"index": 0},
                "updateSequential": {"index": 0},
                "updateParallel": {"index": 0},
                "terminate": {"index": 0},
                "exports": []
            }],
            "nodes": [{"value": 0.0}]
        }))
        .unwrap();
        let watch_ext: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{
                "name": "Test",
                "hasInput": false,
                "preprocess": {"index": 0},
                "spawnTime": {"index": 0},
                "spawnOrder": {"index": 0},
                "shouldSpawn": {"index": 0},
                "initialize": {"index": 0},
                "updateSequential": {"index": 0},
                "updateParallel": {"index": 0},
                "terminate": {"index": 0},
                "exports": []
            }],
            "nodes": [{"func": "Fma", "args": []}]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "entities": [{"archetype": "Test", "data": []}]
        }))
        .unwrap();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();

        // Strict (default) narrows.
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(!runtime.global_memory.fp64_mode());
        runtime.global_memory.set(ENTITY_MEMORY, 0, precise);
        runtime.global_memory.set(2000, 0, precise);
        assert_eq!(runtime.global_memory.get(ENTITY_MEMORY, 0), 1.0);
        assert_eq!(runtime.global_memory.get(2000, 0), 1.0);

        // Additive (gui=true, env=false) stays narrowed.
        let mut runtime_add = WatchRuntime::new(&watch_ext, &level).unwrap();
        runtime_add.set_experimental_mode_enabled_with_env(true, false);
        assert_eq!(runtime_add.runtime_mode(), RuntimeMode::Additive);
        assert!(!runtime_add.global_memory.fp64_mode());
        assert!(!runtime_add.entities[0].memory.fp64_mode());
        runtime_add.entities[0]
            .memory
            .set(ENTITY_MEMORY, 0, precise);
        assert_eq!(runtime_add.entities[0].memory.get(ENTITY_MEMORY, 0), 1.0);

        // FullExperimental (gui=true, env=true) preserves full FP64 precision.
        runtime.set_experimental_mode_enabled_with_env(true, true);
        assert_eq!(runtime.runtime_mode(), RuntimeMode::FullExperimental);
        assert!(runtime.global_memory.fp64_mode());
        assert!(runtime.entities[0].memory.fp64_mode());
        runtime.global_memory.set(2000, 2, precise);
        runtime.entities[0].memory.set(ENTITY_MEMORY, 0, precise);
        assert_eq!(
            runtime.global_memory.get(2000, 2).to_bits(),
            precise.to_bits()
        );
        assert_eq!(
            runtime.entities[0].memory.get(ENTITY_MEMORY, 0).to_bits(),
            precise.to_bits()
        );

        // Precision-sensitive VM arithmetic (Add(1.0, 1e-12)):
        // Strict narrows to 1.0, FullExperimental preserves exact f64.
        let arith_watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [
                {"func": "Add", "args": [1, 2]},
                {"value": 1.0},
                {"value": 1e-12}
            ]
        }))
        .unwrap();
        let mut strict_vm = WatchVm::new(&arith_watch.nodes);
        assert_eq!(strict_vm.execute(0).unwrap(), 1.0);
        let mut fp64_vm = WatchVm::new(&arith_watch.nodes);
        fp64_vm.set_experimental_mode(RuntimeMode::FullExperimental);
        let sum = fp64_vm.execute(0).unwrap();
        assert_eq!(sum.to_bits(), precise.to_bits());
        // Rendering-boundary conversion explicitly narrows to f32 while VM keeps f64.
        assert_eq!((sum as f32), 1.0_f32);

        // Checkpoint capture & restore preserve full FP64 precision and fp64_mode.
        let fp64_cp = runtime.capture_checkpoint().unwrap();
        runtime.global_memory.set(2000, 2, 0.0);
        runtime.entities[0].memory.set(ENTITY_MEMORY, 0, 0.0);
        runtime.restore_checkpoint(&fp64_cp).unwrap();
        assert!(runtime.global_memory.fp64_mode());
        assert!(runtime.entities[0].memory.fp64_mode());
        assert_eq!(
            runtime.global_memory.get(2000, 2).to_bits(),
            precise.to_bits()
        );
        assert_eq!(
            runtime.entities[0].memory.get(ENTITY_MEMORY, 0).to_bits(),
            precise.to_bits()
        );

        // Switching back to Strict disables fp64_mode again.
        runtime.set_experimental_mode_enabled_with_env(false, false);
        assert_eq!(runtime.runtime_mode(), RuntimeMode::Strict);
        assert!(!runtime.global_memory.fp64_mode());
        assert!(!runtime.entities[0].memory.fp64_mode());
        runtime.entities[0].memory.set(ENTITY_MEMORY, 1, precise);
        assert_eq!(runtime.entities[0].memory.get(ENTITY_MEMORY, 1), 1.0);
    }
}

#[cfg(test)]
mod screen_safe_area_tests {
    use super::*;

    fn runtime_for_safe_area() -> (WatchData, LevelData) {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [],
            "nodes": [{ "value": 0 }]
        }))
        .unwrap();
        let level: LevelData = serde_json::from_value(serde_json::json!({
            "bgmOffset": 0,
            "entities": []
        }))
        .unwrap();
        (watch, level)
    }

    fn safe_area(runtime: &WatchRuntime<'_>) -> [f64; 5] {
        [
            runtime.global_memory.get(RUNTIME_ENVIRONMENT, 1),
            runtime
                .global_memory
                .get(RUNTIME_ENVIRONMENT, SAFE_AREA_X_MIN),
            runtime
                .global_memory
                .get(RUNTIME_ENVIRONMENT, SAFE_AREA_X_MAX),
            runtime
                .global_memory
                .get(RUNTIME_ENVIRONMENT, SAFE_AREA_Y_MIN),
            runtime
                .global_memory
                .get(RUNTIME_ENVIRONMENT, SAFE_AREA_Y_MAX),
        ]
    }

    #[test]
    fn full_screen_is_the_safe_area_in_sonolus_screen_coordinates_for_each_aspect() {
        let (watch, level) = runtime_for_safe_area();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        // 16:9, 4:3 and 1:1 as the export paths compute them (width / height).
        for (width, height) in [(1920.0, 1080.0), (1440.0, 1080.0), (1080.0, 1080.0)] {
            let aspect = width / height;
            runtime.set_screen_aspect_ratio(aspect).unwrap();
            // Runtime memory holds single precision, as the engine reads it.
            let stored = f64::from(aspect as f32);
            assert_eq!(
                safe_area(&runtime),
                [stored, -stored, stored, -1.0, 1.0],
                "aspect {aspect}"
            );
        }
    }

    #[test]
    fn rejected_aspect_ratios_leave_the_previous_safe_area_unchanged() {
        let (watch, level) = runtime_for_safe_area();
        let mut runtime = WatchRuntime::new(&watch, &level).unwrap();
        runtime.set_screen_aspect_ratio(4.0 / 3.0).unwrap();
        let before = safe_area(&runtime);
        for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(runtime.set_screen_aspect_ratio(invalid).is_err());
        }
        assert_eq!(safe_area(&runtime), before);
        runtime.set_screen_aspect_ratio(1.0).unwrap();
        assert_eq!(safe_area(&runtime), [1.0, -1.0, 1.0, -1.0, 1.0]);
    }
}
