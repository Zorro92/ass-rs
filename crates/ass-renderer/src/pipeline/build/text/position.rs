//! Where an event's lines go: they form one block, which its alignment, its
//! place or the margins, and its transition effect put on the screen.

use super::super::transition::Transition;
use super::types::RunCtx;
use crate::utils::to_64ths;

/// The room that an event's lines take up together, in square pixels.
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
    /// `alignment`: whole 64ths of a pixel from `start`, which is the left
    /// margin, or the block itself if it is not placed by its margins.
    pub(super) fn line_left(&self, width: f32, alignment: u8, start: Option<f32>) -> f32 {
        let justify = match alignment % 3 {
            1 => 0.0,
            2 => 0.5,
            _ => 1.0,
        };
        let start = start.unwrap_or(self.left);
        start + to_64ths(self.left - start + justify * (self.width - width))
    }

    /// The top of the first line, which is `ascent` high above its baseline.
    /// The baseline is at a whole 64th of a pixel.
    pub(super) fn first_line_top(&self, ascent: f32) -> f32 {
        to_64ths(self.top + ascent) - ascent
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
        let (scale_x, scale_y) = ctx.scales.square;
        match ctx.transition {
            Some(Transition::Banner {
                left_to_right,
                shift,
            }) => {
                left = if left_to_right {
                    shift * scale_x - width
                } else {
                    (self.play_res_x - shift) * scale_x
                };
            }
            Some(Transition::Scroll {
                down,
                top: band_top,
                bottom: band_bottom,
                shift,
            }) => {
                top = if down {
                    (band_top + shift) * scale_y - height
                } else {
                    (band_bottom - shift) * scale_y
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

#[cfg(test)]
mod tests {
    use super::Block;

    fn block(left: f32, top: f32) -> Block {
        Block {
            left,
            top,
            width: 100.0,
            height: 40.0,
        }
    }

    #[test]
    fn lines_start_whole_64ths_from_the_margin() {
        let block = block(20.5 / 64.0 + 0.3, 0.0);
        assert_eq!(block.line_left(100.0, 1, Some(0.3)), 0.3 + 20.0 / 64.0);
        let narrower = 100.0 - 2.0 / 64.0;
        assert_eq!(block.line_left(narrower, 2, Some(0.3)), 0.3 + 22.0 / 64.0);
        assert_eq!(block.line_left(narrower, 3, Some(0.3)), 0.3 + 22.0 / 64.0);
    }

    #[test]
    fn lines_of_a_placed_block_are_whole_64ths_from_its_edge() {
        let block = block(0.3, 0.0);
        assert_eq!(block.line_left(100.0, 2, None), 0.3);
        assert_eq!(
            block.line_left(100.0 - 3.0 / 64.0, 2, None),
            0.3 + 2.0 / 64.0
        );
    }

    #[test]
    fn the_first_baseline_is_at_a_whole_64th() {
        assert_eq!(block(0.0, 10.3).first_line_top(4.0) + 4.0, 915.0 / 64.0);
        assert_eq!(block(0.0, 0.5 / 64.0).first_line_top(4.0), 0.0);
    }
}
