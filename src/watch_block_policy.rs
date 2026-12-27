//! Shared official Watch block permission semantics for native and browser VM
//! implementations. Keep platform-specific storage handling in each host.

use crate::watch_runtime::LifecycleStage as Stage;

/// Return the official Watch block write permission for the callback stage.
/// `None` means the block is a renderer extension or execution is outside a
/// Watch callback, so the caller's existing storage rules remain in force.
pub(crate) fn watch_block_write_allowed(block: i64, stage: Option<u8>) -> Option<bool> {
    let preprocess = Stage::Preprocess as u8;
    let update_spawn = Stage::UpdateSpawn as u8;
    let update_sequential = Stage::UpdateSequential as u8;

    match block {
        // Read-only for every callback.
        1001 | 2002 | 3000 | 4003 | 4103 => Some(false),
        // Preprocess-only blocks in Sonolus v1.1.5 Watch mode.
        // `4004` (Entity Input). Open discrepancy (VM-DISP-04 register): the wiki allows every
        // stage except updateSpawn; kept preprocess-only because the wiki/compiler conflict is not
        // resolved and no engine writes it outside preprocess. The Testing VM follows the wiki.
        // is set only during preprocessing;
        // InitializeJob, UpdateSequentialJob, UpdateParallelJob, TerminateJob,
        // and early update leave it false, and the writable-range table
        // returns 0 when false.
        1000
        | 1005
        | 1006
        | 2001
        | 2003..=2005
        | 4001
        | 4004..=4006
        | 4101
        | 4104..=4106
        | 5000..=5001 => stage.map(|stage| stage == preprocess),
        // Preprocess and sequential-update blocks.
        1002..=1004 | 2000 | 4002 | 4102 => {
            stage.map(|stage| stage == preprocess || stage == update_sequential)
        }
        // Entity Memory is writable whenever the active entity index is >= 0
        // (i.e. all entity callbacks, but not the global updateSpawn callback).
        4000 => stage.map(|stage| stage != update_spawn),
        // Temporary Memory is writable throughout the complete Watch
        // lifecycle, including updateSpawn.
        10000 => Some(true),
        _ => None,
    }
}

#[allow(dead_code)]
pub(crate) fn watch_block_name(block: i64) -> Option<&'static str> {
    Some(match block {
        1000 => "Runtime Environment",
        1001 => "Runtime Update",
        1002 => "Runtime Skin Transform",
        1003 => "Runtime Particle Transform",
        1004 => "Runtime Background",
        1005 => "Runtime UI",
        1006 => "Runtime UI Configuration",
        2000 => "Level Memory",
        2001 => "Level Data",
        2002 => "Level Option",
        2003 => "Level Bucket",
        2004 => "Level Score",
        2005 => "Level Life",
        3000 => "Engine Rom",
        4000 => "Entity Memory",
        4001 => "Entity Data",
        4002 => "Entity Shared Memory",
        4003 => "Entity Info",
        4004 => "Entity Input",
        4005 => "Entity Score",
        4006 => "Entity Life",
        4101 => "Entity Data Array",
        4102 => "Entity Shared Memory Array",
        4103 => "Entity Info Array",
        4104 => "Entity Score Array",
        4105 => "Entity Life Array",
        5000 => "Archetype Life",
        5001 => "Archetype Score",
        10000 => "Temporary Memory",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::watch_block_write_allowed;
    use crate::watch_runtime::LifecycleStage as Stage;

    #[test]
    fn write_permissions_match_the_official_watch_block_table() {
        use Stage::*;

        // Expected writable callbacks from the official Watch Blocks write
        // access table: https://wiki.sonolus.com/engine-specs/watch-blocks/overview
        let cases: &[(i64, &[u8])] = &[
            (1000, &[Preprocess as u8]),
            (1001, &[]),
            (1002, &[Preprocess as u8, UpdateSequential as u8]),
            (1003, &[Preprocess as u8, UpdateSequential as u8]),
            (1004, &[Preprocess as u8, UpdateSequential as u8]),
            (1005, &[Preprocess as u8]),
            (1006, &[Preprocess as u8]),
            (4106, &[Preprocess as u8]),
            (2000, &[Preprocess as u8, UpdateSequential as u8]),
            (2001, &[Preprocess as u8]),
            (2002, &[]),
            (2003, &[Preprocess as u8]),
            (2004, &[Preprocess as u8]),
            (2005, &[Preprocess as u8]),
            (3000, &[]),
            (
                4000,
                &[
                    Preprocess as u8,
                    SpawnTime as u8,
                    DespawnTime as u8,
                    Initialize as u8,
                    UpdateSequential as u8,
                    UpdateParallel as u8,
                    Terminate as u8,
                ],
            ),
            (4001, &[Preprocess as u8]),
            (4002, &[Preprocess as u8, UpdateSequential as u8]),
            (4003, &[]),
            // Sonolus v1.1.5 Watch mode enables the Entity Input write flag
            // only during preprocessing;
            // InitializeJob, UpdateSequentialJob, UpdateParallelJob,
            // TerminateJob, and EarlyUpdateJob leave it false.
            (4004, &[Preprocess as u8]),
            (4005, &[Preprocess as u8]),
            (4006, &[Preprocess as u8]),
            (4101, &[Preprocess as u8]),
            (4102, &[Preprocess as u8, UpdateSequential as u8]),
            (4103, &[]),
            (4104, &[Preprocess as u8]),
            (4105, &[Preprocess as u8]),
            (5000, &[Preprocess as u8]),
            (5001, &[Preprocess as u8]),
            (
                10000,
                &[
                    Preprocess as u8,
                    SpawnTime as u8,
                    DespawnTime as u8,
                    UpdateSpawn as u8,
                    Initialize as u8,
                    UpdateSequential as u8,
                    UpdateParallel as u8,
                    Terminate as u8,
                ],
            ),
        ];
        let stages = [
            Preprocess,
            SpawnTime,
            DespawnTime,
            UpdateSpawn,
            Initialize,
            UpdateSequential,
            UpdateParallel,
            Terminate,
        ];

        for &(block, allowed_stages) in cases {
            for stage in stages {
                assert_eq!(
                    watch_block_write_allowed(block, Some(stage as u8)),
                    Some(allowed_stages.contains(&(stage as u8))),
                    "block {block} at {stage:?}"
                );
            }
        }

        assert_eq!(
            watch_block_write_allowed(9999, Some(Preprocess as u8)),
            None
        );
    }
}
