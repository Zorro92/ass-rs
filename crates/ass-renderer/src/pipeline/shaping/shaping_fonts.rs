//! The fonts that HarfBuzz shapes text with. They keep what was read from the
//! rules of a font, which takes longer than shaping a line of text with it.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};

use fontdb::ID as FontId;
use harfrust::Font;

use super::faces::{FontData, MAX_BYTES};
use super::font_measures::FontChanges;
use super::glyph_measures::MeasureWeights;
use super::open_font::open_font;
use super::style_place::StylePlace;
use crate::utils::LimitedCache;

/// The fonts used last. Each keeps its file, too.
pub(crate) struct ShapingFonts(Mutex<LimitedCache<FontId, Arc<StyledFont>>>);

impl Default for ShapingFonts {
    fn default() -> Self {
        Self(Mutex::new(LimitedCache::new(MAX_BYTES)))
    }
}

impl ShapingFonts {
    /// The bytes that the fonts take.
    pub(crate) fn kept_bytes(&self) -> usize {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.kept_bytes()
    }

    /// Drop the fonts used longest ago, so that this `share` of their memory is
    /// left.
    pub(crate) fn drop_oldest(&self, share: f64) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.drop_oldest(share);
    }

    /// The font `id`, which is the one at `index` in the file `data`, in its
    /// named style if the index has one.
    pub(super) fn get(&self, id: FontId, data: &FontData, index: u32) -> Option<Arc<StyledFont>> {
        let mut fonts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(font) = fonts.get(&id) {
            return Some(Arc::clone(font));
        }
        open_font(data.as_ref().as_ref(), index)?;
        let font = Font::new(Arc::clone(data), index & 0xFFFF)?;
        let font = Arc::new(StyledFont::new(font, index));
        let size = data.as_ref().as_ref().len();
        fonts.store(id, Arc::clone(&font), size);
        fonts.trim();
        Some(font)
    }
}

/// A font in the style of a face.
pub(crate) struct StyledFont {
    /// What HarfBuzz shapes text with.
    pub(super) rules: Font,
    /// The exact place of the style, if it is a named one of the font.
    pub(super) place: Option<StylePlace>,
    /// What the measures of glyphs depend on there.
    pub(super) weights: MeasureWeights,
    /// What the font says about all glyphs has these changes there.
    pub(super) changes: FontChanges,
}

impl StyledFont {
    /// The font at `index` in the file `data`, which also says its named style.
    #[cfg(test)]
    pub(super) fn read(data: Vec<u8>, index: u32) -> Option<Self> {
        Some(Self::new(Font::new(data, index & 0xFFFF)?, index))
    }

    /// `font` in the named style that the `index` of its face has, if any.
    pub(super) fn new(font: Font, index: u32) -> Self {
        let Some(style) = (index >> 16).checked_sub(1) else {
            return Self {
                rules: font,
                place: None,
                weights: MeasureWeights::default(),
                changes: FontChanges::default(),
            };
        };
        let place = StylePlace::of(&font, style);
        let weights = place.as_ref().map(|place| MeasureWeights::of(&font, place));
        let rules = font.instance_builder().named_instance(style).build();
        Self {
            weights: weights.unwrap_or_default(),
            changes: FontChanges::of(&rules, place.as_ref()).unwrap_or_default(),
            place,
            rules,
        }
    }
}
