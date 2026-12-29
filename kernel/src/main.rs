#![no_std]
#![no_main]
#![feature(unsafe_attributes)]

use core::arch::asm;

use limine::BaseRevision;
use limine::request::{FramebufferRequest, RequestsEndMarker, RequestsStartMarker};

mod font;

/// Sets the base revision to the latest revision supported by the crate.
/// See specification for further info.
/// Be sure to mark all limine requests with #[used], otherwise they may be removed by the compiler.
#[used]
// The .requests section allows limine to find the requests faster and more safely.
#[unsafe(link_section = ".requests")]
static BASE_REVISION: BaseRevision = BaseRevision::new();

#[used]
#[unsafe(link_section = ".requests")]
static FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest::new();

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

    if let Some(framebuffer_response) = FRAMEBUFFER_REQUEST.get_response() {
        if let Some(framebuffer) = framebuffer_response.framebuffers().next() {
            // Clear screen to black
            let fb_ptr = framebuffer.addr();
            let pitch = framebuffer.pitch();
            let height = framebuffer.height();
            let width = framebuffer.width();
            for row in 0..height {
                for col in 0..width {
                    let offset = row * pitch + col * 4;
                    unsafe {
                        fb_ptr.add(offset as usize).cast::<u32>().write(0x00000000);
                    }
                }
            }

            // Draw some text
            font::draw_str(
                framebuffer.addr(),
                framebuffer.pitch(),
                10,  // x
                10,  // y
                "Hello from rust-os!\nSecond line of text.",
                0x00FFFFFF, // white
            );

            // Draw a single character at a different position
            font::draw_char(
                framebuffer.addr(),
                framebuffer.pitch(),
                10, 10 + 16, // x, y (below the first line, each line is 8px + 8px spacing)
                b'A',
                0x00FF0000, // red
            );
        }
    }
    loop {
        unsafe {asm!("hlt")};
    }

}

#[panic_handler]
fn rust_panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe {
        loop{
            asm!("hlt");
        }
    }
}

