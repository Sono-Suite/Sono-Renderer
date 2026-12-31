//! Differential tests: restored Watch checkpoints must reproduce uninterrupted
//! execution exactly (frame reports, every mutable host array, entity state,
//! random stream, and memory write provenance).

use super::*;
use crate::runtime::Memory;

/// Blocks compared through `Memory::entries_for_block`. This covers entity
/// memory (4000), entity shared memory (4002), and the Runtime Update, Skin,
/// and Particle transform blocks (1001-1003).
const COMPARED_BLOCKS: [i64; 5] = [4000, 4002, 1001, 1002, 1003];

fn memory_bits(memory: &Memory) -> Vec<(i64, usize, u64)> {
    COMPARED_BLOCKS
        .iter()
        .flat_map(|&block| {
            memory
                .entries_for_block(block)
                .into_iter()
                .map(move |(index, value)| (block, index, value.to_bits()))
        })
        .collect()
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|value| value.to_bits()).collect()
}

/// Full comparable state at a frame boundary, including the report fields a
/// seek consumer observes.
fn fingerprint(runtime: &WatchRuntime<'_>, report: &FrameReport) -> String {
    let entities: Vec<_> = runtime
        .entities
        .iter()
        .map(|entity| {
            (
                entity.id,
                entity.archetype_index,
                entity.spawned,
                entity.active,
                entity.initialized,
                entity.schedule.map(|(a, b)| (a.to_bits(), b.to_bits())),
                bits(&entity.entity_data),
                memory_bits(&entity.memory),
                memory_bits(&entity.shared_memory),
            )
        })
        .collect();
    format!(
        "report: timeline={:?} update={:?} entities={} active={} callbacks={:?} spawned={:?} draws={} life={:?}\n\
         entities={entities:?}\n\
         active_ids={:?} pending={:?} last_time={:?}\n\
         global={:?}\n\
         entity_data_array={:?}\n\
         entity_shared_array={:?}\n\
         entity_info_array={:?}\n\
         random={}\n\
         origins={:?}\n\
         ctx_time={:?} ctx_timescale={:?}",
        report.timeline.map(f64::to_bits),
        bits(&report.runtime_update),
        report.runtime_entity_count,
        report.active_entity_count,
        report.callbacks,
        report.spawned,
        report.display_list.draw_sha1(),
        report.scheduled_life_changes,
        runtime.active_entity_ids,
        runtime.pending,
        runtime.last_frame_time.map(f64::to_bits),
        memory_bits(&runtime.global_memory),
        bits(&runtime.context.entity_data_array.read().unwrap()),
        bits(&runtime.context.entity_shared_memory_array.read().unwrap()),
        bits(&runtime.context.entity_info_array.read().unwrap()),
        runtime
            .context
            .random_state
            .load(std::sync::atomic::Ordering::SeqCst),
        *runtime.context.memory_write_origins.read().unwrap(),
        runtime.context.time.to_bits(),
        runtime.context.timescale.to_bits(),
    )
}

/// Spawner creates Child entities with a Random payload every frame. Children
/// spawn 0.6 s after creation and despawn 0.6 s later. Two NoteA and two NoteB
/// level entities toggle active on overlapping windows and write host shared
/// memory, exercising entity info, shared-array, and despawn/terminate paths.
fn churn_fixture() -> (WatchData, LevelData) {
    let watch: WatchData = serde_json::from_value(serde_json::json!({
        "archetypes": [
            {"name": "Spawner", "spawnTime": {"index": 0}, "despawnTime": {"index": 1}, "updateSequential": {"index": 10}},
            {"name": "Child", "spawnTime": {"index": 13}, "despawnTime": {"index": 14}, "updateSequential": {"index": 20}},
            {"name": "NoteA", "spawnTime": {"index": 21}, "despawnTime": {"index": 22}, "updateSequential": {"index": 26}},
            {"name": "NoteB", "spawnTime": {"index": 23}, "despawnTime": {"index": 24}, "updateSequential": {"index": 26}}
        ],
        "nodes": [
            {"value": -1.0}, {"value": 1e9}, {"value": 1001}, {"value": 0},
            {"func": "Get", "args": [2, 3]}, {"value": 0.6},
            {"func": "Add", "args": [4, 5]}, {"value": 0.0}, {"value": 1.0},
            {"func": "Random", "args": [7, 8]},
            {"func": "Spawn", "args": [8, 6, 9]},
            {"value": 4000}, {"value": 0},
            {"func": "Get", "args": [11, 12]},
            {"func": "Add", "args": [13, 5]},
            {"value": 4002}, {"value": 1},
            {"func": "Set", "args": [15, 16, 9]},
            {"func": "Set", "args": [11, 16, 4]},
            {"func": "Set", "args": [15, 12, 4]},
            {"func": "Execute", "args": [17, 18, 19]},
            {"value": 0.0}, {"value": 1.2}, {"value": 0.6}, {"value": 1.8},
            {"value": 4102},
            {"func": "Set", "args": [25, 12, 4]}
        ]
    }))
    .unwrap();
    let level: LevelData = serde_json::from_value(serde_json::json!({
        "entities": [
            {"archetype": "Spawner", "data": []},
            {"archetype": "NoteA", "data": []},
            {"archetype": "NoteA", "data": []},
            {"archetype": "NoteB", "data": []},
            {"archetype": "NoteB", "data": []}
        ]
    }))
    .unwrap();
    (watch, level)
}

const FRAME_STEP: f64 = 0.1;
const LAST_FRAME: u32 = 40;
const CAPTURE_INTERVAL: u32 = 5;

fn step(runtime: &mut WatchRuntime<'_>, frame: u32) -> String {
    let report = runtime.frame(f64::from(frame) * FRAME_STEP).unwrap();
    fingerprint(runtime, &report)
}

fn configured_runtime(watch: &WatchData, level: &LevelData) -> WatchRuntime<'static> {
    let mut runtime = WatchRuntime::new_owned(watch.clone(), level).unwrap();
    // Memory write provenance is only recorded with draw tracing enabled.
    runtime.set_draw_tracing(true);
    runtime
}

#[test]
fn restored_checkpoints_match_uninterrupted_execution_at_every_frame() {
    let (watch, level) = churn_fixture();

    // Uninterrupted reference: one fingerprint per frame.
    let mut reference = configured_runtime(&watch, &level);
    let expected: Vec<String> = (0..=LAST_FRAME)
        .map(|frame| step(&mut reference, frame))
        .collect();

    // Checkpointed run: capture at interval boundaries during forward play.
    let mut runtime = configured_runtime(&watch, &level);
    // Keyed by the first frame that must be replayed after restoring.
    // The base state precedes frame zero (where preprocessing runs).
    let mut checkpoints: Vec<(u32, WatchRuntimeCheckpoint)> =
        vec![(0, runtime.capture_checkpoint().unwrap())];
    for frame in 0..=LAST_FRAME {
        assert_eq!(step(&mut runtime, frame), expected[frame as usize]);
        if frame > 0 && frame % CAPTURE_INTERVAL == 0 {
            checkpoints.push((frame + 1, runtime.capture_checkpoint().unwrap()));
        }
    }
    assert!(!checkpoints.is_empty());

    // Every target: restore the nearest earlier checkpoint, then replay to it.
    // Each compared frame must match the uninterrupted fingerprint exactly.
    for target in 1..=LAST_FRAME {
        let (first, cp) = checkpoints
            .iter()
            .rev()
            .find(|(first, _)| *first <= target)
            .map(|(first, cp)| (*first, cp))
            .unwrap_or_else(|| panic!("no checkpoint before {target}"));
        runtime.restore_checkpoint(cp).unwrap();
        for frame in first..=target {
            assert_eq!(
                step(&mut runtime, frame),
                expected[frame as usize],
                "restored at {first}, replayed to {frame} (target {target})"
            );
        }
    }

    // Backward sequence reusing one restore per step, then a forward jump.
    for target in [30u32, 12, 25, 6, 39, 16] {
        let (first, cp) = checkpoints
            .iter()
            .rev()
            .find(|(first, _)| *first <= target)
            .map(|(first, cp)| (*first, cp))
            .unwrap();
        runtime.restore_checkpoint(cp).unwrap();
        for frame in first..=target {
            assert_eq!(step(&mut runtime, frame), expected[frame as usize]);
        }
    }
}

#[test]
fn checkpoint_bytes_count_sparse_memory_overflow_exactly() {
    use super::checkpoint::SPARSE_ENTRY_BYTES;
    let (watch, level) = churn_fixture();
    let mut runtime = configured_runtime(&watch, &level);
    for frame in 0..=5 {
        step(&mut runtime, frame);
    }
    let before = runtime.capture_checkpoint().unwrap();
    // Block 7777 is outside every dense slab, so each write is a new sparse
    // overflow entry. Nothing else changes between the two captures.
    const ADDED: usize = 100;
    for index in 0..ADDED {
        runtime.global_memory.set(7777, index, index as f64 + 0.5);
    }
    let after = runtime.capture_checkpoint().unwrap();
    assert_eq!(
        after.approx_bytes(None) - before.approx_bytes(None),
        ADDED * SPARSE_ENTRY_BYTES
    );
    assert_eq!(after.identity(), runtime.checkpoint_identity());
}

#[test]
fn checkpoint_restore_rejects_a_different_runtime_or_configuration() {
    let (watch, level) = churn_fixture();
    let mut runtime = configured_runtime(&watch, &level);
    for frame in 0..=5 {
        step(&mut runtime, frame);
    }
    let cp = runtime.capture_checkpoint().unwrap();

    let mut other = configured_runtime(&watch, &level);
    assert!(other.restore_checkpoint(&cp).is_err());

    // A runtime-affecting configuration change after capture invalidates it.
    runtime.set_draw_tracing(false);
    assert!(runtime.restore_seek_checkpoint(&cp).is_err());
    assert!(runtime.restore_checkpoint(&cp).is_ok());
}

#[test]
fn repeating_the_vm_accounting_setting_keeps_checkpoints_restorable() {
    let (watch, level) = churn_fixture();
    let mut runtime = configured_runtime(&watch, &level);
    runtime.set_vm_accounting(true);
    for frame in 0..=5 {
        step(&mut runtime, frame);
    }
    let cp = runtime.capture_checkpoint().unwrap();

    runtime.set_vm_accounting(true);
    assert!(runtime.restore_seek_checkpoint(&cp).is_ok());

    runtime.set_vm_accounting(false);
    assert!(runtime.restore_seek_checkpoint(&cp).is_err());
}

#[test]
fn bounded_store_restores_are_exact_or_fall_back_to_replay() {
    use super::checkpoint::WatchCheckpointStore;
    let (watch, level) = churn_fixture();
    let mut reference = configured_runtime(&watch, &level);
    let expected: Vec<String> = (0..=LAST_FRAME)
        .map(|frame| step(&mut reference, frame))
        .collect();

    // A three-entry budget forces decimation, so early frames lose coverage.
    let mut runtime = configured_runtime(&watch, &level);
    let mut store = WatchCheckpointStore::new(CAPTURE_INTERVAL, 3, usize::MAX);
    for frame in 0..=LAST_FRAME {
        assert_eq!(step(&mut runtime, frame), expected[frame as usize]);
        if store.should_capture(frame) {
            let cp = runtime.capture_checkpoint().unwrap();
            store.insert(frame, f64::from(frame) * FRAME_STEP, cp);
        }
    }
    assert!(store.len() <= 3, "store exceeded its entry budget");

    let mut restores = 0usize;
    let mut fallbacks = 0usize;
    for target in (1..=LAST_FRAME).rev().step_by(4).chain([3, 1]) {
        if let Some(entry) = store.nearest_before(target) {
            let first = entry.frame_index() + 1;
            runtime.restore_seek_checkpoint(entry.runtime()).unwrap();
            for frame in first..=target {
                assert_eq!(
                    step(&mut runtime, frame),
                    expected[frame as usize],
                    "restored at {}, replayed to {frame}",
                    entry.frame_index()
                );
            }
            restores += 1;
        } else {
            // Replay-from-zero fallback on a fresh runtime.
            let mut fresh = configured_runtime(&watch, &level);
            for frame in 0..=target {
                assert_eq!(step(&mut fresh, frame), expected[frame as usize]);
            }
            fallbacks += 1;
        }
    }
    assert!(restores > 0, "no seek used a checkpoint");
    assert!(fallbacks > 0, "no seek exercised the replay fallback");
}

#[test]
fn checkpoint_store_enforces_entry_and_byte_budgets() {
    use super::checkpoint::WatchCheckpointStore;
    let (watch, level) = churn_fixture();
    let mut runtime = configured_runtime(&watch, &level);
    let mut captures = Vec::new();
    for frame in 0..=LAST_FRAME {
        step(&mut runtime, frame);
        if frame > 0 && frame % CAPTURE_INTERVAL == 0 {
            captures.push((frame, runtime.capture_checkpoint().unwrap()));
        }
    }
    let one = captures[0].1.approx_bytes(None);
    assert!(one > 0);

    let mut entries = WatchCheckpointStore::new(CAPTURE_INTERVAL, 3, usize::MAX);
    for (frame, cp) in captures.iter().cloned() {
        entries.insert(frame, f64::from(frame) * FRAME_STEP, cp);
    }
    assert!(entries.len() <= 3);
    let frames = entries.frame_indices();
    assert!(frames.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(entries.nearest_before(0).map(|e| e.frame_index()), None);

    let mut bytes = WatchCheckpointStore::new(CAPTURE_INTERVAL, 100, one * 3);
    for (frame, cp) in captures.iter().cloned() {
        bytes.insert(frame, f64::from(frame) * FRAME_STEP, cp);
    }
    assert!(bytes.total_bytes() <= one * 3, "byte budget exceeded");
    assert!(bytes.len() >= 1);

    // A checkpoint larger than the whole budget is refused, never stored.
    let mut tiny = WatchCheckpointStore::new(CAPTURE_INTERVAL, 100, one - 1);
    assert!(!tiny.insert(CAPTURE_INTERVAL, 0.0, captures[0].1.clone()));
    assert_eq!(tiny.len(), 0);
}
