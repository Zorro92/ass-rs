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

    /// Drop the effects a drawing does not take: font styling, which has no
    /// glyphs to change, and `\fscx`/`\fscy`, already in the drawing's outline.
    pub(super) fn drop_text_only_effects(layer: &mut TextData) {
        if layer.drawing.is_some() {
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
        }
    }
}
