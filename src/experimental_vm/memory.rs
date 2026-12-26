//! FP64 + genuine Int64/UInt64 memory, fuel accounting, and checkpoints.

use anyhow::{bail, Result};
use std::collections::BTreeMap;

/// Default maximum total entries across `f64`, `i64`, and `u64` maps.
pub const DEFAULT_MAX_ENTRIES: usize = 1_048_576;

/// Default execution fuel limit.
pub const DEFAULT_FUEL_LIMIT: u64 = 50_000_000;

/// Snapshot of [`ExperimentalMemory`] for deterministic checkpoint/restore.
#[derive(Debug, Clone, PartialEq)]
pub struct ExperimentalSnapshot {
    f64_slots: BTreeMap<(i64, usize), f64>,
    i64_slots: BTreeMap<(i64, usize), i64>,
    u64_slots: BTreeMap<(i64, usize), u64>,
    fuel_used: u64,
}

/// Memory store with genuine FP64, signed Int64, and unsigned UInt64 slots,
/// explicit allocation budget, fuel accounting, and checkpoint/restore.
#[derive(Debug, Clone)]
pub struct ExperimentalMemory {
    pub(super) f64_slots: BTreeMap<(i64, usize), f64>,
    i64_slots: BTreeMap<(i64, usize), i64>,
    u64_slots: BTreeMap<(i64, usize), u64>,
    pub max_entries: usize,
    pub fuel_used: u64,
    pub fuel_limit: u64,
}

impl Default for ExperimentalMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl ExperimentalMemory {
    /// Creates an empty memory store with default limits.
    pub fn new() -> Self {
        Self::with_limits(DEFAULT_MAX_ENTRIES, DEFAULT_FUEL_LIMIT)
    }

    /// Creates an empty memory store with explicit entry and fuel limits.
    pub fn with_limits(max_entries: usize, fuel_limit: u64) -> Self {
        Self {
            f64_slots: BTreeMap::new(),
            i64_slots: BTreeMap::new(),
            u64_slots: BTreeMap::new(),
            max_entries,
            fuel_used: 0,
            fuel_limit,
        }
    }

    /// Total allocated entries across all three typed maps.
    pub fn total_entries(&self) -> usize {
        self.f64_slots.len() + self.i64_slots.len() + self.u64_slots.len()
    }

    /// Consumes `cost` fuel units, returning `Err` without mutating state if
    /// doing so would overflow or exceed `fuel_limit`.
    pub fn consume_fuel(&mut self, cost: u64) -> Result<()> {
        let next = self
            .fuel_used
            .checked_add(cost)
            .ok_or_else(|| anyhow::anyhow!("experimental VM fuel overflow"))?;
        if next > self.fuel_limit {
            bail!(
                "experimental VM fuel limit exceeded ({next} > {})",
                self.fuel_limit
            );
        }
        self.fuel_used = next;
        Ok(())
    }

    /// Resets `fuel_used` to zero.
    pub fn reset_fuel(&mut self) {
        self.fuel_used = 0;
    }

    /// Clears all typed memory slots and resets `fuel_used` to zero.
    pub fn reset(&mut self) {
        self.f64_slots.clear();
        self.i64_slots.clear();
        self.u64_slots.clear();
        self.fuel_used = 0;
    }

    /// Validates that `start + len` does not overflow and does not exceed `max_entries`.
    pub fn validate_range(start: usize, len: usize, max_entries: usize) -> Result<usize> {
        let end = start
            .checked_add(len)
            .ok_or_else(|| anyhow::anyhow!("slice range overflow: {start} + {len}"))?;
        if len > max_entries {
            bail!("slice length {len} exceeds allocation budget {max_entries}");
        }
        Ok(end)
    }

    /// Reads an exact `f64` slot (defaults to `0.0` if unset).
    pub fn get_f64(&self, block: i64, index: usize) -> f64 {
        self.f64_slots.get(&(block, index)).copied().unwrap_or(0.0)
    }

    /// Writes an exact `f64` slot without narrowing to `f32`.
    pub fn set_f64(&mut self, block: i64, index: usize, value: f64) -> Result<()> {
        let key = (block, index);
        if !self.f64_slots.contains_key(&key) && self.total_entries() >= self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({})",
                self.max_entries
            );
        }
        self.f64_slots.insert(key, value);
        Ok(())
    }

    /// Reads a genuine `i64` slot (defaults to `0` if unset).
    pub fn get_i64(&self, block: i64, index: usize) -> i64 {
        self.i64_slots.get(&(block, index)).copied().unwrap_or(0)
    }

    /// Writes a genuine `i64` slot.
    pub fn set_i64(&mut self, block: i64, index: usize, value: i64) -> Result<()> {
        let key = (block, index);
        if !self.i64_slots.contains_key(&key) && self.total_entries() >= self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({})",
                self.max_entries
            );
        }
        self.i64_slots.insert(key, value);
        Ok(())
    }

    /// Reads a genuine `u64` slot (defaults to `0` if unset).
    pub fn get_u64(&self, block: i64, index: usize) -> u64 {
        self.u64_slots.get(&(block, index)).copied().unwrap_or(0)
    }

    /// Writes a genuine `u64` slot.
    pub fn set_u64(&mut self, block: i64, index: usize, value: u64) -> Result<()> {
        let key = (block, index);
        if !self.u64_slots.contains_key(&key) && self.total_entries() >= self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({})",
                self.max_entries
            );
        }
        self.u64_slots.insert(key, value);
        Ok(())
    }

    /// Captures a deterministic snapshot of all slots and fuel usage.
    pub fn checkpoint(&self) -> ExperimentalSnapshot {
        ExperimentalSnapshot {
            f64_slots: self.f64_slots.clone(),
            i64_slots: self.i64_slots.clone(),
            u64_slots: self.u64_slots.clone(),
            fuel_used: self.fuel_used,
        }
    }

    /// Restores memory contents and fuel usage from a previously captured snapshot.
    pub fn restore(&mut self, snap: ExperimentalSnapshot) {
        self.f64_slots = snap.f64_slots;
        self.i64_slots = snap.i64_slots;
        self.u64_slots = snap.u64_slots;
        self.fuel_used = snap.fuel_used;
    }

    /// Reads an `f64` slice into a temporary `Vec`, charging fuel proportional to `len`.
    pub fn read_f64_slice(&mut self, block: i64, start: usize, len: usize) -> Result<Vec<f64>> {
        Self::validate_range(start, len, self.max_entries)?;
        self.consume_fuel(len as u64)?;
        let mut out = Vec::with_capacity(len);
        for offset in 0..len {
            out.push(self.get_f64(block, start + offset));
        }
        Ok(out)
    }

    /// Writes an `f64` slice safely after validating range and allocation budget.
    pub fn write_f64_slice(&mut self, block: i64, start: usize, values: &[f64]) -> Result<()> {
        let len = values.len();
        Self::validate_range(start, len, self.max_entries)?;
        let mut new_keys = 0usize;
        for offset in 0..len {
            if !self.f64_slots.contains_key(&(block, start + offset)) {
                new_keys += 1;
            }
        }
        let projected = self
            .total_entries()
            .checked_add(new_keys)
            .ok_or_else(|| anyhow::anyhow!("experimental VM entry count overflow"))?;
        if projected > self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({projected} > {})",
                self.max_entries
            );
        }
        self.consume_fuel(len as u64)?;
        for (offset, &val) in values.iter().enumerate() {
            self.f64_slots.insert((block, start + offset), val);
        }
        Ok(())
    }

    /// Copies an `f64` slice between potentially overlapping ranges safely.
    pub fn copy_f64_slice(
        &mut self,
        src_block: i64,
        src_start: usize,
        dst_block: i64,
        dst_start: usize,
        len: usize,
    ) -> Result<()> {
        let buf = self.read_f64_slice(src_block, src_start, len)?;
        self.write_f64_slice(dst_block, dst_start, &buf)
    }

    /// Reads an `i64` slice into a temporary `Vec`, charging fuel proportional to `len`
    /// before allocating.
    pub fn read_i64_slice(&mut self, block: i64, start: usize, len: usize) -> Result<Vec<i64>> {
        Self::validate_range(start, len, self.max_entries)?;
        self.consume_fuel(len as u64)?;
        let mut out = Vec::with_capacity(len);
        for offset in 0..len {
            out.push(self.get_i64(block, start + offset));
        }
        Ok(out)
    }

    /// Writes an `i64` slice safely after validating range, allocation budget, and fuel.
    pub fn write_i64_slice(&mut self, block: i64, start: usize, values: &[i64]) -> Result<()> {
        let len = values.len();
        Self::validate_range(start, len, self.max_entries)?;
        let mut new_keys = 0usize;
        for offset in 0..len {
            if !self.i64_slots.contains_key(&(block, start + offset)) {
                new_keys += 1;
            }
        }
        let projected = self
            .total_entries()
            .checked_add(new_keys)
            .ok_or_else(|| anyhow::anyhow!("experimental VM entry count overflow"))?;
        if projected > self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({projected} > {})",
                self.max_entries
            );
        }
        self.consume_fuel(len as u64)?;
        for (offset, &val) in values.iter().enumerate() {
            self.i64_slots.insert((block, start + offset), val);
        }
        Ok(())
    }

    /// Reads a `u64` slice into a temporary `Vec`, charging fuel proportional to `len`
    /// before allocating.
    pub fn read_u64_slice(&mut self, block: i64, start: usize, len: usize) -> Result<Vec<u64>> {
        Self::validate_range(start, len, self.max_entries)?;
        self.consume_fuel(len as u64)?;
        let mut out = Vec::with_capacity(len);
        for offset in 0..len {
            out.push(self.get_u64(block, start + offset));
        }
        Ok(out)
    }

    /// Writes a `u64` slice safely after validating range, allocation budget, and fuel.
    pub fn write_u64_slice(&mut self, block: i64, start: usize, values: &[u64]) -> Result<()> {
        let len = values.len();
        Self::validate_range(start, len, self.max_entries)?;
        let mut new_keys = 0usize;
        for offset in 0..len {
            if !self.u64_slots.contains_key(&(block, start + offset)) {
                new_keys += 1;
            }
        }
        let projected = self
            .total_entries()
            .checked_add(new_keys)
            .ok_or_else(|| anyhow::anyhow!("experimental VM entry count overflow"))?;
        if projected > self.max_entries {
            bail!(
                "experimental VM allocation budget exceeded ({projected} > {})",
                self.max_entries
            );
        }
        self.consume_fuel(len as u64)?;
        for (offset, &val) in values.iter().enumerate() {
            self.u64_slots.insert((block, start + offset), val);
        }
        Ok(())
    }
}
