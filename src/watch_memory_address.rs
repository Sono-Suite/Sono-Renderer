//! Shared Watch numeric-to-address conversion helpers.
//!
//! The desktop and browser VMs operate on the same Watch graph semantics, so
//! these conversions live in one module rather than drifting in copied runtime
//! implementations. They follow the Testing VM (`tests/reference_vm`).

/// Slots of Temporary Memory.
pub(crate) const TEMPORARY_SLOTS: usize = 4096;

/// The Watch block a memory instruction addresses. The id must equal a block id
/// exactly; every other value addresses nothing.
pub(crate) fn watch_block(value: f64) -> Option<i64> {
    if !(1000.0..=10000.0).contains(&value) {
        return None;
    }
    let block = value as i64;
    (block as f64 == value
        && matches!(
            block,
            1000..=1006 | 2000..=2005 | 3000 | 4000..=4006 | 4101..=4103 | 4105..=4106
                | 5000..=5001 | 10000
        ))
    .then_some(block)
}

/// Index, offset, stride and length operands: truncated toward zero and saturated
/// to 32 bits. NaN is 0 and positive infinity is the minimum integer.
pub(crate) fn to_index(value: f64) -> i32 {
    if value == f64::INFINITY {
        i32::MIN
    } else {
        value as i32
    }
}

/// Slot count of the blocks whose size does not depend on level or engine data.
pub(crate) fn fixed_block_len(block: i64) -> Option<usize> {
    match block {
        10000 => Some(TEMPORARY_SLOTS),
        4003 | 4004 => Some(3),
        4005 => Some(1),
        4006 => Some(4),
        _ => None,
    }
}

/// The slot of `block` named by `index`, if the block has such a slot.
pub(crate) fn watch_slot(block: i64, index: i32) -> Option<usize> {
    let slot = usize::try_from(index).ok()?;
    fixed_block_len(block)
        .is_none_or(|length| slot < length)
        .then_some(slot)
}

/// The cell named by a block operand and an index.
pub(crate) fn watch_cell(block: f64, index: i32) -> Option<(i64, usize)> {
    let block = watch_block(block)?;
    watch_slot(block, index).map(|slot| (block, slot))
}

/// The row/stride expression of shifted memory operations, with 32-bit wrapping.
pub(crate) fn shifted_index(x: f64, y: f64, stride: f64) -> i32 {
    to_index(x).wrapping_add(to_index(y).wrapping_mul(to_index(stride)))
}

/// The cell of a pointed operation: slot `pointer` holds the block, the next slot
/// the base index, and `offset` is added to the base with 32-bit wrapping.
pub(crate) fn pointed_cell(
    block: f64,
    pointer: f64,
    offset: f64,
    mut read: impl FnMut(Option<(i64, usize)>) -> f64,
) -> Option<(i64, usize)> {
    let pointer = to_index(pointer);
    let target_block = read(watch_cell(block, pointer));
    let base = read(watch_cell(block, pointer.wrapping_add(1)));
    watch_cell(target_block, to_index(base).wrapping_add(to_index(offset)))
}

#[cfg(test)]
mod tests {
    use super::{pointed_cell, shifted_index, to_index, watch_block, watch_cell};

    #[test]
    fn shifted_index_truncates_each_operand_and_wraps() {
        assert_eq!(shifted_index(1.0, 2.0, 3.0), 7);
        assert_eq!(shifted_index(0.5, 1.5, -1.5), -1);
        assert_eq!(shifted_index(f64::from(i32::MAX), 1.0, 1.0), i32::MIN);
    }

    #[test]
    fn index_and_block_conversions_follow_the_testing_vm() {
        assert_eq!(to_index(f64::INFINITY), i32::MIN);
        assert_eq!(to_index(f64::NEG_INFINITY), i32::MIN);
        assert_eq!(to_index(f64::NAN), 0);
        assert_eq!(to_index(-1.9), -1);
        assert_eq!(watch_block(10000.0), Some(10000));
        for value in [10000.5, 1007.0, 4100.0, 4104.0, f64::NAN] {
            assert_eq!(watch_block(value), None, "{value}");
        }
        assert_eq!(watch_cell(10000.0, 4096), None);
        assert_eq!(watch_cell(4006.0, 3), Some((4006, 3)));
        assert_eq!(watch_cell(4006.0, 4), None);
    }

    #[test]
    fn pointed_cell_reads_adjacent_pointer_cells_and_adds_offset() {
        let mut reads = Vec::new();
        let cell = pointed_cell(10000.0, 4.0, -2.0, |cell| {
            reads.push(cell);
            match cell {
                Some((10000, 4)) => 2000.0,
                Some((10000, 5)) => 6.0,
                _ => 0.0,
            }
        });

        assert_eq!(cell, Some((2000, 4)));
        assert_eq!(reads, [Some((10000, 4)), Some((10000, 5))]);
    }
}
