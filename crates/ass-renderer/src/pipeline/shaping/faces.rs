//! Font face data loading, shared by shaping and outline rendering.

#[cfg(feature = "nostd")]
use alloc::string::ToString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use super::charmap::Charmap;
use super::open_font::open_font;
use super::shaping_fonts::StyledFont;
use crate::pipeline::font_set::FontSet;
use crate::utils::{LimitedCache, RenderError};
use fontdb::ID as FontId;

/// The memory that font files may take. One with Chinese, Japanese and Korean
/// has 20 MB and more.
pub(super) const MAX_BYTES: usize = 128 << 20;

/// The contents of a font file.
pub(super) type FontData = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// A face's font data, kept alive so faces can be parsed from it.
#[derive(Clone)]
pub(super) struct LoadedFace {
    /// The face's id in the font database.
    pub(super) id: FontId,
    data: FontData,
    index: u32,
}

impl LoadedFace {
    /// Load the data of face `id` of `fonts`.
    pub(super) fn load(fonts: &FontSet, id: FontId) -> Result<Self, RenderError> {
        let (source, index) = fonts
            .database()
            .face_source(id)
            .ok_or_else(|| RenderError::FontError("Failed to load font data".to_string()))?;
        let data = match source {
            fontdb::Source::Binary(data) | fontdb::Source::SharedFile(_, data) => data,
            fontdb::Source::File(path) => fonts.files().read(path)?,
        };
        Ok(Self { id, data, index })
    }

    /// The font file and the index of the face in it.
    #[cfg(feature = "hinting")]
    pub(super) fn file(&self) -> (&FontData, u32) {
        (&self.data, self.index)
    }

    /// Whether the face has a glyph for `ch`.
    pub(super) fn has(&self, ch: char) -> bool {
        open_font(self.data.as_ref().as_ref(), self.index)
            .is_some_and(|font| Charmap::of(&font).glyph(ch).is_some())
    }

    /// What HarfBuzz shapes text with in this face of `fonts`.
    pub(super) fn shaping_font(&self, fonts: &FontSet) -> Result<Arc<StyledFont>, RenderError> {
        fonts
            .shaping_fonts()
            .get(self.id, &self.data, self.index)
            .ok_or_else(|| RenderError::FontError("Failed to parse font".to_string()))
    }
}

/// The installed font files that text was drawn with last, so that a file is
/// not read again for every text.
pub(crate) struct FontFiles(Mutex<LimitedCache<PathBuf, Arc<Vec<u8>>>>);

impl Default for FontFiles {
    fn default() -> Self {
        Self(Mutex::new(LimitedCache::new(MAX_BYTES)))
    }
}

impl FontFiles {
    /// The bytes that the files take.
    pub(crate) fn kept_bytes(&self) -> usize {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.kept_bytes()
    }

    /// Drop the files used longest ago, so that this `share` of their memory is
    /// left.
    pub(crate) fn drop_oldest(&self, share: f64) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.drop_oldest(share);
    }

    fn read(&self, path: PathBuf) -> Result<Arc<Vec<u8>>, RenderError> {
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(data) = files.get(&path) {
            return Ok(Arc::clone(data));
        }
        let data = std::fs::read(&path)
            .map_err(|e| RenderError::FontError(format!("Failed to read font file: {e}")))?;
        let (size, data) = (data.len(), Arc::new(data));
        files.store(path, Arc::clone(&data), size);
        files.trim();
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, FontFiles};

    #[test]
    fn a_font_file_is_read_once() {
        let name = format!("ass-font-files-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, "font").expect("write");
        let files = FontFiles::default();
        let first = files.read(path.clone()).expect("read");
        std::fs::remove_file(&path).expect("remove");
        assert!(Arc::ptr_eq(
            &first,
            &files.read(path.clone()).expect("kept")
        ));
        assert!(FontFiles::default().read(path).is_err());
    }
}
