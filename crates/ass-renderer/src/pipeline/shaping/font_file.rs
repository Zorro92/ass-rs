//! Font files that come with a video or a script.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use fontdb::Database as FontDatabase;
use ttf_parser::fonts_in_collection;

/// Bytes of a font collection before the places of its fonts, and of a place.
const COLLECTION_HEADER: usize = 12;
const COLLECTION_ENTRY: usize = 4;

/// Add the fonts in `file` to `database`, or none if it is not a font file.
pub(crate) fn add_font_file(database: &mut FontDatabase, file: Vec<u8>) {
    let count = fonts_in_collection(&file).map_or(1, |count| count as usize);
    if count > 1 && COLLECTION_HEADER + count.saturating_mul(COLLECTION_ENTRY) > file.len() {
        return;
    }
    database.load_font_data(file);
}

#[cfg(test)]
mod tests {
    use super::{add_font_file, FontDatabase};

    #[test]
    fn a_collection_with_an_impossible_count_is_left_out() {
        let mut database = FontDatabase::new();
        let file = [&b"ttcf"[..], &[0, 1, 0, 0], &[0xFF; 4], &[0; 64]].concat();
        add_font_file(&mut database, file);
        assert!(database.is_empty());
    }
}
