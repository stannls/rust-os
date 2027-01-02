use spin::Mutex;
use x86_64::instructions::{interrupts::without_interrupts, port::Port};
use x86_64::structures::idt::InterruptStackFrame;

use crate::interupts::pic::PICS;

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;
const BUFFER_SIZE: usize = 128;

pub static KEYBOARD: Keyboard = Keyboard::new();

/// A PS/2 keyboard that buffers raw scancodes.
pub struct Keyboard {
    buffer: Mutex<Buffer>,
}

/// A ring buffer with a fixed size, so the interrupt handler never has to allocate.
struct Buffer {
    data: [u8; BUFFER_SIZE],
    start: usize, // index of the oldest scancode
    len: usize,
}

impl Keyboard {
    const fn new() -> Self {
        Self { buffer: Mutex::new(Buffer { data: [0; BUFFER_SIZE], start: 0, len: 0 }) }
    }

    /// Discards old scancodes. The controller raises no new interrupt while one is left unread.
    pub fn init(&self) {
        let mut status = Port::<u8>::new(STATUS_PORT);
        let mut data = Port::<u8>::new(DATA_PORT);

        // Limited, since the status reads as 0xFF forever if there is no controller
        for _ in 0..32 {
            unsafe {
                if status.read() & 1 == 0 {
                    break;
                }
                data.read();
            }
        }
    }

    /// Adds a scancode, or drops it if the buffer is full.
    fn push(&self, scancode: u8) {
        without_interrupts(|| {
            let mut buffer = self.buffer.lock();
            if buffer.len < BUFFER_SIZE {
                let end = (buffer.start + buffer.len) % BUFFER_SIZE;
                buffer.data[end] = scancode;
                buffer.len += 1;
            }
        });
    }

    /// Removes and returns the oldest scancode.
    pub fn pop(&self) -> Option<u8> {
        // The interrupt handler would deadlock if it interrupted the lock holder
        without_interrupts(|| {
            let mut buffer = self.buffer.lock();
            if buffer.len == 0 {
                return None;
            }
            let scancode = buffer.data[buffer.start];
            buffer.start = (buffer.start + 1) % BUFFER_SIZE;
            buffer.len -= 1;
            Some(scancode)
        })
    }
}

pub extern "x86-interrupt" fn keyboard_handler(_stack_frame: InterruptStackFrame) {
    // Has to be read every time, otherwise the controller sends no further interrupts
    let scancode = unsafe { Port::<u8>::new(DATA_PORT).read() };
    KEYBOARD.push(scancode);
    PICS.lock().end_of_interrupt(1);
}
