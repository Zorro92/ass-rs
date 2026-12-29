//! The size of a line's runs: its width, used to align the line, and its
//! ascent and descent, which give the line its height as libass's `measure_text` does.

use super::run_font::RunFont;
use super::trim::has_visible_text;
use super::types::TextDefaults;
use crate::pipeline::text_segmenter::TextSegment;

/// Width, tallest ascent and deepest descent of a line's runs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct LineMeasure {
    pub(super) width: f32,
    pub(super) ascent: f32,
    pub(super) descent: f32,
}

impl LineMeasure {
    fn add_run(&mut self, width: f32, ascent: f32, descent: f32) {
        self.width += width;
        self.ascent = self.ascent.max(ascent);
        self.descent = self.descent.max(descent);
    }
}

impl super::super::SoftwarePipeline {
    /// Measure `segments` (with `\t` animations applied): text by its shaped
    /// size, letter spacing and `\fscx` (see [`RunFont::width`]), and drawings
    /// by their own metrics. As in libass, a line of only spaces has no
    /// width, and a line with no text at all (an empty line between newlines)
    /// is half as tall as its font.
    pub(super) fn measure_line(
        &mut self,
        segments: &[TextSegment],
        defaults: &TextDefaults,
        screen_scale: (f32, f32),
    ) -> LineMeasure {
        let mut measure = LineMeasure::default();
        for seg in segments {
            if seg.tags.drawing_mode.is_some_and(|level| level > 0) {
                let font_scale = (
                    seg.tags.font.scale_x.unwrap_or(defaults.scale_x),
                    seg.tags.font.scale_y.unwrap_or(defaults.scale_y),
                );
                if let Some(shape) =
                    self.drawing_shape(&seg.text, &seg.tags, font_scale, screen_scale)
                {
                    measure.add_run(shape.advance, shape.ascent, shape.descent);
                }
                continue;
            }
            let font = RunFont::resolve(&seg.tags, defaults, screen_scale);
            if let Ok(shaped) = font.shape(&seg.text, &self.font_database) {
                measure.add_run(
                    font.width(&shaped),
                    shaped.baseline,
                    shaped.height - shaped.baseline,
                );
            }
        }
        if !has_visible_text(segments) {
            measure.width = 0.0;
        }
        if segments.iter().all(|seg| seg.text.is_empty()) {
            measure.ascent *= 0.5;
            measure.descent *= 0.5;
        }
        measure
    }
}
