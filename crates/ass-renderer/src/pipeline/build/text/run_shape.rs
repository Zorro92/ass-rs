//! What a run draws and the room it takes on its line.

use smallvec::SmallVec;

use super::run_font::RunFont;
use super::Scales;
use crate::pipeline::drawing::DrawingShape;
use crate::pipeline::shaping::RunGlyphs;
use crate::pipeline::text_segmenter::TextSegment;
use crate::utils::RenderError;

/// The glyphs or the drawing of a run.
pub(super) struct RunShape {
    /// The drawing, if the run is one.
    pub(super) drawing: Option<DrawingShape>,
    /// The glyphs, or only the size of the drawing.
    pub(super) shaped: RunGlyphs,
}

/// The shapes of a line's runs. One that cannot be shaped only matters if the
/// line is drawn.
pub(super) type RunShapes = SmallVec<[Result<RunShape, RenderError>; 1]>;

impl RunShape {
    /// The width that the run takes up on its line in its `font`. As in libass,
    /// letter spacing does not apply to drawings.
    pub(super) fn width(&self, font: &RunFont) -> f32 {
        let drawing = self.drawing.as_ref().map(DrawingShape::width);
        drawing.unwrap_or_else(|| font.width(&self.shaped))
    }

    /// How far it goes above and below the baseline.
    pub(super) fn reach(&self) -> (f32, f32) {
        let shaped = &self.shaped;
        match &self.drawing {
            Some(drawing) => (drawing.ascent, drawing.descent),
            None => (shaped.baseline, shaped.height - shaped.baseline),
        }
    }

    /// The leftmost start and the rightmost end of a letter or the drawing.
    pub(super) fn span(&self, font: &RunFont) -> Option<(f32, f32)> {
        match &self.drawing {
            Some(drawing) => Some((0.0, drawing.width())),
            None => font.letter_span(&self.shaped),
        }
    }
}

impl super::super::SoftwarePipeline {
    /// Shape a `run` in its `font`, or its drawing with the scale of its style
    /// where it has none of its own.
    pub(super) fn run_shape(
        &mut self,
        run: &TextSegment,
        font: &RunFont,
        style_scale: (f64, f64),
        scales: &Scales,
    ) -> Result<RunShape, RenderError> {
        let drawing = self.drawing_shape(run, style_scale, scales);
        let shaped = match &drawing {
            Some(drawing) => RunGlyphs::Owned(drawing.shaped()),
            None => font.shape_run(run, &self.fonts)?,
        };
        Ok(RunShape { drawing, shaped })
    }
}
