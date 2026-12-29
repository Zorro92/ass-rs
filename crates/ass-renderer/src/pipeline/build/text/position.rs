//! Per-segment positioning for the software pipeline: anchoring lines,
//! applying alignment offsets, and advancing the line pen.

use super::super::transition::Transition;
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
    /// later segments continue from it. A `Banner` or `Scroll` effect moves
    /// the block on its axis (see `apply_transition`).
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
        let (x, block_top) = match ctx.transition {
            Some(transition) => self.apply_transition(
                transition,
                (x, block_top),
                line_width,
                layout,
                ctx,
                alignment,
            ),
            None => (x, block_top),
        };
        if pen.needs_initial_position {
            pen.current_x = x;
            pen.needs_initial_position = false;
        }
        let baseline = block_top + layout.line_top + layout.line_ascent;
        (pen.current_x, baseline - shaped.baseline)
    }

    /// Move a line's start and its block's top by `transition`, as libass
    /// does: a banner puts the block's left edge at `PlayResX - shift` (or
    /// its right edge at `shift`) and lines the lines up inside it by their
    /// alignment; a scroll puts the block's top at `bottom - shift` (or its
    /// bottom at `top + shift`).
    fn apply_transition(
        &self,
        transition: Transition,
        (x, block_top): (f32, f32),
        line_width: f32,
        layout: &LineLayout,
        ctx: &RunCtx,
        alignment: u8,
    ) -> (f32, f32) {
        match transition {
            Transition::Banner {
                left_to_right,
                shift,
            } => {
                let block_left = if left_to_right {
                    shift * ctx.scale_x - layout.block_width
                } else {
                    (self.play_res_x - shift) * ctx.scale_x
                };
                let justify = match alignment % 3 {
                    1 => 0.0,
                    2 => 0.5,
                    _ => 1.0,
                };
                let x = block_left + justify * (layout.block_width - line_width);
                (x, block_top)
            }
            Transition::Scroll {
                down,
                top,
                bottom,
                shift,
            } => {
                let block_top = if down {
                    (top + shift) * ctx.scale_y - layout.block_height
                } else {
                    (bottom - shift) * ctx.scale_y
                };
                (x, block_top)
            }
        }
    }
}
