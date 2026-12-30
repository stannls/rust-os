use limine::{memory_map::{Entry, EntryType}, request::ExecutableAddressRequest};
use x86_64::{PhysAddr, VirtAddr, registers::{control::{Cr3, Cr3Flags}, model_specific::Msr}, structures::paging::{FrameAllocator, Mapper, OffsetPageTable, Page, PageTable, PageTableFlags, PhysFrame, Size4KiB}};

#[used]
#[unsafe(link_section = ".requests")]
static ADDRESS_REQUEST: ExecutableAddressRequest = ExecutableAddressRequest::new();

// Defined in the linker script, only their addresses are meaningful
unsafe extern "C" {
    static __text_start: u8;
    static __rodata_start: u8;
    static __data_start: u8;
    static __kernel_end: u8;
}

/// Returns a mapper for the currently active page table.
///
/// # Safety
///
/// All physical memory containing page tables must be mapped at `physical_memory_offset`, and nothing
/// else may access the active page table while the mapper exists. In particular, only call this once
/// per page table.
unsafe fn active_page_table(physical_memory_offset: VirtAddr) -> OffsetPageTable<'static> {
    // read the active level 4 frame from the CR3 register
    let (page_table, _) = Cr3::read();

    // calculate virtual address of the page table by adding the physical memory offset onto it
    let phys = page_table.start_address();
    let virt = physical_memory_offset + phys.as_u64();
    let page_table_ptr: *mut PageTable = virt.as_mut_ptr();

    unsafe { OffsetPageTable::new(&mut *page_table_ptr, physical_memory_offset) }
}

// Allocate a single level empty page table
unsafe fn new_table(physical_memory_offset: VirtAddr, allocator: &mut impl FrameAllocator<Size4KiB>) -> (PhysFrame, &'static mut PageTable) {
    let frame = allocator.allocate_frame().expect("Out of memory.");
    let table: *mut PageTable = (physical_memory_offset + frame.start_address().as_u64()).as_mut_ptr();
    unsafe {
        table.write(PageTable::new());
        (frame, &mut *table)
    }
}

unsafe fn map_range(
    mapper: &mut OffsetPageTable,
    allocator: &mut impl FrameAllocator<Size4KiB>,
    virt: VirtAddr,
    phys: PhysAddr,
    length: u64,
    flags: PageTableFlags,
) {
    for offset in (0..length).step_by(4096) {
        let page = Page::<Size4KiB>::containing_address(virt + offset);
        let frame = PhysFrame::containing_address(phys + offset);
        unsafe { mapper.map_to(page, frame, flags, allocator) }
            .expect("failed to map page")
            .ignore(); // the table isn't active yet, so there is nothing to flush
    }
}

/// Changes slot 1 of the page attribute table, which is selected by `WRITE_THROUGH`, to
/// write-combining.
///
/// # Safety
///
/// No active mapping may use `WRITE_THROUGH`, since its memory type would change. This has to run on
/// every core that uses the kernel's page table.
pub(super) unsafe fn setup_write_combining() {
    const IA32_PAT: u32 = 0x277;
    const WRITE_COMBINING: u64 = 0x01;

    let mut pat = Msr::new(IA32_PAT);
    unsafe {
        let value = pat.read();
        pat.write((value & !0xff00) | (WRITE_COMBINING << 8));
    }
}

pub(super) unsafe fn setup_page_table(physical_memory_offset: VirtAddr, allocator: &mut impl FrameAllocator<Size4KiB>, memory_map: &[&Entry]) -> OffsetPageTable<'static> {
    let kernel_address = ADDRESS_REQUEST
        .get_response()
        .expect("Limine did not respond to the executable address request.");

    // Level 4 page table
    let (l4_frame, l4_table) = unsafe { new_table(physical_memory_offset, allocator) };
    // Fill in higher half with level 3 entries
    for i in 256..512 {
        let (l3_frame, l3_table) = unsafe { new_table(physical_memory_offset, allocator) };
        l4_table[i].set_frame(l3_frame, PageTableFlags::PRESENT | PageTableFlags::WRITABLE);
    }

    let mut mapper = unsafe { OffsetPageTable::new(l4_table, physical_memory_offset) };

    // Setup kernel image
    let text = VirtAddr::from_ptr(&raw const __text_start);
    let rodata = VirtAddr::from_ptr(&raw const __rodata_start);
    let data = VirtAddr::from_ptr(&raw const __data_start);
    let end = VirtAddr::from_ptr(&raw const __kernel_end);

    for (start, end, flags) in [
        (text, rodata, PageTableFlags::PRESENT),
        (rodata, data, PageTableFlags::PRESENT | PageTableFlags::NO_EXECUTE),
        (data, end, PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE)
    ] {
        let phys = PhysAddr::new(start.as_u64() - kernel_address.virtual_base() + kernel_address.physical_base());
        unsafe { map_range(&mut mapper, allocator, start, phys, end - start, flags) };
    }

    // Setup direct map
    for entry in memory_map {
        let flags = match entry.entry_type {
            EntryType::USABLE | EntryType::BOOTLOADER_RECLAIMABLE | EntryType::EXECUTABLE_AND_MODULES => PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE,
            EntryType::FRAMEBUFFER => PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE | PageTableFlags::WRITE_THROUGH,
            // Dont direct map any mmio for now
            _ => continue
        };
        let phys = PhysAddr::new(entry.base);
        unsafe { map_range(&mut mapper, allocator, physical_memory_offset + entry.base, phys, entry.length, flags) };
    }

    mapper
}

/// Switches this core to the page table of `mapper`.
///
/// # Safety
///
/// The code, data and stack in use must be mapped in it at their current addresses.
pub(super) unsafe fn activate_page_table(mapper: &OffsetPageTable) {
    let l4 = VirtAddr::from_ptr(mapper.level_4_table());
    let l4_frame = PhysFrame::containing_address(PhysAddr::new(l4 - mapper.phys_offset()));

    unsafe {
        // The table uses WRITE_THROUGH for write-combining, so this has to come first
        setup_write_combining();
        Cr3::write(l4_frame, Cr3Flags::empty());
    }
}
