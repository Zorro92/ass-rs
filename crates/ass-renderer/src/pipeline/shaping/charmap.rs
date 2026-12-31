//! Character maps chosen the way libass chooses them. It uses one map of a font:
//! the Windows map of all of Unicode, else the one of its first plane, else the
//! first Windows map of any kind, which may be a symbol map, a symbol map of a
//! legacy Arabic font, or a map in a legacy East Asian encoding. A font without
//! Windows maps has the one that `FreeType` starts with.

use read_fonts::tables::cmap::{CmapSubtable, MapVariant, PlatformId, UvsSubtable};
use read_fonts::types::GlyphId;
use read_fonts::TableProvider;

use super::arabic_charset::ArabicCharset;
use super::double_byte_map::double_byte_glyph;
use super::encodings::legacy_code;

const WINDOWS_SYMBOL: u16 = 0;
const WINDOWS_UNICODE_BMP: u16 = 1;
const WINDOWS_UNICODE_FULL: u16 = 10;
const UNICODE_FULL: u16 = 4;

/// How a face maps characters to glyphs.
#[derive(Clone)]
pub(super) enum Charmap<'a> {
    /// A Unicode map, if the font has one, and the forms of characters that
    /// variation selectors ask for.
    Unicode(Option<CmapSubtable<'a>>, Option<UvsSubtable<'a>>),
    /// A Windows symbol map: a character's own code, or for codes up to
    /// `0xFF` the same code in the `0xF000` page.
    Symbol(CmapSubtable<'a>),
    /// The symbol map of a legacy Arabic font, read through libass's tables.
    Arabic(CmapSubtable<'a>, ArabicCharset),
    /// A Windows map in the legacy encoding with this id.
    Legacy(CmapSubtable<'a>, u16),
}

impl<'a> Charmap<'a> {
    /// The character map of `font`.
    pub(super) fn of(font: &impl TableProvider<'a>) -> Self {
        let Ok(cmap) = font.cmap() else {
            return Self::Unicode(None, None);
        };
        let records = cmap.encoding_records().iter();
        let maps = records.filter_map(|record| {
            let map = record.subtable(cmap.offset_data()).ok()?;
            Some((record.platform_id(), record.encoding_id(), map))
        });
        let windows = maps
            .clone()
            .filter(|(platform, ..)| *platform == PlatformId::Windows)
            .min_by_key(|(_, encoding, _)| match *encoding {
                WINDOWS_UNICODE_FULL => 0,
                WINDOWS_UNICODE_BMP => 1,
                _ => 2,
            });
        match windows {
            Some((_, WINDOWS_SYMBOL, map)) => match ArabicCharset::of(font) {
                Some(charset) => Self::Arabic(map, charset),
                None => Self::Symbol(map),
            },
            Some((_, encoding, map))
                if !matches!(encoding, WINDOWS_UNICODE_BMP | WINDOWS_UNICODE_FULL) =>
            {
                Self::Legacy(map, encoding)
            }
            windows => {
                let is_map = |map: &_| !matches!(map, CmapSubtable::Format14(_));
                let unicode = maps
                    .filter(|(platform, _, map)| *platform == PlatformId::Unicode && is_map(map))
                    .max_by_key(|(_, encoding, _)| *encoding == UNICODE_FULL);
                let forms = cmap.uvs_subtable().map(|(_, forms)| forms);
                Self::Unicode(windows.or(unicode).map(|(.., map)| map), forms)
            }
        }
    }

    /// The glyph for `ch`.
    pub(super) fn glyph(&self, ch: char) -> Option<GlyphId> {
        let code = u32::from(ch);
        match self {
            Self::Unicode(map, _) => find(map.as_ref()?, code),
            Self::Symbol(map) => find(map, code)
                .or_else(|| (code <= 0xFF).then(|| find(map, 0xF000 + code)).flatten()),
            Self::Arabic(map, charset) => find(map, charset.code(ch)),
            Self::Legacy(map, encoding) => find(map, legacy_code(*encoding, ch)?),
        }
    }

    /// The form of `ch` that a variation `selector` after it asks for, if this is
    /// a map that lists such forms.
    pub(super) fn variation(&self, ch: char, selector: char) -> Option<GlyphId> {
        let Self::Unicode(_, Some(forms)) = self else {
            return None;
        };
        match forms.map_variant(ch, selector)? {
            MapVariant::UseDefault => self.glyph(ch),
            MapVariant::Variant(glyph) => Some(glyph),
        }
    }
}

/// The glyph for the character `code` in `map`, unless that is the one for
/// missing characters.
fn find(map: &CmapSubtable<'_>, code: u32) -> Option<GlyphId> {
    let glyph = match map {
        CmapSubtable::Format2(map) => double_byte_glyph(map, code),
        map => map.map_codepoint(code),
    };
    glyph.filter(|glyph| *glyph != GlyphId::NOTDEF)
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build, build_with_charset};
    use super::Charmap;
    use read_fonts::FontRef;

    fn glyph(font: &[u8], ch: char) -> Option<u32> {
        let font = FontRef::new(font).expect("font");
        Charmap::of(&font).glyph(ch).map(|glyph| glyph.to_u32())
    }

    #[test]
    fn legacy_maps_are_read_through_their_encoding() {
        let font = build(
            4,
            &[(1, 0, &[(0x41, 1)]), (3, 2, &[(0x97ED, 2), (0x41, 3)])],
            &[],
        );
        assert_eq!(glyph(&font, '麗'), Some(2));
        assert_eq!(glyph(&font, 'A'), Some(3));
        assert_eq!(glyph(&font, 'ש'), None);
    }

    #[test]
    fn a_windows_unicode_map_wins() {
        let font = build(3, &[(3, 2, &[(0x97ED, 2)]), (3, 1, &[(0x41, 1)])], &[]);
        assert_eq!(glyph(&font, 'A'), Some(1));
        assert_eq!(glyph(&font, '麗'), None);
        let full = build(3, &[(3, 2, &[(0x97ED, 2)]), (3, 10, &[(0x41, 1)])], &[]);
        assert_eq!(glyph(&full, '麗'), None);
    }

    #[test]
    fn one_map_counts() {
        let (bmp, full) = ([(0x41, 1), (0x42, 2)], [(0x41, 3)]);
        for (first, second) in [
            ((3, 1), (3, 10)),
            ((0, 3), (3, 10)),
            ((0, 3), (3, 1)),
            ((0, 4), (3, 1)),
            ((0, 3), (0, 4)),
            ((0, 1), (0, 3)),
        ] {
            let maps = [(first.0, first.1, &bmp[..]), (second.0, second.1, &full)];
            let font = build(4, &maps, &[]);
            assert_eq!(glyph(&font, 'A'), Some(3), "{first:?} {second:?}");
            assert_eq!(glyph(&font, 'B'), None, "{first:?} {second:?}");
        }
        let font = build(4, &[(0, 4, &full), (0, 6, &bmp)], &[]);
        assert_eq!(glyph(&font, 'A'), Some(3));
    }

    #[test]
    fn symbol_maps_use_the_f000_page_for_single_bytes() {
        let font = build(4, &[(3, 0, &[(0xF041, 1), (0x42, 2), (0xF141, 3)])], &[]);
        assert_eq!(glyph(&font, 'A'), Some(1));
        assert_eq!(glyph(&font, 'B'), Some(2));
        assert_eq!(glyph(&font, 'Ł'), None);
    }

    #[test]
    fn fonts_without_windows_maps_are_unicode() {
        let font = build(2, &[(1, 0, &[(0x41, 1)])], &[]);
        assert_eq!(glyph(&font, 'A'), None);
        assert_eq!(glyph(&build(2, &[], &[]), 'A'), None);
    }

    #[test]
    fn legacy_arabic_symbol_maps_use_the_charset_tables() {
        let map = [(0xF151, 1), (0x41, 2), (0xF042, 3)];
        let font = build_with_charset(4, &[(3, 0, &map)], &[], Some(178));
        assert_eq!(glyph(&font, 'ج'), Some(1));
        assert_eq!(glyph(&font, 'A'), Some(2));
        assert_eq!(glyph(&font, 'B'), None);
        let plain = build_with_charset(4, &[(3, 0, &map)], &[], Some(0));
        assert_eq!(glyph(&plain, 'B'), Some(3));
    }
}
