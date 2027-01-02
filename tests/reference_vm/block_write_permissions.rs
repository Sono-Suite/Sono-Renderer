//! Testing VM: per-stage read and write permissions of the Watch memory blocks.
//!
//! Classification: compatibility research on Sonolus 1.1.5, checked against the official
//! pages (accessed 2026-12-27):
//! - <https://wiki.sonolus.com/engine-specs/watch-blocks/overview> (read and write tables);
//! - the per-block pages under `/engine-specs/watch-blocks/`.
//!
//! Where 1.1.5 differs from those pages the application is followed:
//! - Entity Input (4004) is writable at `preprocess` only. The pages allow every stage but
//!   `updateSpawn`; Sonolus's compiler (`sonolus.js-compiler`) also allows `preprocess` only.
//!   This replaces the owner decision of 2026-12-28 to follow the pages.
//! - Reads of 4000-4006 at `updateSpawn`, on which the pages disagree, yield 0.
//! - 4104 is not a Watch block: it reads 0 and ignores writes.
//!
//! A denied write is skipped and the instruction still yields its value. The write rows of
//! all eight callbacks and the `updateSpawn` reads were checked on 1.1.5.

use super::*;

/// Stage order of the official tables.
const STAGES: [RefStage; 8] = [
    RefStage::Preprocess,
    RefStage::SpawnTime,
    RefStage::DespawnTime,
    RefStage::Initialize,
    RefStage::UpdateSequential,
    RefStage::UpdateParallel,
    RefStage::Terminate,
    RefStage::UpdateSpawn,
];

const PREPROCESS: &str = "10000000";
const PRE_AND_SEQUENTIAL: &str = "10001000";
const ALL_BUT_UPDATE_SPAWN: &str = "11111110";
const ALWAYS: &str = "11111111";
const NEVER: &str = "00000000";

/// The write table, one row per Watch block.
const WRITE_TABLE: [(i64, &str); 29] = [
    (1000, PREPROCESS),
    (1001, NEVER),
    (1002, PRE_AND_SEQUENTIAL),
    (1003, PRE_AND_SEQUENTIAL),
    (1004, PRE_AND_SEQUENTIAL),
    (1005, PREPROCESS),
    (1006, PREPROCESS),
    (2000, PRE_AND_SEQUENTIAL),
    (2001, PREPROCESS),
    (2002, NEVER),
    (2003, PREPROCESS),
    (2004, PREPROCESS),
    (2005, PREPROCESS),
    (3000, NEVER),
    (4000, ALL_BUT_UPDATE_SPAWN),
    (4001, PREPROCESS),
    (4002, PRE_AND_SEQUENTIAL),
    (4003, NEVER),
    (4004, PREPROCESS),
    (4005, PREPROCESS),
    (4006, PREPROCESS),
    (4101, PREPROCESS),
    (4102, PRE_AND_SEQUENTIAL),
    (4103, NEVER),
    (4105, PREPROCESS),
    (4106, PREPROCESS),
    (5000, PREPROCESS),
    (5001, PREPROCESS),
    (10000, ALWAYS),
];

#[test]
fn every_block_follows_the_write_table() {
    for (block, mask) in WRITE_TABLE {
        for (stage, allowed) in STAGES.into_iter().zip(mask.chars()) {
            let mut g = Graph::new();
            let blk = g.val(block as f64);
            let idx = g.val(0.0);
            let value = g.val(5.0);
            let entry = g.call("Set", &[blk, idx, value]);
            let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(stage);
            assert_eq!(vm.execute(entry), Ok(5.0), "Set return, {block} {stage:?}");
            let expected = (allowed == '1').then_some(5.0);
            assert_eq!(
                vm.memory.get(&(block, 0)).copied(),
                expected,
                "block {block} at {stage:?}"
            );
        }
    }
}

#[test]
fn entity_blocks_read_zero_at_update_spawn() {
    // Each call reads slot 0 of an entity block that holds 7.
    let calls: [(&str, &[f64], f64); 5] = [
        ("Get", &[4000.0, 0.0], 0.0),
        ("GetShifted", &[4000.0, 0.0, 0.0, 1.0], 0.0),
        ("SetAdd", &[4000.0, 0.0, 1.0], 1.0),
        ("IncrementPost", &[4000.0, 0.0], 1.0),
        ("Copy", &[4000.0, 0.0, 10000.0, 0.0, 1.0], 0.0),
    ];
    for (name, args, expected) in calls {
        let mut g = Graph::new();
        let nodes: Vec<usize> = args.iter().map(|value| g.val(*value)).collect();
        let entry = g.call(name, &nodes);
        let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::UpdateSpawn);
        vm.set_mem(4000, 0, 7.0);
        assert_eq!(vm.execute(entry), Ok(expected), "{name}");
        assert_eq!(vm.memory.get(&(4000, 0)).copied(), Some(7.0), "{name}");
    }
}

/// OWNER DECISION (2026-12-28), matching the renderer: with no lifecycle stage,
/// the blocks that no callback may write still skip the write.
#[test]
fn never_writable_blocks_skip_writes_when_no_stage_is_set() {
    for (block, mask) in WRITE_TABLE {
        let mut g = Graph::new();
        let blk = g.val(block as f64);
        let idx = g.val(0.0);
        let value = g.val(5.0);
        let entry = g.call("Set", &[blk, idx, value]);
        let mut vm = RefVm::new(&g.nodes);
        assert_eq!(vm.execute(entry), Ok(5.0), "Set return, {block}");
        assert_eq!(
            vm.memory.get(&(block, 0)).copied(),
            (mask != NEVER).then_some(5.0),
            "block {block} with no stage"
        );
    }
}
