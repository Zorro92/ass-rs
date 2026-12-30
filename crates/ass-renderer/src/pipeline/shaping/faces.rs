//! Font face data loading, shared by shaping and outline rendering.

#[cfg(feature = "nostd")]
use alloc::string::ToString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::charmap::glyph_index;
use super::instances::{parse_face, set_instance};
use super::shaping_tables::{Shapers, ShapingTables};
use crate::pipeline::font_set::FontSet;
use crate::utils::{LimitedCache, RenderError};
use fontdb::ID as FontId;

/// The memory that font files may take. One with Chinese, Japanese and Korean
/// has 20 MB and more.
const MAX_BYTES: usize = 128 << 20;

/// A face's font data, kept alive so faces can be parsed from it.
#[derive(Clone)]
pub(super) struct LoadedFace {
    /// The face's id in the font database.
    pub(super) id: FontId,
    data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    index: u32,
    /// What rustybuzz gets in place of its tables.
    made: OnceLock<Arc<ShapingTables>>,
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
        Ok(Self {
            id,
            data,
            index,
            made: OnceLock::new(),
        })
    }

    /// The font file and the index of the face in it.
    #[cfg(feature = "auto-hinting")]
    pub(super) fn file(&self) -> (&[u8], u32) {
        (self.data.as_ref().as_ref(), self.index)
    }

    /// Parse the face for tables and outlines.
    pub(super) fn ttf(&self) -> Result<ttf_parser::Face<'_>, RenderError> {
        parse_face(self.data.as_ref().as_ref(), self.index)
            .ok_or_else(|| RenderError::FontError("Failed to parse font".to_string()))
    }

    /// Whether the face has a glyph for `ch`.
    pub(super) fn has(&self, ch: char) -> bool {
        self.ttf()
            .is_ok_and(|face| glyph_index(&face, ch).is_some())
    }

    /// What to shape text with in this face of `fonts`, which is parsed as `ttf`.
    pub(super) fn shapers<'a>(
        &'a self,
        fonts: &FontSet,
        ttf: &ttf_parser::Face<'a>,
    ) -> Shapers<'a> {
        let made = self
            .made
            .get_or_init(|| fonts.made_tables().of(self.id, ttf));
        made.shapers(ttf, |made| set_instance(made, ttf, self.index))
    }
}

/// The installed font files that text was drawn with last, so that a file is
/// not read again for every text.
pub(crate) struct FontFiles(Mutex<LimitedCache<PathBuf, Vec<u8>>>);

impl Default for FontFiles {
    fn default() -> Self {
        Self(Mutex::new(LimitedCache::new(MAX_BYTES)))
    }
}

impl FontFiles {
    fn read(&self, path: PathBuf) -> Result<Arc<Vec<u8>>, RenderError> {
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(data) = files.get(&path) {
            return Ok(data);
        }
        let data = std::fs::read(&path)
            .map_err(|e| RenderError::FontError(format!("Failed to read font file: {e}")))?;
        let (size, data) = (data.len(), Arc::new(data));
        files.store(path, Arc::clone(&data), size);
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
