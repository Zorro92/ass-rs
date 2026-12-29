//! Per-segment positioning for the software pipeline: anchoring lines,
//! applying alignment offsets, and advancing the line pen.

use super::types::{LineLayout, Pen, RunCtx};
use crate::pipeline::shaping::ShapedText;
use crate::pipeline::tag_processor::ProcessedTags;

impl super::super::SoftwarePipeline {
    /// Compute the top-left render position of a segment.
    ///
    /// The event's lines form one block, aligned on the `\pos`/`\move`
    /// anchor or the margins. Each line sits below the ones before it, and
    /// the run's baseline is the line's baseline, as in libass. The first
    /// segment of a line seeds the pen (aligning the whole line's width);
    /// later segments continue from it.
    pub(super) fn position_segment(
        &self,
        tags: &ProcessedTags,
        shaped: &ShapedText,
        layout: &LineLayout,
        pen: &mut Pen,
        ctx: &RunCtx,
        default_alignment: u8,
    ) -> (f32, f32) {
        let alignment = tags.formatting.alignment.unwrap_or(default_alignment);
        let (anchor_x, anchor_y) = if tags.position.is_some() || tags.movement.is_some() {
            self.calculate_position_from_tags(
                tags,
                ctx.event,
                ctx.context,
                ctx.time_cs,
                default_alignment,
            )
        } else {
            self.calculate_position_from_alignment(alignment, ctx.event, ctx.context)
        };
        let line_width = if layout.is_multi_segment {
            layout.line_width
        } else {
            shaped.width
        };
        let (x, block_top) = self.apply_alignment_offset(
            anchor_x,
            anchor_y,
            line_width,
            layout.block_height,
            alignment,
        );
        if pen.needs_initial_position {
            pen.current_x = x;
            pen.needs_initial_position = false;
        }
        let baseline = block_top + layout.line_top + layout.line_ascent;
        (pen.current_x, baseline - shaped.baseline)
    }
}
