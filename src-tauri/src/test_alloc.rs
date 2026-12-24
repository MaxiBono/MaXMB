//! Tests only: the Rust heap's live bytes, counted (every allocation and free through it). The
//! soaks look at these rather than at the process's memory alone, which the C parts (WebKitGTK) and
//! the allocator's own keeping of freed memory make move on their own.
#![allow(unexpected_cfgs)]
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

pub static LIVE: AtomicIsize = AtomicIsize::new(0);
pub struct Counting;
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        #[cfg(xmb_guard)] if guard::takes(l) { LIVE.fetch_add(l.size() as isize, Ordering::Relaxed); return unsafe { guard::alloc(l, false) }; }
        let p = unsafe { System.alloc(l) };
        if !p.is_null() { LIVE.fetch_add(l.size() as isize, Ordering::Relaxed); }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        #[cfg(xmb_guard)] if guard::takes(l) { LIVE.fetch_add(l.size() as isize, Ordering::Relaxed); return unsafe { guard::alloc(l, true) }; }
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() { LIVE.fetch_add(l.size() as isize, Ordering::Relaxed); }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        #[cfg(xmb_guard)] if guard::takes(l) { LIVE.fetch_sub(l.size() as isize, Ordering::Relaxed); return unsafe { guard::dealloc(p) }; }
        unsafe { System.dealloc(p, l) };
        LIVE.fetch_sub(l.size() as isize, Ordering::Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        #[cfg(xmb_guard)] {
            let nl = unsafe { Layout::from_size_align_unchecked(n, l.align()) };
            if guard::takes(l) || guard::takes(nl) {
                let q = unsafe { self.alloc(nl) };
                if !q.is_null() { unsafe { std::ptr::copy_nonoverlapping(p, q, l.size().min(n)); self.dealloc(p, l); } }
                return q;
            }
        }
        let q = unsafe { System.realloc(p, l, n) };
        if !q.is_null() { LIVE.fetch_add(n as isize - l.size() as isize, Ordering::Relaxed); }
        q
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

/// The Rust heap's live bytes now.
pub fn live() -> isize { LIVE.load(Ordering::Relaxed) }

/// (a build for finding memory written after it was freed: RUSTFLAGS="--cfg xmb_guard") the Rust
/// heap's blocks of 57-72 bytes each on a page of its own; freed, the page is locked and kept a while,
/// so whatever writes to it afterwards stops right there (its place in the core dump).
#[cfg(xmb_guard)]
mod guard {
    use std::alloc::Layout;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    extern "C" {
        fn mmap(a: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
        fn munmap(a: *mut u8, len: usize) -> i32;
        fn mprotect(a: *mut u8, len: usize, prot: i32) -> i32;
        fn madvise(a: *mut u8, len: usize, advice: i32) -> i32;
    }
    const PAGE: usize = 4096;
    const KEEP: usize = 24576;
    static RING: [AtomicUsize; KEEP] = [const { AtomicUsize::new(0) }; KEEP];
    static AT: AtomicUsize = AtomicUsize::new(0);
    static LOCK: AtomicBool = AtomicBool::new(false);
    pub static COUNT: AtomicUsize = AtomicUsize::new(0);
    pub fn takes(l: Layout) -> bool { l.size() >= 57 && l.size() <= 72 && l.align() <= 16 }
    pub unsafe fn alloc(_l: Layout, _zero: bool) -> *mut u8 {
        // PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS (fresh pages are zeroed)
        let p = unsafe { mmap(std::ptr::null_mut(), PAGE, 3, 0x22, -1, 0) };
        if p as isize == -1 { return std::ptr::null_mut(); }
        COUNT.fetch_add(1, Ordering::Relaxed);
        p
    }
    pub unsafe fn dealloc(p: *mut u8) {
        unsafe {
            madvise(p, PAGE, 4);          // MADV_DONTNEED: no memory kept for it
            mprotect(p, PAGE, 0);         // PROT_NONE: any use from now on stops there
        }
        while LOCK.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() { std::hint::spin_loop(); }
        let i = AT.fetch_add(1, Ordering::Relaxed) % KEEP;
        let old = RING[i].swap(p as usize, Ordering::Relaxed);
        LOCK.store(false, Ordering::Release);
        if old != 0 { unsafe { munmap(old as *mut u8, PAGE); } }
    }
}
