use core::ptr;
use x86_64::{VirtAddr, structures::paging::{FrameAllocator, Mapper, OffsetPageTable, Page, PageTableFlags, Size4KiB}};

pub const USER_END: u64 = 0x7fff_ffff_f000;

/// Maps a new page for user mode at `address` and fills it with `data`, followed by zeros.
///
/// # Panics
///
/// Panics if `data` is larger than a page, `address` is already mapped, or there is no free memory.
pub fn map_user_page(
    mapper: &mut OffsetPageTable,
    allocator: &mut impl FrameAllocator<Size4KiB>,
    address: VirtAddr,
    data: &[u8],
    flags: PageTableFlags,
) {
    assert!(data.len() <= 4096);
    assert!(address.is_aligned(4096u64), "user page is not aligned");
    assert!(address.as_u64() < USER_END, "user page is not in the lower half");

    let frame = allocator.allocate_frame().expect("Out of memory.");

    // Write through the direct map, since the user page itself may be read-only
    let target: *mut u8 = (mapper.phys_offset() + frame.start_address().as_u64()).as_mut_ptr();
    // SAFETY: the frame is unused, and `data` fits into it
    unsafe {
        ptr::write_bytes(target, 0, 4096);
        ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
    }

    let page = Page::<Size4KiB>::containing_address(address);
    let flags = flags | PageTableFlags::PRESENT | PageTableFlags::USER_ACCESSIBLE;
    unsafe { mapper.map_to(page, frame, flags, allocator) }
        .expect("failed to map user page")
        .flush();
}
