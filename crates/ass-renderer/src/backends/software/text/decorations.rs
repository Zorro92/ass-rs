//! Decoration passes for the software text layer: sharp shadow, opaque box,
//! outline and underline/strikethrough.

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

    /// Opaque-box pass (`BorderStyle: 3`): fill the glyph bounds expanded by the
    /// per-axis padding, in the outline colour, behind the text.
    pub(super) fn draw_opaque_box(&mut self, data: &TextData, run: &TextRun) {
        for effect in &data.effects {
            if let crate::pipeline::TextEffect::OpaqueBox {
                color,
                padding_x,
                padding_y,
            } = effect
            {
                let mut bounds: Option<tiny_skia::Rect> = None;
                for path in &run.paths {
                    if let Some(t) = path.clone().transform(run.base_transform) {
                        let b = t.bounds();
                        bounds = Some(match bounds {
                            None => b,
                            Some(acc) => tiny_skia::Rect::from_ltrb(
                                acc.left().min(b.left()),
                                acc.top().min(b.top()),
                                acc.right().max(b.right()),
                                acc.bottom().max(b.bottom()),
                            )
                            .unwrap_or(acc),
                        });
                    }
                }
                if let Some(b) = bounds {
                    if let Some(rect) = tiny_skia::Rect::from_ltrb(
                        b.left() - *padding_x,
                        b.top() - *padding_y,
                        b.right() + *padding_x,
                        b.bottom() + *padding_y,
                    ) {
                        let mut box_paint = tiny_skia::Paint::default();
                        box_paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
                        box_paint.anti_alias = true;
                        box_paint.blend_mode = tiny_skia::BlendMode::SourceOver;
                        self.pixmap.fill_rect(
                            rect,
                            &box_paint,
                            Transform::identity(),
                            run.clip_mask.as_ref(),
                        );
                    }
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

    /// Underline / strikethrough decoration pass, positioned from the baseline
    /// using libass's offsets and stroked in the primary colour.
    pub(super) fn draw_text_decorations(&mut self, data: &TextData, run: &TextRun) {
        let shaped = &run.shaped;
        let baseline_y = run.baseline_y;
        let text_paint = &run.text_paint;
        let clip_mask = run.clip_mask.as_ref();

        // Draw underline if present
        if run.underline {
            // Position underline according to libass formula: baseline + descent/2
            // baseline_y is already calculated as data.y + (*shaped).baseline
            // descent is negative, so we need to subtract half of its absolute value
            let underline_y = baseline_y - shaped.descent / 2.0;
            let mut builder = tiny_skia::PathBuilder::new();
            builder.move_to(data.x, underline_y);
            builder.line_to(data.x + shaped.width, underline_y);

            if let Some(underline_path) = builder.finish() {
                let stroke = tiny_skia::Stroke {
                    width: data.font_size * 0.08,
                    line_cap: tiny_skia::LineCap::Round,
                    ..Default::default()
                };
                self.pixmap.stroke_path(
                    &underline_path,
                    text_paint,
                    &stroke,
                    Transform::identity(),
                    clip_mask,
                );
            }
        }

        // Draw strikethrough if present
        if run.strikethrough {
            // Position strikethrough according to libass formula: baseline - ascent/3
            // baseline_y is already calculated as data.y + (*shaped).baseline
            let strike_y = baseline_y - shaped.ascent / 3.0;
            let mut builder = tiny_skia::PathBuilder::new();
            builder.move_to(data.x, strike_y);
            builder.line_to(data.x + shaped.width, strike_y);

            if let Some(strike_path) = builder.finish() {
                let stroke = tiny_skia::Stroke {
                    width: data.font_size * 0.06,
                    line_cap: tiny_skia::LineCap::Round,
                    ..Default::default()
                };
                self.pixmap.stroke_path(
                    &strike_path,
                    text_paint,
                    &stroke,
                    Transform::identity(),
                    clip_mask,
                );
            }
        }
    }
}
