use pc_keyboard::{DecodedKey, PS2Keyboard, ScancodeSet1, layouts::Us104Key};
use spin::Mutex;
use x86_64::instructions::interrupts;

use crate::{keyboard::KEYBOARD, print, println};

pub static CONSOLE: Console = Console::new();

/// Combines the keyboard and the screen into a line based terminal.
pub struct Console {
    // Remembers pressed modifier keys and incomplete scancodes
    decoder: Mutex<PS2Keyboard<Us104Key, ScancodeSet1>>,
}

impl Console {
    const fn new() -> Self {
        Self {
            decoder: Mutex::new(PS2Keyboard::new(ScancodeSet1::new(), Us104Key, pc_keyboard::HandleControl::Ignore)),
        }
    }

    /// Waits for a line of ASCII text and echoes it while it is typed.
    ///
    /// Returns the number of bytes written to `buf`, including the final newline. Characters that
    /// don't fit are ignored.
    ///
    /// Interrupts are enabled afterwards. Don't call this from an interrupt handler.
    ///
    /// # Panics
    ///
    /// Panics if `buf` is empty.
    pub fn read_line(&self, buf: &mut [u8]) -> usize {
        assert!(!buf.is_empty(), "no space for the newline");
        let mut len = 0;

        loop {
            match self.read_char() {
                '\n' => {
                    println!();
                    buf[len] = b'\n';
                    return len + 1;
                }
                '\x08' if len > 0 => {
                    len -= 1;
                    print!("\x08");
                }
                // The last byte is reserved for the newline
                c @ ' '..='~' if len < buf.len() - 1 => {
                    buf[len] = c as u8;
                    len += 1;
                    print!("{c}");
                }
                _ => {}
            }
        }
    }

     /// Waits for a key press that produces a character.
    fn read_char(&self) -> char {
        loop {
            interrupts::disable();
            let Some(scancode) = KEYBOARD.pop() else {
                interrupts::enable_and_hlt();
                continue;
            };
            interrupts::enable();

            if let Some(c) = self.decode(scancode) {
                return c;
            }
        }
    }

    fn decode(&self, scancode: u8) -> Option<char> {
        let mut decoder = self.decoder.lock();
        let event = decoder.add_byte(scancode).ok()??;
        match decoder.process_keyevent(event)? {
            DecodedKey::Unicode(c) => Some(c),
            DecodedKey::RawKey(_) => None,
        }
    }
}
