//! Font face data loading, shared by shaping and outline rendering.

#[cfg(feature = "nostd")]
use alloc::{string::ToString, sync::Arc};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::charmap::glyph_index;
use super::instances::parse_face;
use crate::utils::RenderError;
use fontdb::{Database as FontDatabase, ID as FontId};

/// A face's font data, kept alive so faces can be parsed from it.
#[derive(Clone)]
pub(super) struct LoadedFace {
    /// The face's id in the font database.
    pub(super) id: FontId,
    data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    index: u32,
}

impl LoadedFace {
    /// Load the data of face `id`. File sources are read once per thread.
    pub(super) fn load(db: &FontDatabase, id: FontId) -> Result<Self, RenderError> {
        let (source, index) = db
            .face_source(id)
            .ok_or_else(|| RenderError::FontError("Failed to load font data".to_string()))?;
        let data = match source {
            fontdb::Source::Binary(data) | fontdb::Source::SharedFile(_, data) => data,
            fontdb::Source::File(path) => {
                #[cfg(not(feature = "nostd"))]
                {
                    cached_font_file(&path)?
                }
                #[cfg(feature = "nostd")]
                {
                    let _ = path;
                    return Err(RenderError::FontError(
                        "File reading not supported in no_std mode".into(),
                    ));
                }
            }
        };
        Ok(Self { id, data, index })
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

    /// Parse the face for shaping.
    pub(super) fn shaper(&self) -> Result<rustybuzz::Face<'_>, RenderError> {
        self.ttf().map(rustybuzz::Face::from_face)
    }
}

/// Read a font file once and cache its bytes (per thread), so repeated shaping of
/// the same font does not re-read it from disk on every call.
#[cfg(not(feature = "nostd"))]
fn cached_font_file(
    path: &std::path::Path,
) -> Result<Arc<dyn AsRef<[u8]> + Send + Sync>, RenderError> {
    use ahash::AHashMap;
    use std::cell::RefCell;
    use std::path::PathBuf;

    thread_local! {
        static CACHE: RefCell<AHashMap<PathBuf, Arc<Vec<u8>>>> = RefCell::new(AHashMap::new());
    }

    CACHE.with(|cache| {
        let cached = cache.borrow().get(path).cloned();
        let data = if let Some(data) = cached {
            data
        } else {
            let bytes = std::fs::read(path)
                .map_err(|e| RenderError::FontError(format!("Failed to read font file: {e}")))?;
            let data = Arc::new(bytes);
            cache.borrow_mut().insert(path.to_path_buf(), data.clone());
            data
        };
        let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = data;
        Ok(shared)
    })
}
