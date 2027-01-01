//! Breaking lines that are too wide for the room between the margins.
//! libass wraps an event after it shaped all of its text, so every character
//! counts with the width it has in its own run.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use super::characters::Character;
use super::line_breaks::{wrapped_starts, Cell, CellKind};
use super::run_font::RunFont;
use super::types::TextDefaults;
use super::Scales;
use crate::pipeline::drawing::DrawingShape;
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

    /// Add the `characters` of the run `index` of the event with `spacing`
    /// after each.
    fn push_text(&mut self, index: usize, characters: &[Character], spacing: f32) {
        for character in characters {
            let kind = match character.ch {
                ' ' => CellKind::Space,
                '\n' => CellKind::Newline,
                _ => CellKind::Letter,
            };
            let end = character.start + character.ch.len_utf8();
            self.push(kind, character.ink, (index, end));
            self.pen += units(character.advance) + units(spacing);
        }
    }
}

/// `pixels` in the unit of [`Cell`], limited so that the positions on a row
/// of any length do not overflow.
fn units(pixels: f32) -> i64 {
    i64::from((pixels * 64.0).round_ties_even() as i32)
}

impl super::super::SoftwarePipeline {
    /// Break the lines of an event that reach `max_width` pixels, by adding
    /// breaks after spaces to its `runs`. `balance` makes neighbouring lines
    /// about as wide as each other; without it each line takes all the words it
    /// has room for. A drawing is laid out like a letter. Text without a space
    /// stays as it is.
    pub(super) fn wrap_lines(
        &mut self,
        runs: &mut [TextSegment],
        defaults: &TextDefaults,
        scales: &Scales,
        max_width: f64,
        balance: bool,
    ) -> Result<(), RenderError> {
        let has_space = |run: &TextSegment| !run.is_drawing() && run.text.contains(' ');
        if !runs.iter().any(has_space) {
            return Ok(());
        }
        let mut row = Row::default();
        for (index, run) in runs.iter().enumerate() {
            if run.is_drawing() {
                let shape = self.drawing_shape(run, defaults.scale(), scales);
                let ink = shape.as_ref().map_or((0.0, 0.0), DrawingShape::ink);
                row.push(CellKind::Letter, ink, (index, run.text.len()));
                row.pen += units(shape.map_or(0.0, |shape| shape.width()));
                continue;
            }
            let font = RunFont::resolve(&run.tags, defaults, scales);
            let characters = font.characters(run, &self.fonts)?;
            row.push_text(index, &characters, font.spacing);
        }
        for start in wrapped_starts(&row.cells, max_width, balance) {
            let (run, end) = row.ends[start - 1];
            runs[run].breaks.push(end);
        }
        Ok(())
    }
}
