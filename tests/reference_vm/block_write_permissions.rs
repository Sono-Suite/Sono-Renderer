//! Testing VM: per-stage write permission for `RuntimeUIConfiguration` (1006) and
//! `EntityLifeArray` (4106).
//!
//! Expectations come only from the official Watch Blocks pages, accessed 2026-12-27:
//! - <https://wiki.sonolus.com/engine-specs/watch-blocks/runtime-ui-configuration> (`const RuntimeUIConfigurationId = 1006`):
//!   write permitted at `preprocess` only.
//! - <https://wiki.sonolus.com/engine-specs/watch-blocks/entity-life-array> (`const EntityLifeArrayId = 4106`):
//!   write permitted at `preprocess` only.
//! - <https://wiki.sonolus.com/engine-specs/watch-blocks/overview> (Write Access Table): the same rows.
//!
//! None of these pages carries a version statement. The pages do not say what a denied
//! write returns; the assertions use the Testing VM's silent-skip rule (returns the assigned
//! value, memory unchanged), which is compatibility research and is labelled as such in
//! `docs/REFERENCE_VM.md`. The memory outcome is the part the official table determines.

use super::*;

const ALL_STAGES: [RefStage; 8] = [
    RefStage::Preprocess,
    RefStage::SpawnTime,
    RefStage::DespawnTime,
    RefStage::Initialize,
    RefStage::UpdateSequential,
    RefStage::UpdateParallel,
    RefStage::Terminate,
    RefStage::UpdateSpawn,
];

/// Runs `Set(block, 0, 5)` at `stage` and returns the Set result and slot `(block, 0)`.
fn set_once_at_stage(block: i64, stage: RefStage) -> (f64, Option<f64>) {
    let mut g = Graph::new();
    let blk = g.val(block as f64);
    let idx = g.val(0.0);
    let value = g.val(5.0);
    let entry = g.call("Set", &[blk, idx, value]);
    let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(stage);
    let result = vm.execute(entry).unwrap();
    (result, vm.memory.get(&(block, 0)).copied())
}

#[test]
fn runtime_ui_configuration_1006_is_writable_only_at_preprocess() {
    for stage in ALL_STAGES.iter().copied() {
        let (result, slot) = set_once_at_stage(1006, stage);
        assert_eq!(result, 5.0, "Set return at {stage:?}");
        let expected = (stage == RefStage::Preprocess).then_some(5.0);
        assert_eq!(slot, expected, "block 1006 slot 0 at {stage:?}");
    }
}

#[test]
fn entity_life_array_4106_is_writable_only_at_preprocess() {
    for stage in ALL_STAGES.iter().copied() {
        let (result, slot) = set_once_at_stage(4106, stage);
        assert_eq!(result, 5.0, "Set return at {stage:?}");
        let expected = (stage == RefStage::Preprocess).then_some(5.0);
        assert_eq!(slot, expected, "block 4106 slot 0 at {stage:?}");
    }
}
