//! `\p` drawing segments for the software pipeline: the drawing's outline,
//! laid out as one glyph of its text run (see [`DrawingShape`]), and the shape
//! of a drawing `\clip`.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use tiny_skia::Path;

use crate::cache::DrawingCacheKey;
use crate::pipeline::{
    drawing::{process_drawing_commands, ClipShape, DrawingShape},
    tag_processor::ProcessedTags,
    text_segmenter::TextSegment,
    TextData, TextEffect,
};

impl super::SoftwarePipeline {
    /// The drawing of a `run` in `\p` mode, scaled by its `\fscx`/`\fscy`, or
    /// else its style's (`style_scale`, in percent), and the PlayRes-to-frame
    /// `screen_scale`. `None` for a text run or a drawing with nothing to draw.
    pub(super) fn drawing_shape(
        &mut self,
        run: &TextSegment,
        style_scale: (f32, f32),
        screen_scale: (f32, f32),
    ) -> Option<DrawingShape> {
        let tags = &run.tags;
        let level = tags.drawing_mode.filter(|&level| level > 0)?;
        let outline = self.drawing_outline(&run.text)?;
        DrawingShape::new(
            &outline,
            level,
            screen_scale.0 * tags.font.scale_x.unwrap_or(style_scale.0) / 100.0,
            screen_scale.1 * tags.font.scale_y.unwrap_or(style_scale.1) / 100.0,
            tags.baseline_offset.unwrap_or(0.0),
        )
    }

    /// The shape of the event's `\clip`/`\iclip` drawing, scaled by the
    /// PlayRes-to-frame `screen_scale`.
    pub(super) fn clip_shape(
        &mut self,
        tags: &ProcessedTags,
        screen_scale: (f32, f32),
    ) -> Option<Arc<ClipShape>> {
        let clip = tags.clip_drawing.as_ref()?;
        let outline = self.drawing_outline(&clip.commands);
        Some(Arc::new(ClipShape::new(
            outline,
            clip.level,
            screen_scale,
            clip.inverse,
        )))
    }

    /// The outline of a drawing's `commands` in drawing units, kept between
    /// frames. `None` when there is nothing to draw.
    fn drawing_outline(&mut self, commands: &str) -> Option<Path> {
        let key = DrawingCacheKey {
            commands: commands.to_owned(),
        };
        if let Some(cached) = self.cache.get_drawing_path(&key) {
            return cached;
        }
        let outline = process_drawing_commands(commands).ok().flatten();
        self.cache.store_drawing_path(key, outline.clone());
        outline
    }

    /// Fit a drawing's effects to its outline, which already holds
    /// `\fscx`/`\fscy` (`font_scale`, as fractions): drop font styling, which
    /// has no glyphs to change, and the scale, and scale the shear as libass's
    /// `calc_transform_matrix` does for shearing after the scale.
    pub(super) fn fit_effects_to_drawing(layer: &mut TextData, (scale_x, scale_y): (f32, f32)) {
        if layer.drawing.is_none() {
            return;
        }
        layer.effects.retain(|effect| {
            !matches!(
                effect,
                TextEffect::Weight(_)
                    | TextEffect::Italic
                    | TextEffect::Underline
                    | TextEffect::Strikethrough
                    | TextEffect::Scale { .. }
            )
        });
        if scale_x == 0.0 || scale_y == 0.0 {
            return;
        }
        for effect in &mut layer.effects {
            if let TextEffect::Shear { x, y } = effect {
                *x *= scale_x / scale_y;
                *y *= scale_y / scale_x;
            }
        }
    }
}
