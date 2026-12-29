//! Breaking lines that are too wide for the room between the margins.
//! libass wraps an event after it shaped all of its text, so every character
//! counts with the width it has in its own run.

#[cfg(feature = "nostd")]
use alloc::{collections::BTreeMap, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{collections::BTreeMap, vec::Vec};

use super::line_breaks::{wrapped_starts, Cell, CellKind};
use super::run_font::RunFont;
use super::types::TextDefaults;
use crate::pipeline::font_set::FontSet;
use crate::pipeline::shaping::ShapedGlyph;
use crate::pipeline::text_segmenter::TextSegment;
use crate::utils::RenderError;

/// The characters of an event in one row.
#[derive(Default)]
struct Row {
    cells: Vec<Cell>,
    /// The run of each cell and where the cell ends in its text.
    ends: Vec<(usize, usize)>,
    /// Where the next cell goes, in the unit of [`Cell`].
    pen: i64,
}

impl Row {
    /// Add a cell whose ink spans `ink` pixels from the pen.
    fn push(&mut self, kind: CellKind, ink: (f32, f32), end: (usize, usize)) {
        self.cells.push(Cell {
            kind,
            left: self.pen + units(ink.0),
            right: self.pen + units(ink.1),
        });
        self.ends.push(end);
    }

    /// Add the characters of `run`, the run `index` of the event. `lined`
    /// says whether a line is drawn along them. A character that is part of
    /// the one before it, such as the end of a ligature, has the outline it
    /// has on its own but takes no room.
    fn push_text(
        &mut self,
        index: usize,
        run: &TextSegment,
        font: &RunFont<'_>,
        lined: bool,
        fonts: &FontSet,
    ) -> Result<(), RenderError> {
        let shaped = font.shape_run(run, fonts)?;
        let clusters: BTreeMap<usize, &[ShapedGlyph]> = shaped
            .glyphs
            .chunk_by(|a, b| a.cluster == b.cluster)
            .map(|glyphs| (glyphs[0].cluster as usize, glyphs))
            .collect();
        for (at, ch) in run.text.char_indices() {
            let kind = match ch {
                ' ' => CellKind::Space,
                '\n' => CellKind::Newline,
                _ => CellKind::Letter,
            };
            let own = clusters.get(&at).copied().unwrap_or_default();
            let (left, right) = match own.first() {
                Some(glyph) => glyph_edges(glyph, lined),
                None => font
                    .shape(ch.encode_utf8(&mut [0; 4]), fonts)?
                    .glyphs
                    .first()
                    .map_or((0.0, 0.0), |glyph| glyph_edges(glyph, lined)),
            };
            let ink = (left * font.stretch, right * font.stretch);
            self.push(kind, ink, (index, at + ch.len_utf8()));
            let advances = own
                .iter()
                .map(|glyph| units(glyph.x_advance * font.stretch));
            self.pen += advances.sum::<i64>() + units(font.spacing * font.stretch);
        }
        Ok(())
    }
}

/// Left and right edge of `glyph`, with the line along it when it is `lined`.
fn glyph_edges(glyph: &ShapedGlyph, lined: bool) -> (f32, f32) {
    let line = lined.then_some((0.0, glyph.x_advance));
    match (glyph.ink, line) {
        (Some(ink), Some(line)) => (ink.0.min(line.0), ink.1.max(line.1)),
        (ink, line) => ink.or(line).unwrap_or_default(),
    }
}

/// `pixels` in the unit of [`Cell`], limited so that the positions on a row
/// of any length do not overflow.
fn units(pixels: f32) -> i64 {
    i64::from((pixels * 64.0).round_ties_even() as i32)
}

impl super::super::SoftwarePipeline {
    /// Break the lines of an event that reach `max_width` pixels, by adding
    /// newlines after spaces to its `runs`. `balance` makes neighbouring lines
    /// about as wide as each other; without it each line takes all the words it
    /// has room for. A drawing is laid out like a letter.
    pub(super) fn wrap_lines(
        &mut self,
        runs: &mut [TextSegment],
        defaults: &TextDefaults,
        screen_scale: (f32, f32),
        max_width: f32,
        balance: bool,
    ) -> Result<(), RenderError> {
        let mut row = Row::default();
        for (index, run) in runs.iter().enumerate() {
            if run.is_drawing() {
                let shape = self.drawing_shape(run, defaults.scale(), screen_scale);
                let ink = shape.as_ref().map(|shape| shape.path.bounds());
                let ink = ink.map_or((0.0, 0.0), |ink| (ink.left(), ink.right()));
                row.push(CellKind::Letter, ink, (index, run.text.len()));
                row.pen += units(shape.map_or(0.0, |shape| shape.advance));
                continue;
            }
            let font = RunFont::resolve(&run.tags, defaults, screen_scale);
            let format = &run.tags.formatting;
            let lined = format.underline.unwrap_or(defaults.underline)
                || format.strikeout.unwrap_or(defaults.strikeout);
            row.push_text(index, run, &font, lined, &self.fonts)?;
        }
        for start in wrapped_starts(&row.cells, max_width, balance)
            .into_iter()
            .rev()
        {
            let (run, end) = row.ends[start - 1];
            runs[run].text.insert(end, '\n');
        }
        Ok(())
    }
}
