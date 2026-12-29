use limine::memory_map::EntryType;
use limine::request::{HhdmRequest, MemoryMapRequest};
use spin::Mutex;
use x86_64::VirtAddr;
use x86_64::structures::paging::OffsetPageTable;

use crate::memory::physical::BumpFrameAllocator;
use crate::println;

pub mod physical;
pub mod paging;

#[used]
#[unsafe(link_section = ".requests")]
static MEMORY_MAP_REQUEST: MemoryMapRequest = MemoryMapRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
static HHDM_REQUEST: HhdmRequest = HhdmRequest::new();

/// Mapper for the active page table.
///
/// This is `None` until [`init_memory`] has been called. When locking both, lock this before
/// [`FRAME_ALLOCATOR`] to avoid deadlocks.
pub static MAPPER: Mutex<Option<OffsetPageTable<'static>>> = Mutex::new(None);

/// This is `None` until [`init_memory`] has been called.
pub static FRAME_ALLOCATOR: Mutex<Option<BumpFrameAllocator>> = Mutex::new(None);

/// Prints the offset of the higher half direct map and the physical memory map provided by Limine.
///
/// # Panics
///
/// Panics if Limine did not respond to the memory map or HHDM request.
pub fn print_memory_map() {
    let hhdm_offset = HHDM_REQUEST
        .get_response()
        .expect("Limine did not respond to the HHDM request")
        .offset();
    println!("HHDM offset: {hhdm_offset:#x}");

    let entries = MEMORY_MAP_REQUEST
        .get_response()
        .expect("Limine did not respond to the memory map request")
        .entries();

    let mut usable = 0;
    for entry in entries {
        let kind = match entry.entry_type {
            EntryType::USABLE => "usable",
            EntryType::RESERVED => "reserved",
            EntryType::ACPI_RECLAIMABLE => "ACPI reclaimable",
            EntryType::ACPI_NVS => "ACPI NVS",
            EntryType::BAD_MEMORY => "bad memory",
            EntryType::BOOTLOADER_RECLAIMABLE => "bootloader reclaimable",
            EntryType::EXECUTABLE_AND_MODULES => "kernel and modules",
            EntryType::FRAMEBUFFER => "framebuffer",
            _ => "unknown",
        };
        println!("{:#012x} - {:#012x} {kind}", entry.base, entry.base + entry.length);

        if entry.entry_type == EntryType::USABLE {
            usable += entry.length;
        }
    }
    println!("Usable: {} MiB", usable / 1024 / 1024);
}

/// Sets up [`MAPPER`] and [`FRAME_ALLOCATOR`].
///
/// # Panics
///
/// Panics if it is called more than once, or if Limine did not respond to the memory map or HHDM
/// request.
pub fn init_memory() {
    let hhdm_offset = HHDM_REQUEST
        .get_response()
        .expect("Limine did not respond to the HHDM request")
        .offset();
    let entries = MEMORY_MAP_REQUEST
        .get_response()
        .expect("Limine did not respond to the memory map request")
        .entries();

    let mut mapper = MAPPER.lock();
    let mut allocator = FRAME_ALLOCATOR.lock();
    assert!(mapper.is_none() && allocator.is_none(), "memory is already initialized");

    // SAFETY: Limine's page tables are in bootloader reclaimable memory, which is mapped at the HHDM
    // offset, and the assert above ensures that this is the only mapper
    *mapper = Some(unsafe { paging::active_page_table(VirtAddr::new(hhdm_offset)) });

    // SAFETY: the memory map comes from Limine, which leaves usable regions unused, and the assert
    // above ensures that this is the only allocator
    *allocator = Some(unsafe { BumpFrameAllocator::new(entries) });
}
