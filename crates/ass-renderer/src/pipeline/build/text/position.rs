//! Where an event's lines go: they form one block, which its alignment, its
//! place or the margins, and its transition effect put on the screen.

use super::super::transition::Transition;
use super::types::RunCtx;

/// The room that an event's lines take up together, in frame pixels.
pub(super) struct Block {
    pub(super) left: f32,
    pub(super) top: f32,
    /// The width of the widest line.
    pub(super) width: f32,
    /// The height of all lines.
    pub(super) height: f32,
}

impl Block {
    /// Where a line of `width` starts in the block, lined up by numpad
    /// `alignment`.
    pub(super) fn line_left(&self, width: f32, alignment: u8) -> f32 {
        let justify = match alignment % 3 {
            1 => 0.0,
            2 => 0.5,
            _ => 1.0,
        };
        self.left + justify * (self.width - width)
    }
}

impl super::super::SoftwarePipeline {
    /// Place a block of `size` with the point that numpad `alignment` names on
    /// `anchor`, the `\pos`/`\move` point or one on the margins. A `Banner` or
    /// `Scroll` effect moves the block on its axis instead, as libass does: a
    /// banner puts its left edge at `PlayResX - shift` (or its right edge at
    /// `shift`), a scroll its top at `bottom - shift` (or its bottom at
    /// `top + shift`).
    pub(super) fn place_block(
        &self,
        (width, height): (f32, f32),
        anchor: (f32, f32),
        alignment: u8,
        ctx: &RunCtx,
    ) -> Block {
        let (mut left, mut top) =
            self.apply_alignment_offset(anchor.0, anchor.1, width, height, alignment);
        match ctx.transition {
            Some(Transition::Banner {
                left_to_right,
                shift,
            }) => {
                left = if left_to_right {
                    shift * ctx.scale_x - width
                } else {
                    (self.play_res_x - shift) * ctx.scale_x
                };
            }
            Some(Transition::Scroll {
                down,
                top: band_top,
                bottom: band_bottom,
                shift,
            }) => {
                top = if down {
                    (band_top + shift) * ctx.scale_y - height
                } else {
                    (band_bottom - shift) * ctx.scale_y
                };
            }
            None => {}
        }
        Block {
            left,
            top,
            width,
            height,
        }
    }
}
