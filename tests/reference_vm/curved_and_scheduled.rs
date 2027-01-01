//! Testing VM: the six `DrawCurved*` operations and `AddLifeScheduled` (VM-SEQ-01 Phase 1).
//!
//! Evidence (official Sonolus engine-spec pages, accessed 2026-12-27; none of the
//! pages carries a version statement, so 1.1.5 applicability is the repository target):
//! - `DrawCurvedB`, `DrawCurvedBT`, `DrawCurvedL`, `DrawCurvedLR`, `DrawCurvedR`,
//!   `DrawCurvedT`: <https://wiki.sonolus.com/engine-specs/functions/draw-curved-b>,
//!   `-bt`, `-l`, `-lr`, `-r` and `-t`. Argument order (as listed on each page):
//!   `id`, the four corners `x1 y1 .. x4 y4` (bottom-left, top-left, top-right,
//!   bottom-right), `z1`, `a`, `n` (number of segments), then control-point
//!   parameters, then optional `z2`, `z3`, `z4`. `B`, `L`, `R` and `T` take one
//!   `p`/`q` pair (14 required, 17 with `z2..z4`). `BT` and `LR` take two pairs
//!   `p1 q1 p2 q2` (16 required, 19 with `z2..z4`). Every variant returns `0`.
//! - `AddLifeScheduled`: <https://wiki.sonolus.com/engine-specs/functions/add-life-scheduled>.
//!   Arguments `value`, `time`; returns `0`; callable only during `preprocess`
//!   in play and watch mode.
//!
//! What the pages do NOT establish, and therefore what this module does not implement:
//! - The geometry. The pages say control points come from "bilinear interpolation"
//!   with the bottom-left point at (-1, -1) and the top-right point at (1, 1), and that
//!   curved edges are Bezier curves through their vertices. They give no formula for
//!   the mapping from `p`/`q` to a point, no rule for how `n` subdivides an edge, and
//!   no meaning for `z1..z4` or `a` beyond their labels. The reference records the
//!   operands and does not evaluate a curve. This is the exact remaining uncertainty.
//! - The meaning of the `time` argument of `AddLifeScheduled`, and the behaviour
//!   when it is called outside `preprocess`. The official page states the
//!   restriction. The reference accepts the call only in the `Preprocess` stage and
//!   fails closed otherwise, including when no stage is set (ASSUMPTION: no-stage
//!   contexts are not preprocess). The production interpreter behaves the same way.
//!
//! No production backend is compared here. The public `WatchVm` API does not expose
//! a hook for these records, and the compiled and host-bridge paths are recorded
//! in the matrix as fallback or absent.

use super::*;

/// (name, required argument count, total count with optional `z2..z4`).
const CURVED_SPECS: &[(&str, usize, usize)] = &[
    ("DrawCurvedB", 14, 17),
    ("DrawCurvedBT", 16, 19),
    ("DrawCurvedL", 14, 17),
    ("DrawCurvedLR", 16, 19),
    ("DrawCurvedR", 14, 17),
    ("DrawCurvedT", 14, 17),
];

/// Dispatch for the six curved-draw operations. 1.1.5 evaluates exactly `total` operands
/// from at least `required`: missing ones are 0 and later ones are never evaluated.
pub(super) fn eval_curved(vm: &mut RefVm<'_>, index: usize, func: &str) -> Result<f64, String> {
    let spec = CURVED_SPECS.iter().find(|(name, _, _)| *name == func);
    let &(kind, required, total) = match spec {
        Some(spec) => spec,
        None => return Err(format!("{func} is not a curved-draw operation")),
    };
    let count = vm.nodes[index].args.len();
    if count < required {
        return Err(format!(
            "{func} expects at least {required} args, got {count}"
        ));
    }
    let mut operands = Vec::with_capacity(total);
    for i in 0..total {
        operands.push(if i < count {
            vm.eval_arg(index, i)?
        } else {
            0.0
        });
    }
    // 1.1.5 draws nothing for a sprite the skin does not have, or for fewer than one
    // segment (the count is truncated toward zero, NaN as 0). A count of -2 or lower
    // is not established and is not modelled.
    let segments = operands[11] as f32 as i32;
    if resource_loaded(&vm.skin_sprites, operands[0]) && segments >= 1 {
        vm.request(HostGate::Render, RefEffect::CurvedDraw { kind, operands });
    }
    Ok(0.0)
}

/// `AddLifeScheduled(value, time)`: evaluates both operands, records the request and
/// returns `0`. Only `preprocess` may make it; other stages drop it. With no lifecycle
/// stage it fails closed, as the production interpreter does (ASSUMPTION).
pub(super) fn eval_add_life_scheduled(vm: &mut RefVm<'_>, index: usize) -> Result<f64, String> {
    require_arity("AddLifeScheduled", vm.nodes[index].args.len(), 2)?;
    if vm.lifecycle_stage.is_none() {
        return Err(
            "AddLifeScheduled is only callable during preprocess; no lifecycle stage is set"
                .to_owned(),
        );
    }
    let args = vm.eval_all_args(index)?;
    // 1.1.5 takes the life value as an integer: truncation toward zero, saturated to
    // 32 bits, with NaN as 0.
    let value = args[0] as f32 as i32;
    if vm.lifecycle_stage == Some(RefStage::Preprocess) {
        vm.effects.push(RefEffect::ScheduledLife {
            value: f64::from(value),
            time: args[1],
        });
    }
    Ok(0.0)
}

fn curved_graph(func: &str, count: usize) -> (Graph, usize) {
    let mut g = Graph::new();
    let vals: Vec<usize> = (0..count).map(|i| g.val(i as f64 + 1.0)).collect();
    let entry = g.call(func, &vals);
    (g, entry)
}

#[test]
fn ref_vm_curved_draw_pads_to_the_full_count_and_ignores_extras() {
    for &(func, required, total) in CURVED_SPECS {
        let (g, entry) = curved_graph(func, required - 1);
        assert!(RefVm::new(&g.nodes).execute(entry).is_err(), "{func}");
        for count in [required, required + 1, total, total + 1] {
            let (g, entry) = curved_graph(func, count);
            let mut vm = RefVm::new(&g.nodes);
            vm.skin_sprites.insert(1);
            assert_eq!(vm.execute(entry).unwrap(), 0.0, "{func} with {count} args");
            let expected: Vec<f64> = (0..total)
                .map(|i| if i < count { i as f64 + 1.0 } else { 0.0 })
                .collect();
            match &vm.effects[0] {
                RefEffect::CurvedDraw { kind, operands } => {
                    assert_eq!(*kind, func);
                    assert_eq!(*operands, expected, "{func} with {count} args");
                }
                other => panic!("unexpected effect {other:?}"),
            }
        }
    }
}

#[test]
fn ref_vm_curved_draw_records_operands_in_documented_order() {
    // DrawCurvedBT, 19 operands: id, 8 corners, z1, a, n, p1, q1, p2, q2, z2..z4.
    let (g, entry) = curved_graph("DrawCurvedBT", 19);
    let mut vm = RefVm::new(&g.nodes);
    vm.skin_sprites.insert(1);
    assert_eq!(vm.execute(entry).unwrap(), 0.0);
    match &vm.effects[0] {
        RefEffect::CurvedDraw { operands, .. } => {
            let expected: Vec<f64> = (1..=19).map(|i| i as f64).collect();
            assert_eq!(*operands, expected);
        }
        other => panic!("unexpected effect {other:?}"),
    }
}

#[test]
fn ref_vm_curved_draw_evaluates_every_operand_for_side_effects() {
    // The write in the last operand must happen even though the result is 0.
    let mut g = Graph::new();
    let c = g.val(10000.0);
    let slot = g.val(7.0);
    let value = g.val(42.0);
    let write = g.call("Set", &[c, slot, value]);
    let mut vals: Vec<usize> = (0..13).map(|i| g.val(i as f64)).collect();
    vals.push(write);
    let entry = g.call("DrawCurvedB", &vals);
    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(entry).unwrap(), 0.0);
    assert_eq!(vm.get_mem(10000, 7), 42.0);
}

#[test]
fn ref_vm_add_life_scheduled_arity_stage_and_recording() {
    let mut g = Graph::new();
    let v = g.val(3.0);
    let t = g.val(0.5);
    let ok = g.call("AddLifeScheduled", &[v, t]);
    let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::Preprocess);
    assert_eq!(vm.execute(ok).unwrap(), 0.0);
    assert!(matches!(
        vm.effects[0],
        RefEffect::ScheduledLife { value, time } if value == 3.0 && time == 0.5
    ));

    let one = g.call("AddLifeScheduled", &[v]);
    assert!(RefVm::new(&g.nodes)
        .with_lifecycle_stage(RefStage::Preprocess)
        .execute(one)
        .is_err());

    let mut unstaged = RefVm::new(&g.nodes);
    assert!(
        unstaged.execute(ok).is_err(),
        "AddLifeScheduled without a lifecycle stage must fail closed"
    );

    for stage in [
        RefStage::SpawnTime,
        RefStage::UpdateSpawn,
        RefStage::UpdateSequential,
        RefStage::Terminate,
    ] {
        let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(stage);
        assert_eq!(vm.execute(ok), Ok(0.0), "{stage:?}");
        assert!(vm.effects.is_empty(), "{stage:?} must not schedule life");
    }
}

#[test]
fn draws_need_a_loaded_sprite_and_curves_a_segment() {
    // (sprite loaded, segment count, recorded); the count is operand 11.
    for (loaded, segments, recorded) in [
        (true, 1.0, true),
        (true, 2.9, true),
        (true, 0.9, false),
        (true, -1.0, false),
        (false, 1.0, false),
    ] {
        let mut g = Graph::new();
        let vals: Vec<usize> = (0..17)
            .map(|i| g.val(if i == 11 { segments } else { 1.0 }))
            .collect();
        let entry = g.call("DrawCurvedL", &vals);
        let mut vm = RefVm::new(&g.nodes);
        if loaded {
            vm.skin_sprites.insert(1);
        }
        assert_eq!(vm.execute(entry), Ok(0.0));
        assert_eq!(!vm.effects.is_empty(), recorded, "{loaded} {segments}");
    }
}
