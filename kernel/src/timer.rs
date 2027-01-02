use core::sync::atomic::{AtomicU64, Ordering};
use x86_64::instructions::{interrupts::without_interrupts, port::Port};
use x86_64::structures::idt::InterruptStackFrame;

use crate::interupts::pic::PICS;

const PIT_FREQUENCY: u32 = 1_193_182;
pub const TICKS_PER_SECOND: u32 = 100;

pub static TIMER: Timer = Timer::new();

/// A timer based on the PIT.
pub struct Timer {
    ticks: AtomicU64,
}

impl Timer {
    const fn new() -> Self {
        Self { ticks: AtomicU64::new(0) }
    }

    /// Programs the PIT to raise IRQ 0 `TICKS_PER_SECOND` times per second.
    pub fn init(&self) {
        let divisor = (PIT_FREQUENCY / TICKS_PER_SECOND) as u16;
        let [low, high] = divisor.to_le_bytes();
        let mut command = Port::<u8>::new(0x43);
        let mut data = Port::<u8>::new(0x40);

        // The two data bytes must not be separated by another access to the PIT
        without_interrupts(|| unsafe {
            command.write(0x34); // channel 0, low then high byte, mode 2
            data.write(low);
            data.write(high);
        });
    }

    fn tick(&self) {
        self.ticks.fetch_add(1, Ordering::Relaxed);
    }

    pub fn ticks(&self) -> u64 {
        self.ticks.load(Ordering::Relaxed)
    }
}

pub extern "x86-interrupt" fn timer_handler(_stack_frame: InterruptStackFrame) {
    TIMER.tick();
    PICS.lock().end_of_interrupt(0);
}
