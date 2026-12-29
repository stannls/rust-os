use x86_64::{VirtAddr, registers::control::Cr3, structures::paging::{OffsetPageTable, PageTable}};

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
