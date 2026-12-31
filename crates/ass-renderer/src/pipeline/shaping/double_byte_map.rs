//! Character maps of format 2, which are for encodings such as Shift-JIS: a
//! character has one byte or two, and the first says which.

use read_fonts::tables::cmap::{Cmap2, SubHeader};
use read_fonts::types::{FixedSize, GlyphId};

/// The bytes of `map` before the records that say which glyphs the second bytes
/// have.
const HEADER: usize = 6 + 256 * 2;

/// The glyph for the character `code` in `map`.
pub(super) fn double_byte_glyph(map: &Cmap2<'_>, code: u32) -> Option<GlyphId> {
    let [first, last] = u16::try_from(code).ok()?.to_be_bytes();
    let is_single = first == 0;
    let lead = if is_single { last } else { first };
    let record = usize::from(map.sub_header_keys().get(usize::from(lead))?.get() / 8);
    if is_single != (record == 0) {
        return None;
    }
    let data = map.offset_data();
    let end = HEADER + (record + 1) * SubHeader::RAW_BYTE_LEN;
    let found: &SubHeader = data.read_ref_at(end - SubHeader::RAW_BYTE_LEN).ok()?;
    let place = u16::from(last).checked_sub(found.first_code())?;
    if place >= found.entry_count() {
        return None;
    }
    let glyphs = end - u16::RAW_BYTE_LEN + usize::from(found.id_range_offset());
    let glyph: u16 = data.read_at(glyphs + 2 * usize::from(place)).ok()?;
    let change = found.id_delta();
    (glyph != 0).then(|| glyph.wrapping_add_signed(change).into())
}

#[cfg(all(test, feature = "legacy-encodings"))]
mod tests {
    use super::super::charmap::Charmap;
    use super::super::test_font::{build, with_tables};
    use read_fonts::FontRef;

    /// A map in Shift-JIS. The byte 0x41 has glyph 2. Of the bytes after 0x97,
    /// 0x40 and 0x42 have the glyphs 5 and 6, which are written as 2 and 3.
    fn table() -> Vec<u8> {
        let mut lead_bytes = [0_u16; 256];
        lead_bytes[0x97] = 8;
        let single = [0x41, 1, 0, 10];
        let double = [0x40, 3, 3, 4];
        let glyphs = [2, 2, 0, 3];
        let header = [0, 1, 3, 2, 0, 12, 2, 0, 0].into_iter();
        let words = header.chain(lead_bytes).chain(single).chain(double);
        words.chain(glyphs).flat_map(u16::to_be_bytes).collect()
    }

    #[test]
    fn characters_have_one_byte_or_two() {
        let font = with_tables(&build(7, &[], &[]), &[(*b"cmap", table())]);
        let font = FontRef::new(&font).expect("font");
        let charmap = Charmap::of(&font);
        let glyph = |ch| charmap.glyph(ch).map(|glyph| glyph.to_u32());
        assert_eq!(['A', 'B'].map(glyph), [Some(2), None]);
        assert_eq!(['諭', '輸', '唯'].map(glyph), [Some(5), None, Some(6)]);
    }

    /// Here 0x97 is a character by itself, and so is 0x40.
    #[test]
    fn the_second_byte_alone_is_no_character() {
        let mut table = table();
        let first = 12 + 6 + 2 * 0x97;
        table[first..first + 2].copy_from_slice(&[0, 0]);
        let single = 12 + 6 + 512;
        table[single..single + 4].copy_from_slice(&[0, 0x40, 0, 3]);
        let font = with_tables(&build(7, &[], &[]), &[(*b"cmap", table)]);
        let font = FontRef::new(&font).expect("font");
        assert_eq!(Charmap::of(&font).glyph('諭'), None);
    }
}
