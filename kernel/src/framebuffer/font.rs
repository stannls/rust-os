//! PSF1 (PC Screen Font v1) bitmap font parser.
//! Reference: https://kbd-project.org/docs/font-formats/font-formats-1.html

const PSF1_MAGIC0: u8 = 0x36;
const PSF1_MAGIC1: u8 = 0x04;
const PSF1_MODE512: u8 = 0x01;
const PSF1_HEADER_SIZE: usize = 4;

/// Embedded at compile time, so an invalid font file is a build error.
pub static CP437: Font = Font::from_psf1(include_bytes!("../../fonts/cp437.psf"));

/// A bitmap font. It only provides glyph data, drawing is up to the caller.
pub struct Font {
    glyphs: &'static [u8],
    height: usize,
}

impl Font {
    /// PSF1 glyphs are always 8 pixels wide.
    pub const WIDTH: usize = 8;

    /// Panics if `data` is not a complete PSF1 font.
    pub const fn from_psf1(data: &'static [u8]) -> Self {
        assert!(data.len() >= PSF1_HEADER_SIZE);
        assert!(data[0] == PSF1_MAGIC0);
        assert!(data[1] == PSF1_MAGIC1);

        // Number of glyphs: 512 if MODE512 bit is set, otherwise 256
        let num_glyphs = if data[2] & PSF1_MODE512 != 0 { 512 } else { 256 };
        // charsize = bytes per glyph = glyph height in pixels (one byte per row)
        let height = data[3] as usize;
        assert!(height > 0);

        let (_, glyphs) = data.split_at(PSF1_HEADER_SIZE);
        assert!(glyphs.len() >= num_glyphs * height);

        Self { glyphs, height }
    }

    pub const fn width(&self) -> usize {
        Self::WIDTH
    }

    pub const fn height(&self) -> usize {
        self.height
    }

    /// Rows of the glyph from top to bottom, the leftmost pixel is the highest bit.
    pub fn glyph(&self, ch: u8) -> &'static [u8] {
        let offset = ch as usize * self.height;
        &self.glyphs[offset..offset + self.height]
    }
}
