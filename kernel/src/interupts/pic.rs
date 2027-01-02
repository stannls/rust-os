use spin::Mutex;
use x86_64::instructions::{interrupts::without_interrupts, port::Port};

pub const OFFSET: u8 = 32;
const EOI: u8 = 0x20;

pub static PICS: Mutex<Pics> = Mutex::new(Pics {
    primary: Pic::new(0x20),
    secondary: Pic::new(0xA0),
});

struct Pic {
    command: Port<u8>,
    data: Port<u8>,
}

pub struct Pics {
    primary: Pic,
    secondary: Pic,
}

impl Pic {
    const fn new(base: u16) -> Self {
        Self { command: Port::new(base), data: Port::new(base + 1) }
    }

    /// `wiring` is ICW3: how this PIC is connected to the other one.
    unsafe fn init(&mut self, offset: u8, wiring: u8) {
        unsafe {
            self.command.write(0x11); // start init, expect ICW4
            io_wait();
            self.data.write(offset);
            io_wait();
            self.data.write(wiring); 
            io_wait();
            self.data.write(1); 
            io_wait();
            self.data.write(0xFF); 
        }
    }
}

/// Gives old, slow devices about 1 µs to process the last port write.
fn io_wait() {
    // Port 0x80 is only used for POST codes, so writing to it has no effect
    unsafe { Port::<u8>::new(0x80).write(0) };
}

impl Pics {
    pub fn init(&mut self) {
        unsafe {
            self.primary.init(OFFSET, 1 << 2); // secondary is on IRQ 2
            self.secondary.init(OFFSET + 8, 2);
        }
    }

    pub fn set_masked(&mut self, irq: u8, masked: bool) {
        assert!(irq < 16);
        let pic = if irq < 8 { &mut self.primary } else { &mut self.secondary };
        let bit = 1 << (irq % 8);
        unsafe {
            let old = pic.data.read();
            pic.data.write(if masked { old | bit } else { old & !bit });
        }
    }

    pub fn end_of_interrupt(&mut self, irq: u8) {
        unsafe {
            if irq >= 8 {
                self.secondary.command.write(EOI);
            }
            self.primary.command.write(EOI);
        }
    }
}
