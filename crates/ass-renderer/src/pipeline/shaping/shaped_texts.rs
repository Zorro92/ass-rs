//! The texts that were shaped with a font set.

use std::sync::{Arc, Mutex, PoisonError};

use smallvec::SmallVec;

use crate::utils::{LimitedCache, RenderError};

use super::shape_key::{AsShapeKey, KeptShapeKey, ShapeKey};
use super::shaped_run::ShapedRun;
use super::unscaled_run::UnscaledRun;
use super::{GlyphSize, GlyphSizeKey};

/// The memory that the texts may take.
const MAX_BYTES: usize = 16 << 20;

/// How many sizes a text is kept at. One that is in several sizes at once, like
/// its border or its copies, is scaled again for the others.
const MAX_SIZES: usize = 4;

/// The texts that were shaped with a font set. The backend draws what the
/// pipeline shaped for the layout, and most texts come back in the next frame,
/// even if in another size.
pub(crate) struct ShapedTexts(Mutex<LimitedCache<KeptShapeKey, KeptText>>);

/// A text that was shaped, and what came of that at the sizes used last.
struct KeptText {
    run: UnscaledRun,
    sizes: SmallVec<[(GlyphSizeKey, Arc<ShapedRun>); 1]>,
}

impl KeptText {
    /// The text at `size`.
    fn at(&mut self, size: GlyphSize) -> Arc<ShapedRun> {
        let key = size.key();
        if let Some((_, run)) = self.sizes.iter().rev().find(|(size, _)| *size == key) {
            return Arc::clone(run);
        }
        if self.sizes.len() == MAX_SIZES {
            self.sizes.remove(0);
        }
        let run = Arc::new(self.run.at(size));
        self.sizes.push((key, Arc::clone(&run)));
        run
    }

    /// The memory that the text takes, in bytes. Its glyphs are as many at every
    /// size.
    fn bytes(&self) -> usize {
        let size = self.sizes.first().map_or(0, |(_, run)| run.bytes());
        self.run.bytes() + self.sizes.len() * size
    }
}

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

    /// The text for `key` at `size`, which was shaped before or is now by `shape`.
    pub(super) fn get_or_shape(
        &self,
        key: ShapeKey,
        size: GlyphSize,
        shape: impl FnOnce() -> Result<UnscaledRun, RenderError>,
    ) -> Result<Arc<ShapedRun>, RenderError> {
        let texts = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let key_bytes = size_of::<KeptShapeKey>() + key.text.len() + key.family.len();
        let mut run = None;
        let grow = |text: &mut KeptText| {
            run = Some(text.at(size));
            key_bytes + text.bytes()
        };
        texts().get_growing(&key as &dyn AsShapeKey, grow);
        if let Some(run) = run {
            return Ok(run);
        }
        let mut text = KeptText {
            run: shape()?,
            sizes: SmallVec::new(),
        };
        let run = text.at(size);
        let bytes = key_bytes + text.bytes();
        let mut texts = texts();
        texts.store(key.into(), text, bytes);
        texts.trim();
        Ok(run)
    }
}

#[cfg(test)]
mod tests {
    use super::super::shape::shape_run;
    use super::super::text_flow::EventText;
    use super::super::ShapeStyle;
    use super::{GlyphSize, RenderError, ShapeKey, UnscaledRun, MAX_SIZES};
    use crate::pipeline::font_set::FontSet;

    fn shape(text: &str, fonts: &FontSet) -> Result<UnscaledRun, RenderError> {
        shape_run(&text.into(), "Arial", false, ShapeStyle::default(), fonts)
    }

    fn key(text: &str) -> ShapeKey<'_> {
        ShapeKey {
            text,
            flow: None,
            family: "Arial",
            is_of_font: false,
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
            let shaped = fonts
                .shaped()
                .get_or_shape(*key, 40.0.into(), shape)
                .expect("shape");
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
        let mut style = key.style;
        style.italic = true;
        let keys = [
            key,
            ShapeKey { text: "two", ..key },
            ShapeKey {
                family: "one",
                ..key
            },
            ShapeKey {
                is_of_font: true,
                ..key
            },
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
        assert!(fonts.shaped().get_or_shape(key, 40.0.into(), fail).is_err());
        let shape = || shape("a", &fonts);
        assert!(fonts.shaped().get_or_shape(key, 40.0.into(), shape).is_ok());
    }

    /// Every size comes back as from a text that is shaped for it alone, before
    /// and after it is dropped.
    #[test]
    fn a_text_is_shaped_once_for_all_sizes() {
        let (fonts, key) = (FontSet::system(), key("one"));
        let sizes: Vec<GlyphSize> = (0..=MAX_SIZES as u8)
            .map(|step| GlyphSize::scaled(40.0, (1.0 + f64::from(step) / 7.0, 0.9)))
            .collect();
        let mut count = 0;
        let mut most = 0;
        for size in sizes.iter().chain(&sizes) {
            let shape = || {
                count += 1;
                shape(key.text, &fonts)
            };
            let kept = fonts.shaped().get_or_shape(key, *size, shape).expect("run");
            let fresh =
                super::super::shape_text_with_style(key.text, key.family, *size, key.style, &fonts);
            assert_eq!(
                format!("{:?}", Ok::<_, RenderError>(&kept.whole)),
                format!("{fresh:?}")
            );
            most = most.max(fonts.shaped().kept_bytes());
        }
        assert_eq!(count, 1);
        assert_eq!(fonts.shaped().kept_bytes(), most);
    }

    #[test]
    fn a_text_takes_more_memory_with_every_size_it_is_kept_at() {
        let (fonts, key) = (FontSet::system(), key("one"));
        let bytes = [40.0, 41.0, 42.0, 43.0, 44.0, 45.0].map(|size| {
            let shape = || shape(key.text, &fonts);
            let run = fonts.shaped().get_or_shape(key, size.into(), shape);
            assert!(run.is_ok());
            fonts.shaped().kept_bytes()
        });
        let steps: Vec<_> = bytes.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(steps[0] > 3 * size_of::<super::super::ShapedGlyph>());
        assert_eq!(steps[..3], [steps[0]; 3]);
        assert_eq!(steps[3..], [0, 0]);
    }
}
