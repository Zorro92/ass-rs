//! The texts that were shaped with a font set.

use std::sync::{Arc, Mutex, PoisonError};

use crate::utils::{LimitedCache, RenderError};

use super::shape_key::{AsShapeKey, KeptShapeKey, ShapeKey};
use super::shaped_run::ShapedRun;

/// The memory that the texts may take.
const MAX_BYTES: usize = 16 << 20;

/// The texts that were shaped with a font set. The backend draws what the
/// pipeline shaped for the layout, and most texts come back in the next frame.
pub(crate) struct ShapedTexts(Mutex<LimitedCache<KeptShapeKey, Arc<ShapedRun>>>);

impl Default for ShapedTexts {
    fn default() -> Self {
        Self(Mutex::new(LimitedCache::new(MAX_BYTES)))
    }
}

impl ShapedTexts {
    /// The bytes that the texts take.
    pub(crate) fn kept_bytes(&self) -> usize {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.kept_bytes()
    }

    /// Drop the texts used longest ago, so that this `share` of their memory is
    /// left.
    pub(crate) fn drop_oldest(&self, share: f64) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.drop_oldest(share);
    }

    /// The text shaped for `key` before, or by `shape` now.
    pub(super) fn get_or_shape(
        &self,
        key: ShapeKey,
        shape: impl FnOnce() -> Result<ShapedRun, RenderError>,
    ) -> Result<Arc<ShapedRun>, RenderError> {
        let texts = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(shaped) = texts().get(&key as &dyn AsShapeKey) {
            return Ok(Arc::clone(shaped));
        }
        let shaped = Arc::new(shape()?);
        let size = size(&key, &shaped);
        let mut texts = texts();
        texts.store(key.into(), shaped.clone(), size);
        texts.trim();
        Ok(shaped)
    }
}

/// The memory that a text takes with its glyphs, in bytes.
fn size(key: &ShapeKey, shaped: &ShapedRun) -> usize {
    let names = key.text.len() + key.family.len();
    let glyphs = size_of_val(shaped.whole.glyphs.as_slice());
    size_of::<KeptShapeKey>() + names + size_of::<ShapedRun>() + glyphs
}

#[cfg(test)]
mod tests {
    use super::super::shape::shape_run;
    use super::super::text_flow::EventText;
    use super::super::ShapeStyle;
    use super::{RenderError, ShapeKey, ShapedRun};
    use crate::pipeline::font_set::FontSet;

    fn shape(text: &str, fonts: &FontSet) -> Result<ShapedRun, RenderError> {
        let (size, style) = (40.0.into(), ShapeStyle::default());
        shape_run(&text.into(), "Arial", size, style, fonts)
    }

    fn key(text: &str) -> ShapeKey<'_> {
        ShapeKey {
            text,
            flow: None,
            family: "Arial",
            size: ([0, 0], false),
            style: ShapeStyle::default(),
        }
    }

    /// How often texts are shaped that are asked for one after the other, each
    /// with a font set.
    fn times_shaped(asked: &[(ShapeKey, &FontSet)]) -> usize {
        let mut count = 0;
        for (key, fonts) in asked {
            let shape = || {
                count += 1;
                shape(key.text, fonts)
            };
            let shaped = fonts.shaped().get_or_shape(*key, shape).expect("shape");
            assert_eq!(shaped.whole.glyphs.len(), key.text.len());
        }
        count
    }

    #[test]
    fn copies_of_a_font_set_share_the_shaped_texts() {
        let (fonts, key) = (FontSet::system(), key("one"));
        let asked = [(key, &fonts), (key, &fonts.clone()), (key, &fonts)];
        assert_eq!(times_shaped(&asked), 1);
    }

    /// They would stay in memory after the last renderer is gone.
    #[test]
    fn the_shaped_texts_are_not_kept_with_the_installed_fonts() {
        let sets = [FontSet::system(), FontSet::system()];
        assert_eq!(
            times_shaped(&sets.each_ref().map(|set| (key("one"), set))),
            2
        );
    }

    #[test]
    fn a_text_is_shaped_again_when_any_part_of_its_key_is_new() {
        let (fonts, key) = (FontSet::system(), key("one"));
        let flow = EventText::new("one".into()).run(0);
        let (size, mut style) = (([0, 1], false), key.style);
        style.italic = true;
        let keys = [
            key,
            ShapeKey { text: "two", ..key },
            ShapeKey {
                family: "one",
                ..key
            },
            ShapeKey { size, ..key },
            ShapeKey { style, ..key },
            ShapeKey {
                flow: Some(&flow),
                ..key
            },
        ];
        let twice = keys.iter().chain(&keys).map(|key| (*key, &fonts));
        assert_eq!(times_shaped(&twice.collect::<Vec<_>>()), keys.len());
    }

    #[test]
    fn a_text_that_cannot_be_shaped_is_tried_again() {
        let fonts = FontSet::system();
        let key = key("a");
        let fail = || Err(RenderError::InvalidDimensions);
        assert!(fonts.shaped().get_or_shape(key, fail).is_err());
        let shape = || shape("a", &fonts);
        assert!(fonts.shaped().get_or_shape(key, shape).is_ok());
    }
}
