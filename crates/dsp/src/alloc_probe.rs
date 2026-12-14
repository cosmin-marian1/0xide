//! Test-only allocation probe.
//!
//! The audio-path rule in `plan/PLAN.md` #2 ("no allocation on a 4096 block")
//! is checked by counting real calls into the global allocator while the
//! counter is armed. Arming is per thread, so the parallel test runner cannot
//! pollute the count from other tests.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
}

static COUNT: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn note() {
    let _ = ARMED.try_with(|armed| {
        if armed.get() {
            COUNT.fetch_add(1, Ordering::Relaxed);
        }
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Start counting allocations on the current thread and reset the counter.
pub(crate) fn arm() {
    COUNT.store(0, Ordering::SeqCst);
    ARMED.with(|a| a.set(true));
}

/// Stop counting and return how many allocations happened while armed.
pub(crate) fn disarm() -> usize {
    ARMED.with(|a| a.set(false));
    COUNT.load(Ordering::SeqCst)
}
