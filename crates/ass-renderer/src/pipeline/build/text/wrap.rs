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
pub(in crate::pipeline::build) struct Row {
    cells: Vec<Cell>,
    /// The run of each cell and where the cell ends in its text.
    ends: Vec<(usize, usize)>,
    /// Where the next cell goes, in the unit of [`Cell`].
    pen: i64,
}

impl Row {
    /// The bytes of empty storage kept for the next event.
    pub(in crate::pipeline::build) fn kept_bytes(&self) -> usize {
        self.cells.capacity() * size_of::<Cell>()
            + self.ends.capacity() * size_of::<(usize, usize)>()
    }

    /// Add a cell whose ink spans `ink` pixels from the pen.
    fn push(&mut self, kind: CellKind, ink: (f32, f32), end: (usize, usize)) {
        self.cells.push(Cell {
            kind,
            left: self.pen + units(ink.0),
            right: self.pen + units(ink.1),
        });
        self.ends.push(end);
    }

    /// Add a character of the run `index` of the event with `spacing`
    /// after each.
    fn push_text(&mut self, index: usize, character: Character, spacing: f32) {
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
        let mut row = core::mem::take(&mut self.row);
        for (index, run) in runs.iter().enumerate() {
            if run.is_drawing() {
                let shape = self.drawing_shape(run, defaults.scale(), scales);
                let ink = shape.as_ref().map_or((0.0, 0.0), DrawingShape::ink);
                row.push(CellKind::Letter, ink, (index, run.text.len()));
                row.pen += units(shape.map_or(0.0, |shape| shape.width()));
                continue;
            }
            let font = RunFont::resolve(&run.tags, defaults, scales);
            font.for_each_character(run, &self.fonts, |character| {
                row.push_text(index, character, font.spacing)
            })?;
        }
        for start in wrapped_starts(&row.cells, max_width, balance) {
            let (run, end) = row.ends[start - 1];
            runs[run].breaks.push(end);
        }
        if row.cells.capacity() <= 256 && row.ends.capacity() <= 256 {
            row.cells.clear();
            row.ends.clear();
            row.pen = 0;
            self.row = row;
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "software-backend", feature = "analysis-integration"))]
mod tests {
    use ass_core::parser::Script;

    use crate::backends::BackendType;
    use crate::renderer::{RenderContext, Renderer};

    /// Change text, runs, font and frame size between uses of the same buffers.
    #[test]
    fn wrapping_after_another_event_matches_a_fresh_renderer() {
        let renderer = |width| {
            Renderer::new(BackendType::Software, RenderContext::new(width, 180)).expect("renderer")
        };
        let mut warm = renderer(320);
        let mut pictures = Vec::new();
        for (mode, width) in [(2, 320), (0, 300), (1, 320), (3, 300)] {
            let source = format!(
                "[Script Info]\nPlayResX: 320\nPlayResY: 180\n[Events]\n\
                 Dialogue: 0,0:00:00.00,0:00:01.00,Default,,0,0,0,,{{\\fs22\\fnArial}}a short line\n\
                 Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{{\\q{mode}\\fs30\\fnDejaVu Sans}}office affinity אב גד {{\\i1}}fluent{{\\i0}} letters and words\n"
            );
            let script = Script::parse(&source).expect("script");
            warm.render_frame(&script, 0).expect("first");
            warm.set_context(RenderContext::new(width, 180));
            let second = warm.render_frame(&script, 100).expect("second");
            let fresh = renderer(width).render_frame(&script, 100).expect("fresh");
            assert!(second.data().iter().any(|&byte| byte != 0));
            assert!(second.data() == fresh.data(), "wrap mode {mode}");
            pictures.push(second);
        }
        assert!(pictures[0].data() != pictures[2].data());
    }
}
