//! Test-only legacy `BTreeMap`-backed `Memory` correctness oracle.
//!
//! Recovered verbatim from pre-migration commit `e19098cb082be444445ef1024bf2dacca9dd17d5`
//! (`src/runtime.rs`, lines 2665–3015) before the dense `entity_mem` slab migration
//! (`ENTITY_MEMORY_BLOCK = 4000`, `DENSE_ENTITY_MEM_CAP = 4096`).
//!
//! Correctness evidence hierarchy. The Testing VM and official sources are the
//! semantic reference; items 3 to 5 are production consistency references only:
//! 1. Official Sonolus specification (`wiki.sonolus.com`).
//! 2. Verified official Sonolus runtime behavior.
//! 3. This legacy `BTreeMap` oracle + `WatchVm::eval` (consistency reference).
//! 4. Optimized dense-slab `Memory`.
//! 5. Sono-GCC and WASM JIT execution paths.
//!
//! Never compiled into production builds (`#[cfg(test)]` only).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{same_entry, watch_single, Memory};

#[derive(Debug, Clone, Default)]
pub(crate) struct LegacyMemory {
    values: Arc<BTreeMap<(i64, usize), f64>>,
    base: Option<Arc<LegacyMemory>>,
    hidden_blocks: BTreeSet<i64>,
    copied_entries: u64,
    entity_baseline: Option<Arc<BTreeMap<(i64, usize), f64>>>,
}

impl LegacyMemory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, block: i64, index: usize) -> f64 {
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

    pub fn set(&mut self, block: i64, index: usize, value: f64) {
        let value = watch_single(value);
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
    }

    pub fn retain_other_than(&mut self, block: i64) {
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
        }
        if self.base.is_some() {
            self.hidden_blocks.insert(block);
        }
    }

    pub fn retain_only(&mut self, block: i64) {
        let values = self
            .materialize()
            .into_iter()
            .filter(|((key, _), _)| *key == block)
            .collect();
        *self = Self {
            values: Arc::new(values),
            ..Self::default()
        };
    }

    pub fn overlay(&mut self, source: &LegacyMemory) {
        let base = Arc::new(self.clone());
        let values = if source.base.is_none() && source.hidden_blocks.is_empty() {
            source.values.clone()
        } else {
            Arc::new(source.materialize())
        };
        *self = Self {
            values,
            base: Some(base),
            hidden_blocks: BTreeSet::new(),
            copied_entries: 0,
            entity_baseline: None,
        };
    }

    pub(crate) fn fork(base: &LegacyMemory) -> Self {
        Self {
            base: Some(Arc::new(base.clone())),
            ..Self::default()
        }
    }

    pub(crate) fn callback_view(global: &LegacyMemory, entity: &LegacyMemory) -> Self {
        let values = if entity.base.is_none() && entity.hidden_blocks.is_empty() {
            entity.values.clone()
        } else {
            Arc::new(entity.materialize())
        };
        let entity_baseline = Some(Arc::clone(&values));
        Self {
            values,
            base: Some(Arc::new(global.clone())),
            hidden_blocks: BTreeSet::new(),
            copied_entries: 0,
            entity_baseline,
        }
    }

    pub(crate) fn differs_outside_overlay(
        &self,
        original_overlay: &LegacyMemory,
        allowed_blocks: &[i64],
    ) -> bool {
        let before = original_overlay.materialize();
        let after = &self.values;
        before
            .keys()
            .chain(after.keys())
            .filter(|(block, _)| !allowed_blocks.contains(block))
            .any(|key| !same_entry(before.get(key), after.get(key)))
    }

    pub(crate) fn into_global_memory(self, excluded_blocks: &[i64]) -> Self {
        let Self {
            values,
            base,
            mut hidden_blocks,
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
        match base {
            None => Self {
                values: Arc::new(local_values),
                base: None,
                hidden_blocks: BTreeSet::new(),
                copied_entries: 0,
                entity_baseline: None,
            },
            Some(base) => {
                let hides_existing = hidden_blocks
                    .iter()
                    .any(|block| base.block_len(*block) != 0);
                if local_values.is_empty() && !hides_existing {
                    return (*base).clone();
                }
                Self {
                    values: Arc::new(local_values),
                    base: Some(base),
                    hidden_blocks,
                    copied_entries: 0,
                    entity_baseline: None,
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
        if self.base.is_none() {
            let mut values =
                Arc::try_unwrap(self.values).unwrap_or_else(|values| (*values).clone());
            let mut entity_and_later = values.split_off(&(entity_memory_block, 0));
            let mut later = entity_and_later.split_off(&(entity_memory_block.saturating_add(1), 0));
            later.retain(|(block, _), _| !excluded_global_blocks.contains(block));
            values.append(&mut later);
            return (
                Self {
                    values: Arc::new(values),
                    ..Self::default()
                },
                Self {
                    values: Arc::new(entity_and_later),
                    ..Self::default()
                },
            );
        }
        let entity_baseline = self.entity_baseline.take();
        let entity_unchanged = entity_baseline
            .as_ref()
            .is_some_and(|baseline| Arc::ptr_eq(baseline, &self.values));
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
                values: Arc::new(global_values),
                base: Some(base),
                hidden_blocks,
                copied_entries: 0,
                entity_baseline: None,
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
                values: entity_values,
                ..Self::default()
            },
        )
    }

    fn contains(&self, block: i64, index: usize) -> bool {
        self.values.contains_key(&(block, index))
            || (!self.hidden_blocks.contains(&block)
                && self
                    .base
                    .as_ref()
                    .is_some_and(|base| base.contains(block, index)))
    }

    fn block_len(&self, block: i64) -> usize {
        let hidden = self.hidden_blocks.contains(&block);
        let base_len = if hidden {
            0
        } else {
            self.base.as_ref().map_or(0, |base| base.block_len(block))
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
        base_len + local
    }

    fn materialize(&self) -> BTreeMap<(i64, usize), f64> {
        let mut values = self
            .base
            .as_ref()
            .map_or_else(BTreeMap::new, |base| base.materialize());
        if !self.hidden_blocks.is_empty() {
            values.retain(|(block, _), _| !self.hidden_blocks.contains(block));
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
            Self {
                values: Arc::new(self.materialize()),
                ..Self::default()
            }
        }
    }
}

const TEST_BLOCKS: &[i64] = &[20, 4000, 4001, 4002, 5000, 10000];
const TEST_SLOTS: &[usize] = &[0, 1, 7, 15, 16, 63, 64, 4094, 4095, 4096, 4097];

fn assert_equivalent_values(legacy: &LegacyMemory, opt: &Memory, context: &str) {
    for &block in TEST_BLOCKS {
        for &slot in TEST_SLOTS {
            let lv = legacy.get(block, slot);
            let ov = opt.get(block, slot);
            let match_bits = lv.to_bits() == ov.to_bits() || (lv.is_nan() && ov.is_nan());
            assert!(
                match_bits,
                "ORACLE DIVERGENCE ({context}): block={block} slot={slot} legacy={lv:?} (0x{:016x}) optimized={ov:?} (0x{:016x})",
                lv.to_bits(),
                ov.to_bits()
            );
        }
    }
}

struct XorShift64(u64);
impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next_u64() as usize) % n
    }
}

#[test]
fn differential_memory_matches_legacy_oracle_step_by_step() {
    let mut leg = LegacyMemory::new();
    let mut opt = Memory::new();
    assert_equivalent_values(&leg, &opt, "initial");

    // Dense/sparse boundary + signed zero + NaN + Inf
    for &(b, s, v) in &[
        (4000, 0, 0.0),
        (4000, 0, -0.0),
        (4000, 0, 1.25),
        (4000, 15, -3.5),
        (4000, 16, f64::INFINITY),
        (4000, 4095, f64::NEG_INFINITY),
        (4000, 4096, f64::NAN),
        (4000, 4097, 9.75),
        (4000, 4095, 0.0),
        (20, 0, 42.0),
        (10000, 7, 123.0),
    ] {
        leg.set(b, s, v);
        opt.set(b, s, v);
        assert_equivalent_values(&leg, &opt, &format!("set({b},{s},{v})"));
    }

    // Checkpoints
    let leg_cp = leg.clone();
    let opt_cp = opt.clone();
    leg.set(4000, 0, 99.0);
    opt.set(4000, 0, 99.0);
    assert_equivalent_values(&leg, &opt, "after post-checkpoint write");
    assert_equivalent_values(&leg_cp, &opt_cp, "checkpoint untouched");

    // retain_other_than + retain_only
    let mut leg_ro = leg.clone();
    let mut opt_ro = opt.clone();
    leg_ro.retain_other_than(4000);
    opt_ro.retain_other_than(4000);
    assert_equivalent_values(&leg_ro, &opt_ro, "retain_other_than(4000)");

    let mut leg_only = leg.clone();
    let mut opt_only = opt.clone();
    leg_only.retain_only(4000);
    opt_only.retain_only(4000);
    assert_equivalent_values(&leg_only, &opt_only, "retain_only(4000)");

    // Callback view + differs_outside_overlay + into_watch_entity_parts
    let mut leg_cb = LegacyMemory::callback_view(&leg_ro, &leg_only);
    let mut opt_cb = Memory::callback_view_owned(&opt_ro, opt_only.clone());
    assert_equivalent_values(&leg_cb, &opt_cb, "callback_view start");
    leg_cb.set(4000, 1, 7.5);
    opt_cb.set(4000, 1, 7.5);
    assert_eq!(
        leg_cb.differs_outside_overlay(&leg_only, &[4000, 10000]),
        opt_cb.differs_outside_overlay(&opt_only, &[4000, 10000])
    );
    let (lg, le) = leg_cb.into_watch_entity_parts(4000, &[10000]);
    let (og, oe) = opt_cb.into_watch_entity_parts(4000, &[10000]);
    assert_equivalent_values(&lg, &og, "split global");
    assert_equivalent_values(&le, &oe, "split entity");

    // Deep compaction regression (`compact_if_deep_preserves_entity_mem_values`)
    let mut leg_deep = leg.clone();
    let mut opt_deep = opt.clone();
    for step in 0..20 {
        let mut lf = LegacyMemory::fork(&leg_deep);
        let mut of = Memory::fork(&opt_deep);
        lf.set(20, 1, step as f64);
        of.set(20, 1, step as f64);
        leg_deep = lf.into_global_memory(&[]);
        opt_deep = of.into_global_memory(&[]);
        assert_equivalent_values(&leg_deep, &opt_deep, &format!("compact step {step}"));
    }
}

#[test]
fn differential_memory_deterministic_randomized_sequences() {
    let vals: &[f64] = &[0.0, -0.0, 1.0, -1.5, 42.25, 1000.0, f64::INFINITY, f64::NAN];
    for seed in [
        0x1a2b_3c4d_5e6f_7788_u64,
        0xdead_beef_cafe_babe,
        0x0001_0002_0003_0004,
        0x9e37_79b9_7f4a_7c15,
        0xc0ff_ee00_1234_5678,
    ] {
        let mut rng = XorShift64(seed);
        let mut leg_global = LegacyMemory::new();
        let mut opt_global = Memory::new();
        let mut leg_entity = LegacyMemory::new();
        let mut opt_entity = Memory::new();
        let mut leg_cp = leg_global.clone();
        let mut opt_cp = opt_global.clone();
        let mut trace = Vec::new();

        for step in 0..400 {
            let op = rng.pick(8);
            match op {
                0..=2 => {
                    let b = TEST_BLOCKS[rng.pick(TEST_BLOCKS.len())];
                    let s = TEST_SLOTS[rng.pick(TEST_SLOTS.len())];
                    let v = vals[rng.pick(vals.len())];
                    trace.push(format!("set({b},{s},{v})"));
                    leg_global.set(b, s, v);
                    opt_global.set(b, s, v);
                }
                3 => {
                    let s = TEST_SLOTS[rng.pick(TEST_SLOTS.len())];
                    let v = vals[rng.pick(vals.len())];
                    trace.push(format!("entity_set(4000,{s},{v})"));
                    leg_entity.set(4000, s, v);
                    opt_entity.set(4000, s, v);
                }
                4 => {
                    trace.push("callback_roundtrip".to_owned());
                    let mut lc = LegacyMemory::callback_view(&leg_global, &leg_entity);
                    let mut oc = Memory::callback_view(&opt_global, &opt_entity);
                    let b = TEST_BLOCKS[rng.pick(TEST_BLOCKS.len())];
                    let s = TEST_SLOTS[rng.pick(TEST_SLOTS.len())];
                    let v = vals[rng.pick(vals.len())];
                    lc.set(b, s, v);
                    oc.set(b, s, v);
                    let (lg, le) = lc.into_watch_entity_parts(4000, &[4001, 4002, 10000]);
                    let (og, oe) = oc.into_watch_entity_parts(4000, &[4001, 4002, 10000]);
                    leg_global = lg;
                    opt_global = og;
                    leg_entity = le;
                    opt_entity = oe;
                }
                5 => {
                    trace.push("fork_commit".to_owned());
                    let mut lf = LegacyMemory::fork(&leg_global);
                    let mut of = Memory::fork(&opt_global);
                    let b = TEST_BLOCKS[rng.pick(TEST_BLOCKS.len())];
                    let s = TEST_SLOTS[rng.pick(TEST_SLOTS.len())];
                    let v = vals[rng.pick(vals.len())];
                    lf.set(b, s, v);
                    of.set(b, s, v);
                    leg_global = lf.into_global_memory(&[10000]);
                    opt_global = of.into_global_memory(&[10000]);
                }
                6 => {
                    trace.push("retain_other_than(4000)".to_owned());
                    leg_global.retain_other_than(4000);
                    opt_global.retain_other_than(4000);
                }
                _ => {
                    if rng.pick(2) == 0 {
                        trace.push("checkpoint_save".to_owned());
                        leg_cp = leg_global.clone();
                        opt_cp = opt_global.clone();
                    } else {
                        trace.push("checkpoint_restore".to_owned());
                        leg_global = leg_cp.clone();
                        opt_global = opt_cp.clone();
                    }
                }
            }
            let ctx = format!("seed={seed:#x} step={step} last={}", trace.last().unwrap());
            assert_equivalent_values(&leg_global, &opt_global, &ctx);
            assert_equivalent_values(&leg_entity, &opt_entity, &format!("{ctx} (entity)"));
        }
    }
}

#[test]
fn differential_high_slot_sparse_and_overlay_parity() {
    const HIGH_SLOTS: &[usize] = &[4096, 65536, 100_000];
    let assert_all_slots = |leg: &LegacyMemory, opt: &Memory, context: &str| {
        assert_equivalent_values(leg, opt, context);
        for &block in TEST_BLOCKS {
            for &slot in HIGH_SLOTS {
                let lv = leg.get(block, slot);
                let ov = opt.get(block, slot);
                let match_bits = lv.to_bits() == ov.to_bits() || (lv.is_nan() && ov.is_nan());
                assert!(
                    match_bits,
                    "ORACLE DIVERGENCE ({context}): block={block} slot={slot} legacy={lv:?} optimized={ov:?}"
                );
            }
        }
    };

    let mut leg_base = LegacyMemory::new();
    let mut opt_base = Memory::new();
    for &(b, s, v) in &[
        (4000, 0, 1.0),
        (4000, 4096, 12.5),
        (4000, 65536, -33.25),
        (4000, 100_000, f64::INFINITY),
        (20, 4096, 4.0),
        (20, 65536, -0.0),
        (10000, 100_000, 7.75),
    ] {
        leg_base.set(b, s, v);
        opt_base.set(b, s, v);
    }
    assert_all_slots(&leg_base, &opt_base, "high_slots initial base");

    // Overlay layer overriding a subset of dense and high sparse slots.
    let mut leg_source = LegacyMemory::new();
    let mut opt_source = Memory::new();
    for &(b, s, v) in &[
        (4000, 0, 99.0),
        (4000, 65536, 42.0),
        (4000, 100_000, f64::NAN),
        (5000, 4096, 5.5),
        (10000, 100_000, -1.25),
    ] {
        leg_source.set(b, s, v);
        opt_source.set(b, s, v);
    }

    let mut leg_overlaid = leg_base.clone();
    let mut opt_overlaid = opt_base.clone();
    leg_overlaid.overlay(&leg_source);
    opt_overlaid.overlay(&opt_source);
    assert_all_slots(&leg_overlaid, &opt_overlaid, "after direct overlay");
    assert_all_slots(&leg_base, &opt_base, "base untouched after overlay");

    // Overlay with a source that itself has a base layer and hidden block.
    let mut leg_nested = LegacyMemory::fork(&leg_source);
    let mut opt_nested = Memory::fork(&opt_source);
    leg_nested.retain_other_than(5000);
    opt_nested.retain_other_than(5000);
    leg_nested.set(4000, 4096, -8.5);
    opt_nested.set(4000, 4096, -8.5);

    let mut leg_overlaid_nested = leg_base.clone();
    let mut opt_overlaid_nested = opt_base.clone();
    leg_overlaid_nested.overlay(&leg_nested);
    opt_overlaid_nested.overlay(&opt_nested);
    assert_all_slots(
        &leg_overlaid_nested,
        &opt_overlaid_nested,
        "after nested overlay with hidden block",
    );
}
