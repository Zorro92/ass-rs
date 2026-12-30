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
use crate::utils::LimitedCache;

/// The fonts used last. Each keeps its file, too.
pub(crate) struct ShapingFonts(Mutex<LimitedCache<FontId, Font>>);

impl Default for ShapingFonts {
    fn default() -> Self {
        Self(Mutex::new(LimitedCache::new(MAX_BYTES)))
    }
}

impl ShapingFonts {
    /// The font `id`, which is the one at `index` in the file `data`, in its
    /// named style if the index has one.
    pub(super) fn get(&self, id: FontId, data: &FontData, index: u32) -> Option<Arc<Font>> {
        let mut fonts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(font) = fonts.get(&id) {
            return Some(font);
        }
        let font = Font::new(Arc::clone(data), index & 0xFFFF)?;
        let font = Arc::new(in_style(font, index));
        let size = data.as_ref().as_ref().len();
        fonts.store(id, Arc::clone(&font), size);
        Some(font)
    }
}

/// `font` in the named style that the `index` of its face has, if any.
pub(super) fn in_style(font: Font, index: u32) -> Font {
    match (index >> 16).checked_sub(1) {
        Some(style) => font.instance_builder().named_instance(style).build(),
        None => font,
    }
}
