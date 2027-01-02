use limine::memory_map::EntryType;
use limine::request::{HhdmRequest, MemoryMapRequest};
use spin::Mutex;
use x86_64::VirtAddr;
use x86_64::structures::paging::{FrameAllocator, Mapper, OffsetPageTable, Page, PageTableFlags, Size4KiB};

use crate::memory::physical::{BitmapFrameAllocator, BumpFrameAllocator};
use crate::println;

pub mod physical;
pub mod paging;
pub mod heap;
pub mod user;

const KERNEL_STACK_GUARD: u64 = 0xffff_ff00_0000_0000;
const KERNEL_STACK_PAGES: u64 = 16; // 64 KiB

const KERNEL_HEAP_START: u64 = 0xffff_c000_0000_0000;
const KERNEL_HEAP_PAGES: u64 = 256; // 1 MiB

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
pub static FRAME_ALLOCATOR: Mutex<Option<BitmapFrameAllocator>> = Mutex::new(None);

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
/// # Returns
///
/// Returns start address of the new stack that is protected with a guard page.
///
/// # Panics
///
/// Panics if it is called more than once, or if Limine did not respond to the memory map or HHDM
/// request.
pub fn init_memory() -> VirtAddr {
    let physical_memory_offset = HHDM_REQUEST
        .get_response()
        .expect("Limine did not respond to the HHDM request")
        .offset();
    let entries = MEMORY_MAP_REQUEST
        .get_response()
        .expect("Limine did not respond to the memory map request")
        .entries();

    let mut mapper = MAPPER.lock();
    assert!(mapper.is_none(), "memory is already initialized");

    // Create initial bump allocator until we have kernel heap
    let mut allocator = unsafe { BumpFrameAllocator::new(entries) };

    // Create a new page table and activate it
    let new_mapper = unsafe {
        let new_mapper = paging::setup_page_table(VirtAddr::new(physical_memory_offset), &mut allocator, entries);
        paging::activate_page_table(&new_mapper);
        new_mapper
    };
    let mapper = mapper.insert(new_mapper);

    let kernel_stack_top = setup_kernel_stack(mapper, &mut allocator);
    setup_kernel_heap(mapper, &mut allocator);
    unsafe { heap::init_heap(KERNEL_HEAP_START, KERNEL_HEAP_PAGES * 4096) };

    // SAFETY: we are still on Limine's stack, but no frames are allocated until the stack switch
    *FRAME_ALLOCATOR.lock() = Some(unsafe { BitmapFrameAllocator::new(allocator) });

    kernel_stack_top
}

/// Maps the kernel stack above an unmapped guard page and returns its top.
fn setup_kernel_stack(mapper: &mut OffsetPageTable, frame_allocator: &mut BumpFrameAllocator) -> VirtAddr {
    let bottom = VirtAddr::new(KERNEL_STACK_GUARD + 4096);
    let stack_flags = PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE;

    // Allocate and setup stack pages
    for i in 0..KERNEL_STACK_PAGES {
        let page = Page::<Size4KiB>::containing_address(bottom + i * 4096);
        let frame = frame_allocator.allocate_frame().expect("Out of memory.");
        unsafe { mapper.map_to(page, frame, stack_flags, frame_allocator) }
            .expect("failed to map kernel stack")
            .flush(); 
    };

    bottom + KERNEL_STACK_PAGES * 4096
}

/// Switches to the stack ending at `stack_top` and calls `entry` on it.
///
/// # Safety
///
/// `stack_top` must be the 16-byte aligned top of a mapped, writable and unused stack.
/// Nothing on the old stack is dropped, so don't hold any lock guards when calling this.
pub unsafe fn switch_stack(stack_top: VirtAddr, entry: extern "C" fn() -> !) -> ! {
    unsafe {
        core::arch::asm!(
            "mov rsp, {stack}",
            "xor ebp, ebp",
            "call {entry}",
            "ud2",
            stack = in(reg) stack_top.as_u64(),
            entry = in(reg) entry,
            options(noreturn),
        );
    }
}


/// Maps the kernel heap and hands it to the global allocator.
///
/// `Box`, `Vec` etc. can be used after this. Only call this once.
fn setup_kernel_heap(mapper: &mut OffsetPageTable, frame_allocator: &mut BumpFrameAllocator) {
    let start = VirtAddr::new(KERNEL_HEAP_START);
    let heap_flags = PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE;

    for i in 0..KERNEL_HEAP_PAGES {
        let page = Page::<Size4KiB>::containing_address(start + i * 4096);
        let frame = frame_allocator.allocate_frame().expect("Out of memory.");
        unsafe { mapper.map_to(page, frame, heap_flags, frame_allocator) }
            .expect("failed to map kernel heap")
            .ignore(); // was not present before, so there is nothing to flush
    }
}
