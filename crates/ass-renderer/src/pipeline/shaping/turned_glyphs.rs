//! Which glyphs of `@` fonts are turned, and so advance by their height. libass
//! settles that when it first needs a glyph and remembers it, so it depends on the
//! character that the glyph was asked for then, even in an earlier line.

#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};

use ahash::AHashMap;
use fontdb::ID as FontId;
use harfrust::GlyphId;

/// What a font is asked for by: its family, weight and slant.
type Font = (String, u16, bool);

/// A glyph of a face that text in a font is drawn with, and whether that is in font
/// units.
type FaceGlyph = (FontId, bool, GlyphId);

/// The glyphs of each `@` font that were needed so far.
#[derive(Default)]
pub(crate) struct TurnedGlyphs(Mutex<AHashMap<Font, Arc<Turns>>>);

impl TurnedGlyphs {
    /// Those of `font`.
    pub(super) fn of(&self, font: Font) -> Arc<Turns> {
        let mut fonts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(fonts.entry(font).or_default())
    }
}

/// Whether each of the glyphs of a font that were needed so far is turned.
#[derive(Default)]
pub(super) struct Turns(Mutex<AHashMap<FaceGlyph, bool>>);

impl Turns {
    /// Whether `glyph` is turned: if it wasn't needed before, `now`.
    pub(super) fn settle(&self, glyph: FaceGlyph, now: bool) -> bool {
        let mut glyphs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *glyphs.entry(glyph).or_insert(now)
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build, Name};
    use super::super::{shape_text, shape_text_with_style, ShapeStyle};
    use crate::pipeline::font_set::FontSet;

    const NAMES: [Name<'_>; 2] = [(1, 0, 1, b"Font"), (1, 0, 6, b"Font")];

    /// A font with one glyph for an A and a Japanese letter.
    fn fonts() -> FontSet {
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(build(2, &[(3, 1, &[(0x41, 1), (0x30A2, 1)])], &NAMES));
        FontSet::new(fonts)
    }

    fn width(fonts: &FontSet, family: &str, text: &str) -> f32 {
        let shaped = shape_text(text, family, 256.0, fonts).expect("shape");
        shaped.width
    }

    #[test]
    fn a_glyph_stays_as_it_was_first_asked_for() {
        let upright = width(&fonts(), "Font", "A");
        let first = fonts();
        assert_eq!(width(&first, "@Font", "A"), upright);
        assert_eq!(width(&first, "@Font", "ア"), upright);
        let second = fonts();
        let turned = width(&second, "@Font", "ア");
        assert_ne!(turned, upright);
        assert_eq!(width(&second, "@Font", "A"), turned);
        assert_eq!(width(&second, "Font", "A"), upright);
    }

    /// Another font can be the same one in bold.
    #[test]
    fn each_font_has_its_own_glyphs() {
        let fonts = fonts();
        let shape = |weight, text| {
            let style = ShapeStyle {
                weight,
                ..ShapeStyle::default()
            };
            let shaped = shape_text_with_style(text, "@Font", 256.0, style, &fonts);
            shaped.expect("shape").width
        };
        let turned = shape(400, "ア");
        assert_ne!(shape(700, "A"), turned);
        assert_eq!(shape(400, "A"), turned);
    }
}
