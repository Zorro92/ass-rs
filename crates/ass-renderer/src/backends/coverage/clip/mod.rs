//! Rectangular `\clip` and `\iclip` on positioned bitmaps, as libass applies
//! them (`render_glyph`, `render_glyph_i`): the rectangle is rounded to whole
//! pixels and each bitmap is cropped to it (`\clip`) or split into the up to
//! four pieces around it (`\iclip`), with no anti-aliased edge. Clips to a
//! drawing are in [`shape`].

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::RenderBitmap;

mod shape;

pub use shape::ShapeMask;

/// A clip rectangle in whole frame pixels: columns `x0..x1`, rows `y0..y1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    /// `\iclip`: keep what lies outside the rectangle instead.
    pub inverse: bool,
}

/// A region of a bitmap in its own pixels: columns `x0..x1`, rows `y0..y1`.
type Region = (i32, i32, i32, i32);

impl ClipRect {
    /// The clip with corners `(x1, y1)` and `(x2, y2)` in frame pixels,
    /// rounded half away from zero like libass's `lround`.
    #[must_use]
    pub fn from_corners(x1: f32, y1: f32, x2: f32, y2: f32, inverse: bool) -> Self {
        Self {
            x0: x1.round() as i32,
            y0: y1.round() as i32,
            x1: x2.round() as i32,
            y1: y2.round() as i32,
            inverse,
        }
    }

    /// The parts of a `width` by `height` bitmap placed at `(x, y)` that stay
    /// visible in a `frame`-sized picture.
    fn visible(
        &self,
        (x, y): (i32, i32),
        (width, height): (i32, i32),
        frame: (u32, u32),
    ) -> impl Iterator<Item = Region> {
        let (frame_w, frame_h) = (
            i32::try_from(frame.0).unwrap_or(i32::MAX),
            i32::try_from(frame.1).unwrap_or(i32::MAX),
        );
        let on_screen = move |(x0, y0, x1, y1): Region| {
            (
                x0.max(-x),
                y0.max(-y),
                x1.min(frame_w - x),
                y1.min(frame_h - y),
            )
        };
        let (cx0, cx1) = (self.x0.clamp(0, frame_w) - x, self.x1.clamp(0, frame_w) - x);
        let (cy0, cy1) = (self.y0.clamp(0, frame_h) - y, self.y1.clamp(0, frame_h) - y);
        let pieces = if self.inverse {
            [
                (0, 0, cx0.min(width), height),
                (cx0.max(0), 0, cx1.min(width), cy0.min(height)),
                (cx0.max(0), cy1.max(0), cx1.min(width), height),
                (cx1.max(0), 0, width, height),
            ]
        } else {
            let mut pieces = [(0, 0, 0, 0); 4];
            pieces[0] = (cx0.max(0), cy0.max(0), cx1.min(width), cy1.min(height));
            pieces
        };
        pieces
            .into_iter()
            .take(if self.inverse { 4 } else { 1 })
            .map(on_screen)
            .filter(|&(x0, y0, x1, y1)| x1 > x0 && y1 > y0)
    }
}

/// Copy `region` out of a row-major `width`-wide buffer of `bpp`-byte pixels to
/// the `memory` for as many bytes as there are.
fn crop(
    data: &[u8],
    width: i32,
    bpp: usize,
    (x0, y0, x1, y1): Region,
    memory: impl FnOnce(usize) -> Vec<u8>,
) -> Vec<u8> {
    let to_index = |v: i32| usize::try_from(v).unwrap_or(0);
    let (stride, row) = (to_index(width) * bpp, to_index(x1 - x0) * bpp);
    let mut out = memory(row * to_index(y1 - y0));
    if row == stride {
        out.extend_from_slice(&data[to_index(y0) * row..to_index(y1) * row]);
        return out;
    }
    for y in to_index(y0)..to_index(y1) {
        let start = y * stride + to_index(x0) * bpp;
        out.extend_from_slice(&data[start..start + row]);
    }
    out
}

/// The position and size of `bitmap`: `(x, y, width, height)`.
fn placement(bitmap: &RenderBitmap) -> (i32, i32, i32, i32) {
    let (RenderBitmap::Coverage {
        x,
        y,
        width,
        height,
        ..
    }
    | RenderBitmap::Rgba {
        x,
        y,
        width,
        height,
        ..
    }) = bitmap;
    let signed = |size: u32| i32::try_from(size).unwrap_or(i32::MAX);
    (*x, *y, signed(*width), signed(*height))
}

/// The part of `bitmap` in `region` as a bitmap of its own.
fn cut(bitmap: &RenderBitmap, region: Region) -> RenderBitmap {
    part(bitmap, region, |pixels, stride, bpp| {
        Arc::new(crop(pixels, stride, bpp, region, Vec::with_capacity))
    })
}

/// The bitmap at the place of `region` in `bitmap` with what `copy` makes of the
/// pixels, which are in rows of a width and have a number of bytes each.
fn part(
    bitmap: &RenderBitmap,
    region: Region,
    copy: impl FnOnce(&[u8], i32, usize) -> Arc<Vec<u8>>,
) -> RenderBitmap {
    let (left, top, stride, _) = placement(bitmap);
    let (x0, y0, x1, y1) = region;
    let (x, y) = (left + x0, top + y0);
    let width = u32::try_from(x1 - x0).unwrap_or(0);
    let height = u32::try_from(y1 - y0).unwrap_or(0);
    match bitmap {
        RenderBitmap::Coverage {
            coverage, color, ..
        } => RenderBitmap::Coverage {
            width,
            height,
            coverage: copy(coverage, stride, 1),
            x,
            y,
            color: *color,
        },
        RenderBitmap::Rgba { pixels, .. } => RenderBitmap::Rgba {
            width,
            height,
            pixels: copy(pixels, stride, 4),
            x,
            y,
        },
    }
}

/// The visible pieces of `bitmap` under `clip` in a `frame`-sized picture. A
/// bitmap the clip leaves whole is passed on without a copy.
#[must_use]
pub fn clip_bitmap(bitmap: RenderBitmap, clip: &ClipRect, frame: (u32, u32)) -> Vec<RenderBitmap> {
    let mut pieces = Vec::new();
    for_each_piece(bitmap, clip, frame, |piece| pieces.push(piece));
    pieces
}

/// Pass the visible parts straight to the drawing pass.
pub(crate) fn for_each_piece(
    bitmap: RenderBitmap,
    clip: &ClipRect,
    frame: (u32, u32),
    mut draw: impl FnMut(RenderBitmap),
) {
    let (x, y, width, height) = placement(&bitmap);
    for region in clip.visible((x, y), (width, height), frame) {
        if region == (0, 0, width, height) {
            draw(bitmap.clone());
        } else {
            draw(cut(&bitmap, region));
        }
    }
}

/// `bitmap` cut in two at the frame's `column`: what is left of it, and the
/// rest. A side without pixels is `None`.
#[must_use]
pub fn split_bitmap(
    bitmap: RenderBitmap,
    column: i32,
) -> (Option<RenderBitmap>, Option<RenderBitmap>) {
    let (x, _, width, height) = placement(&bitmap);
    let at = column.saturating_sub(x);
    if at <= 0 {
        (None, Some(bitmap))
    } else if at >= width {
        (Some(bitmap), None)
    } else {
        let left = cut(&bitmap, (0, 0, at, height));
        (Some(left), Some(cut(&bitmap, (at, 0, width, height))))
    }
}

#[cfg(test)]
mod tests;
