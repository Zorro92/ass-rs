//! `\p` drawing segments for the software pipeline: the drawing's outline,
//! laid out as one glyph of its text run (see [`DrawingShape`]), and the shape
//! of a drawing `\clip`.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use crate::cache::DrawingCacheKey;
use crate::pipeline::{
    drawing::{ClipShape, DrawingOutline, DrawingShape},
    tag_processor::ProcessedTags,
    text_segmenter::TextSegment,
};
use crate::utils::to_64ths;

impl super::SoftwarePipeline {
    /// The drawing of a `run` in `\p` mode, scaled by its `\fscx`/`\fscy`, or
    /// else its style's (`style_scale`, in percent), and the PlayRes-to-frame
    /// `screen_scale`. Before upright text an italic drawing takes all the
    /// room it covers, like a letter. `None` for a text run.
    pub(super) fn drawing_shape(
        &mut self,
        run: &TextSegment,
        style_scale: (f32, f32),
        screen_scale: (f64, f64),
    ) -> Option<DrawingShape> {
        let tags = &run.tags;
        let level = tags.drawing_mode.filter(|&level| level > 0)?;
        let outline = self.drawing_outline(&run.text);
        let scale = |screen: f64, percent: f32| screen * (f64::from(percent) / 100.0);
        let mut shape = DrawingShape::new(
            &outline,
            level,
            (
                scale(screen_scale.0, tags.font.scale_x.unwrap_or(style_scale.0)),
                scale(screen_scale.1, tags.font.scale_y.unwrap_or(style_scale.1)),
            ),
            tags.baseline_offset.unwrap_or(0.0),
        );
        if run.ends_italics {
            shape.advance = shape.advance.max(to_64ths(shape.ink().1.into()) as f32);
        }
        Some(shape)
    }

    /// The shape of the event's `\clip`/`\iclip` drawing, scaled by the
    /// PlayRes-to-frame `screen_scale`.
    pub(super) fn clip_shape(
        &mut self,
        tags: &ProcessedTags,
        screen_scale: (f64, f64),
    ) -> Option<Arc<ClipShape>> {
        let clip = tags.clip_drawing.as_ref()?;
        let outline = self.drawing_outline(&clip.commands);
        Some(Arc::new(ClipShape::new(
            outline.outline.as_ref(),
            clip.level,
            screen_scale,
            clip.inverse,
        )))
    }

    /// The outline of a drawing's `commands`, kept between frames.
    fn drawing_outline(&mut self, commands: &str) -> DrawingOutline {
        let key = DrawingCacheKey {
            commands: commands.to_owned(),
        };
        if let Some(cached) = self.cache.get_drawing(&key) {
            return cached;
        }
        let outline = DrawingOutline::parse(commands);
        self.cache.store_drawing(key, outline.clone());
        outline
    }
}
