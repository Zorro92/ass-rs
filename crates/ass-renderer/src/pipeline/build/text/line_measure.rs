//! The size of a line's runs: its width, used to align the line, and its
//! ascent and descent, which give the line its height as libass's `measure_text` does.

use super::run_font::RunFont;
use super::run_shape::{RunShape, RunShapes};
use super::trim::has_visible_text;
use super::types::TextDefaults;
use super::Scales;
use crate::pipeline::text_segmenter::TextSegment;

/// Width, tallest ascent and deepest descent of a line's runs, and where the
/// line goes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct LineMeasure {
    pub(super) width: f32,
    pub(super) ascent: f32,
    pub(super) descent: f32,
    /// Whether nothing is drawn on the line.
    pub(super) is_blank: bool,
    /// The leftmost start and the rightmost end of a letter or drawing, from the
    /// start of the line.
    pub(super) span: Option<(f32, f32)>,
    /// Where the line starts, in pixels from the left margin.
    pub(super) start: f64,
}

impl LineMeasure {
    /// The height of the line.
    pub(super) fn height(&self) -> f64 {
        f64::from(self.ascent) + f64::from(self.descent)
    }

    /// Add a run with this `shape` in this `font`.
    fn add_run(&mut self, shape: &RunShape, font: &RunFont) {
        let placed = shape.span(font);
        let placed = placed.map(|(left, right)| (self.width + left, self.width + right));
        let spans = self.span.into_iter().chain(placed);
        self.span = spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        self.width += shape.width(font);
        let (ascent, descent) = shape.reach();
        self.ascent = self.ascent.max(ascent);
        self.descent = self.descent.max(descent);
    }
}

impl super::super::SoftwarePipeline {
    /// Shape and measure `segments` (with `\t` animations applied): text by its shaped
    /// size, letter spacing and `\fscx` (see [`RunFont::width`]), and drawings
    /// by their own metrics. As in libass, a line of only spaces has no
    /// width, and a line with no text at all (an empty line between newlines)
    /// is half as tall as its font.
    pub(super) fn measure_line(
        &mut self,
        segments: &[TextSegment],
        defaults: &TextDefaults,
        scales: &Scales,
    ) -> (LineMeasure, RunShapes) {
        let mut measure = LineMeasure::default();
        let mut shapes = RunShapes::with_capacity(segments.len());
        for segment in segments {
            let font = RunFont::resolve(&segment.tags, defaults, scales);
            let shape = self.run_shape(segment, &font, defaults.scale(), scales);
            if let Ok(shape) = &shape {
                measure.add_run(shape, &font);
            }
            shapes.push(shape);
        }
        measure.is_blank = !has_visible_text(segments);
        if measure.is_blank {
            measure.width = 0.0;
        }
        if segments.iter().all(|seg| seg.text.is_empty()) {
            measure.ascent *= 0.5;
            measure.descent *= 0.5;
        }
        (measure, shapes)
    }
}
