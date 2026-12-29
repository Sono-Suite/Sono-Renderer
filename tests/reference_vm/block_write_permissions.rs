//! Testing VM: per-stage read and write permissions of every documented Watch block.
//!
//! Classification: documentation-supported, not independently verified against the
//! application. Expectations come from the official pages, accessed 2026-12-27:
//! - <https://wiki.sonolus.com/engine-specs/watch-blocks/overview> (read and write tables);
//! - the 29 per-block pages under `/engine-specs/watch-blocks/`, whose write columns all
//!   agree with the overview.
//!
//! Known disagreements between official sources:
//! - Entity Input (4004) writes: the wiki allows every stage except `updateSpawn` (followed
//!   here). Sonolus's compiler (`sonolus.js-compiler`, "Support Sonolus 1.1.5") lets engines
//!   write it at `preprocess` only. It agrees with the wiki on the other blocks it declares.
//! - Reads of 4000-4006 at `updateSpawn`: the overview denies them, the block pages allow
//!   them. Unresolved; the Testing VM rejects the read instead of choosing.
//!
//! The pages do not say what a denied write returns; the silent-skip rule is compatibility
//! research (see `docs/REFERENCE_VM.md`). The pages carry no version statement.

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

/// The official write table, one row per documented block.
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
    (4004, ALL_BUT_UPDATE_SPAWN),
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
fn every_documented_block_follows_the_official_write_table() {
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

fn disputed_read(block: i64, stage: RefStage) -> bool {
    stage == RefStage::UpdateSpawn && [4000, 4001, 4002, 4003, 4004, 4005, 4006].contains(&block)
}

#[test]
fn every_documented_block_is_readable_unless_the_official_pages_disagree() {
    for (block, _) in WRITE_TABLE {
        for stage in STAGES {
            let mut g = Graph::new();
            let blk = g.val(block as f64);
            let idx = g.val(0.0);
            let entry = g.call("Get", &[blk, idx]);
            let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(stage);
            let result = vm.execute(entry);
            if disputed_read(block, stage) {
                let error = result.expect_err("disputed read must not produce a value");
                assert!(error.contains("unresolved"), "{error}");
            } else {
                assert_eq!(result, Ok(0.0), "Get {block} at {stage:?}");
            }
        }
    }
}

#[test]
fn every_reading_instruction_goes_through_the_read_gate() {
    // Each call reads Entity Memory (4000), which is disputed at updateSpawn.
    let calls: [(&str, &[f64]); 8] = [
        ("Get", &[4000.0, 0.0]),
        ("GetShifted", &[4000.0, 0.0, 0.0, 1.0]),
        ("GetPointed", &[4000.0, 0.0, 0.0]),
        ("SetAdd", &[4000.0, 0.0, 1.0]),
        ("SetAddShifted", &[4000.0, 0.0, 0.0, 1.0, 1.0]),
        ("SetPointed", &[4000.0, 0.0, 0.0, 1.0]),
        ("IncrementPre", &[4000.0, 0.0]),
        ("Copy", &[4000.0, 0.0, 10000.0, 0.0, 1.0]),
    ];
    for (name, args) in calls {
        let mut g = Graph::new();
        let nodes: Vec<usize> = args.iter().map(|value| g.val(*value)).collect();
        let entry = g.call(name, &nodes);
        let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::UpdateSpawn);
        let error = vm.execute(entry).expect_err(name);
        assert!(error.contains("unresolved"), "{name}: {error}");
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
