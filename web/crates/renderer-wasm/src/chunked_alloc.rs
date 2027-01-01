//! Browsers charge a few milliseconds for every `memory.grow`, whatever its size,
//! and the default allocator grows 64 KiB at a time. Reserving a block after each
//! growth turns hundreds of grows into one.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

const RESERVE: usize = 32 * 1024 * 1024;

struct Chunked;

thread_local!(static SEEN_PAGES: Cell<usize> = const { Cell::new(0) });

unsafe fn reserve_after_growth() {
    SEEN_PAGES.with(|seen| {
        let pages = core::arch::wasm32::memory_size(0);
        if pages == seen.get() {
            return;
        }
        let layout = Layout::from_size_align_unchecked(RESERVE, 8);
        let block = System.alloc(layout);
        if !block.is_null() {
            System.dealloc(block, layout);
        }
        seen.set(core::arch::wasm32::memory_size(0));
    });
}

unsafe impl GlobalAlloc for Chunked {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let out = System.alloc(layout);
        reserve_after_growth();
        out
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let out = System.alloc_zeroed(layout);
        reserve_after_growth();
        out
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let out = System.realloc(ptr, layout, size);
        reserve_after_growth();
        out
    }
}

#[global_allocator]
static ALLOCATOR: Chunked = Chunked;
