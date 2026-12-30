//! How large glyphs are drawn, and the way there from the size they are
//! shaped at.

/// The size that libass shapes text and loads the outlines of glyphs at.
pub(super) const SHAPING_SIZE: i64 = 256;

/// About how large most fonts are drawn at a font size of 0.
const SIZE_OF_ZERO: f64 = 36.0;

/// A [`GlyphSize`] as part of a cache key.
pub(crate) type GlyphSizeKey = ([u64; 2], bool);

/// How large glyphs are in pixels, as ASS gives font sizes: from the font's
/// ascender to its descender. `\fscx` and `\fscy` make it differ across and
/// down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphSize {
    /// The size that widths go by.
    pub across: f64,
    /// The size that heights go by.
    pub down: f64,
    /// Whether the font size is 0. The font says how large the glyphs are then,
    /// and the numbers above are only close to that.
    of_font: bool,
}

impl From<f32> for GlyphSize {
    /// Glyphs with the proportions that their font gives them.
    fn from(size: f32) -> Self {
        let size = f64::from(size);
        Self {
            across: size,
            down: size,
            of_font: false,
        }
    }
}

impl GlyphSize {
    /// Glyphs of a font `size` in pixels with an `\fscx` and `\fscy` of these
    /// percentages.
    pub(crate) fn scaled(size: f64, (scale_x, scale_y): (f64, f64)) -> Self {
        let of_font = size == 0.0;
        let size = if of_font { SIZE_OF_ZERO } else { size };
        Self {
            across: scale_x / 100.0 * size,
            down: scale_y / 100.0 * size,
            of_font,
        }
    }

    /// Whether the font size is 0.
    pub(super) fn is_of_font(self) -> bool {
        self.of_font
    }

    /// The size for a font that is `height` units high. At a font size of 0,
    /// one of its units is a 64th of a pixel.
    pub(super) fn for_height(self, height: f32) -> Self {
        if !self.of_font {
            return self;
        }
        let size = f64::from(height) / 64.0;
        let sized = |length: f64| length / SIZE_OF_ZERO * size;
        Self {
            across: sized(self.across),
            down: sized(self.down),
            of_font: true,
        }
    }

    /// The width and height in pixels of a 64th of a pixel at the shaping
    /// size.
    pub(super) fn units(self) -> (f64, f64) {
        let unit = |size: f64| size / (SHAPING_SIZE * 64) as f64;
        (unit(self.across), unit(self.down))
    }

    /// A `length` across, in 64ths at the shaping size, in pixels. Like all
    /// of libass's layout it is a whole number of 64ths.
    pub(super) fn x(self, length: i64) -> f32 {
        at_size(length, self.across)
    }

    /// The same for a `length` down.
    pub(super) fn y(self, length: i64) -> f32 {
        at_size(length, self.down)
    }

    /// The size as part of a cache key.
    pub(crate) fn key(self) -> GlyphSizeKey {
        let size = [self.across, self.down].map(f64::to_bits);
        (size, self.of_font)
    }
}

/// A `length` in 64ths at the shaping size in pixels at `size`.
fn at_size(length: i64, size: f64) -> f32 {
    let steps = length as f64 * (size / SHAPING_SIZE as f64);
    (steps.round_ties_even() / 64.0) as f32
}

#[cfg(test)]
mod tests {
    use super::GlyphSize;

    #[test]
    fn each_axis_is_rounded_at_its_own_size() {
        let size = GlyphSize::scaled(60.0, (100.0, 250.0));
        assert_eq!((size.across, size.down), (60.0, 150.0));
        assert_eq!(size.x(5 * 64), 75.0 / 64.0);
        assert_eq!(size.y(5 * 64), 188.0 / 64.0, "187.5 rounds to even");
        assert_eq!(size.x(-6 * 64), -90.0 / 64.0);
        assert_eq!(size.units(), (60.0 / 16_384.0, 150.0 / 16_384.0));
    }

    #[test]
    fn fonts_say_how_large_a_size_of_zero_is() {
        let zero = GlyphSize::scaled(0.0, (100.0, 250.0));
        let size = zero.for_height(1280.0);
        assert_eq!((size.across, size.down), (20.0, 50.0));
        let other = GlyphSize::scaled(10.0, (100.0, 250.0));
        assert_eq!(other.for_height(1280.0), other);
        let nominal = GlyphSize::scaled(zero.across, (100.0, 250.0));
        assert_ne!(zero.key(), nominal.key());
    }
}
