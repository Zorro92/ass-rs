//! Character maps chosen the way libass chooses them: a Windows Unicode map
//! when the font has one, else its first Windows map of any kind, which may
//! be a symbol map, a symbol map of a legacy Arabic font, or a map in a
//! legacy East Asian encoding.

use ttf_parser::cmap::Subtable;
use ttf_parser::{Face, GlyphId, PlatformId};

use super::arabic_charset::ArabicCharset;
use super::encodings::legacy_code;

const WINDOWS_SYMBOL: u16 = 0;
const WINDOWS_UNICODE_BMP: u16 = 1;
const WINDOWS_UNICODE_FULL: u16 = 10;

/// How a face maps characters to glyphs.
#[derive(Clone, Copy)]
pub(super) enum Charmap<'a> {
    /// A Unicode map, as rustybuzz reads it.
    Unicode,
    /// A Windows symbol map: a character's own code, or for codes up to
    /// `0xFF` the same code in the `0xF000` page, as rustybuzz reads it.
    Symbol(Subtable<'a>),
    /// The symbol map of a legacy Arabic font, read through libass's tables,
    /// which rustybuzz cannot do.
    Arabic(Subtable<'a>, ArabicCharset),
    /// A Windows map in a legacy encoding, which rustybuzz cannot read.
    Legacy(Subtable<'a>),
}

impl<'a> Charmap<'a> {
    /// The character map of `face`.
    pub(super) fn of(face: &Face<'a>) -> Self {
        let Some(cmap) = face.tables().cmap else {
            return Self::Unicode;
        };
        let windows = || {
            cmap.subtables
                .into_iter()
                .filter(|table| table.platform_id == PlatformId::Windows)
        };
        if windows().any(|table| {
            matches!(
                table.encoding_id,
                WINDOWS_UNICODE_BMP | WINDOWS_UNICODE_FULL
            )
        }) {
            return Self::Unicode;
        }
        match windows().next() {
            Some(table) if table.encoding_id == WINDOWS_SYMBOL => ArabicCharset::of(face)
                .map_or(Self::Symbol(table), |charset| Self::Arabic(table, charset)),
            Some(table) => Self::Legacy(table),
            None => Self::Unicode,
        }
    }

    /// Whether glyphs must be looked up here rather than by rustybuzz.
    pub(super) fn is_legacy(self) -> bool {
        matches!(self, Self::Legacy(_) | Self::Arabic(..))
    }

    /// Whether this is the map of a legacy Arabic font, whose letters must
    /// be joined before their glyphs are looked up.
    pub(super) fn is_arabic(self) -> bool {
        matches!(self, Self::Arabic(..))
    }

    /// The glyph for `ch` in `face`, whose map this is.
    pub(super) fn glyph(self, face: &Face<'_>, ch: char) -> Option<GlyphId> {
        let code = u32::from(ch);
        match self {
            Self::Unicode => face.glyph_index(ch),
            Self::Symbol(table) => table
                .glyph_index(code)
                .or_else(|| (code <= 0xFF).then(|| table.glyph_index(0xF000 + code))?),
            Self::Arabic(table, charset) => table.glyph_index(charset.code(ch)),
            Self::Legacy(table) => table.glyph_index(legacy_code(table.encoding_id, ch)?),
        }
    }
}

/// The glyph for `ch` in `face`, through the map libass would use.
pub(super) fn glyph_index(face: &Face<'_>, ch: char) -> Option<GlyphId> {
    Charmap::of(face).glyph(face, ch)
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build, build_with_charset};
    use super::Charmap;
    use ttf_parser::{Face, GlyphId};

    fn glyph(font: &[u8], ch: char) -> Option<u16> {
        let face = Face::parse(font, 0).expect("font");
        Charmap::of(&face).glyph(&face, ch).map(|GlyphId(id)| id)
    }

    fn is_legacy(font: &[u8]) -> bool {
        Charmap::of(&Face::parse(font, 0).expect("font")).is_legacy()
    }

    #[test]
    fn legacy_maps_are_read_through_their_encoding() {
        let font = build(
            4,
            &[(1, 0, &[(0x41, 1)]), (3, 2, &[(0x97ED, 2), (0x41, 3)])],
            &[],
        );
        assert!(is_legacy(&font));
        assert_eq!(glyph(&font, '麗'), Some(2));
        assert_eq!(glyph(&font, 'A'), Some(3));
        assert_eq!(glyph(&font, 'ש'), None);
    }

    #[test]
    fn a_windows_unicode_map_wins() {
        let font = build(3, &[(3, 2, &[(0x97ED, 2)]), (3, 1, &[(0x41, 1)])], &[]);
        assert!(!is_legacy(&font));
        assert_eq!(glyph(&font, 'A'), Some(1));
        assert_eq!(glyph(&font, '麗'), None);
        let full = build(3, &[(3, 2, &[(0x97ED, 2)]), (3, 10, &[(0x41, 1)])], &[]);
        assert!(!is_legacy(&full));
    }

    #[test]
    fn symbol_maps_use_the_f000_page_for_single_bytes() {
        let font = build(4, &[(3, 0, &[(0xF041, 1), (0x42, 2), (0xF141, 3)])], &[]);
        assert!(!is_legacy(&font));
        assert_eq!(glyph(&font, 'A'), Some(1));
        assert_eq!(glyph(&font, 'B'), Some(2));
        assert_eq!(glyph(&font, 'Ł'), None);
    }

    #[test]
    fn fonts_without_windows_maps_are_unicode() {
        let font = build(2, &[(1, 0, &[(0x41, 1)])], &[]);
        assert!(!is_legacy(&font));
        assert_eq!(glyph(&font, 'A'), None);
        assert!(!is_legacy(&build(2, &[], &[])));
    }

    #[test]
    fn legacy_arabic_symbol_maps_use_the_charset_tables() {
        let map = [(0xF151, 1), (0x41, 2), (0xF042, 3)];
        let font = build_with_charset(4, &[(3, 0, &map)], &[], Some(178));
        let face = Face::parse(&font, 0).expect("font");
        assert!(Charmap::of(&face).is_arabic() && Charmap::of(&face).is_legacy());
        assert_eq!(glyph(&font, 'ج'), Some(1));
        assert_eq!(glyph(&font, 'A'), Some(2));
        assert_eq!(glyph(&font, 'B'), None);
        let plain = build_with_charset(4, &[(3, 0, &map)], &[], Some(0));
        assert!(!Charmap::of(&Face::parse(&plain, 0).expect("font")).is_arabic());
        assert_eq!(glyph(&plain, 'B'), Some(3));
    }
}
