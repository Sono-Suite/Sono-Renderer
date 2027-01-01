use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A deferred entity creation requested by WatchData's `Spawn` function.
/// Sonolus queues these until the next spawning system pass.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnRequest {
    pub archetype_id: i64,
    pub data: Vec<f64>,
}

/// Deferred audio intent emitted by Watch. Times remain in the BGM/gameplay
/// timeline; an audio backend applies its device/audio offset when dispatching.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledEffect {
    pub clip_id: i64,
    pub time: f64,
    pub minimum_distance: f64,
    pub requested_at: f64,
    pub has_required_lead_time: bool,
}

/// Deferred life change requested by Watch preprocessing. The host applies it
/// on the level timeline, allowing seeks to reconstruct the scheduled value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledLifeChange {
    pub value: f64,
    pub time: f64,
    pub requested_at: f64,
}

/// Deferred request to start a looping effect clip on the BGM timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledLoopedEffect {
    pub instance_id: i64,
    pub clip_id: i64,
    pub start_time: f64,
    pub requested_at: f64,
    pub has_required_lead_time: bool,
}

/// Deferred request to stop one looping effect instance on the BGM timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledLoopedEffectStop {
    pub instance_id: i64,
    pub end_time: f64,
    pub requested_at: f64,
    pub has_required_lead_time: bool,
}

/// Backend-neutral audio commands emitted by Watch VM calls. These preserve
/// the operation request and timeline time; they do not perform playback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AudioEffectEvent {
    Play {
        clip_id: i64,
        minimum_distance: f64,
        requested_at: f64,
    },
    StartLoop {
        instance_id: i64,
        clip_id: i64,
        requested_at: f64,
    },
    StopLoop {
        instance_id: i64,
        requested_at: f64,
    },
}

/// Request to destroy a previously spawned particle-effect instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DestroyedParticleEffect {
    pub particle_id: i64,
}

/// Backend-neutral description of a live particle-effect instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticleEffectInstance {
    pub instance_id: i64,
    pub effect_id: i64,
    /// Sonolus corner order: bottom-left, top-left, top-right, bottom-right.
    pub corners: [[f64; 2]; 4],
    pub duration: f64,
    pub is_looped: bool,
    pub spawned_at: f64,
}

pub fn hash_particle_instances(instances: &[ParticleEffectInstance]) -> String {
    use sha1::{Digest, Sha1};

    let mut digest = Sha1::new();
    digest.update((instances.len() as u64).to_le_bytes());
    for instance in instances {
        digest.update(instance.instance_id.to_le_bytes());
        digest.update(instance.effect_id.to_le_bytes());
        for coordinate in instance.corners.iter().flatten() {
            digest.update(coordinate.to_bits().to_le_bytes());
        }
        digest.update(instance.duration.to_bits().to_le_bytes());
        digest.update([u8::from(instance.is_looped)]);
        digest.update(instance.spawned_at.to_bits().to_le_bytes());
    }
    hex::encode(digest.finalize())
}

/// Particle host events emitted by Watch operations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ParticleEffectEvent {
    Spawn(ParticleEffectInstance),
    Move {
        instance_id: i64,
        /// Sonolus corner order: bottom-left, top-left, top-right, bottom-right.
        corners: [[f64; 2]; 4],
    },
    Destroy {
        instance_id: i64,
    },
}

/// Headless observations of Sonolus debug operations. `value` remains the
/// original VM `f64`; `value_text` is the JSON-safe display form used by CLI
/// and serialized frame reports for exceptional values.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DebugEvent {
    Log {
        #[serde(skip_serializing)]
        value: f64,
        value_text: String,
        entity_id: Option<usize>,
        archetype: Option<String>,
        callback: Option<String>,
        callback_node: Option<usize>,
        node: usize,
    },
    Pause {
        entity_id: Option<usize>,
        archetype: Option<String>,
        callback: Option<String>,
        callback_node: Option<usize>,
        node: usize,
    },
}

impl DebugEvent {
    pub fn display_value(value: f64) -> String {
        if value.is_nan() {
            "NaN".to_owned()
        } else if value == f64::INFINITY {
            "inf".to_owned()
        } else if value == f64::NEG_INFINITY {
            "-inf".to_owned()
        } else if value == 0.0 && value.is_sign_negative() {
            "-0".to_owned()
        } else {
            value.to_string()
        }
    }
}

/// Shared particle instance allocator and live-instance table for a Watch run.
#[derive(Debug, Default, Clone)]
pub struct ParticleEffectState {
    pub(super) next_instance_id: i64,
    pub(super) instances: BTreeMap<i64, ParticleEffectInstance>,
    /// The random handle the engine holds (its bits), to the host's instance id.
    pub(super) handles: BTreeMap<u32, i64>,
}

impl ParticleEffectState {
    pub fn instances(&self) -> &BTreeMap<i64, ParticleEffectInstance> {
        &self.instances
    }
}
