use crate::watch_numeric::watch_single;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(super) const ENTITY_MEMORY_BLOCK: i64 = 4000;
pub(super) const DENSE_ENTITY_MEM_CAP: usize = 4096;

#[derive(Debug, Clone, Default)]
pub struct Memory {
    /// Dense contiguous slab for `ENTITY_MEMORY_BLOCK` (4000), slots `< DENSE_ENTITY_MEM_CAP`.
    /// Authoritative storage for those slots; never duplicated into `values`.
    pub(super) entity_mem: Option<Arc<Vec<f64>>>,
    /// Entries written in this layer. Runtime snapshots and callback-local
    /// changes share immutable maps; a Set copies only the current layer.
    pub(super) values: Arc<BTreeMap<(i64, usize), f64>>,
    /// Immutable lower-priority memory view. Callback memory layers place the
    /// current entity's memory above the frame's global snapshot.
    pub(super) base: Option<Arc<Memory>>,
    /// Blocks hidden from this layer and all of its parents.
    pub(super) hidden_blocks: BTreeSet<i64>,
    /// Number of entries copied by copy-on-write changes to this layer.
    pub(super) copied_entries: u64,
    /// Original entity layer, reused at commit when the callback leaves it intact.
    pub(super) entity_baseline: Option<Arc<BTreeMap<(i64, usize), f64>>>,
    /// Tracks whether any entry in `values` was mutated in this layer.
    pub(super) values_dirty: bool,
    /// When `true` (only in `RuntimeMode::FullExperimental`), writes preserve
    /// full IEEE 754 `f64` precision instead of narrowing via `watch_single`.
    pub(super) fp64_mode: bool,
}

impl Memory {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn fp64_mode(&self) -> bool {
        self.fp64_mode
    }

    #[inline]
    pub fn set_fp64_mode(&mut self, enabled: bool) {
        self.fp64_mode = enabled;
    }

    #[inline]
    pub(crate) fn entity_mem_set(&mut self, index: usize, value: f64) -> bool {
        if index >= DENSE_ENTITY_MEM_CAP {
            return false;
        }
        let value = if self.fp64_mode {
            value
        } else {
            watch_single(value)
        };
        let is_pos_zero = value == 0.0 && value.is_sign_positive();
        let base_is_pos_zero = |m: &Memory| {
            m.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK)
                || m.base.as_ref().is_none_or(|b| {
                    b.get(ENTITY_MEMORY_BLOCK, index).to_bits() == 0.0_f64.to_bits()
                })
        };
        if let Some(em) = &self.entity_mem {
            if index < em.len() && em[index].to_bits() == value.to_bits() {
                return true;
            }
            if index >= em.len() && is_pos_zero && base_is_pos_zero(self) {
                return true;
            }
        } else if is_pos_zero && base_is_pos_zero(self) {
            return true;
        }
        let base_copy =
            if self.entity_mem.is_none() && !self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
                self.base
                    .as_ref()
                    .map(|b| b.entries_for_block(ENTITY_MEMORY_BLOCK))
            } else {
                None
            };
        let em = self.entity_mem.get_or_insert_with(|| {
            let mut cap = (index + 1)
                .next_power_of_two()
                .clamp(16, DENSE_ENTITY_MEM_CAP);
            if let Some(entries) = &base_copy {
                if let Some((max_idx, _)) = entries
                    .iter()
                    .rev()
                    .find(|(idx, _)| *idx < DENSE_ENTITY_MEM_CAP)
                {
                    cap = cap.max(
                        (*max_idx + 1)
                            .next_power_of_two()
                            .clamp(16, DENSE_ENTITY_MEM_CAP),
                    );
                }
            }
            let mut vec = vec![0.0; cap];
            if let Some(entries) = &base_copy {
                for &(slot, v) in entries {
                    if slot < vec.len() {
                        vec[slot] = v;
                    }
                }
            }
            Arc::new(vec)
        });
        if Arc::strong_count(em) > 1 {
            self.copied_entries += em.len() as u64;
        }
        let vec = Arc::make_mut(em);
        if index >= vec.len() {
            let new_len = (index + 1)
                .next_power_of_two()
                .clamp(16, DENSE_ENTITY_MEM_CAP);
            let old_len = vec.len();
            vec.resize(new_len, 0.0);
            if !self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
                if let Some(base) = &self.base {
                    for (slot, v) in base.entries_for_block(ENTITY_MEMORY_BLOCK) {
                        if slot >= old_len && slot < vec.len() {
                            vec[slot] = v;
                        }
                    }
                }
            }
        }
        vec[index] = value;
        true
    }

    /// Ensure the dense entity memory slab exists and is uniquely owned, returning
    /// a raw mutable pointer and valid length capped to `max_len` (for `WatchMemView`).
    #[cfg(any(windows, target_arch = "wasm32"))]
    #[inline]
    pub(crate) fn ensure_entity_mem_mut_view(
        &mut self,
        max_len: Option<usize>,
    ) -> (*mut f64, usize) {
        let target_cap = max_len
            .map_or(64, |m| m.min(DENSE_ENTITY_MEM_CAP))
            .clamp(0, DENSE_ENTITY_MEM_CAP);
        if target_cap == 0 {
            return (core::ptr::null_mut(), 0);
        }
        let created = self.entity_mem.is_none();
        let em = self
            .entity_mem
            .get_or_insert_with(|| Arc::new(vec![0.0; target_cap]));
        if Arc::strong_count(em) > 1 {
            self.copied_entries += em.len() as u64;
        }
        let vec = Arc::make_mut(em);
        // Slots this layer has not held yet still show the layers below it.
        let old_len = if created { 0 } else { vec.len() };
        if vec.len() < target_cap {
            vec.resize(target_cap, 0.0);
        }
        if old_len < vec.len() && !self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
            if let Some(base) = &self.base {
                for (slot, value) in base.entries_for_block(ENTITY_MEMORY_BLOCK) {
                    if slot >= old_len && slot < vec.len() {
                        vec[slot] = value;
                    }
                }
            }
        }
        let len = max_len.map_or(vec.len(), |m| vec.len().min(m));
        (vec.as_mut_ptr(), len)
    }

    #[inline]
    pub fn get(&self, block: i64, index: usize) -> f64 {
        if block == ENTITY_MEMORY_BLOCK && index < DENSE_ENTITY_MEM_CAP {
            if let Some(em) = &self.entity_mem {
                if index < em.len() {
                    return em[index];
                }
                if self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) || self.base.is_none() {
                    return 0.0;
                }
            }
            if let Some(&value) = self.values.get(&(block, index)) {
                return value;
            }
            if !self.hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
                if let Some(base) = &self.base {
                    return base.get(block, index);
                }
            }
            return 0.0;
        }
        self.values
            .get(&(block, index))
            .copied()
            .or_else(|| {
                (!self.hidden_blocks.contains(&block))
                    .then(|| self.base.as_ref().map(|base| base.get(block, index)))
                    .flatten()
            })
            .unwrap_or(0.0)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        let Some(base) = &self.base else {
            return self.values.len();
        };
        let hidden = self
            .hidden_blocks
            .iter()
            .map(|block| base.block_len(*block))
            .sum::<usize>();
        let base_len = base.len().saturating_sub(hidden);
        base_len
            + self
                .values
                .keys()
                .filter(|(block, index)| {
                    self.hidden_blocks.contains(block) || !base.contains(*block, *index)
                })
                .count()
    }

    #[inline]
    pub fn set(&mut self, block: i64, index: usize, value: f64) {
        if block == ENTITY_MEMORY_BLOCK && self.entity_mem_set(index, value) {
            return;
        }
        let value = if self.fp64_mode {
            value
        } else {
            watch_single(value)
        };
        if self
            .values
            .get(&(block, index))
            .is_some_and(|current| current.to_bits() == value.to_bits())
        {
            return;
        }
        if Arc::strong_count(&self.values) > 1 {
            self.copied_entries += self.values.len() as u64;
        }
        Arc::make_mut(&mut self.values).insert((block, index), value);
        self.values_dirty = true;
    }

    pub(crate) fn copied_entries(&self) -> u64 {
        self.copied_entries
    }

    /// True when both layers hold the very same storage, not merely equal values.
    pub(crate) fn shares_storage_with(&self, other: &Memory) -> bool {
        let slab = match (&self.entity_mem, &other.entity_mem) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        slab && Arc::ptr_eq(&self.values, &other.values)
    }

    /// Sparse overflow entries (the `values` map) retained by this layer chain,
    /// including inherited parent layers and the entity baseline snapshot.
    /// Dense entity-slab slots are excluded. Used only for checkpoint byte
    /// accounting; `Arc`-shared maps are counted at each reference.
    pub(crate) fn sparse_overflow_entries(&self) -> usize {
        self.values.len()
            + self
                .entity_baseline
                .as_ref()
                .map_or(0, |baseline| baseline.len())
            + self
                .base
                .as_ref()
                .map_or(0, |base| base.sparse_overflow_entries())
    }

    pub fn entries_for_block(&self, block: i64) -> Vec<(usize, f64)> {
        let mut entries = if self.hidden_blocks.contains(&block) {
            BTreeMap::new()
        } else {
            self.base.as_ref().map_or_else(BTreeMap::new, |base| {
                base.entries_for_block(block).into_iter().collect()
            })
        };
        entries.extend(
            self.values
                .range((block, 0)..=(block, usize::MAX))
                .map(|(&(_, index), &value)| (index, value)),
        );
        if block == ENTITY_MEMORY_BLOCK {
            if let Some(em) = &self.entity_mem {
                for (index, &value) in em.iter().enumerate() {
                    if value != 0.0 || value.is_sign_negative() {
                        entries.insert(index, value);
                    }
                }
            }
        }
        entries.into_iter().collect()
    }

    pub fn retain_other_than(&mut self, block: i64) {
        if block == ENTITY_MEMORY_BLOCK {
            self.entity_mem = None;
        }
        if self
            .values
            .range((block, 0)..=(block, usize::MAX))
            .next()
            .is_some()
        {
            if Arc::strong_count(&self.values) > 1 {
                self.copied_entries += self.values.len() as u64;
            }
            Arc::make_mut(&mut self.values).retain(|(key, _), _| *key != block);
            self.values_dirty = true;
        }
        if self.base.is_some() {
            self.hidden_blocks.insert(block);
        }
    }

    pub fn retain_only(&mut self, block: i64) {
        let materialized = self.materialize();
        let mut entity_mem: Option<Vec<f64>> = None;
        let mut values = BTreeMap::new();
        for ((key, index), value) in materialized {
            if key != block {
                continue;
            }
            if key == ENTITY_MEMORY_BLOCK && index < DENSE_ENTITY_MEM_CAP {
                let vec = entity_mem.get_or_insert_with(|| {
                    let cap = (index + 1)
                        .next_power_of_two()
                        .clamp(16, DENSE_ENTITY_MEM_CAP);
                    vec![0.0; cap]
                });
                if index >= vec.len() {
                    let new_len = (index + 1)
                        .next_power_of_two()
                        .clamp(16, DENSE_ENTITY_MEM_CAP);
                    vec.resize(new_len, 0.0);
                }
                vec[index] = value;
            } else {
                values.insert((key, index), value);
            }
        }
        let fp64_mode = self.fp64_mode;
        *self = Self {
            entity_mem: entity_mem.map(Arc::new),
            values: Arc::new(values),
            fp64_mode,
            ..Self::default()
        };
    }

    pub fn overlay(&mut self, source: &Memory) {
        let base = Arc::new(self.clone());
        let fp64_mode = self.fp64_mode || source.fp64_mode;
        let (entity_mem, values) = if source.base.is_none() && source.hidden_blocks.is_empty() {
            (source.entity_mem.clone(), source.values.clone())
        } else {
            (None, Arc::new(source.materialize()))
        };
        *self = Self {
            entity_mem,
            values,
            base: Some(base),
            hidden_blocks: BTreeSet::new(),
            copied_entries: 0,
            entity_baseline: None,
            values_dirty: false,
            fp64_mode,
        };
    }

    /// Create a cheap immutable snapshot for a callback that can update global
    /// state. Its writes stay in a small local layer until deterministic commit.
    pub(crate) fn fork(base: &Memory) -> Self {
        Self {
            base: Some(Arc::new(base.clone())),
            fp64_mode: base.fp64_mode,
            ..Self::default()
        }
    }

    /// Place per-entity memory over the frame's shared global memory without
    /// copying either map. Callback writes are isolated in the entity layer.
    pub(crate) fn callback_view(global: &Memory, entity: &Memory) -> Self {
        let fp64_mode = global.fp64_mode || entity.fp64_mode;
        let (entity_mem, values) = if entity.base.is_none() && entity.hidden_blocks.is_empty() {
            (entity.entity_mem.clone(), entity.values.clone())
        } else {
            (None, Arc::new(entity.materialize()))
        };
        let entity_baseline = Some(Arc::clone(&values));
        Self {
            entity_mem,
            values,
            base: Some(Arc::new(global.clone())),
            hidden_blocks: BTreeSet::new(),
            copied_entries: 0,
            entity_baseline,
            values_dirty: false,
            fp64_mode,
        }
    }

    /// Take-ownership variant of `callback_view` that drops the duplicate `Arc`
    /// reference so sequential entity callbacks mutate `entity_mem` in place!
    pub(crate) fn callback_view_owned(global: &Memory, entity: Memory) -> Self {
        let fp64_mode = global.fp64_mode || entity.fp64_mode;
        let (entity_mem, values) = if entity.base.is_none() && entity.hidden_blocks.is_empty() {
            (entity.entity_mem, entity.values)
        } else {
            (None, Arc::new(entity.materialize()))
        };
        let entity_baseline = Some(Arc::clone(&values));
        Self {
            entity_mem,
            values,
            base: Some(Arc::new(global.clone())),
            hidden_blocks: BTreeSet::new(),
            copied_entries: 0,
            entity_baseline,
            values_dirty: false,
            fp64_mode,
        }
    }

    /// Detect callback writes to state outside its entity/temporary blocks.
    /// This is used to keep legacy global-memory behavior ordered.
    pub(crate) fn differs_outside_overlay(
        &self,
        original_overlay: &Memory,
        allowed_blocks: &[i64],
    ) -> bool {
        if !self.values_dirty && allowed_blocks.contains(&ENTITY_MEMORY_BLOCK) {
            return false;
        }
        let before = original_overlay.materialize();
        let after = &self.values;
        before
            .keys()
            .chain(after.keys())
            .filter(|(block, _)| !allowed_blocks.contains(block))
            .any(|key| !same_entry(before.get(key), after.get(key)))
    }

    /// Commit a global callback's local writes while retaining its immutable
    /// parent map. Callers may discard temporary blocks before committing.
    pub(crate) fn into_global_memory(self, excluded_blocks: &[i64]) -> Self {
        let Self {
            entity_mem,
            values,
            base,
            mut hidden_blocks,
            fp64_mode,
            ..
        } = self;
        for block in excluded_blocks {
            hidden_blocks.insert(*block);
        }
        let local_values = values
            .iter()
            .filter(|((block, _), _)| !hidden_blocks.contains(block))
            .map(|(key, value)| (*key, *value))
            .collect::<BTreeMap<_, _>>();
        let entity_mem = if hidden_blocks.contains(&ENTITY_MEMORY_BLOCK) {
            None
        } else {
            entity_mem
        };
        match base {
            None => Self {
                entity_mem,
                values: Arc::new(local_values),
                base: None,
                hidden_blocks: BTreeSet::new(),
                copied_entries: 0,
                entity_baseline: None,
                values_dirty: false,
                fp64_mode,
            },
            Some(base) => {
                let hides_existing = hidden_blocks
                    .iter()
                    .any(|block| base.block_len(*block) != 0);
                if entity_mem.is_none() && local_values.is_empty() && !hides_existing {
                    return (*base).clone();
                }
                Self {
                    entity_mem,
                    values: Arc::new(local_values),
                    base: Some(base),
                    hidden_blocks,
                    copied_entries: 0,
                    entity_baseline: None,
                    values_dirty: false,
                    fp64_mode,
                }
                .compact_if_deep()
            }
        }
    }

    pub(crate) fn into_watch_entity_parts(
        mut self,
        entity_memory_block: i64,
        excluded_global_blocks: &[i64],
    ) -> (Self, Self) {
        let fp64_mode = self.fp64_mode;
        if self.base.is_none() {
            let mut values =
                Arc::try_unwrap(self.values).unwrap_or_else(|values| (*values).clone());
            let mut entity_and_later = values.split_off(&(entity_memory_block, 0));
            let mut later = entity_and_later.split_off(&(entity_memory_block.saturating_add(1), 0));
            later.retain(|(block, _), _| !excluded_global_blocks.contains(block));
            values.append(&mut later);
            let entity_mem = if entity_memory_block == ENTITY_MEMORY_BLOCK {
                self.entity_mem.take()
            } else {
                None
            };
            return (
                Self {
                    entity_mem: if entity_memory_block == ENTITY_MEMORY_BLOCK {
                        None
                    } else {
                        self.entity_mem
                    },
                    values: Arc::new(values),
                    fp64_mode,
                    ..Self::default()
                },
                Self {
                    entity_mem,
                    values: Arc::new(entity_and_later),
                    fp64_mode,
                    ..Self::default()
                },
            );
        }

        // Fast path: only dense `entity_mem` (block 4000) was touched — zero BTreeMap work!
        let entity_baseline = self.entity_baseline.take();
        let entity_unchanged = entity_baseline
            .as_ref()
            .is_some_and(|baseline| Arc::ptr_eq(baseline, &self.values));
        if entity_memory_block == ENTITY_MEMORY_BLOCK && !self.values_dirty && entity_unchanged {
            let base = self.base.take().expect("checked above");
            let mut hidden_blocks = self.hidden_blocks;
            hidden_blocks.insert(entity_memory_block);
            hidden_blocks.extend(excluded_global_blocks.iter().copied());
            let hides_existing = hidden_blocks
                .iter()
                .any(|block| base.block_len(*block) != 0);
            let global = if !hides_existing {
                (*base).clone()
            } else {
                Self {
                    entity_mem: None,
                    values: Arc::new(BTreeMap::new()),
                    base: Some(base),
                    hidden_blocks,
                    copied_entries: 0,
                    entity_baseline: None,
                    values_dirty: false,
                    fp64_mode,
                }
                .compact_if_deep()
            };
            let entity_values = entity_baseline.unwrap_or_else(|| self.values);
            return (
                global,
                Self {
                    entity_mem: self.entity_mem,
                    values: entity_values,
                    fp64_mode,
                    ..Self::default()
                },
            );
        }

        let mut global_values = BTreeMap::new();
        let mut entity_values = BTreeMap::new();
        for (&(block, index), &value) in self.values.iter() {
            if self.hidden_blocks.contains(&block) {
                continue;
            }
            if block == entity_memory_block {
                if !entity_unchanged {
                    entity_values.insert((block, index), value);
                }
            } else if block < entity_memory_block || !excluded_global_blocks.contains(&block) {
                global_values.insert((block, index), value);
            }
        }
        let base = self.base.take().expect("checked above");
        let mut hidden_blocks = self.hidden_blocks;
        hidden_blocks.insert(entity_memory_block);
        hidden_blocks.extend(excluded_global_blocks.iter().copied());
        let hides_existing = hidden_blocks
            .iter()
            .any(|block| base.block_len(*block) != 0);
        let global = if global_values.is_empty() && !hides_existing {
            (*base).clone()
        } else {
            Self {
                entity_mem: None,
                values: Arc::new(global_values),
                base: Some(base),
                hidden_blocks,
                copied_entries: 0,
                entity_baseline: None,
                values_dirty: false,
                fp64_mode,
            }
            .compact_if_deep()
        };
        let entity_values = if entity_unchanged {
            entity_baseline.expect("unchanged entity layer has its baseline")
        } else {
            Arc::new(entity_values)
        };
        (
            global,
            Self {
                entity_mem: if entity_memory_block == ENTITY_MEMORY_BLOCK {
                    self.entity_mem
                } else {
                    None
                },
                values: entity_values,
                fp64_mode,
                ..Self::default()
            },
        )
    }

    pub(super) fn contains(&self, block: i64, index: usize) -> bool {
        if block == ENTITY_MEMORY_BLOCK && index < DENSE_ENTITY_MEM_CAP {
            if let Some(em) = &self.entity_mem {
                if index < em.len() && (em[index] != 0.0 || em[index].is_sign_negative()) {
                    return true;
                }
            }
        }
        self.values.contains_key(&(block, index))
            || (!self.hidden_blocks.contains(&block)
                && self
                    .base
                    .as_ref()
                    .is_some_and(|base| base.contains(block, index)))
    }

    pub(super) fn block_len(&self, block: i64) -> usize {
        let hidden = self.hidden_blocks.contains(&block);
        let base_len = if hidden {
            0
        } else {
            self.base.as_ref().map_or(0, |base| base.block_len(block))
        };
        let dense_local = if block == ENTITY_MEMORY_BLOCK {
            self.entity_mem.as_ref().map_or(0, |em| {
                em.iter()
                    .enumerate()
                    .filter(|(idx, v)| {
                        (**v != 0.0 || v.is_sign_negative())
                            && (hidden
                                || self
                                    .base
                                    .as_ref()
                                    .is_none_or(|base| !base.contains(ENTITY_MEMORY_BLOCK, *idx)))
                    })
                    .count()
            })
        } else {
            0
        };
        let local = self
            .values
            .range((block, 0)..=(block, usize::MAX))
            .filter(|((key, index), _)| {
                hidden
                    || self
                        .base
                        .as_ref()
                        .is_none_or(|base| !base.contains(*key, *index))
            })
            .count();
        base_len + dense_local + local
    }

    pub(super) fn materialize(&self) -> BTreeMap<(i64, usize), f64> {
        let mut values = self
            .base
            .as_ref()
            .map_or_else(BTreeMap::new, |base| base.materialize());
        if !self.hidden_blocks.is_empty() {
            values.retain(|(block, _), _| !self.hidden_blocks.contains(block));
        }
        if let Some(em) = &self.entity_mem {
            for (index, &value) in em.iter().enumerate() {
                if value != 0.0 || value.is_sign_negative() {
                    values.insert((ENTITY_MEMORY_BLOCK, index), value);
                }
            }
        }
        values.extend(self.values.iter().map(|(key, value)| (*key, *value)));
        values
    }

    fn compact_if_deep(self) -> Self {
        const MAX_MEMORY_LAYER_DEPTH: usize = 16;
        let mut depth = 0;
        let mut parent = self.base.as_deref();
        while let Some(memory) = parent {
            depth += 1;
            parent = memory.base.as_deref();
        }
        if depth <= MAX_MEMORY_LAYER_DEPTH {
            self
        } else {
            let materialized = self.materialize();
            let mut entity_mem: Option<Vec<f64>> = None;
            let mut values = BTreeMap::new();
            for ((key, index), value) in materialized {
                if key == ENTITY_MEMORY_BLOCK && index < DENSE_ENTITY_MEM_CAP {
                    let vec = entity_mem.get_or_insert_with(|| {
                        let cap = (index + 1)
                            .next_power_of_two()
                            .clamp(16, DENSE_ENTITY_MEM_CAP);
                        vec![0.0; cap]
                    });
                    if index >= vec.len() {
                        let new_len = (index + 1)
                            .next_power_of_two()
                            .clamp(16, DENSE_ENTITY_MEM_CAP);
                        vec.resize(new_len, 0.0);
                    }
                    vec[index] = value;
                } else {
                    values.insert((key, index), value);
                }
            }
            Self {
                entity_mem: entity_mem.map(Arc::new),
                values: Arc::new(values),
                fp64_mode: self.fp64_mode,
                ..Self::default()
            }
        }
    }
}

pub(super) fn same_entry(left: Option<&f64>, right: Option<&f64>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => left.to_bits() == right.to_bits(),
        (None, None) => true,
        _ => false,
    }
}

#[cfg(all(test, windows))]
mod view_tests {
    use super::*;

    #[test]
    fn direct_view_shows_the_layers_below() {
        let mut base = Memory::new();
        assert!(base.entity_mem_set(3, 7.0));
        assert!(base.entity_mem_set(40, 9.0));
        let mut layer = Memory::new();
        layer.base = Some(Arc::new(base));

        // A new view, then the same view grown.
        for (length, slot, expected) in [(8, 3, 7.0), (64, 40, 9.0)] {
            let (pointer, len) = layer.ensure_entity_mem_mut_view(Some(length));
            assert!(slot < len);
            // SAFETY: `pointer` is valid for `len` cells until the next change.
            assert_eq!(unsafe { *pointer.add(slot) }, expected);
            assert_eq!(layer.get(ENTITY_MEMORY_BLOCK, slot), expected);
        }
    }
}
