//! The layout of a shaped run in its line: its glyph advances and letter
//! spacing, stretched by `\fscx`.

use tiny_skia::Point;

use super::{ShapedGlyph, ShapedText};

/// How much wider than its shaped glyphs a run is drawn. `\fscy` is part of
/// the font size a run is shaped at, which scales both axes, so the width
/// only needs `\fscx` over `\fscy` (both in percent).
#[must_use]
pub fn run_stretch(scale_x: f32, scale_y: f32) -> f32 {
    if scale_y == 0.0 {
        scale_x / 100.0
    } else {
        scale_x / scale_y
    }
}

impl ShapedText {
    /// Width with `spacing` after every character, the last one included, as
    /// libass lays out `\fsp`. The glyphs of one cluster (a letter and its
    /// marks) stay together. A drawing has no glyphs and gets no spacing.
    #[must_use]
    pub fn spaced_width(&self, spacing: f32) -> f32 {
        let clusters = self.glyphs.chunk_by(|a, b| a.cluster == b.cluster).count();
        self.width + spacing * clusters as f32
    }

    /// Take away the height of the line, not the width of the text.
    pub(crate) fn flatten(&mut self) {
        self.height = 0.0;
        self.baseline = 0.0;
        self.ascent = 0.0;
        self.descent = 0.0;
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
    /// run is sheared by `\fax` and `\fay`.
    ///
    /// As in libass, each glyph is moved right for its ascender line to stay
    /// in place, and the baseline climbs with the advances of the glyphs, not
    /// with the letter spacing, by whole 64ths of a pixel
    /// (`calc_transform_matrix` and `apply_baseline_shear`).
    pub(crate) fn pens(
        &self,
        spacing: f32,
        (fax, fay): (f32, f32),
    ) -> impl Iterator<Item = (&ShapedGlyph, Point)> {
        let cut = |pixels: f32| (pixels * 64.0).trunc() / 64.0;
        self.spaced_glyphs(spacing)
            .scan(0.0, move |climb, (glyph, x)| {
                let y = glyph.y_position + cut(*climb + fay * glyph.x_offset);
                *climb = cut(*climb + fay * glyph.x_advance);
                Some((glyph, Point::from_xy(x + fax * glyph.ascent, y)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::run_stretch;
    use crate::pipeline::font_set::FontSet;
    use crate::pipeline::shaping::shape_text;

    #[test]
    fn the_stretch_takes_fscy_out_of_the_width() {
        assert_eq!(run_stretch(100.0, 100.0), 1.0);
        assert_eq!(run_stretch(150.0, 50.0), 3.0);
        assert_eq!(run_stretch(150.0, 0.0), 1.5);
    }

    #[test]
    fn a_sheared_baseline_does_not_climb_with_the_spacing() {
        let shaped = shape_text("HHH", "Arial", 40.0, &FontSet::system()).expect("shape");
        let climb = |spacing| -> Vec<f32> {
            let pens = shaped.pens(spacing, (0.0, 0.5));
            pens.map(|(_, pen)| pen.y).collect()
        };
        let advance = shaped.glyphs[0].x_advance;
        let steps = climb(0.0);
        assert_eq!(steps[0], 0.0);
        assert!((steps[2] - advance).abs() <= 2.0 / 64.0);
        assert!(steps.iter().all(|step| (step * 64.0).fract() == 0.0));
        assert_eq!(climb(10.0), steps);
    }

    #[test]
    fn the_glyphs_of_a_cluster_stay_together() {
        let shape = |text| shape_text(text, "Arial", 40.0, &FontSet::system()).expect("shape");
        let shaped = shape("Hx\u{301}H");
        assert!((shaped.spaced_width(10.0) - shaped.width - 30.0).abs() < 1e-3);
        assert_eq!(shape("").spaced_width(10.0), 0.0);
    }
}
