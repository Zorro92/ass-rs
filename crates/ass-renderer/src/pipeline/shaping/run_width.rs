//! The layout of a shaped run in its line: its glyph advances and letter
//! spacing.

use tiny_skia::Point;

use super::{ShapedGlyph, ShapedText};

impl ShapedText {
    /// Width with `spacing` after every character, the last one included, as
    /// libass lays out `\fsp`. The glyphs of one cluster (a letter and its
    /// marks) stay together. A drawing has no glyphs and gets no spacing.
    #[must_use]
    pub fn spaced_width(&self, spacing: f32) -> f32 {
        let clusters = self.glyphs.chunk_by(|a, b| a.cluster == b.cluster).count();
        self.width + spacing * clusters as f32
    }

    /// The leftmost start and the rightmost end of a letter with `spacing`
    /// after each, from the start of the run. For libass, a letter starts where
    /// its first glyph is drawn: a mark in right-to-left text.
    pub(crate) fn letter_span(&self, spacing: f32) -> Option<(f32, f32)> {
        let letters = self.glyphs.chunk_by(|a, b| a.cluster == b.cluster);
        let spans = letters.enumerate().map(|(index, letter)| {
            let start = letter[0].x_position + spacing * index as f32;
            let advances = letter.iter().map(|glyph| glyph.x_advance + glyph.room);
            (start, start + advances.sum::<f32>() + spacing)
        });
        spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// Let the letter that starts at the byte `start` of the text take as much
    /// room as its outline covers if its advance and `spacing` are less, and
    /// move what follows along. Like libass, leave the text alone when a
    /// character starts there that is part of another letter.
    pub fn make_room_for_letter(&mut self, start: usize, spacing: f32) {
        let in_letter = |glyph: &ShapedGlyph| usize::try_from(glyph.cluster) == Ok(start);
        let Some(first) = self.glyphs.iter().position(in_letter) else {
            return;
        };
        let last = self.glyphs.iter().rposition(in_letter).unwrap_or(first);
        let letter = &self.glyphs[first..=last];
        let advance: f32 = letter.iter().map(|glyph| glyph.x_advance).sum();
        let covered = letter[0].ink.map_or(0.0, |(_, right)| right);
        let room = covered - advance - spacing;
        if room > 0.0 {
            self.glyphs[last].room = room;
            for glyph in &mut self.glyphs[last + 1..] {
                glyph.x_position += room;
            }
            self.width += room;
        }
    }

    /// The glyphs with their x positions once `spacing` is put between the
    /// characters (the glyphs of a cluster stay together).
    pub fn spaced_glyphs(&self, spacing: f32) -> impl Iterator<Item = (&ShapedGlyph, f32)> {
        self.glyphs
            .chunk_by(|a, b| a.cluster == b.cluster)
            .enumerate()
            .flat_map(move |(index, cluster)| {
                let shift = spacing * index as f32;
                cluster
                    .iter()
                    .map(move |glyph| (glyph, glyph.x_position + shift))
            })
    }

    /// The glyphs with the places of their origins, from the start of the run
    /// on the baseline, once `spacing` is put between the characters and the
    /// baseline climbs by this much for every pixel to the right. That
    /// baseline lies `line` pixels below the first one of the event.
    ///
    /// As in libass (`apply_baseline_shear`), the baseline climbs with the
    /// advances of the glyphs, not with the letter spacing. What it has climbed
    /// is cut to a whole 64th of a pixel, and so is every place, counted from
    /// the first baseline of the event.
    pub(crate) fn pens(
        &self,
        spacing: f32,
        climb: f64,
        line: f64,
    ) -> impl Iterator<Item = (&ShapedGlyph, Point)> {
        let steps = |pixels: f32| f64::from(pixels) * 64.0;
        let line = line * 64.0;
        self.spaced_glyphs(spacing)
            .scan(0.0, move |climbed: &mut f64, (glyph, x)| {
                let way = *climbed + climb * steps(glyph.x_offset);
                let y = (line + steps(glyph.y_position) + way).trunc() - line;
                *climbed = climbed_over(glyph.x_advance, *climbed, climb);
                Some((glyph, Point::from_xy(x, (y / 64.0) as f32)))
            })
    }

    /// How many pixels a baseline has climbed at the end of the run that is up
    /// by the pixels `climbed` at its start and climbs like that of
    /// [`Self::pens`]. A drawing has no glyphs and counts as one.
    pub(crate) fn climbed(&self, climbed: f64, climb: f64) -> f64 {
        let advances = self.glyphs.iter().map(|glyph| glyph.x_advance);
        let drawing = self.glyphs.is_empty().then_some(self.width);
        let end = advances
            .chain(drawing)
            .fold(climbed * 64.0, |climbed, advance| {
                climbed_over(advance, climbed, climb)
            });
        end / 64.0
    }
}

/// The width that a karaoke sweep goes over, added up piece by piece in the
/// order of the text: from its first letter to the end of its last one.
///
/// libass puts the letter spacing after every character here, even one that is
/// part of the letter before it, such as an accent. Of the last letter it only
/// counts the first glyph, without the room after it.
#[derive(Default)]
pub(crate) struct SungWidth {
    /// The advances of the pieces so far and the characters in them.
    end: (f32, usize),
    /// The number of the character that the first letter starts with.
    first: Option<usize>,
    pub(crate) pixels: f64,
}

impl SungWidth {
    /// Go on over the next piece, the `shaped` form of `text`. A drawing has no
    /// glyphs and is a run of its own.
    pub(crate) fn add(&mut self, text: &str, shaped: &ShapedText, spacing: f32) {
        if shaped.glyphs.is_empty() {
            self.pixels += f64::from(shaped.width);
            return;
        }
        let (advances, characters) = self.end;
        let start = |letter: &[ShapedGlyph]| {
            let before = text.char_indices().map(|(start, _)| start);
            characters
                + before
                    .take_while(|&at| at < letter[0].cluster as usize)
                    .count()
        };
        let letters = || shaped.glyphs.chunk_by(|a, b| a.cluster == b.cluster);
        let first = letters().min_by_key(|letter| letter[0].cluster);
        let last = letters().max_by_key(|letter| letter[0].cluster);
        if let Some((first, last)) = first.zip(last) {
            let first = *self.first.get_or_insert(start(first));
            let glyphs = last.iter().map(|glyph| glyph.x_advance + glyph.room);
            let others = glyphs.sum::<f32>() - last[0].x_advance;
            let spaces = f64::from(spacing) * (start(last) - first) as f64;
            self.pixels = f64::from(advances + shaped.width - others) + spaces;
        }
        self.end = (advances + shaped.width, characters + text.chars().count());
    }
}

/// Where a baseline that climbs by `climb` for every pixel to the right is after
/// an `advance`, in whole 64ths of a pixel, if it is at `climbed` before it.
fn climbed_over(advance: f32, climbed: f64, climb: f64) -> f64 {
    (climbed + climb * f64::from(advance) * 64.0).trunc()
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build_with_boxes, Name};
    use crate::pipeline::font_set::FontSet;
    use crate::pipeline::shaping::{shape_text, ShapedText, SungWidth};

    #[test]
    fn a_sheared_baseline_does_not_climb_with_the_spacing() {
        let shaped = shape_text("HHH", "Arial", 40.0, &FontSet::system()).expect("shape");
        let climb = |spacing| -> Vec<f32> {
            let pens = shaped.pens(spacing, 0.5, 0.0);
            pens.map(|(_, pen)| pen.y).collect()
        };
        let advance = shaped.glyphs[0].x_advance;
        let steps = climb(0.0);
        assert_eq!(steps[0], 0.0);
        assert!((steps[2] - advance).abs() <= 2.0 / 64.0);
        assert!(steps.iter().all(|step| (step * 64.0).fract() == 0.0));
        assert_eq!(climb(10.0), steps);
    }

    /// Places are cut towards the first baseline of the event, so above it
    /// they are cut the other way.
    #[test]
    fn places_are_cut_from_the_first_baseline() {
        let shaped = shape_text("HH", "Arial", 40.0, &FontSet::system()).expect("shape");
        let advance = f64::from(shaped.glyphs[0].x_advance) * 64.0;
        let climb = -10.5 / advance;
        let second = |line: f64| {
            let (_, pen) = shaped.pens(0.0, climb, line).nth(1).expect("a letter");
            pen.y * 64.0
        };
        assert_eq!([second(0.0), second(30.0)], [-10.0, -10.0], "after a cut");

        let mut moved = shaped.clone();
        moved.glyphs[0].x_offset = shaped.glyphs[0].x_advance;
        let first = |line: f64| {
            let (_, pen) = moved.pens(0.0, climb, line).next().expect("a letter");
            pen.y * 64.0
        };
        assert_eq!([first(0.0), first(30.0)], [-10.0, -11.0]);
    }

    /// Letters 51 pixels wide with ink over 50 of them.
    fn letters(text: &str) -> ShapedText {
        let map = [(0x628, 1), (0x64E, 2), (0x41, 1)];
        let boxes = [[0; 4], [0, 0, 200, 400], [0, 0, 100, 50]];
        let names: [Name<'_>; 2] = [(1, 0, 1, b"Marks"), (1, 0, 6, b"Marks")];
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(build_with_boxes(3, &[(3, 1, &map)], &names, None, &boxes));
        shape_text(text, "Marks", 256.0, &FontSet::new(fonts)).expect("shape")
    }

    /// The width of a sweep over these pieces.
    fn sung(pieces: &[&str], spacing: f32) -> f64 {
        let mut width = SungWidth::default();
        for piece in pieces {
            width.add(piece, &letters(piece), spacing);
        }
        width.pixels
    }

    /// The mark is centred on its letter, and its glyph comes first.
    #[test]
    fn a_letter_starts_at_its_first_glyph() {
        let span = |text, spacing| letters(text).letter_span(spacing);
        assert_eq!(span("AA", 0.0), Some((0.0, 102.0)));
        assert_eq!(span("AA", 7.0), Some((0.0, 116.0)));
        assert_eq!(span("ببَ", 0.0), Some((12.5, 102.0)));
        assert_eq!(span("بَب", 0.0), Some((0.0, 114.5)));
        assert_eq!(span("", 0.0), None);
    }

    #[test]
    fn a_sweep_ends_with_the_first_glyph_of_the_last_letter() {
        let sung = |text, spacing| sung(&[text], spacing);
        assert_eq!(sung("AAA", 7.0), 167.0);
        assert_eq!(sung("ببب", 7.0), 167.0);
        let mark = f64::from(letters("َ").width);
        assert_eq!(sung("ببَ", 0.0), 51.0 + mark);
        assert_eq!(sung("", 7.0), 0.0);
    }

    #[test]
    fn a_sweep_goes_over_all_pieces_of_a_run() {
        assert_eq!(sung(&["AA", "ببب", "A"], 7.0), 6.0 * 51.0 + 5.0 * 7.0);
        assert_eq!(sung(&["AA", ""], 7.0), 109.0);
        assert_eq!(sung(&["", "AA"], 7.0), 109.0);
    }

    /// The mark is a character without a letter of its own.
    #[test]
    fn a_sweep_counts_the_spacing_after_every_character() {
        let whole = f64::from(letters("بَب").width);
        assert_eq!(sung(&["بَب"], 7.0), whole + 14.0);
        assert_eq!(sung(&["بَ", "ب"], 7.0), whole + 14.0);
    }

    /// The last letter of the text is the first one on the line.
    #[test]
    fn room_moves_what_follows_but_is_no_advance() {
        let mut shaped = letters("بب");
        let ink = shaped.glyphs[0].ink.expect("ink").1;
        let room = ink - 51.0 + 20.0;
        shaped.make_room_for_letter(2, -20.0);
        let glyph = |index: usize| {
            let glyph = &shaped.glyphs[index];
            (glyph.x_position, glyph.x_advance, glyph.room)
        };
        assert_eq!(
            [glyph(0), glyph(1)],
            [(0.0, 51.0, room), (51.0 + room, 51.0, 0.0)]
        );
        assert_eq!(shaped.width, 102.0 + room);
        assert_eq!(shaped.letter_span(-20.0), Some((0.0, 62.0 + room)));
        let mut width = SungWidth::default();
        width.add("بب", &shaped, -20.0);
        assert_eq!(width.pixels, 82.0);
    }

    #[test]
    fn the_glyphs_of_a_cluster_stay_together() {
        let shape = |text| shape_text(text, "Arial", 40.0, &FontSet::system()).expect("shape");
        let shaped = shape("Hx\u{301}H");
        assert!((shaped.spaced_width(10.0) - shaped.width - 30.0).abs() < 1e-3);
        assert_eq!(shape("").spaced_width(10.0), 0.0);
    }
}
