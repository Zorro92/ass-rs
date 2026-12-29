//! `\p` drawing segments for the software pipeline: the drawing's outline,
//! laid out as one glyph of its text run (see [`DrawingShape`]).

use crate::cache::DrawingCacheKey;
use crate::pipeline::{
    drawing::{process_drawing_commands, DrawingShape},
    tag_processor::ProcessedTags,
    TextData, TextEffect,
};

impl super::SoftwarePipeline {
    /// The drawing of a segment in `\p` mode, scaled by `\fscx`/`\fscy`
    /// (`font_scale`, in percent) and the PlayRes-to-frame `screen_scale`.
    /// `None` for a text segment or a drawing with nothing to draw.
    pub(super) fn drawing_shape(
        &mut self,
        commands: &str,
        tags: &ProcessedTags,
        font_scale: (f32, f32),
        screen_scale: (f32, f32),
    ) -> Option<DrawingShape> {
        let level = tags.drawing_mode.filter(|&level| level > 0)?;
        let key = DrawingCacheKey {
            commands: commands.to_owned(),
        };
        let outline = if let Some(cached) = self.cache.get_drawing_path(&key) {
            cached
        } else {
            let outline = process_drawing_commands(commands).ok().flatten();
            self.cache.store_drawing_path(key, outline.clone());
            outline
        }?;
        DrawingShape::new(
            &outline,
            level,
            screen_scale.0 * font_scale.0 / 100.0,
            screen_scale.1 * font_scale.1 / 100.0,
            tags.baseline_offset.unwrap_or(0.0),
        )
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
                TextEffect::Bold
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
