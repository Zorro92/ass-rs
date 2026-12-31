//! What a font says about all of its glyphs, such as how high it is and where
//! its lines go. A named style of a variable font can have other numbers there.
//! `FreeType` rounds the changes to whole font units.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::tables::variations::DeltaSetIndex;
use read_fonts::types::Tag;
use read_fonts::TableProvider;
use ttf_parser::{Face, LineMetrics};

use super::shaping_fonts::StyledFont;
use super::style_place::StylePlace;

/// The changes that a named style makes, each with the tag of what it changes.
#[derive(Default)]
pub(super) struct FontChanges(Vec<(Tag, i16)>);

impl FontChanges {
    /// Those of `font`, which is in the named style at `place` if there is one.
    pub(super) fn of(font: &Font, place: Option<&StylePlace>) -> Option<Self> {
        let table = font.tables().mvar().ok()?;
        let store = table.item_variation_store()?.ok()?;
        let weights = place.map_or_else(Vec::new, |place| place.weights(&store));
        let changes = table.value_records().iter().filter_map(|record| {
            let record = record.ok()?;
            let index = DeltaSetIndex {
                outer: record.delta_set_outer_index(),
                inner: record.delta_set_inner_index(),
            };
            let places = font.normalized_coords();
            let change = store.compute_delta_with_scalars(index, places, &weights)?;
            let change = (change.to_bits() + 0x8000) >> 16;
            Some((record.value_tag(), change as i16))
        });
        Some(Self(changes.collect()))
    }

    fn change(&self, tag: &[u8; 4]) -> i16 {
        let mut changes = self.0.iter();
        let change = changes.find(|(other, _)| *other == Tag::new(tag));
        change.map_or(0, |(_, change)| *change)
    }
}

/// How far a font reaches above and below the baseline. Down is negative.
pub(super) type Extent = (i16, i16);

impl StyledFont {
    /// The extent that Windows uses for this font, which is parsed as `face`.
    pub(super) fn windows_extent(&self, face: &Face<'_>) -> Option<Extent> {
        let os2 = face.tables().os2?;
        let [up, down] = [b"hcla", b"hcld"].map(|tag| self.changes.change(tag));
        Some((
            os2.windows_ascender().wrapping_add(up),
            os2.windows_descender().wrapping_sub(down),
        ))
    }

    /// The extent that the font has for laying out text.
    pub(super) fn typographic_extent(&self, face: &Face<'_>) -> Option<Extent> {
        let os2 = face.tables().os2?;
        let own = (os2.typographic_ascender(), os2.typographic_descender());
        Some(self.changed_extent(own))
    }

    /// The extent that `FreeType` takes for that of the font.
    pub(super) fn extent(&self, face: &Face<'_>) -> Extent {
        let header = face.tables().hhea;
        let own = (header.ascender, header.descender);
        let os2 = face.tables().os2;
        let os2 = os2.filter(|os2| os2.use_typographic_metrics() || own == (0, 0));
        os2.and_then(|_| self.typographic_extent(face))
            .unwrap_or_else(|| self.changed_extent(own))
    }

    fn changed_extent(&self, (up, down): Extent) -> Extent {
        let changes = [b"hasc", b"hdsc"].map(|tag| self.changes.change(tag));
        (up.wrapping_add(changes[0]), down.wrapping_add(changes[1]))
    }

    /// Where an underline goes.
    pub(super) fn underline(&self, face: &Face<'_>) -> Option<LineMetrics> {
        let own = face.tables().post?.underline_metrics;
        Some(self.changed_line(own, [b"undo", b"unds"]))
    }

    /// Where a strikeout goes.
    pub(super) fn strikeout(&self, face: &Face<'_>) -> Option<LineMetrics> {
        let own = face.tables().os2?.strikeout_metrics();
        Some(self.changed_line(own, [b"stro", b"strs"]))
    }

    fn changed_line(&self, own: LineMetrics, tags: [&[u8; 4]; 2]) -> LineMetrics {
        let [position, thickness] = tags.map(|tag| self.changes.change(tag));
        LineMetrics {
            position: own.position.wrapping_add(position),
            thickness: own.thickness.wrapping_add(thickness),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::instances::parse_face;
    use super::super::test_font::{build_with_charset, fvar, with_tables};
    use super::super::test_variations::mvar;
    use super::{Extent, StyledFont};
    use ttf_parser::{Face, LineMetrics};

    /// The words of a table that has these numbers `(word, number)`.
    fn table(words: usize, numbers: &[(usize, i16)]) -> Vec<u8> {
        let mut table = vec![0; 2 * words];
        for (word, number) in numbers {
            table[2 * word..2 * word + 2].copy_from_slice(&number.to_be_bytes());
        }
        table
    }

    /// What `measure` finds in a font, and in its style at 0.3 of the way to one
    /// with these `changes`. The extent of its header is `own`.
    fn measured<T>(
        own: Extent,
        changes: &[([u8; 4], i16)],
        measure: impl Fn(&StyledFont, &Face<'_>) -> T,
    ) -> [T; 2] {
        let os2 = [
            (13, 50),
            (14, 300),
            (34, 800),
            (35, -200),
            (37, 900),
            (38, 250),
        ];
        let post = [(0, 3), (4, -100), (5, 40)];
        let header = [(0, 1), (2, own.0), (3, own.1), (17, 1)];
        let tables = [
            (*b"OS/2", table(39, &os2)),
            (*b"post", table(16, &post)),
            (*b"hhea", table(18, &header)),
            (*b"fvar", fvar((*b"wght", [100, 400, 900]), &[(256, 550)])),
            mvar([0.0, 1.0, 1.0], changes),
        ];
        let font = with_tables(&build_with_charset(1, &[], &[], Some(0)), &tables);
        [0, 1 << 16].map(|index| {
            let styled = StyledFont::read(font.clone(), index).expect("font");
            measure(&styled, &parse_face(&font, index).expect("face"))
        })
    }

    /// 0.3 of 5 units is a bit more than one and a half, and that of -5 units a
    /// bit less than minus one and a half.
    #[test]
    fn lines_change_by_whole_units() {
        let line = |position, thickness| LineMetrics {
            position,
            thickness,
        };
        let changes = [(*b"stro", 5), (*b"strs", -5), (*b"undo", -5), (*b"unds", 5)];
        let lines = measured((0, 0), &changes, |font, face| {
            [font.underline(face), font.strikeout(face)].map(|line| line.expect("line"))
        });
        assert_eq!(lines[0], [line(-100, 40), line(300, 50)]);
        assert_eq!(lines[1], [line(-102, 42), line(302, 48)]);
    }

    #[test]
    fn fonts_get_higher_with_their_style() {
        let changes = [
            (*b"hasc", 10),
            (*b"hcla", 20),
            (*b"hcld", 40),
            (*b"hdsc", 30),
        ];
        let extents = |own| {
            measured(own, &changes, |font, face| {
                let typographic = font.typographic_extent(face).expect("extent");
                let windows = font.windows_extent(face).expect("extent");
                [windows, typographic, font.extent(face)]
            })
        };
        let of_font = [(900, -250), (800, -200)];
        let of_style = [(906, -262), (803, -191)];
        assert_eq!(
            extents((700, 0)),
            [
                [of_font[0], of_font[1], (700, 0)],
                [of_style[0], of_style[1], (703, 9)]
            ]
        );
        assert_eq!(
            extents((0, 0)),
            [
                [of_font[0], of_font[1], of_font[1]],
                [of_style[0], of_style[1], of_style[1]]
            ]
        );
    }
}
