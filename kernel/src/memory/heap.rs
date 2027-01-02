use linked_list_allocator::LockedHeap;

#[global_allocator]
static HEAP: LockedHeap = LockedHeap::empty();

/// # Safety
///
/// The range must be mapped, writable and unused. Only call this once.
pub(super) unsafe fn init_heap(start: u64, size: u64) {
    unsafe { HEAP.lock().init(start as *mut u8, size as usize) };
}
