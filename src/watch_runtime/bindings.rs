use super::{zeroed_watch_values, LifecycleStage, WatchEntity};
use crate::watch::WatchArchetype;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn bind_named_ids(
    binding_root: &Value,
    collection: &str,
    present_names: &BTreeSet<String>,
    label: &str,
) -> Result<BTreeSet<u32>> {
    let bindings = binding_root
        .get(collection)
        .and_then(Value::as_array)
        .with_context(|| format!("{label} has no {collection} array"))?;
    let mut result = BTreeSet::new();
    for (index, binding) in bindings.iter().enumerate() {
        let name = binding
            .get("name")
            .and_then(Value::as_str)
            .with_context(|| format!("{label} entry {index} has no string name"))?;
        let id = binding
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok())
            .with_context(|| format!("{label} entry {index} has an invalid ID"))?;
        if present_names.contains(name) {
            result.insert(id);
        }
    }
    Ok(result)
}

pub(super) fn collect_entity_names(
    entities: &[crate::formats::LevelEntity],
) -> Result<BTreeMap<String, usize>> {
    let mut names = BTreeMap::new();
    for (index, entity) in entities.iter().enumerate() {
        if let Some(name) = entity.extra.get("name").and_then(Value::as_str) {
            if names.insert(name.to_owned(), index).is_some() {
                bail!("duplicate level entity name {name:?}");
            }
        }
    }
    Ok(names)
}

pub(super) fn imported_value(
    entity: &WatchEntity,
    archetype: &WatchArchetype,
    name: &str,
) -> Result<f64> {
    let index = archetype
        .imports
        .iter()
        .find(|import| import.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|import| import.get("index").and_then(Value::as_u64))
        .with_context(|| format!("{} archetype has no {name} import", archetype.name))?
        as usize;
    entity
        .entity_data
        .get(index)
        .copied()
        .with_context(|| format!("entity {} has no imported {name} value", entity.id))
}

pub(super) fn map_imports(
    archetype: &WatchArchetype,
    raw_data: &Value,
    names: &BTreeMap<String, usize>,
    entity_index: usize,
    entity_data_length: usize,
) -> Result<Vec<f64>> {
    let data = raw_data
        .as_array()
        .with_context(|| format!("level entity {entity_index} data must be an array"))?;
    enum ImportedValue<'b> {
        Number(f64),
        Reference(&'b str),
    }
    let mut values = BTreeMap::<String, ImportedValue<'_>>::new();
    for item in data {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .context("entity data entry is missing string name")?;
        let value = if let Some(value) = item.get("value").and_then(Value::as_f64) {
            ImportedValue::Number(value)
        } else if let Some(reference) = item.get("ref").and_then(Value::as_str) {
            ImportedValue::Reference(reference)
        } else {
            bail!(
                "entity {entity_index} data field {name:?} has neither numeric value nor reference"
            );
        };
        if values.insert(name.to_owned(), value).is_some() {
            bail!("entity {entity_index} contains duplicate data field {name:?}");
        }
    }
    let mut result = zeroed_watch_values(entity_data_length, "Entity Data imports")?;
    let mut occupied = BTreeSet::new();
    for import in &archetype.imports {
        let name = import
            .get("name")
            .and_then(Value::as_str)
            .context("archetype import is missing name")?;
        let index = usize::try_from(
            import
                .get("index")
                .and_then(Value::as_u64)
                .context("archetype import is missing a nonnegative index")?,
        )
        .context("archetype import index does not fit this platform")?;
        if index >= result.len() {
            bail!(
                "archetype {} import index {index} exceeds Entity Data block",
                archetype.name
            );
        }
        if !occupied.insert(index) {
            bail!(
                "archetype {} maps multiple imports to Entity Data index {index}",
                archetype.name
            );
        }
        if let Some(value) = values.get(name) {
            result[index] = match value {
                ImportedValue::Number(value) => crate::watch_numeric::watch_single(*value),
                ImportedValue::Reference(reference) => crate::watch_numeric::watch_single(
                    *names.get(*reference).ok_or_else(|| {
                        anyhow!("entity {entity_index} imported reference {name:?} -> {reference:?} does not resolve")
                    })? as f64,
                ),
            };
        } else if let Some(default) = import.get("def").and_then(Value::as_f64) {
            result[index] = crate::watch_numeric::watch_single(default);
        }
    }
    Ok(result)
}

pub(super) fn stage_name(stage: LifecycleStage) -> &'static str {
    match stage {
        LifecycleStage::Preprocess => "Preprocess",
        LifecycleStage::SpawnTime => "SpawnTime",
        LifecycleStage::DespawnTime => "DespawnTime",
        LifecycleStage::UpdateSpawn => "UpdateSpawn",
        LifecycleStage::Initialize => "Initialize",
        LifecycleStage::UpdateSequential => "UpdateSequential",
        LifecycleStage::UpdateParallel => "UpdateParallel",
        LifecycleStage::Terminate => "Terminate",
    }
}

pub(super) fn callback_ref(archetype: &WatchArchetype, stage: LifecycleStage) -> Option<&Value> {
    match stage {
        LifecycleStage::Preprocess => archetype.preprocess.as_ref(),
        LifecycleStage::SpawnTime => archetype.spawn_time.as_ref(),
        LifecycleStage::DespawnTime => archetype.despawn_time.as_ref(),
        LifecycleStage::Initialize => archetype.initialize.as_ref(),
        LifecycleStage::UpdateSequential => archetype.update_sequential.as_ref(),
        LifecycleStage::UpdateParallel => archetype.update_parallel.as_ref(),
        LifecycleStage::Terminate => archetype.terminate.as_ref(),
        LifecycleStage::UpdateSpawn => None,
    }
}

pub(super) fn callback_index(value: &Value) -> Result<usize> {
    value
        .get("index")
        .and_then(Value::as_u64)
        .map(|index| index as usize)
        .context("callback has no valid node index")
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CallbackOrder(pub(super) f32);

impl PartialEq for CallbackOrder {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for CallbackOrder {}

impl PartialOrd for CallbackOrder {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CallbackOrder {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Match .NET System.Single.CompareTo used by Sonolus v1.1.5 Watch
        // callback comparers (Archetype.Callback.Order is Single).
        if self.0 < other.0 {
            std::cmp::Ordering::Less
        } else if self.0 > other.0 {
            std::cmp::Ordering::Greater
        } else if self.0 == other.0 {
            std::cmp::Ordering::Equal
        } else if self.0.is_nan() {
            if other.0.is_nan() {
                std::cmp::Ordering::Equal
            } else {
                std::cmp::Ordering::Less
            }
        } else {
            std::cmp::Ordering::Greater
        }
    }
}

pub(super) fn callback_order(callback: Option<&Value>) -> CallbackOrder {
    CallbackOrder(
        callback
            .and_then(|v| v.get("order"))
            .and_then(Value::as_f64)
            .map(|value| value as f32)
            .unwrap_or(0.0),
    )
}

pub(super) fn in_spawn_range(entity: &WatchEntity, timeline: f64) -> bool {
    entity
        .schedule
        .is_some_and(|(start, end)| timeline >= start && timeline < end)
}
