//! Decoration passes for the software text layer: sharp shadow and outline.

use tiny_skia::Transform;

use crate::backends::geometry::{merge_transformed, stroke_outline};
use crate::pipeline::TextData;

use super::TextRun;

impl super::super::SoftwareBackend {
    /// Sharp shadow pass: fill the shadow silhouette (glyphs offset on the
    /// screen, plus the stroked border so it matches libass's final-glyph
    /// silhouette). Skipped when `\blur` or `\be` is active — the shadow is
    /// folded into the blur temp instead.
    pub(super) fn draw_text_shadow(&mut self, run: &TextRun) {
        if !run.blurred() {
            if let Some((color, x_offset, y_offset)) = run.shadow_info {
                let mut shadow_paint = tiny_skia::Paint::default();
                shadow_paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
                shadow_paint.anti_alias = true;
                shadow_paint.blend_mode = tiny_skia::BlendMode::SourceOver;

                let shadow_transform = run.base_transform.post_translate(x_offset, y_offset);

                if let Some(merged) = merge_transformed(&run.paths, shadow_transform) {
                    // libass's shadow is the silhouette of the FINAL glyph (fill +
                    // border), so when there is an outline, stroke it into the shadow
                    // too. Without this the shadow is thinner than libass's by the
                    // border width (and inconsistent with the \blur branch, which
                    // already includes it).
                    if let Some((_, owx, owy)) = run.outline_info {
                        if let Some(stroked) = stroke_outline(&merged, owx, owy) {
                            self.pixmap.fill_path(
                                &stroked,
                                &shadow_paint,
                                tiny_skia::FillRule::Winding,
                                Transform::identity(),
                                run.clip_mask.as_ref(),
                            );
                        }
                    }
                    self.pixmap.fill_path(
                        &merged,
                        &shadow_paint,
                        tiny_skia::FillRule::Winding,
                        Transform::identity(),
                        run.clip_mask.as_ref(),
                    );
                }
            }
        }
    }

    /// Outline pass (`\bord`): stroke the merged glyph path once and fill the
    /// expansion. Skipped when `\blur` or `\be` is active: the outline then goes
    /// into the blur temp so it softens together with the shadow.
    pub(super) fn draw_text_outline(&mut self, data: &TextData, run: &TextRun) {
        if run.blurred() {
            return;
        }
        for effect in &data.effects {
            if let crate::pipeline::TextEffect::Outline {
                color,
                width_x,
                width_y,
            } = effect
            {
                let mut outline_paint = tiny_skia::Paint::default();
                outline_paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
                outline_paint.anti_alias = true;
                outline_paint.blend_mode = tiny_skia::BlendMode::SourceOver;

                // Draw outline using path expansion (like libass): stroke the
                // merged glyph path once and fill the expansion, rather than
                // stroking each glyph separately.
                if let Some(ref merged) = run.merged_base {
                    if let Some(outlined_path) = stroke_outline(merged, *width_x, *width_y) {
                        self.pixmap.fill_path(
                            &outlined_path,
                            &outline_paint,
                            tiny_skia::FillRule::Winding,
                            Transform::identity(),
                            run.clip_mask.as_ref(),
                        );
                    }
                }
            }
        }
    }
}
