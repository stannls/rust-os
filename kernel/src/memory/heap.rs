use core::{alloc::GlobalAlloc, ptr};

use spin::Mutex;

struct Bump {
    next: u64, // next free address
    end: u64,  // end of the heap
}

struct BumpAllocator(Mutex<Bump>);

#[global_allocator]
static HEAP: BumpAllocator = BumpAllocator(Mutex::new(Bump { next: 0, end: 0 }));

/// # Safety
///
/// The range must be mapped, writable and unused. Only call this once.
pub(super) unsafe fn init_heap(start: u64, size: u64) {
    *HEAP.0.lock() = Bump { next: start, end: start + size };
}

unsafe impl GlobalAlloc for BumpAllocator {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        let mut heap = self.0.lock();

        let start = heap.next.next_multiple_of(layout.align() as u64);
        let end = start.checked_add(layout.size() as u64);

        if let Some(end) = end && end <= heap.end {
            heap.next = end;
            start as *mut u8
        } else {
            ptr::null_mut()
        }
    }
    
    unsafe fn dealloc(&self, ptr: *mut u8, layout: core::alloc::Layout) {
        // We cant free. So leak instead.
    }
}
