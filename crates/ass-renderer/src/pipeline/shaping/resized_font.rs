//! The tables of fonts whose em has another size than their file says, without a
//! copy of the file.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use core::ops::Range;

use skrifa::font::Blob;
use skrifa::Tag;

use super::faces::{FontData, LoadedFace};
use super::open_font::open_font;

/// What finds the tables of a font.
pub(super) type FontTables = Arc<dyn Fn(Tag) -> Option<Blob> + Send + Sync>;

/// Where the table `head` says how many units the em has.
const UNITS_PER_EM: Range<usize> = 18..20;

/// A table in a font file.
struct Table {
    file: FontData,
    range: Range<usize>,
}

impl AsRef<[u8]> for Table {
    fn as_ref(&self) -> &[u8] {
        let file = self.file.as_ref().as_ref();
        file.get(self.range.clone()).unwrap_or_default()
    }
}

/// The tables of `face` with an em of `units`.
pub(super) fn with_em(face: &LoadedFace, units: u16) -> Option<FontTables> {
    let (file, index) = face.file();
    let font = open_font(file.as_ref().as_ref(), index)?;
    let mut head = font.table_data(Tag::new(b"head"))?.as_bytes().to_vec();
    head.get_mut(UNITS_PER_EM)?
        .copy_from_slice(&units.to_be_bytes());
    let head = Blob::from(head);
    let records = font.table_directory().table_records().iter();
    let tables: Vec<(Tag, Range<usize>)> = records
        .map(|table| {
            let start = table.offset() as usize;
            let end = start.saturating_add(table.length() as usize);
            (table.tag(), start..end)
        })
        .collect();
    let file = Arc::clone(file);
    Some(Arc::new(move |tag: Tag| {
        if tag == Tag::new(b"head") {
            return Some(head.clone());
        }
        let (_, range) = tables.iter().find(|(name, _)| *name == tag)?;
        let table = Table {
            file: Arc::clone(&file),
            range: range.clone(),
        };
        Some(Blob::Shared(Arc::new(table)))
    }))
}

#[cfg(test)]
mod tests {
    use super::super::faces::LoadedFace;
    use super::super::test_font::{build, Name};
    use super::with_em;
    use crate::pipeline::font_set::FontSet;
    use skrifa::font::Font;

    #[test]
    fn only_the_em_changes() {
        let names: &[Name<'_>] = &[(1, 0, 1, b"Font"), (1, 0, 6, b"Font")];
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(build(3, &[], names));
        let id = fonts.faces().next().expect("face").id;
        let face = LoadedFace::load(&FontSet::new(fonts), id).expect("load");
        let tables = with_em(&face, 1007).expect("tables");
        let font = Font::new(tables, 0).expect("font");
        assert_eq!((font.units_per_em(), font.num_glyphs()), (1007, 3));
        let metrics = font.glyph_metrics().scaled_f32(1007.0);
        assert_eq!(metrics.h_advance(1u32.into()), 200.0);
    }
}
