//! Bulk slice arithmetic, reductions, prefix sums, and array algorithms
//! (fuel proportional to slice length).

use anyhow::{bail, Result};

use super::memory::ExperimentalMemory;

#[allow(clippy::too_many_arguments)]
fn bulk_binary_op(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
    op: fn(f64, f64) -> f64,
) -> Result<()> {
    let a = mem.read_f64_slice(a_block, a_start, len)?;
    let b = mem.read_f64_slice(b_block, b_start, len)?;
    let out: Vec<f64> = a.into_iter().zip(b).map(|(x, y)| op(x, y)).collect();
    mem.write_f64_slice(dst_block, dst_start, &out)
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_add(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        |x, y| x + y,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_subtract(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        |x, y| x - y,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_multiply(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        |x, y| x * y,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_divide(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        |x, y| x / y,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_min(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        f64::min,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_max(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    len: usize,
) -> Result<()> {
    bulk_binary_op(
        mem,
        dst_block,
        dst_start,
        a_block,
        a_start,
        b_block,
        b_start,
        len,
        f64::max,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_clamp(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    src_block: i64,
    src_start: usize,
    lo: f64,
    hi: f64,
    len: usize,
) -> Result<()> {
    let src = mem.read_f64_slice(src_block, src_start, len)?;
    let out: Vec<f64> = src
        .into_iter()
        .map(|v| {
            if v.is_nan() {
                f64::NAN
            } else {
                v.clamp(lo, hi)
            }
        })
        .collect();
    mem.write_f64_slice(dst_block, dst_start, &out)
}

#[allow(clippy::too_many_arguments)]
pub fn bulk_lerp(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    a_block: i64,
    a_start: usize,
    b_block: i64,
    b_start: usize,
    t: f64,
    len: usize,
) -> Result<()> {
    let a = mem.read_f64_slice(a_block, a_start, len)?;
    let b = mem.read_f64_slice(b_block, b_start, len)?;
    let out: Vec<f64> = a.into_iter().zip(b).map(|(x, y)| x + (y - x) * t).collect();
    mem.write_f64_slice(dst_block, dst_start, &out)
}

pub fn bulk_fill(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    value: f64,
    len: usize,
) -> Result<()> {
    ExperimentalMemory::validate_range(dst_start, len, mem.max_entries)?;
    let mut new_keys = 0usize;
    for offset in 0..len {
        if !mem.f64_slots.contains_key(&(dst_block, dst_start + offset)) {
            new_keys += 1;
        }
    }
    let projected = mem
        .total_entries()
        .checked_add(new_keys)
        .ok_or_else(|| anyhow::anyhow!("experimental VM entry count overflow"))?;
    if projected > mem.max_entries {
        bail!(
            "experimental VM allocation budget exceeded ({projected} > {})",
            mem.max_entries
        );
    }
    mem.consume_fuel(len as u64)?;
    for offset in 0..len {
        mem.f64_slots.insert((dst_block, dst_start + offset), value);
    }
    Ok(())
}

pub fn reduce_sum(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    let values = mem.read_f64_slice(block, start, len)?;
    Ok(values.into_iter().sum())
}

pub fn reduce_product(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    let values = mem.read_f64_slice(block, start, len)?;
    Ok(values.into_iter().product())
}

pub fn reduce_min(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    if len == 0 {
        bail!("reduce_min requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut best = values[0];
    for &v in &values[1..] {
        if v.total_cmp(&best).is_lt() {
            best = v;
        }
    }
    Ok(best)
}

pub fn reduce_max(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    if len == 0 {
        bail!("reduce_max requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut best = values[0];
    for &v in &values[1..] {
        if v.total_cmp(&best).is_gt() {
            best = v;
        }
    }
    Ok(best)
}

pub fn reduce_mean(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    if len == 0 {
        bail!("reduce_mean requires a non-empty slice");
    }
    let sum = reduce_sum(mem, block, start, len)?;
    Ok(sum / (len as f64))
}

/// Population variance using Welford's single-pass algorithm.
pub fn reduce_variance(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    if len == 0 {
        bail!("reduce_variance requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut mean = 0.0_f64;
    let mut m2 = 0.0_f64;
    for (idx, v) in values.into_iter().enumerate() {
        let count = (idx + 1) as f64;
        let delta = v - mean;
        mean += delta / count;
        let delta2 = v - mean;
        m2 += delta * delta2;
    }
    Ok(m2 / (len as f64))
}

pub fn reduce_stddev(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<f64> {
    Ok(reduce_variance(mem, block, start, len)?.sqrt())
}

pub fn reduce_argmin(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<usize> {
    if len == 0 {
        bail!("reduce_argmin requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut best_idx = 0;
    let mut best_val = values[0];
    for (idx, &v) in values.iter().enumerate().skip(1) {
        if v.total_cmp(&best_val).is_lt() {
            best_val = v;
            best_idx = idx;
        }
    }
    Ok(best_idx)
}

pub fn reduce_argmax(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<usize> {
    if len == 0 {
        bail!("reduce_argmax requires a non-empty slice");
    }
    let values = mem.read_f64_slice(block, start, len)?;
    let mut best_idx = 0;
    let mut best_val = values[0];
    for (idx, &v) in values.iter().enumerate().skip(1) {
        if v.total_cmp(&best_val).is_gt() {
            best_val = v;
            best_idx = idx;
        }
    }
    Ok(best_idx)
}

pub fn prefix_sum(
    mem: &mut ExperimentalMemory,
    dst_block: i64,
    dst_start: usize,
    src_block: i64,
    src_start: usize,
    len: usize,
) -> Result<()> {
    let src = mem.read_f64_slice(src_block, src_start, len)?;
    let mut acc = 0.0_f64;
    let out: Vec<f64> = src
        .into_iter()
        .map(|v| {
            acc += v;
            acc
        })
        .collect();
    mem.write_f64_slice(dst_block, dst_start, &out)
}

pub fn array_reverse(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<()> {
    let mut values = mem.read_f64_slice(block, start, len)?;
    values.reverse();
    mem.write_f64_slice(block, start, &values)
}

pub fn array_sort(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
) -> Result<()> {
    let mut values = mem.read_f64_slice(block, start, len)?;
    if len > 1 {
        let log_factor = (usize::BITS - (len - 1).leading_zeros()) as u64;
        mem.consume_fuel((len as u64).saturating_mul(log_factor))?;
        values.sort_by(f64::total_cmp);
    }
    mem.write_f64_slice(block, start, &values)
}

pub fn array_binary_search(
    mem: &mut ExperimentalMemory,
    block: i64,
    start: usize,
    len: usize,
    target: f64,
) -> Result<Option<usize>> {
    ExperimentalMemory::validate_range(start, len, mem.max_entries)?;
    if len == 0 {
        return Ok(None);
    }
    let log_cost = (usize::BITS - len.leading_zeros()) as u64;
    mem.consume_fuel(log_cost.max(1))?;
    let mut lo = 0usize;
    let mut hi = len;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let val = mem.get_f64(block, start + mid);
        match val.total_cmp(&target) {
            std::cmp::Ordering::Equal => return Ok(Some(mid)),
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    Ok(None)
}
