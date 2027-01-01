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
//! Sonolus 1.1.5 behaviour (compatibility research), which overrides the contracts above:
//! - Watch ignores `PlayLooped` (it returns 0) and `StopLooped`; only the scheduled forms act.
//! - `PlayLoopedScheduled` and `SpawnParticleEffect` return 0, and do nothing, when the
//!   clip or effect is not loaded. Otherwise the instance identifier is a random value in
//!   `[1, 2)` drawn from the same generator as `Random`, which advances it.
//!
//! NOT MODELLED: whether the host accepts the request in the current callback, and how a
//! non-integer clip or effect id is matched (truncated here).

use super::*;

fn corners_from(values: &[f64]) -> [[f64; 2]; 4] {
    [
        [values[0], values[1]],
        [values[2], values[3]],
        [values[4], values[5]],
        [values[6], values[7]],
    ]
}

/// Whether the host has the resource `id`.
fn loaded(ids: &BTreeSet<u32>, id: f64) -> bool {
    ids.contains(&(id as u32))
}

/// Dispatch for the four looped-audio host calls.
pub(super) fn eval_looped(vm: &mut RefVm<'_>, index: usize, func: &str) -> Result<f64, String> {
    match func {
        "PlayLooped" => {
            require_arity(func, vm.nodes[index].args.len(), 1)?;
            vm.eval_arg(index, 0)?;
            Ok(0.0)
        }
        "PlayLoopedScheduled" => {
            require_arity(func, vm.nodes[index].args.len(), 2)?;
            let args = vm.eval_all_args(index)?;
            if !vm.host_accepts(HostGate::Audio) || !loaded(&vm.effect_clips, args[0]) {
                return Ok(0.0);
            }
            let instance_id = random::instance_id(vm);
            vm.effects.push(RefEffect::LoopedPlay {
                instance_id,
                clip_id: args[0],
                start_time: Some(args[1]),
            });
            Ok(instance_id)
        }
        "StopLooped" => {
            require_arity(func, vm.nodes[index].args.len(), 1)?;
            vm.eval_arg(index, 0)?;
            Ok(0.0)
        }
        "StopLoopedScheduled" => {
            require_arity(func, vm.nodes[index].args.len(), 2)?;
            let args = vm.eval_all_args(index)?;
            let stop = RefEffect::LoopedStop {
                loop_id: args[0],
                end_time: Some(args[1]),
            };
            vm.request(HostGate::Audio, stop);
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
            if !vm.host_accepts(HostGate::Particle) || !loaded(&vm.particle_effects, a[0]) {
                return Ok(0.0);
            }
            let instance_id = random::instance_id(vm);
            vm.effects.push(RefEffect::ParticleSpawn {
                instance_id,
                effect_id: a[0],
                corners: corners_from(&a[1..9]),
                duration: a[9],
                looped: a[10],
            });
            Ok(instance_id)
        }
        "MoveParticleEffect" => {
            require_arity(func, count, 9)?;
            let a = vm.eval_all_args(index)?;
            let moved = RefEffect::ParticleMove {
                instance_id: a[0],
                corners: corners_from(&a[1..9]),
            };
            vm.request(HostGate::Particle, moved);
            Ok(0.0)
        }
        "DestroyParticleEffect" => {
            require_arity(func, count, 1)?;
            let instance_id = vm.eval_arg(index, 0)?;
            vm.request(
                HostGate::Particle,
                RefEffect::ParticleDestroy { instance_id },
            );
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
    fn ref_looped_audio_acts_only_when_scheduled_and_loaded() {
        let mut g = Graph::new();
        let entry = looped_sequence(&mut g);
        let nodes = g.nodes;

        let mut unloaded = RefVm::new(&nodes);
        assert_eq!(unloaded.execute(entry).unwrap(), 0.0);
        assert_eq!(unloaded.random_state, random::TEST_FIXTURE_STATE);
        assert_eq!(
            unloaded.effects,
            vec![RefEffect::LoopedStop {
                loop_id: 2.0,
                end_time: Some(10.0)
            }]
        );

        let mut vm = RefVm::new(&nodes);
        vm.effect_clips.extend([3, 4]);
        assert_eq!(vm.execute(entry).unwrap(), 0.0);
        assert!(matches!(
            vm.effects[0],
            RefEffect::LoopedPlay { instance_id, clip_id, start_time: Some(t) }
                if (1.0..2.0).contains(&instance_id) && clip_id == 4.0 && t == 10.0
        ));
        assert_eq!(
            vm.effects.len(),
            2,
            "immediate play and stop record nothing"
        );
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

        let mut unloaded = RefVm::new(&nodes);
        assert_eq!(unloaded.execute(entry).unwrap(), 0.0);
        assert!(unloaded.effects.is_empty());

        let mut vm = RefVm::new(&nodes);
        vm.particle_effects.insert(7);
        let id = vm.execute(entry).unwrap();
        // 0x2545_F491 >> 9 = 0x0012_A2FA is the mantissa of the first sample.
        assert_eq!(
            id.to_bits(),
            f64::from(f32::from_bits(0x3F92_A2FA)).to_bits()
        );
        assert_eq!(
            vm.effects[0],
            RefEffect::ParticleSpawn {
                instance_id: id,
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
        assert!(matches!(
            vm.effects[0],
            RefEffect::ParticleMove { instance_id, .. } if instance_id == id
        ));

        let (nodes, entry) = call_graph("DestroyParticleEffect", &[id]);
        let mut vm = RefVm::new(&nodes);
        assert_eq!(vm.execute(entry).unwrap(), 0.0);
        assert_eq!(
            vm.effects[0],
            RefEffect::ParticleDestroy { instance_id: id }
        );
    }
}
