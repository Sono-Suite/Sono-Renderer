//! Testing VM: looped audio and particle-effect host calls (VM-1 plan package P5, partial).
//!
//! Evidence used for the expected behaviour (official Engine Specs contracts
//! recorded in the artifacts named below; not live-client observations):
//! - `artifacts/conformance/watch-audio-functions.json`:
//!   `PlayLooped(id)` returns a unique looping-instance identifier;
//!   `PlayLoopedScheduled(id, startTime)` returns one; `StopLooped(loopId)` and
//!   `StopLoopedScheduled(loopId, endTime)` return 0. Scheduled variants need a
//!   0.5 s lead on the BGM timeline (a host timing rule, recorded here only as a
//!   flag, not enforced by the reference).
//! - `artifacts/conformance/watch-particle-host-lifecycle.json`:
//!   `SpawnParticleEffect` takes 11 arguments (effect id, BL/TL/TR/BR corner X/Y
//!   pairs, duration, loop flag) and returns a unique instance id;
//!   `MoveParticleEffect` takes 9 arguments (instance id, then the corner pairs)
//!   and returns 0; `DestroyParticleEffect` takes 1 argument and returns 0.
//!
//! ASSUMPTIONS: the origin of the returned instance identifiers is not specified,
//! so the reference starts both counters at 1 and tests compare identifiers only
//! through their relations (uniqueness and first-appearance order). The numeric
//! effect-id range and the handling of unknown ids are unspecified and not tested.

use super::*;
use renderer::runtime::{AudioEffectEvent, ParticleEffectEvent};

/// Counter origin for looped-audio instance ids (ASSUMPTION: not specified).
pub(super) const ASSUMED_FIRST_INSTANCE_ID: i64 = 1;

fn corners_from(values: &[f64]) -> [[f64; 2]; 4] {
    [
        [values[0], values[1]],
        [values[2], values[3]],
        [values[4], values[5]],
        [values[6], values[7]],
    ]
}

/// Dispatch for the four looped-audio host calls.
pub(super) fn eval_looped(vm: &mut RefVm<'_>, index: usize, func: &str) -> Result<f64, String> {
    match func {
        "PlayLooped" => {
            require_arity(func, vm.nodes[index].args.len(), 1)?;
            let clip_id = vm.eval_arg(index, 0)?;
            let instance_id = vm.next_loop_instance;
            vm.next_loop_instance += 1;
            vm.effects.push(RefEffect::LoopedPlay {
                instance_id,
                clip_id,
                start_time: None,
            });
            Ok(instance_id as f64)
        }
        "PlayLoopedScheduled" => {
            require_arity(func, vm.nodes[index].args.len(), 2)?;
            let args = vm.eval_all_args(index)?;
            let instance_id = vm.next_loop_instance;
            vm.next_loop_instance += 1;
            vm.effects.push(RefEffect::LoopedPlay {
                instance_id,
                clip_id: args[0],
                start_time: Some(args[1]),
            });
            Ok(instance_id as f64)
        }
        "StopLooped" => {
            require_arity(func, vm.nodes[index].args.len(), 1)?;
            let loop_id = vm.eval_arg(index, 0)?;
            vm.effects.push(RefEffect::LoopedStop {
                loop_id,
                end_time: None,
            });
            Ok(0.0)
        }
        "StopLoopedScheduled" => {
            require_arity(func, vm.nodes[index].args.len(), 2)?;
            let args = vm.eval_all_args(index)?;
            vm.effects.push(RefEffect::LoopedStop {
                loop_id: args[0],
                end_time: Some(args[1]),
            });
            Ok(0.0)
        }
        other => Err(format!("looped dispatch received {other}")),
    }
}

/// Dispatch for the three particle-effect host calls.
pub(super) fn eval_particle(vm: &mut RefVm<'_>, index: usize, func: &str) -> Result<f64, String> {
    let count = vm.nodes[index].args.len();
    match func {
        "SpawnParticleEffect" => {
            require_arity(func, count, 11)?;
            let a = vm.eval_all_args(index)?;
            let instance_id = vm.next_particle_instance;
            vm.next_particle_instance += 1;
            vm.effects.push(RefEffect::ParticleSpawn {
                instance_id,
                effect_id: a[0],
                corners: corners_from(&a[1..9]),
                duration: a[9],
                looped: a[10],
            });
            Ok(instance_id as f64)
        }
        "MoveParticleEffect" => {
            require_arity(func, count, 9)?;
            let a = vm.eval_all_args(index)?;
            vm.effects.push(RefEffect::ParticleMove {
                instance_id: a[0],
                corners: corners_from(&a[1..9]),
            });
            Ok(0.0)
        }
        "DestroyParticleEffect" => {
            require_arity(func, count, 1)?;
            let instance_id = vm.eval_arg(index, 0)?;
            vm.effects.push(RefEffect::ParticleDestroy { instance_id });
            Ok(0.0)
        }
        other => Err(format!("particle dispatch received {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORNERS: [f64; 8] = [-1.0, -2.0, -1.0, 2.0, 1.0, 2.0, 1.0, -2.0];

    /// Graph: `func(args...)`, with values taken from `vals`.
    fn call_graph(func: &str, vals: &[f64]) -> (Vec<EngineNode>, usize) {
        let mut g = Graph::new();
        let ids: Vec<usize> = vals.iter().map(|&v| g.val(v)).collect();
        let entry = g.call(func, &ids);
        (g.nodes, entry)
    }

    /// Normalises instance identifiers by first appearance so that the two
    /// interpreters can be compared without assuming the same counter origin.
    fn normalise_ids(ids: &[i64]) -> Vec<usize> {
        let mut seen: Vec<i64> = Vec::new();
        ids.iter()
            .map(|&id| match seen.iter().position(|&s| s == id) {
                Some(p) => p,
                None => {
                    seen.push(id);
                    seen.len() - 1
                }
            })
            .collect()
    }

    /// Looped-audio sequence. Graph nodes are expressions, so each call node is
    /// used once and loop identifiers are literals rather than shared node results.
    fn looped_sequence(g: &mut Graph) -> usize {
        let clip = g.val(3.0);
        let play = g.call("PlayLooped", &[clip]);
        let clip2 = g.val(4.0);
        let start = g.val(10.0);
        let sched = g.call("PlayLoopedScheduled", &[clip2, start]);
        let loop_id = g.val(1.0);
        let stop = g.call("StopLooped", &[loop_id]);
        let loop_id2 = g.val(2.0);
        let stop_s = g.call("StopLoopedScheduled", &[loop_id2, start]);
        g.call("Execute", &[play, sched, stop, stop_s])
    }

    #[test]
    fn ref_looped_audio_returns_unique_instances_and_zero_on_stop() {
        let mut g = Graph::new();
        let entry = looped_sequence(&mut g);
        let nodes = g.nodes;
        let mut vm = RefVm::new(&nodes);
        assert_eq!(vm.execute(entry).unwrap(), 0.0);
        let plays: Vec<i64> = vm
            .effects
            .iter()
            .filter_map(|e| match e {
                RefEffect::LoopedPlay { instance_id, .. } => Some(*instance_id),
                _ => None,
            })
            .collect();
        assert_eq!(plays.len(), 2);
        assert_ne!(plays[0], plays[1], "instance ids must be unique");
        assert!(vm.effects.iter().any(|e| matches!(
            e,
            RefEffect::LoopedStop { end_time: Some(t), .. } if *t == 10.0
        )));
    }

    #[test]
    fn ref_looped_and_particle_calls_reject_wrong_arity_before_operands() {
        // Each wrong-arity call (one count below and one above the contract) has
        // a DebugLog first operand that must not run.
        let cases: [(&str, usize); 14] = [
            ("PlayLooped", 0),
            ("PlayLooped", 2),
            ("PlayLoopedScheduled", 1),
            ("PlayLoopedScheduled", 3),
            ("StopLooped", 0),
            ("StopLooped", 2),
            ("StopLoopedScheduled", 1),
            ("StopLoopedScheduled", 3),
            ("SpawnParticleEffect", 10),
            ("SpawnParticleEffect", 12),
            ("MoveParticleEffect", 8),
            ("MoveParticleEffect", 10),
            ("DestroyParticleEffect", 0),
            ("DestroyParticleEffect", 2),
        ];
        for (func, args) in cases {
            let mut g = Graph::new();
            let mut ids: Vec<usize> = Vec::new();
            if args > 0 {
                let log_arg = g.val(9.0);
                ids.push(g.call("DebugLog", &[log_arg]));
                ids.extend((1..args).map(|_| g.val(1.0)));
            }
            let entry = g.call(func, &ids);
            let nodes = g.nodes;
            let mut vm = RefVm::new(&nodes);
            assert!(vm.execute(entry).is_err(), "{func} with {args} args");
            assert!(
                vm.effects.is_empty(),
                "{func} ran operands before arity check"
            );
        }
    }

    #[test]
    fn ref_particle_spawn_move_destroy_record_corner_order() {
        let mut spawn_vals = vec![7.0];
        spawn_vals.extend_from_slice(&CORNERS);
        spawn_vals.extend_from_slice(&[2.5, 1.0]);
        let (nodes, entry) = call_graph("SpawnParticleEffect", &spawn_vals);
        let mut vm = RefVm::new(&nodes);
        let id = vm.execute(entry).unwrap();
        assert_eq!(id, ASSUMED_FIRST_INSTANCE_ID as f64);
        assert_eq!(
            vm.effects[0],
            RefEffect::ParticleSpawn {
                instance_id: 1,
                effect_id: 7.0,
                corners: [[-1.0, -2.0], [-1.0, 2.0], [1.0, 2.0], [1.0, -2.0]],
                duration: 2.5,
                looped: 1.0,
            }
        );

        let mut move_vals = vec![id];
        move_vals.extend_from_slice(&CORNERS);
        let (nodes, entry) = call_graph("MoveParticleEffect", &move_vals);
        let mut vm = RefVm::new(&nodes);
        assert_eq!(vm.execute(entry).unwrap(), 0.0);
        assert!(
            matches!(vm.effects[0], RefEffect::ParticleMove { instance_id, .. } if instance_id == 1.0)
        );

        let (nodes, entry) = call_graph("DestroyParticleEffect", &[id]);
        let mut vm = RefVm::new(&nodes);
        assert_eq!(vm.execute(entry).unwrap(), 0.0);
        assert_eq!(
            vm.effects[0],
            RefEffect::ParticleDestroy { instance_id: 1.0 }
        );
    }

    #[test]
    fn differential_looped_audio_matches_watchvm_up_to_instance_ids() {
        // Production consistency check: WatchVm agreement is not independent evidence.
        let mut g = Graph::new();
        let entry = looped_sequence(&mut g);
        let nodes = g.nodes;

        let mut rv = RefVm::new(&nodes);
        let r = rv.execute(entry).unwrap();
        let mut pv = WatchVm::new(&nodes);
        let p = pv.execute(entry).unwrap();
        assert_f64_same_value(p, r, "looped audio sequence result");

        // Scheduled play and stop records must agree on clip, start and end time.
        let ref_sched = rv.effects.iter().find_map(|e| match e {
            RefEffect::LoopedPlay {
                clip_id,
                start_time: Some(t),
                ..
            } => Some((*clip_id, *t)),
            _ => None,
        });
        let prod_sched = pv
            .scheduled_looped_effects
            .first()
            .map(|e| (e.clip_id as f64, e.start_time));
        assert_eq!(prod_sched, ref_sched, "scheduled looped play");
        let ref_stop_end = rv.effects.iter().find_map(|e| match e {
            RefEffect::LoopedStop {
                end_time: Some(t), ..
            } => Some(*t),
            _ => None,
        });
        let prod_stop_end = pv.scheduled_looped_effect_stops.first().map(|e| e.end_time);
        assert_eq!(prod_stop_end, ref_stop_end, "scheduled looped stop");

        // Immediate play/stop: identifiers compared by first appearance.
        let ref_ids: Vec<i64> = rv
            .effects
            .iter()
            .filter_map(|e| match e {
                RefEffect::LoopedPlay {
                    instance_id,
                    start_time: None,
                    ..
                } => Some(*instance_id),
                _ => None,
            })
            .collect();
        let prod_ids: Vec<i64> = pv
            .audio_events
            .iter()
            .filter_map(|e| match e {
                AudioEffectEvent::StartLoop { instance_id, .. } => Some(*instance_id),
                _ => None,
            })
            .collect();
        assert_eq!(normalise_ids(&ref_ids), normalise_ids(&prod_ids));
    }

    #[test]
    fn differential_particle_effect_records_match_watchvm() {
        // Production consistency check: WatchVm agreement is not independent evidence.
        let mut spawn_vals = vec![7.0];
        spawn_vals.extend_from_slice(&CORNERS);
        spawn_vals.extend_from_slice(&[2.5, 0.0]);
        let (nodes, entry) = call_graph("SpawnParticleEffect", &spawn_vals);
        let mut rv = RefVm::new(&nodes);
        let mut pv = WatchVm::new(&nodes);
        let r = rv.execute(entry);
        let p = pv.execute(entry);
        match (r, p) {
            (Ok(rv_out), Ok(pv_out)) => {
                assert_eq!(rv_out, 1.0);
                assert_eq!(pv_out.fract(), 0.0);
            }
            (r, p) => panic!("SpawnParticleEffect outcome differs: ref {r:?}, prod {p:?}"),
        }
        let prod_corners = match pv.particle_events.first() {
            Some(ParticleEffectEvent::Spawn(inst)) => {
                assert_eq!(inst.effect_id, 7);
                assert_eq!(inst.duration, 2.5);
                assert!(!inst.is_looped);
                inst.corners
            }
            other => panic!("expected a particle spawn event, got {other:?}"),
        };
        let ref_corners = match rv.effects.first() {
            Some(RefEffect::ParticleSpawn { corners, .. }) => *corners,
            other => panic!("expected a RefVm particle spawn, got {other:?}"),
        };
        assert_eq!(prod_corners, ref_corners, "BL/TL/TR/BR corner order");
    }
}
