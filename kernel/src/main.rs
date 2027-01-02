#![no_std]
#![no_main]
#![feature(abi_x86_interrupt)]

#[macro_use]
extern crate alloc;

use core::arch::asm;
use core::fmt::Write;

use limine::BaseRevision;
use limine::request::{RequestsEndMarker, RequestsStartMarker};
use x86_64::instructions::interrupts;

use crate::interupts::pic::PICS;
use crate::keyboard::KEYBOARD;
use crate::timer::TIMER;

mod framebuffer;
mod interupts;
mod gdt;
mod memory;
mod timer;
mod keyboard;

/// Sets the base revision to the latest revision supported by the crate.
/// See specification for further info.
/// Be sure to mark all limine requests with #[used], otherwise they may be removed by the compiler.
#[used]
// The .requests section allows limine to find the requests faster and more safely.
#[unsafe(link_section = ".requests")]
static BASE_REVISION: BaseRevision = BaseRevision::new();

/// Define the stand and end markers for Limine requests.
#[used]
#[unsafe(link_section = ".requests_start_marker")]
static _START_MARKER: RequestsStartMarker = RequestsStartMarker::new();
#[used]
#[unsafe(link_section = ".requests_end_marker")]
static _END_MARKER: RequestsEndMarker = RequestsEndMarker::new();

#[unsafe(no_mangle)]
unsafe extern "C" fn kmain() -> ! {
    // All limine requests must also be referenced in a called function, otherwise they may be
    // removed by the linker.
    assert!(BASE_REVISION.is_supported());

    // Setup the frame buffer
    framebuffer::setup_framebuffer();

    // Setup the global descriptor table
    gdt::init_gdt();
 
    // Load the interupt descriptor table
    interupts::init_idt();

    println!("Hello from rust-os!");

    // Setup the memory subsystem and switch to new stack
    memory::print_memory_map();
    let kernel_stack = memory::init_memory();
    unsafe { memory::switch_stack(kernel_stack, kernel_main) };

}

// The real kernel main function after setting up our own kernel stack.
extern "C" fn kernel_main() -> ! {
    println!("Memory initialization sucessfull.");
    // Initialize hardware interupts
    PICS.lock().init();

    // Initialize timer
    TIMER.init();
    PICS.lock().set_masked(0, false);

    // Initialize keyboard
    KEYBOARD.init();
    PICS.lock().set_masked(1, false);

    println!("Enabling interupts...");
    interrupts::enable();

    loop {
        unsafe {asm!("hlt")};
    }
}

#[panic_handler]
fn rust_panic(info: &core::panic::PanicInfo) -> ! {
    // A panicking kernel should not be interupted
    unsafe { asm!("cli") };

    // Only print the panic if the writer is unlocked and already setup
    if let Some(mut guard) = framebuffer::WRITER.try_lock() {
        if let Some(writer) = guard.as_mut() {
            let _ = writeln!(writer, "{info}");
        }
    }

    loop {
        unsafe { asm!("hlt") };
    }
}
