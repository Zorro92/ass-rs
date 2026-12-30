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
            let advance: f32 = letter.iter().map(|glyph| glyph.x_advance).sum();
            (start, start + advance + spacing)
        });
        spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// Let the last letter of `text`, which was shaped, take as much room as
    /// its outline covers if its advance and `spacing` are less, and move what
    /// follows along. Like libass, leave a letter alone that is part of a
    /// ligature or carries marks of its own.
    pub fn make_room_for_last_letter(&mut self, text: &str, spacing: f32) {
        let Some((start, _)) = text.char_indices().rfind(|(_, ch)| !ch.is_whitespace()) else {
            return;
        };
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
            self.glyphs[last].x_advance += room;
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
    /// run is sheared by `\fay`.
    ///
    /// As in libass (`apply_baseline_shear`), the baseline climbs with the
    /// advances of the glyphs, not with the letter spacing, by whole 64ths of a
    /// pixel.
    pub(crate) fn pens(
        &self,
        spacing: f32,
        fay: f64,
    ) -> impl Iterator<Item = (&ShapedGlyph, Point)> {
        let cut = |pixels: f64| (pixels * 64.0).trunc() / 64.0;
        self.spaced_glyphs(spacing)
            .scan(0.0, move |climb, (glyph, x)| {
                let y = glyph.y_position + cut(*climb + fay * f64::from(glyph.x_offset)) as f32;
                *climb = cut(*climb + fay * f64::from(glyph.x_advance));
                Some((glyph, Point::from_xy(x, y)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build_with_boxes, Name};
    use crate::pipeline::font_set::FontSet;
    use crate::pipeline::shaping::shape_text;

    #[test]
    fn a_sheared_baseline_does_not_climb_with_the_spacing() {
        let shaped = shape_text("HHH", "Arial", 40.0, &FontSet::system()).expect("shape");
        let climb = |spacing| -> Vec<f32> {
            let pens = shaped.pens(spacing, 0.5);
            pens.map(|(_, pen)| pen.y).collect()
        };
        let advance = shaped.glyphs[0].x_advance;
        let steps = climb(0.0);
        assert_eq!(steps[0], 0.0);
        assert!((steps[2] - advance).abs() <= 2.0 / 64.0);
        assert!(steps.iter().all(|step| (step * 64.0).fract() == 0.0));
        assert_eq!(climb(10.0), steps);
    }

    /// The mark is centred on its letter, and its glyph comes first.
    #[test]
    fn a_letter_starts_at_its_first_glyph() {
        let map = [(0x628, 1), (0x64E, 2), (0x41, 1)];
        let boxes = [[0; 4], [0, 0, 200, 400], [0, 0, 100, 50]];
        let names: [Name<'_>; 2] = [(1, 0, 1, b"Marks"), (1, 0, 6, b"Marks")];
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(build_with_boxes(3, &[(3, 1, &map)], &names, None, &boxes));
        let fonts = FontSet::new(fonts);
        let span = |text, spacing| {
            let shaped = shape_text(text, "Marks", 256.0, &fonts).expect("shape");
            shaped.letter_span(spacing)
        };
        assert_eq!(span("AA", 0.0), Some((0.0, 102.0)));
        assert_eq!(span("AA", 7.0), Some((0.0, 116.0)));
        assert_eq!(span("ببَ", 0.0), Some((12.796875, 102.0)));
        assert_eq!(span("بَب", 0.0), Some((0.0, 114.796875)));
        assert_eq!(span("", 0.0), None);
    }

    #[test]
    fn the_glyphs_of_a_cluster_stay_together() {
        let shape = |text| shape_text(text, "Arial", 40.0, &FontSet::system()).expect("shape");
        let shaped = shape("Hx\u{301}H");
        assert!((shaped.spaced_width(10.0) - shaped.width - 30.0).abs() < 1e-3);
        assert_eq!(shape("").spaced_width(10.0), 0.0);
    }
}
