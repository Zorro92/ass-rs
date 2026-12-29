//! The rendered width of a line's runs, used to align a multi-run line as one
//! unit.

use super::types::TextDefaults;
use crate::pipeline::{shaping::shape_text_cached, text_segmenter::TextSegment};

impl super::super::SoftwarePipeline {
    /// The summed advance of `segments` before `\t` animations: shaped text
    /// scaled by `\fscx`, and drawings by their own advance.
    pub(super) fn line_width(
        &mut self,
        segments: &[TextSegment],
        defaults: &TextDefaults,
        screen_scale: (f32, f32),
    ) -> f32 {
        let mut width = 0.0;
        for seg in segments {
            let fsx = seg.tags.font.scale_x.unwrap_or(defaults.scale_x);
            let fsy = seg.tags.font.scale_y.unwrap_or(defaults.scale_y);
            if seg.tags.drawing_mode.is_some_and(|level| level > 0) {
                width += self
                    .drawing_shape(&seg.text, &seg.tags, (fsx, fsy), screen_scale)
                    .map_or(0.0, |shape| shape.advance);
                continue;
            }
            let size = seg.tags.font.size.unwrap_or(defaults.font_size_base)
                * screen_scale.1
                * (fsy / 100.0);
            let font = seg.tags.font.name.as_deref().unwrap_or(defaults.font_name);
            let bold = seg.tags.formatting.bold.unwrap_or(defaults.bold);
            let italic = seg.tags.formatting.italic.unwrap_or(defaults.italic);
            width += shape_text_cached(&seg.text, font, size, bold, italic, &self.font_database)
                .map_or(0.0, |shaped| shaped.width * fsx / 100.0);
        }
        width
    }
}
