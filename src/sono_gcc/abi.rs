// ---------------------------------------------------------------------------
// Phase 3 (P2 + P3): Flat WatchMemView slabs + structured CFG callback ABI v5
// ---------------------------------------------------------------------------

pub(crate) const WATCH_ENGINE_ROM_BLOCK: i64 = 3000;
pub(crate) const WATCH_ENTITY_DATA_ARRAY_BLOCK: i64 = 4101;
pub(crate) const WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK: i64 = 4102;
pub(crate) const WATCH_ENTITY_INFO_ARRAY_BLOCK: i64 = 4103;
pub(crate) const WATCH_TEMPORARY_MEMORY_BLOCK: i64 = 10000;
#[allow(dead_code)]
pub(crate) const WATCH_TEMPORARY_MEMORY_SLOTS: usize = 4096;

/// C-compatible flat memory slab view passed into compiled Watch callbacks.
///
/// Hot constant-block `Get`/`Set` operations index these slices directly with
/// bounds checks and `watch_single` (`f32`) rounding on writes. Dynamic,
/// uncommon, or out-of-range accesses fall back cleanly to the host callbacks.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WatchMemView {
    pub temp: *mut f64,
    pub temp_len: usize,
    pub entity_mem: *mut f64,
    pub entity_mem_len: usize,
    pub entity_mem_block: i64,
    pub entity_data: *const f64,
    pub entity_data_len: usize,
    pub entity_info: *const f64,
    pub entity_info_len: usize,
    pub entity_shared: *mut f64,
    pub entity_shared_len: usize,
    pub entity_shared_writable: u8,
    pub engine_rom: *const f64,
    pub engine_rom_len: usize,
    pub runtime_bg: *const f64,
    pub runtime_bg_len: usize,
    pub entity_data_row: *const f64,
    pub entity_data_row_len: usize,
    pub entity_shared_row: *const f64,
    pub entity_shared_row_len: usize,
}

impl Default for WatchMemView {
    fn default() -> Self {
        Self {
            temp: core::ptr::null_mut(),
            temp_len: 0,
            entity_mem: core::ptr::null_mut(),
            entity_mem_len: 0,
            entity_mem_block: i64::MIN,
            entity_data: core::ptr::null(),
            entity_data_len: 0,
            entity_info: core::ptr::null(),
            entity_info_len: 0,
            entity_shared: core::ptr::null_mut(),
            entity_shared_len: 0,
            entity_shared_writable: 0,
            engine_rom: core::ptr::null(),
            engine_rom_len: 0,
            runtime_bg: core::ptr::null(),
            runtime_bg_len: 0,
            entity_data_row: core::ptr::null(),
            entity_data_row_len: 0,
            entity_shared_row: core::ptr::null(),
            entity_shared_row_len: 0,
        }
    }
}

impl WatchMemView {
    /// Read a scalar from a flat slab if the block and slot are in bounds.
    /// Returns `None` when the caller should fall back to `WatchVm`.
    #[inline]
    pub(crate) unsafe fn read(&self, block: i64, slot: usize) -> Option<f64> {
        if block == WATCH_TEMPORARY_MEMORY_BLOCK {
            if !self.temp.is_null() && slot < self.temp_len {
                return Some(*self.temp.add(slot));
            }
            return None;
        }
        if block == self.entity_mem_block {
            if !self.entity_mem.is_null() && slot < self.entity_mem_len {
                return Some(*self.entity_mem.add(slot));
            }
            return None;
        }
        if block == WATCH_ENTITY_DATA_ARRAY_BLOCK {
            if !self.entity_data.is_null() && slot < self.entity_data_len {
                return Some(*self.entity_data.add(slot));
            }
            return None;
        }
        if block == WATCH_ENTITY_INFO_ARRAY_BLOCK {
            if !self.entity_info.is_null() && slot < self.entity_info_len {
                return Some(*self.entity_info.add(slot));
            }
            return None;
        }
        if block == WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK {
            if !self.entity_shared.is_null() && slot < self.entity_shared_len {
                return Some(*self.entity_shared.add(slot));
            }
            return None;
        }
        if block == WATCH_ENGINE_ROM_BLOCK {
            if !self.engine_rom.is_null() && slot < self.engine_rom_len {
                return Some(*self.engine_rom.add(slot));
            }
            return None;
        }
        if block == 1004 {
            if !self.runtime_bg.is_null() && slot < self.runtime_bg_len {
                return Some(*self.runtime_bg.add(slot));
            }
            return None;
        }
        if block == 4001 {
            if !self.entity_data_row.is_null() && slot < self.entity_data_row_len {
                return Some(*self.entity_data_row.add(slot));
            }
            return None;
        }
        if block == 4002 {
            if !self.entity_shared_row.is_null() && slot < self.entity_shared_row_len {
                return Some(*self.entity_shared_row.add(slot));
            }
            return None;
        }
        None
    }

    /// Write a `watch_single`-rounded scalar to a writable flat slab if in bounds.
    /// Returns `false` when the caller should fall back to `WatchVm`.
    #[inline]
    pub(crate) unsafe fn write(&mut self, block: i64, slot: usize, value: f64) -> bool {
        let rounded = f64::from(value as f32);
        if block == WATCH_TEMPORARY_MEMORY_BLOCK {
            if !self.temp.is_null() && slot < self.temp_len {
                *self.temp.add(slot) = rounded;
                return true;
            }
            return false;
        }
        if block == self.entity_mem_block {
            if !self.entity_mem.is_null() && slot < self.entity_mem_len {
                *self.entity_mem.add(slot) = rounded;
                return true;
            }
            return false;
        }
        if block == WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK && self.entity_shared_writable != 0 {
            if !self.entity_shared.is_null() && slot < self.entity_shared_len {
                *self.entity_shared.add(slot) = rounded;
                return true;
            }
            return false;
        }
        false
    }
}

/// Host trampoline context passed to compiled whole-callback CFG functions.
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(crate) struct WatchHostCtx {
    pub mem: WatchMemView,
    pub eval_node: unsafe extern "C" fn(*mut WatchHostCtx, usize, *mut f64) -> i32,
    pub mem_get: unsafe extern "C" fn(*mut core::ffi::c_void, i64, usize, *mut f64) -> i32,
    pub mem_set: unsafe extern "C" fn(*mut core::ffi::c_void, i64, usize, f64) -> i32,
    pub evaluations: usize,
    pub max_evaluations: usize,
    /// 0 = normal execution, 1+ = 1-indexed enclosing `Block` unwind depth.
    pub break_target: usize,
    pub break_value: f64,
    pub block_depth: usize,
    pub host_ptr: *mut core::ffi::c_void,
}

pub(super) const CFG_CALLBACK_PREAMBLE: &str = "\
const WATCH_ENGINE_ROM_BLOCK: i64 = 3000;\n\
const WATCH_ENTITY_DATA_ARRAY_BLOCK: i64 = 4101;\n\
const WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK: i64 = 4102;\n\
const WATCH_ENTITY_INFO_ARRAY_BLOCK: i64 = 4103;\n\
const WATCH_TEMPORARY_MEMORY_BLOCK: i64 = 10000;\n\
#[repr(C)]\n\
#[derive(Clone, Copy)]\n\
pub struct WatchMemView {\n\
    pub temp: *mut f64,\n\
    pub temp_len: usize,\n\
    pub entity_mem: *mut f64,\n\
    pub entity_mem_len: usize,\n\
    pub entity_mem_block: i64,\n\
    pub entity_data: *const f64,\n\
    pub entity_data_len: usize,\n\
    pub entity_info: *const f64,\n\
    pub entity_info_len: usize,\n\
    pub entity_shared: *mut f64,\n\
    pub entity_shared_len: usize,\n\
    pub entity_shared_writable: u8,\n\
    pub engine_rom: *const f64,\n\
    pub engine_rom_len: usize,\n\
    pub runtime_bg: *const f64,\n\
    pub runtime_bg_len: usize,\n\
    pub entity_data_row: *const f64,\n\
    pub entity_data_row_len: usize,\n\
    pub entity_shared_row: *const f64,\n\
    pub entity_shared_row_len: usize,\n\
}\n\
impl WatchMemView {\n\
    #[inline(always)]\n\
    pub unsafe fn read(&self, block: i64, slot: usize) -> Option<f64> {\n\
        if block == WATCH_TEMPORARY_MEMORY_BLOCK {\n\
            if !self.temp.is_null() && slot < self.temp_len { return Some(*self.temp.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == self.entity_mem_block {\n\
            if !self.entity_mem.is_null() && slot < self.entity_mem_len { return Some(*self.entity_mem.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == WATCH_ENTITY_DATA_ARRAY_BLOCK {\n\
            if !self.entity_data.is_null() && slot < self.entity_data_len { return Some(*self.entity_data.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == WATCH_ENTITY_INFO_ARRAY_BLOCK {\n\
            if !self.entity_info.is_null() && slot < self.entity_info_len { return Some(*self.entity_info.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK {\n\
            if !self.entity_shared.is_null() && slot < self.entity_shared_len { return Some(*self.entity_shared.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == WATCH_ENGINE_ROM_BLOCK {\n\
            if !self.engine_rom.is_null() && slot < self.engine_rom_len { return Some(*self.engine_rom.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == 1004 {\n\
            if !self.runtime_bg.is_null() && slot < self.runtime_bg_len { return Some(*self.runtime_bg.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == 4001 {\n\
            if !self.entity_data_row.is_null() && slot < self.entity_data_row_len { return Some(*self.entity_data_row.add(slot)); }\n\
            return None;\n\
        }\n\
        if block == 4002 {\n\
            if !self.entity_shared_row.is_null() && slot < self.entity_shared_row_len { return Some(*self.entity_shared_row.add(slot)); }\n\
            return None;\n\
        }\n\
        None\n\
    }\n\
    #[inline(always)]\n\
    pub unsafe fn write(&mut self, block: i64, slot: usize, value: f64) -> bool {\n\
        let rounded = watch_single(value);\n\
        if block == WATCH_TEMPORARY_MEMORY_BLOCK {\n\
            if !self.temp.is_null() && slot < self.temp_len { *self.temp.add(slot) = rounded; return true; }\n\
            return false;\n\
        }\n\
        if block == self.entity_mem_block {\n\
            if !self.entity_mem.is_null() && slot < self.entity_mem_len { *self.entity_mem.add(slot) = rounded; return true; }\n\
            return false;\n\
        }\n\
        if block == WATCH_ENTITY_SHARED_MEMORY_ARRAY_BLOCK && self.entity_shared_writable != 0 {\n\
            if !self.entity_shared.is_null() && slot < self.entity_shared_len { *self.entity_shared.add(slot) = rounded; return true; }\n\
            return false;\n\
        }\n\
        false\n\
    }\n\
}\n\
#[inline(always)]\n\
fn watch_int(v: f64) -> Result<i64, i32> {\n\
    if !v.is_finite() || v.fract() != 0.0 || v < i64::MIN as f64 || v >= 9_223_372_036_854_775_808.0 { return Err(2); }\n\
    Ok(v as i64)\n\
}\n\
#[inline(always)]\n\
fn watch_idx(v: f64) -> Result<usize, i32> {\n\
    let upper = (usize::MAX as u128 + 1) as f64;\n\
    if !v.is_finite() || v.fract() != 0.0 || v < 0.0 || v >= upper { return Err(2); }\n\
    Ok(v as usize)\n\
}\n\
#[inline(always)]\n\
fn watch_mem_idx(block: i64, v: f64) -> Result<Option<usize>, i32> {\n\
    if matches!(block, 4000..=4002) && v.is_finite() && v < 0.0 { return Ok(None); }\n\
    watch_idx(v).map(Some)\n\
}\n\
#[inline(always)]\n\
unsafe fn watch_read(ctx: &mut WatchHostCtx, b: i64, s: usize) -> Result<f64, i32> {\n\
    if let Some(v) = ctx.mem.read(b, s) { return Ok(watch_single(v)); }\n\
    let mut v = 0.0_f64;\n\
    if (ctx.mem_get)(ctx.host_ptr, b, s, &mut v) != 0 { return Err(2); }\n\
    Ok(watch_single(v))\n\
}\n\
#[inline(always)]\n\
unsafe fn watch_write(ctx: &mut WatchHostCtx, b: i64, s: usize, v: f64) -> Result<(), i32> {\n\
    let r = watch_single(v);\n\
    if !ctx.mem.write(b, s, r) && (ctx.mem_set)(ctx.host_ptr, b, s, r) != 0 { return Err(2); }\n\
    Ok(())\n\
}\n\
#[inline(always)]\n\
unsafe fn watch_pointed_base(ctx: &mut WatchHostCtx, bv: f64, iv: f64) -> Result<(f64, f64), i32> {\n\
    let b = watch_int(bv).ok();\n\
    let pb = match (b, watch_idx(iv).ok()) { (Some(b), Some(s)) => watch_read(ctx, b, s)?, _ => 0.0 };\n\
    let pi = match (b, watch_idx(iv + 1.0).ok()) { (Some(b), Some(s)) => watch_read(ctx, b, s)?, _ => 0.0 };\n\
    Ok((pb, pi))\n\
}\n\
#[inline(always)]\n\
fn watch_pointed_addr(pb: f64, base: f64, off: f64, writing: bool) -> Result<Option<(i64, usize)>, i32> {\n\
    let ti = base + off;\n\
    if writing {\n\
        let tb = watch_int(pb)?;\n\
        Ok(watch_mem_idx(tb, ti)?.map(|s| (tb, s)))\n\
    } else {\n\
        Ok(watch_int(pb).ok().zip(watch_idx(ti).ok()))\n\
    }\n\
}\n\
#[repr(C)]\n\
#[derive(Clone, Copy)]\n\
pub struct WatchHostCtx {\n\
    pub mem: WatchMemView,\n\
    pub eval_node: unsafe extern \"C\" fn(*mut WatchHostCtx, usize, *mut f64) -> i32,\n\
    pub mem_get: unsafe extern \"C\" fn(*mut core::ffi::c_void, i64, usize, *mut f64) -> i32,\n\
    pub mem_set: unsafe extern \"C\" fn(*mut core::ffi::c_void, i64, usize, f64) -> i32,\n\
    pub evaluations: usize,\n\
    pub max_evaluations: usize,\n\
    pub break_target: usize,\n\
    pub break_value: f64,\n\
    pub block_depth: usize,\n\
    pub host_ptr: *mut core::ffi::c_void,\n\
}\n\
type NativeCallback = unsafe extern \"C\" fn(*mut WatchHostCtx, *mut f64) -> i32;\n\
#[repr(C)]\n\
#[derive(Clone, Copy)]\n\
struct NativeCallbackEntry {\n\
    node: usize,\n\
    run: NativeCallback,\n\
}\n";
