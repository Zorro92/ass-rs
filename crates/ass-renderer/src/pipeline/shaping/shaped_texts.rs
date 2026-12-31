//! The texts that were shaped with a font set.

use std::sync::{Arc, Mutex, PoisonError};

use crate::cache::KeptBytes;
use crate::utils::{LimitedCache, RenderError};

use super::shaped_run::ShapedRun;
use super::{GlyphSizeKey, ShapeStyle, ShapedGlyph, TextFlow};

/// The memory that the texts may take.
const MAX_BYTES: usize = 16 << 20;

/// Everything the glyphs of a text depend on besides the fonts.
#[derive(PartialEq, Eq, Hash)]
pub(super) struct ShapeKey {
    pub(super) text: String,
    /// The place of the text in its event.
    pub(super) flow: Option<TextFlow>,
    pub(super) family: String,
    pub(super) size: GlyphSizeKey,
    pub(super) style: ShapeStyle,
}

impl ShapeKey {
    /// The memory that the text takes with its `glyphs`, in bytes.
    fn size(&self, glyphs: &[ShapedGlyph]) -> usize {
        let names = self.text.len() + self.family.len();
        size_of::<Self>() + names + size_of::<ShapedRun>() + size_of_val(glyphs)
    }
}

/// The texts that were shaped with a font set. The backend draws what the
/// pipeline shaped for the layout, and most texts come back in the next frame.
pub(crate) struct ShapedTexts(Mutex<LimitedCache<ShapeKey, ShapedRun>>);

impl Default for ShapedTexts {
    fn default() -> Self {
        Self(Mutex::new(LimitedCache::new(MAX_BYTES)))
    }
}

impl ShapedTexts {
    /// The bytes that the texts take.
    pub(crate) fn kept_bytes(&self) -> KeptBytes {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.kept_bytes()
    }

    /// Drop the texts that were not used since the last time.
    pub(crate) fn drop_unused(&self) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.drop_unused();
    }

    /// The text shaped for `key` before, or by `shape` now.
    pub(super) fn get_or_shape(
        &self,
        key: ShapeKey,
        shape: impl FnOnce() -> Result<ShapedRun, RenderError>,
    ) -> Result<Arc<ShapedRun>, RenderError> {
        let texts = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(shaped) = texts().get(&key) {
            return Ok(shaped.clone());
        }
        let shaped = Arc::new(shape()?);
        let size = key.size(&shaped.whole.glyphs);
        texts().store(key, shaped.clone(), size);
        Ok(shaped)
    }
}

#[cfg(test)]
mod tests {
    use super::super::shape::shape_run;
    use super::{RenderError, ShapeKey, ShapeStyle, ShapedRun};
    use crate::pipeline::font_set::FontSet;

    fn shape(text: &str, fonts: &FontSet) -> Result<ShapedRun, RenderError> {
        let (size, style) = (40.0.into(), ShapeStyle::default());
        shape_run(&text.into(), "Arial", size, style, fonts)
    }

    /// How often a text is shaped that is asked for once in each of `sets`.
    fn times_shaped(sets: &[&FontSet]) -> usize {
        let mut count = 0;
        for fonts in sets {
            let key = ShapeKey {
                text: "one".to_string(),
                flow: None,
                family: "Arial".to_string(),
                size: ([0, 0], false),
                style: ShapeStyle::default(),
            };
            let shape_one = || {
                count += 1;
                shape("one", fonts)
            };
            let shaped = fonts.shaped().get_or_shape(key, shape_one).expect("shape");
            assert_eq!(shaped.whole.glyphs.len(), 3);
        }
        count
    }

    #[test]
    fn copies_of_a_font_set_share_the_shaped_texts() {
        let fonts = FontSet::system();
        assert_eq!(times_shaped(&[&fonts, &fonts.clone(), &fonts]), 1);
    }

    /// They would stay in memory after the last renderer is gone.
    #[test]
    fn the_shaped_texts_are_not_kept_with_the_installed_fonts() {
        assert_eq!(times_shaped(&[&FontSet::system(), &FontSet::system()]), 2);
    }

    #[test]
    fn a_text_that_cannot_be_shaped_is_tried_again() {
        let fonts = FontSet::system();
        let key = || ShapeKey {
            text: String::new(),
            flow: None,
            family: String::new(),
            size: ([0, 0], false),
            style: ShapeStyle::default(),
        };
        let fail = || Err(RenderError::InvalidDimensions);
        assert!(fonts.shaped().get_or_shape(key(), fail).is_err());
        let shape = || shape("a", &fonts);
        assert!(fonts.shaped().get_or_shape(key(), shape).is_ok());
    }
}
