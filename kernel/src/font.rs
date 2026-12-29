/// PSF1 (PC Screen Font v1) bitmap font parser.
/// Embeds the font binary at compile time and parses the header to extract glyphs.
/// Reference: https://kbd-project.org/docs/font-formats/font-formats-1.html

const PSF1_FONT_RAW: &[u8] = include_bytes!("../fonts/cp437.psf");

const PSF1_MAGIC0: u8 = 0x36;
const PSF1_MAGIC1: u8 = 0x04;
const PSF1_MODE512: u8 = 0x01;
const PSF1_HEADER_SIZE: usize = 4;

struct Psf1Header {
    #[allow(dead_code)]
    num_glyphs: usize,
    glyph_height: usize,
}

const fn parse_header(data: &[u8]) -> Psf1Header {
    assert!(data.len() >= PSF1_HEADER_SIZE);
    assert!(data[0] == PSF1_MAGIC0);
    assert!(data[1] == PSF1_MAGIC1);

    let mode = data[2];
    let charsize = data[3] as usize;

    // Number of glyphs: 512 if MODE512 bit is set, otherwise 256
    let num_glyphs = if mode & PSF1_MODE512 != 0 { 512 } else { 256 };
    // charsize = bytes per glyph = glyph height in pixels (width is always 8)
    let glyph_height = charsize;

    Psf1Header {
        num_glyphs,
        glyph_height,
    }
}

const HEADER: Psf1Header = parse_header(PSF1_FONT_RAW);

pub const FONT_WIDTH: usize = 8;
pub const FONT_HEIGHT: usize = HEADER.glyph_height;

pub fn glyph(ch: u8) -> &'static [u8; FONT_HEIGHT] {
    let offset = PSF1_HEADER_SIZE + (ch as usize) * FONT_HEIGHT;
    let slice = &PSF1_FONT_RAW[offset..offset + FONT_HEIGHT];
    unsafe { &*(slice.as_ptr() as *const [u8; FONT_HEIGHT]) }
}

pub fn draw_char(
    framebuffer: *mut u8,
    pitch: u64,
    x: usize,
    y: usize,
    ch: u8,
    color: u32,
) {
    let glyph = glyph(ch);
    for row in 0..FONT_HEIGHT {
        for col in 0..FONT_WIDTH {
            if glyph[row] & (0x80 >> col) != 0 {
                let offset = (y + row) * pitch as usize + (x + col) * 4;
                unsafe {
                    framebuffer.add(offset).cast::<u32>().write(color);
                }
            }
        }
    }
}

pub fn draw_str(
    framebuffer: *mut u8,
    pitch: u64,
    x: usize,
    y: usize,
    s: &str,
    color: u32,
) {
    let mut cursor_x = x;
    let mut cursor_y = y;
    for ch in s.bytes() {
        if ch == b'\n' {
            cursor_x = x;
            cursor_y += FONT_HEIGHT;
            continue;
        }
        draw_char(framebuffer, pitch, cursor_x, cursor_y, ch, color);
        cursor_x += FONT_WIDTH;
    }
}
