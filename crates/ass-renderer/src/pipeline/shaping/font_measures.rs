//! What a font says about all of its glyphs, such as how high it is and where
//! its lines go. A named style of a variable font can have other numbers there.
//! `FreeType` rounds the changes to whole font units.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::tables::os2::{Os2, SelectionFlags};
use read_fonts::tables::variations::DeltaSetIndex;
use read_fonts::types::Tag;
use read_fonts::TableProvider;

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

/// Where a line along the text goes, in font units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LinePlace {
    /// The middle of the line above the baseline.
    pub(super) position: i16,
    pub(super) thickness: i16,
}

/// The first version of the table `OS/2` that can say that its measures are the
/// ones for laying out text.
const LAYOUT_VERSION: u16 = 4;

impl StyledFont {
    fn os2(&self) -> Option<Os2<'_>> {
        self.rules.tables().os2().ok()
    }

    /// The extent that Windows uses for this font.
    pub(super) fn windows_extent(&self) -> Option<Extent> {
        let os2 = self.os2()?;
        let [up, down] = [b"hcla", b"hcld"].map(|tag| self.changes.change(tag));
        let own_down = (os2.us_win_descent() as i16).wrapping_neg();
        Some((
            (os2.us_win_ascent() as i16).wrapping_add(up),
            own_down.wrapping_sub(down),
        ))
    }

    /// The extent that the font has for laying out text.
    pub(super) fn typographic_extent(&self) -> Option<Extent> {
        let os2 = self.os2()?;
        Some(self.changed_extent((os2.s_typo_ascender(), os2.s_typo_descender())))
    }

    /// The extent that `FreeType` takes for that of the font.
    pub(super) fn extent(&self) -> Extent {
        let header = self.rules.tables().hhea();
        let own = header.map_or((0, 0), |header| {
            (header.ascender().to_i16(), header.descender().to_i16())
        });
        let os2 = self.layout_os2(own);
        os2.and_then(|_| self.typographic_extent())
            .unwrap_or_else(|| self.changed_extent(own))
    }

    /// The gap between two lines, from the same table as [`Self::extent`].
    pub(super) fn line_gap(&self) -> i16 {
        let header = self.rules.tables().hhea();
        let (own, gap) = header.map_or(((0, 0), 0), |header| {
            let own = (header.ascender().to_i16(), header.descender().to_i16());
            (own, header.line_gap().to_i16())
        });
        let gap = self
            .layout_os2(own)
            .map_or(gap, |os2| os2.s_typo_line_gap());
        gap.wrapping_add(self.changes.change(b"hlgp"))
    }

    /// The table `OS/2` if its extent counts instead of the `own` one, which is
    /// that of the table `hhea`.
    fn layout_os2(&self, own: Extent) -> Option<Os2<'_>> {
        let is_for_layout = |os2: &Os2<'_>| {
            let is_marked = os2
                .fs_selection()
                .contains(SelectionFlags::USE_TYPO_METRICS);
            os2.version() >= LAYOUT_VERSION && is_marked
        };
        self.os2().filter(|os2| own == (0, 0) || is_for_layout(os2))
    }

    fn changed_extent(&self, (up, down): Extent) -> Extent {
        let changes = [b"hasc", b"hdsc"].map(|tag| self.changes.change(tag));
        (up.wrapping_add(changes[0]), down.wrapping_add(changes[1]))
    }

    /// Where an underline goes.
    pub(super) fn underline(&self) -> Option<LinePlace> {
        let post = self.rules.tables().post().ok()?;
        let own = LinePlace {
            position: post.underline_position().to_i16(),
            thickness: post.underline_thickness().to_i16(),
        };
        Some(self.changed_line(own, [b"undo", b"unds"]))
    }

    /// Where a strikeout goes.
    pub(super) fn strikeout(&self) -> Option<LinePlace> {
        let os2 = self.os2()?;
        let own = LinePlace {
            position: os2.y_strikeout_position(),
            thickness: os2.y_strikeout_size(),
        };
        Some(self.changed_line(own, [b"stro", b"strs"]))
    }

    fn changed_line(&self, own: LinePlace, tags: [&[u8; 4]; 2]) -> LinePlace {
        let [position, thickness] = tags.map(|tag| self.changes.change(tag));
        LinePlace {
            position: own.position.wrapping_add(position),
            thickness: own.thickness.wrapping_add(thickness),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build_with_charset, fvar, with_tables};
    use super::super::test_variations::mvar;
    use super::{Extent, LinePlace, StyledFont};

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
        measure: impl Fn(&StyledFont) -> T,
    ) -> [T; 2] {
        let os2 = [
            (13, 50),
            (14, 300),
            (34, 800),
            (35, -200),
            (36, 70),
            (37, 900),
            (38, 250),
        ];
        let post = [(0, 3), (4, -100), (5, 40)];
        let header = [(0, 1), (2, own.0), (3, own.1), (4, 60), (17, 1)];
        let tables = [
            (*b"OS/2", table(39, &os2)),
            (*b"post", table(16, &post)),
            (*b"hhea", table(18, &header)),
            (*b"fvar", fvar((*b"wght", [100, 400, 900]), &[(256, 550)])),
            mvar([0.0, 1.0, 1.0], changes),
        ];
        let font = with_tables(&build_with_charset(1, &[], &[], Some(0)), &tables);
        [0, 1 << 16].map(|index| measure(&StyledFont::read(font.clone(), index).expect("font")))
    }

    /// 0.3 of 5 units is a bit more than one and a half, and that of -5 units a
    /// bit less than minus one and a half.
    #[test]
    fn lines_change_by_whole_units() {
        let line = |position, thickness| LinePlace {
            position,
            thickness,
        };
        let changes = [(*b"stro", 5), (*b"strs", -5), (*b"undo", -5), (*b"unds", 5)];
        let lines = measured((0, 0), &changes, |font| {
            [font.underline(), font.strikeout()].map(|line| line.expect("line"))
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
            measured(own, &changes, |font| {
                let typographic = font.typographic_extent().expect("extent");
                let windows = font.windows_extent().expect("extent");
                [windows, typographic, font.extent()]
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

    #[test]
    fn the_gap_between_lines_is_from_the_same_table_as_their_height() {
        let changes = [(*b"hlgp", 10)];
        assert_eq!(measured((700, 0), &changes, StyledFont::line_gap), [60, 63]);
        assert_eq!(measured((0, 0), &changes, StyledFont::line_gap), [70, 73]);
    }
}
