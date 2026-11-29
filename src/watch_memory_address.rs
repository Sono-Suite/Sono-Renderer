//! Shared Watch numeric-to-address conversion helpers.
//!
//! The desktop and browser VMs operate on the same Watch graph semantics, so
//! these conversions live in one module rather than drifting in copied runtime
//! implementations. Their edge behavior is an implementation policy pending
//! official-client comparison; centralization does not claim those cases are
//! fully specified or conformant.

use anyhow::{bail, Result};

const I64_UPPER_BOUND_EXCLUSIVE: f64 = 9_223_372_036_854_775_808.0;

pub(crate) fn integer(value: f64, label: &str) -> Result<i64> {
    if !value.is_finite()
        || value.fract() != 0.0
        || value < i64::MIN as f64
        // `i64::MAX as f64` rounds up to 2^63, so use an exclusive upper
        // bound to prevent a saturating float-to-int cast from accepting it.
        || value >= I64_UPPER_BOUND_EXCLUSIVE
    {
        bail!("{label} must be a finite integer, got {value}");
    }
    Ok(value as i64)
}

pub(crate) fn watch_memory_index(block: i64, value: f64) -> Result<Option<usize>> {
    if matches!(block, 4000..=4002) && value.is_finite() && value < 0.0 {
        return Ok(None);
    }
    index_of(value).map(Some)
}

/// Resolve the documented row/stride expression used by shifted Watch memory
/// operations. Address validation remains the responsibility of each VM's
/// block-aware memory path.
pub(crate) fn shifted_index(x: f64, y: f64, stride: f64) -> f64 {
    x + y * stride
}

pub(crate) fn index_of(value: f64) -> Result<usize> {
    let upper_bound_exclusive = (usize::MAX as u128 + 1) as f64;
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value >= upper_bound_exclusive {
        bail!("memory index must be a finite non-negative integer, got {value}");
    }
    Ok(value as usize)
}

/// Resolve the two-cell pointer pair used by `GetPointed` and pointed writes.
///
/// Sonolus documents the pointer representation as `Get(id, index)` for the
/// target block and `Get(id, index + 1) + offset` for the target index. The
/// supplied reader preserves each VM's memory backend while this address
/// resolution remains shared across native and browser runtimes.
pub(crate) fn pointed_values(
    block_value: f64,
    index_value: f64,
    offset: f64,
    mut read: impl FnMut(i64, usize) -> f64,
) -> (f64, f64) {
    let base_block = integer(block_value, "block id").ok();
    let first_slot = index_of(index_value).ok();
    let pointed_block_value = match (base_block, first_slot) {
        (Some(block), Some(slot)) => read(block, slot),
        _ => 0.0,
    };

    let second_slot = index_of(index_value + 1.0).ok();
    let pointer_value = match (base_block, second_slot) {
        (Some(block), Some(slot)) => read(block, slot),
        _ => 0.0,
    };

    (pointed_block_value, pointer_value + offset)
}

#[cfg(test)]
mod tests {
    use super::{index_of, integer, pointed_values, shifted_index};

    #[test]
    fn shifted_index_multiplies_row_by_stride_before_adding_column() {
        assert_eq!(shifted_index(1.0, 2.0, 3.0), 7.0);
        assert_eq!(shifted_index(0.0, 1.0, -1.0), -1.0);
    }

    #[test]
    fn integer_rejects_the_exclusive_i64_upper_bound_without_saturating() {
        const UPPER: f64 = 9_223_372_036_854_775_808.0;
        assert_eq!(integer(-UPPER, "block id").unwrap(), i64::MIN);
        assert!(integer(UPPER, "block id").is_err());
        assert!(integer(-UPPER - 2048.0, "block id").is_err());

        let largest_representable_below_upper = f64::from_bits(UPPER.to_bits() - 1);
        assert_eq!(
            integer(largest_representable_below_upper, "block id").unwrap(),
            largest_representable_below_upper as i64
        );
    }

    #[test]
    fn index_of_rejects_the_exclusive_usize_upper_bound_without_saturating() {
        let upper_bound_exclusive = (usize::MAX as u128 + 1) as f64;
        assert!(index_of(upper_bound_exclusive).is_err());

        let largest_representable_integer_below_upper = if usize::BITS == 64 {
            upper_bound_exclusive - 2048.0
        } else {
            usize::MAX as f64
        };
        assert_eq!(
            index_of(largest_representable_integer_below_upper).unwrap(),
            largest_representable_integer_below_upper as usize
        );
    }

    #[test]
    fn pointed_values_reads_adjacent_pointer_cells_and_adds_offset() {
        let mut reads = Vec::new();
        let values = pointed_values(10000.0, 4.0, -2.0, |block, index| {
            reads.push((block, index));
            match (block, index) {
                (10000, 4) => 2000.0,
                (10000, 5) => 6.0,
                _ => 0.0,
            }
        });

        assert_eq!(values, (2000.0, 4.0));
        assert_eq!(reads, [(10000, 4), (10000, 5)]);
    }
}
