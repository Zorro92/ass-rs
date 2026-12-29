//! The size of a line's runs: its width, used to align a multi-run line as
//! one unit, and its ascent and descent, which give the line its height as
//! libass's `measure_text` does.

use super::types::TextDefaults;
use crate::pipeline::{shaping::shape_text_cached, text_segmenter::TextSegment};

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
    /// Measure `segments` (with `\t` animations applied): shaped text scaled by
    /// `\fscx` (its ascent and descent already include `\fscy`), and
    /// drawings by their own metrics. A line with no text (an empty line
    /// between newlines) is half as tall as its font, as in libass.
    pub(super) fn measure_line(
        &mut self,
        segments: &[TextSegment],
        defaults: &TextDefaults,
        screen_scale: (f32, f32),
    ) -> LineMeasure {
        let mut measure = LineMeasure::default();
        for seg in segments {
            let fsx = seg.tags.font.scale_x.unwrap_or(defaults.scale_x);
            let fsy = seg.tags.font.scale_y.unwrap_or(defaults.scale_y);
            if seg.tags.drawing_mode.is_some_and(|level| level > 0) {
                if let Some(shape) =
                    self.drawing_shape(&seg.text, &seg.tags, (fsx, fsy), screen_scale)
                {
                    measure.add_run(shape.advance, shape.ascent, shape.descent);
                }
                continue;
            }
            let size = seg.tags.font.size.unwrap_or(defaults.font_size_base)
                * screen_scale.1
                * (fsy / 100.0);
            let font = seg.tags.font.name.as_deref().unwrap_or(defaults.font_name);
            let bold = seg.tags.formatting.bold.unwrap_or(defaults.bold);
            let italic = seg.tags.formatting.italic.unwrap_or(defaults.italic);
            if let Ok(shaped) =
                shape_text_cached(&seg.text, font, size, bold, italic, &self.font_database)
            {
                measure.add_run(
                    shaped.width * fsx / 100.0,
                    shaped.baseline,
                    shaped.height - shaped.baseline,
                );
            }
        }
        if segments.iter().all(|seg| seg.text.is_empty()) {
            measure.ascent *= 0.5;
            measure.descent *= 0.5;
        }
        measure
    }
}
