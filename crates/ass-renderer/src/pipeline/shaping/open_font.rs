//! Opening the fonts of a font file, to look at their tables.

use core::ops::RangeInclusive;

use read_fonts::{FontRef, TableProvider};

use super::instances::{instance_of, is_instance};

/// How many units the em of a font may have.
const UNITS_PER_EM: RangeInclusive<u16> = 16..=16384;

/// The font that `index` stands for in the file `data`, or `None` if it lacks
/// what every font needs. An index with a named style gives the same font as one
/// without, but only if the font has that style.
pub(super) fn open_font(data: &[u8], index: u32) -> Option<FontRef<'_>> {
    let font = FontRef::from_index(data, index & 0xFFFF).ok()?;
    let has_style = !is_instance(index) || instance_of(&font, index).is_some();
    (has_style && is_complete(&font)).then_some(font)
}

fn is_complete(font: &FontRef<'_>) -> bool {
    let has_em = |units| UNITS_PER_EM.contains(&units);
    font.head().is_ok_and(|head| has_em(head.units_per_em()))
        && font.hhea().is_ok()
        && font.maxp().is_ok_and(|maxp| maxp.num_glyphs() > 0)
}

/// Whether `font` has TrueType outlines.
pub(super) fn has_truetype_outlines<'a>(font: &impl TableProvider<'a>) -> bool {
    font.loca(None).is_ok() && font.glyf().is_ok()
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build, build_variable, with_tables};
    use super::open_font;

    #[test]
    fn a_font_needs_glyphs_and_an_em() {
        let font = build(1, &[], &[]);
        assert!(open_font(&font, 0).is_some());
        assert!(open_font(&font, 1).is_none());
        assert!(open_font(&build(0, &[], &[]), 0).is_none());
        assert!(open_font(b"not a font", 0).is_none());
        for (units, is_font) in [(15_u16, false), (16, true), (16384, true), (16385, false)] {
            let mut head = vec![0; 54];
            head[18..20].copy_from_slice(&units.to_be_bytes());
            let font = with_tables(&font, &[(*b"head", head)]);
            assert_eq!(open_font(&font, 0).is_some(), is_font, "{units}");
        }
    }

    #[test]
    fn a_named_style_has_to_be_in_the_font() {
        let styles = [(256, 200), (257, 700)];
        let font = build_variable(&[], (*b"wght", [100, 400, 900]), &styles);
        let is_there = |index| open_font(&font, index).is_some();
        assert!(is_there(0) && is_there(0x1_0000) && is_there(0x2_0000));
        assert!(!is_there(0x3_0000));
    }
}
