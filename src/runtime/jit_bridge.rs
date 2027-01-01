//! Browser only, experimental and off by default: runs Watch-to-WASM JIT callbacks
//! against this runtime.
//!
//! The JIT module shares this module's memory. It reads Temporary, Entity Memory,
//! the shared entity arrays and Engine ROM directly, at the locations in [`Ctx`],
//! and calls the `sono_jit_*` exports for everything else. Writes to anything but
//! Temporary and Entity Memory go through the runtime, which applies block policy.

use super::*;
use std::cell::{Cell, RefCell, UnsafeCell};

/// Layout fixed by the emitter: the callback's result, then a (base, length) pair
/// per directly readable block, then the arguments of a `Draw`.
#[repr(C, align(8))]
struct Ctx {
    result: f32,
    padding: u32,
    slabs: [u32; 10],
    draw: [f32; 14],
}

const SLAB_TEMP: usize = 0;
const SLAB_ENTITY_MEMORY: usize = 1;
const SLAB_ENTITY_DATA: usize = 2;
const SLAB_ENTITY_SHARED: usize = 3;
const SLAB_ROM: usize = 4;

struct Host {
    vm: *mut core::ffi::c_void,
    graph: *const CompiledWatchGraph,
    refs: FastReadRefs<'static>,
    error: Option<anyhow::Error>,
}

#[derive(Default)]
struct Registry {
    /// Changes whenever the engine does, so stale code is never installed.
    generation: u32,
    /// Function table index by entry node; 0 means not compiled.
    functions: Vec<u32>,
}

thread_local! {
    static CTX: UnsafeCell<Ctx> = const {
        UnsafeCell::new(Ctx { result: 0.0, padding: 0, slabs: [0; 10], draw: [0.0; 14] })
    };
    static HOST: Cell<*mut Host> = const { Cell::new(core::ptr::null_mut()) };
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default());
}

fn ctx() -> *mut Ctx {
    CTX.with(UnsafeCell::get)
}

/// The interpreter's limit on evaluations per callback.
pub const EVALUATION_LIMIT: u32 = super::MAX_EVALUATIONS as u32;

/// Address of the context, and byte offset of the `Draw` arguments within it.
pub fn context_address() -> (u32, u32) {
    (
        ctx() as u32,
        core::mem::offset_of!(Ctx, draw).try_into().unwrap_or(0),
    )
}

/// Forget installed callbacks. Returns the generation code must be compiled for.
pub fn reset() -> u32 {
    REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        registry.generation = registry.generation.wrapping_add(1);
        registry.functions.clear();
        registry.generation
    })
}

pub fn generation() -> u32 {
    REGISTRY.with(|registry| registry.borrow().generation)
}

/// Use the function at `table_index` for the callback at `entry`, unless the
/// engine has changed since it was compiled.
pub fn install(generation: u32, entry: u32, table_index: u32) -> bool {
    REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        if registry.generation != generation {
            return false;
        }
        let entry = entry as usize;
        if registry.functions.len() <= entry {
            registry.functions.resize(entry + 1, 0);
        }
        registry.functions[entry] = table_index;
        true
    })
}

pub(super) fn lookup(entry: usize) -> Option<usize> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .functions
            .get(entry)
            .copied()
            .filter(|&index| index != 0)
            .map(|index| index as usize)
    })
}

/// Run `f` with the runtime that called the current JIT callback.
fn with_host<R: Default>(
    f: impl FnOnce(&mut WatchVm<'static>, &CompiledWatchGraph, FastReadRefs<'static>) -> Result<R>,
) -> R {
    let host = HOST.with(Cell::get);
    // SAFETY: `HOST` points at the `Host` of the `execute_jit` frame below the
    // JIT call that reached here, on this same thread.
    let Some(host) = (unsafe { host.as_mut() }) else {
        return R::default();
    };
    let (vm, graph) = unsafe { (&mut *host.vm.cast::<WatchVm<'static>>(), &*host.graph) };
    match f(vm, graph, host.refs) {
        Ok(value) => value,
        Err(error) => {
            host.error.get_or_insert(error);
            R::default()
        }
    }
}

fn set_slab(index: usize, pointer: *const f64, length: usize) {
    // SAFETY: the context is only touched from this thread, and not across a call.
    unsafe {
        (*ctx()).slabs[2 * index] = pointer as u32;
        (*ctx()).slabs[2 * index + 1] = length as u32;
    }
}

impl WatchVm<'_> {
    fn jit_publish_temporary(&mut self) {
        let length = if self.temp_fast_enabled {
            self.temp_fast.len()
        } else {
            0
        };
        set_slab(SLAB_TEMP, self.temp_fast.as_ptr(), length);
    }

    fn jit_publish_entity_memory(&mut self) {
        let stage = self.context.lifecycle_stage;
        if watch_block_write_allowed(ENTITY_MEMORY_BLOCK, stage) == Some(false) {
            set_slab(SLAB_ENTITY_MEMORY, core::ptr::null(), 0);
        } else {
            let (pointer, length) = self
                .memory
                .ensure_entity_mem_mut_view(self.context.entity_memory_length);
            set_slab(SLAB_ENTITY_MEMORY, pointer, length);
        }
    }

    /// Publish where each directly readable block is now. Anything that may
    /// reallocate one of them must be followed by this.
    fn jit_publish(&mut self, refs: FastReadRefs<'_>) {
        self.jit_publish_temporary();
        self.jit_publish_entity_memory();
        for (index, values) in [
            (SLAB_ENTITY_DATA, refs.entity_data_array),
            (SLAB_ENTITY_SHARED, refs.entity_shared_memory_array),
        ] {
            let (pointer, length) = values.map_or((core::ptr::null(), 0), |values| {
                (values.as_ptr(), values.len())
            });
            set_slab(index, pointer, length);
        }
        set_slab(
            SLAB_ROM,
            self.context.engine_rom.as_ptr(),
            self.context.engine_rom.len(),
        );
    }

    pub(super) fn execute_jit(
        &mut self,
        function: usize,
        graph: &CompiledWatchGraph,
        refs: FastReadRefs<'_>,
    ) -> Result<f64> {
        self.jit_publish(refs);
        let mut host = Host {
            vm: (self as *mut Self).cast(),
            graph,
            // SAFETY: only used while `host` is published, within this call.
            refs: unsafe { core::mem::transmute::<FastReadRefs<'_>, FastReadRefs<'static>>(refs) },
            error: None,
        };
        let previous = HOST.with(|slot| slot.replace(&mut host));
        // SAFETY: `function` is the table index of an exported `() -> i32`
        // callback, installed by the host for this engine.
        let status = unsafe {
            let callback: extern "C" fn() -> i32 = core::mem::transmute(function);
            callback()
        };
        HOST.with(|slot| slot.set(previous));
        // Compiled code may have written any part of the published Temporary block.
        if self.temp_fast_enabled {
            self.temp_high_water = self.temp_fast.len();
        }
        if let Some(error) = host.error {
            return Err(error);
        }
        if status != 0 {
            bail!("Watch evaluation limit exceeded in compiled callback");
        }
        // SAFETY: the callback has returned, so nothing else holds the context.
        Ok(watch_single(f64::from(unsafe { (*ctx()).result })))
    }
}

/// `Get`: an address that is not a valid block and index reads 0.
fn read(block: f64, slot: f64) -> f32 {
    with_host(|vm, _, refs| {
        Ok(match (integer(block, "block id"), index_of(slot)) {
            (Ok(block), Ok(slot)) => vm.memory_get_fast(block, slot, refs) as f32,
            _ => 0.0,
        })
    })
}

/// `Set`: an address that is not a valid block and index is an error.
fn write(block: f64, slot: f64, value: f32) -> f32 {
    with_host(|vm, _, _| {
        let block = integer(block, "block id")?;
        if let Some(slot) = watch_memory_index(block, slot)? {
            vm.memory_set_fast(block, slot, f64::from(value), 0)?;
            if block == TEMPORARY_MEMORY_BLOCK {
                vm.jit_publish_temporary();
            } else if block == ENTITY_MEMORY_BLOCK {
                vm.jit_publish_entity_memory();
            }
        }
        Ok(())
    });
    value
}

#[no_mangle]
pub extern "C" fn sono_jit_mem_get(block: f32, slot: f32) -> f32 {
    read(block.into(), slot.into())
}

#[no_mangle]
pub extern "C" fn sono_jit_mem_set(block: f32, slot: f32, value: f32) -> f32 {
    write(block.into(), slot.into(), value)
}

#[no_mangle]
pub extern "C" fn sono_jit_mem_get_shifted(block: f32, x: f32, y: f32, stride: f32) -> f32 {
    read(
        block.into(),
        shifted_index(x.into(), y.into(), stride.into()),
    )
}

#[no_mangle]
pub extern "C" fn sono_jit_mem_set_shifted(
    block: f32,
    x: f32,
    y: f32,
    stride: f32,
    value: f32,
) -> f32 {
    write(
        block.into(),
        shifted_index(x.into(), y.into(), stride.into()),
        value,
    )
}

#[no_mangle]
pub extern "C" fn sono_jit_pow(base: f32, exponent: f32) -> f32 {
    f64::from(base).powf(f64::from(exponent)) as f32
}

#[no_mangle]
pub extern "C" fn sono_jit_sin(value: f32) -> f32 {
    f64::from(value).sin() as f32
}

#[no_mangle]
pub extern "C" fn sono_jit_cos(value: f32) -> f32 {
    f64::from(value).cos() as f32
}

#[no_mangle]
pub extern "C" fn sono_jit_tan(value: f32) -> f32 {
    f64::from(value).tan() as f32
}

#[no_mangle]
pub extern "C" fn sono_jit_log(value: f32) -> f32 {
    f64::from(value).ln() as f32
}

#[no_mangle]
pub extern "C" fn sono_jit_rem(left: f32, right: f32) -> f32 {
    remainder(left.into(), right.into()) as f32
}

/// An operation with no compiled form, evaluated whole by the runtime.
#[no_mangle]
pub extern "C" fn sono_jit_eval(node: f32) -> f32 {
    with_host(|vm, graph, refs| {
        let result = vm.eval_compiled(graph, node as usize, refs);
        vm.jit_publish(refs);
        result.map(|value| value as f32)
    })
}

/// `Draw`, whose arguments the compiled code has already stored in the context.
#[no_mangle]
pub extern "C" fn sono_jit_draw(node: f32, count: f32) -> f32 {
    with_host(|vm, _, _| {
        // SAFETY: the compiled code stored the arguments and is waiting on this call.
        let arguments = unsafe { (*ctx()).draw }.map(f64::from);
        vm.push_draw(&arguments, count as usize, node as usize)?;
        Ok(0.0_f32)
    })
}
