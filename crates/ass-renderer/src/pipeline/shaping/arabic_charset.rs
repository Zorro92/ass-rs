//! Legacy Arabic symbol fonts: which charset a font names, and the code of
//! a character in its symbol map, as libass reads them.

use read_fonts::TableProvider;

use super::arabic_pua::{SIMPLIFIED, TRADITIONAL};

/// Offset of `fsSelection` in the OS/2 table.
const FS_SELECTION: usize = 62;

/// A legacy Arabic charset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArabicCharset {
    /// Simplified Arabic, charset 178.
    Simplified,
    /// Traditional Arabic, charset 179.
    Traditional,
}

impl ArabicCharset {
    /// The charset `font` names in the high byte of its OS/2 `fsSelection`,
    /// where libass reads it, if it is one of the two Arabic ones.
    pub(super) fn of<'a>(font: &impl TableProvider<'a>) -> Option<Self> {
        let os2 = font.os2().ok()?;
        match os2.offset_data().as_bytes().get(FS_SELECTION)? {
            178 => Some(Self::Simplified),
            179 => Some(Self::Traditional),
            _ => None,
        }
    }

    /// The code of `ch` in a font of this charset: the listed code, else the
    /// character's own code, as libass does.
    pub(super) fn code(self, ch: char) -> u32 {
        let table = match self {
            Self::Simplified => SIMPLIFIED,
            Self::Traditional => TRADITIONAL,
        };
        u16::try_from(ch)
            .ok()
            .and_then(|key| row(table, 2, key))
            .and_then(|row| row.get(1))
            .map_or(u32::from(ch), |&code| u32::from(code))
    }
}

/// The row of `table`, a flat list of `stride`-wide rows sorted by their
/// first entry, whose first entry is `key`.
pub(super) fn row(table: &[u16], stride: usize, key: u16) -> Option<&[u16]> {
    let (mut low, mut high) = (0, table.len() / stride);
    while low < high {
        let middle = (low + high) / 2;
        let row = table.get(middle * stride..(middle + 1) * stride)?;
        match row.first()?.cmp(&key) {
            core::cmp::Ordering::Less => low = middle + 1,
            core::cmp::Ordering::Greater => high = middle,
            core::cmp::Ordering::Equal => return Some(row),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::arabic_pua::{SIMPLIFIED, TRADITIONAL};
    use super::super::test_font::build_with_charset;
    use super::{row, ArabicCharset};
    use read_fonts::FontRef;

    fn charset(byte: Option<u8>) -> Option<ArabicCharset> {
        let font = build_with_charset(1, &[(3, 0, &[])], &[], byte);
        ArabicCharset::of(&FontRef::new(&font).expect("font"))
    }

    #[test]
    fn the_charset_is_read_from_the_os2_table() {
        assert_eq!(charset(Some(178)), Some(ArabicCharset::Simplified));
        assert_eq!(charset(Some(179)), Some(ArabicCharset::Traditional));
        assert_eq!(charset(Some(177)), None);
        assert_eq!(charset(Some(180)), None);
        assert_eq!(charset(None), None);
    }

    #[test]
    fn characters_map_to_the_listed_codes() {
        let simplified = ArabicCharset::Simplified;
        let traditional = ArabicCharset::Traditional;
        assert_eq!(simplified.code('ج'), 0xF151);
        assert_eq!(simplified.code('\u{FE9F}'), 0xF14F);
        assert_eq!(simplified.code(' '), 0xF120);
        assert_eq!(simplified.code('\u{FEFC}'), 0xF1BC);
        assert_eq!(traditional.code('ج'), 0xF258);
        assert_eq!(traditional.code('\u{FC9C}'), 0xF280);
        assert_eq!(simplified.code('A'), 0x41);
        assert_eq!(simplified.code('😀'), 0x1F600);
    }

    #[test]
    fn tables_are_sorted_pairs() {
        for table in [SIMPLIFIED, TRADITIONAL] {
            assert_eq!(table.len() % 2, 0);
            let keys: Vec<u16> = table.iter().step_by(2).copied().collect();
            assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
        }
        assert_eq!(SIMPLIFIED.len(), 480);
        assert_eq!(TRADITIONAL.len(), 570);
    }

    #[test]
    fn rows_are_found_by_their_first_entry() {
        let table = [1, 10, 11, 3, 30, 31, 5, 50, 51];
        assert_eq!(row(&table, 3, 1), Some(&[1, 10, 11][..]));
        assert_eq!(row(&table, 3, 3), Some(&[3, 30, 31][..]));
        assert_eq!(row(&table, 3, 5), Some(&[5, 50, 51][..]));
        for missing in [0, 2, 4, 6] {
            assert_eq!(row(&table, 3, missing), None);
        }
        assert_eq!(row(&[], 2, 0), None);
    }
}
