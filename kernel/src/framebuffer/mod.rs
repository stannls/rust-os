use core::fmt;
use core::ptr;
use limine::request::FramebufferRequest;
use spin::Mutex;

pub mod font;

use font::Font;

#[used]
#[unsafe(link_section = ".requests")]
static FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest::new();

/// The global framebuffer writer used by [`print!`] and [`println!`].
///
/// This is `None` until [`setup_framebuffer`] has been called, so only use it after that.
///
/// This is a spinlock: locking it again while already holding the guard hangs forever. In
/// particular, don't call [`print!`] or [`println!`] while holding it.
pub static WRITER: Mutex<Option<Writer>> = Mutex::new(None);

/// Clears the first framebuffer provided by Limine and sets up [`WRITER`] to draw to it.
///
/// Call this once, early in `kmain`.
///
/// # Panics
///
/// Panics if Limine did not provide a framebuffer, or if it does not use 32 bits per pixel.
pub fn setup_framebuffer() {
    let framebuffer = FRAMEBUFFER_REQUEST
        .get_response()
        .expect("Limine did not respond to the framebuffer request")
        .framebuffers()
        .next()
        .expect("Limine did not provide a framebuffer");
    assert_eq!(framebuffer.bpp(), 32, "unsupported framebuffer pixel size");

    let mut writer = Writer::new(
        framebuffer.addr(),
        framebuffer.pitch(),
        framebuffer.height(),
        framebuffer.width(),
        0x00FFFFFF, // white
        &font::CP437,
    );
    writer.clear();
    *WRITER.lock() = Some(writer);
}

pub struct Writer {
    framebuffer: *mut u8,
    pitch: u64,
    height: u64,
    width: u64,
    x_pos: u64,
    y_pos: u64,
    color: u32,
    font: &'static Font,
}

// SAFETY: the framebuffer stays mapped at the same address on every core, and once
// `WRITER` is set up it is only accessed through this Writer.
unsafe impl Send for Writer {}

impl Writer {
    pub fn new(framebuffer: *mut u8, pitch: u64, height: u64, width: u64, color: u32, font: &'static Font) -> Self {
        Self { framebuffer, pitch, height, width, x_pos: 0, y_pos: 0, color, font }
    }

    /// Clears the screen to black and moves back to the top left corner.
    pub fn clear(&mut self) {
        // SAFETY: the framebuffer is `height * pitch` bytes long.
        unsafe {
            ptr::write_bytes(self.framebuffer, 0, (self.height * self.pitch) as usize);
        }
        self.x_pos = 0;
        self.y_pos = 0;
    }

    pub fn write_byte(&mut self, byte: u8) {
        match byte {
            b'\n' => self.new_line(),
            b'\x08' => self.backspace(),
            byte => {
                if self.x_pos + self.font.width() as u64 > self.width {
                    self.new_line();
                }

                self.draw_char(byte);
                self.x_pos += self.font.width() as u64;
            }
        }
    }

    pub fn write_string(&mut self, s: &str) {
        for byte in s.bytes() {
            match byte {
                // printable ASCII range
                0x20..=0x7e | b'\n' | b'\x08' => self.write_byte(byte),
                // not part of the printable ASCII range
                _ => self.write_byte(0xfe),
            }
        }
    }

    fn new_line(&mut self) {
        let font_height = self.font.height() as u64;
        self.x_pos = 0;
        if self.y_pos + 2 * font_height <= self.height {
            self.y_pos += font_height;
        } else {
            // already on the last line, so move the content instead of the cursor
            self.scroll();
        }
    }

    /// Moves the screen content up by one text line and clears the bottom.
    fn scroll(&mut self) {
        let line_bytes = self.font.height() * self.pitch as usize;
        let total_bytes = (self.height * self.pitch) as usize;
        // Only happens if the screen is smaller than a single line of text.
        let Some(keep) = total_bytes.checked_sub(line_bytes) else {
            return;
        };

        // SAFETY: both ranges lie within the framebuffer, which is `height * pitch` bytes long.
        unsafe {
            ptr::copy(self.framebuffer.add(line_bytes), self.framebuffer, keep);
            ptr::write_bytes(self.framebuffer.add(keep), 0, line_bytes);
        }
    }

    /// Draws a glyph at the current position without moving it.
    fn draw_char(&mut self, ch: u8) {
        let font = self.font;
        for (row, bits) in font.glyph(ch).iter().enumerate() {
            for col in 0..font.width() {
                if bits & (0x80 >> col) != 0 {
                    self.put_pixel(self.x_pos + col as u64, self.y_pos + row as u64, self.color);
                }
            }
        }
    }

    fn put_pixel(&mut self, x: u64, y: u64, color: u32) {
        if x >= self.width || y >= self.height {
            return;
        }
        let offset = (y * self.pitch + x * 4) as usize;
        // SAFETY: x and y are in bounds, and `framebuffer` points to a mapped 32-bpp
        // framebuffer with these dimensions.
        unsafe {
            self.framebuffer.add(offset).cast::<u32>().write_volatile(color);
        }
    }

    /// Move back by one character and erase it
    fn backspace(&mut self) {
        let font_width = self.font.width() as u64;
        let font_height = self.font.height() as u64;

        if self.x_pos == 0 {
            if self.y_pos == 0 {
                return;
            }
            // Continue after the last column of the previous line
            self.y_pos -= font_height;
            self.x_pos = self.width / font_width * font_width;
        }
        self.x_pos -= font_width;

        for y in 0..font_height {
            for x in 0..font_width {
                self.put_pixel(self.x_pos + x, self.y_pos + y, 0);
            }
        }
    }
}

impl fmt::Write for Writer {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.write_string(s);
        Ok(())
    }
}

/// Prints to the framebuffer through [`WRITER`](crate::framebuffer::WRITER).
///
/// Only use this after [`setup_framebuffer`](crate::framebuffer::setup_framebuffer) has been
/// called, and not while holding the lock of `WRITER`.
///
/// # Panics
///
/// Panics if `WRITER` has not been set up yet.
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => ($crate::framebuffer::_print(format_args!($($arg)*)));
}

/// Prints to the framebuffer through [`WRITER`](crate::framebuffer::WRITER), with a newline.
///
/// Only use this after [`setup_framebuffer`](crate::framebuffer::setup_framebuffer) has been
/// called, and not while holding the lock of `WRITER`.
///
/// # Panics
///
/// Panics if `WRITER` has not been set up yet.
#[macro_export]
macro_rules! println {
    () => ($crate::print!("\n"));
    ($($arg:tt)*) => ($crate::print!("{}\n", format_args!($($arg)*)));
}

#[doc(hidden)]
pub fn _print(args: fmt::Arguments) {
    use core::fmt::Write;

    // An interrupt handler that prints would deadlock if it interrupted the lock holder on this core
    x86_64::instructions::interrupts::without_interrupts(|| {
        WRITER.lock().as_mut().unwrap().write_fmt(args).unwrap();
    });
}
