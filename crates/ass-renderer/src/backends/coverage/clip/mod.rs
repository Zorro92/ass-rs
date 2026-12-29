//! Rectangular `\clip` and `\iclip` on positioned bitmaps, as libass applies
//! them (`render_glyph`, `render_glyph_i`): the rectangle is rounded to whole
//! pixels and each bitmap is cropped to it (`\clip`) or split into the up to
//! four pieces around it (`\iclip`), with no anti-aliased edge. Clips to a
//! drawing are in [`shape`].

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec, vec::Vec};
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

    /// A `frame`-sized mask of 255 for the pixels the clip keeps and 0 for
    /// the others.
    #[must_use]
    pub fn frame_mask(&self, (width, height): (u32, u32)) -> Vec<u8> {
        let clamped = |edge: i32, size: u32| u32::try_from(edge).unwrap_or(0).min(size) as usize;
        let columns = clamped(self.x0, width)..clamped(self.x1, width);
        let rows = clamped(self.y0, height)..clamped(self.y1, height);
        let (inside, outside) = if self.inverse { (0, 255) } else { (255, 0) };
        let mut mask = vec![outside; width as usize * height as usize];
        if columns.is_empty() {
            return mask;
        }
        for row in mask
            .chunks_exact_mut(width as usize)
            .take(rows.end)
            .skip(rows.start)
        {
            row[columns.clone()].fill(inside);
        }
        mask
    }

    /// The parts of a `width` by `height` bitmap placed at `(x, y)` that stay
    /// visible in a `frame`-sized picture.
    fn visible(
        &self,
        (x, y): (i32, i32),
        (width, height): (i32, i32),
        frame: (u32, u32),
    ) -> Vec<Region> {
        let (frame_w, frame_h) = (
            i32::try_from(frame.0).unwrap_or(i32::MAX),
            i32::try_from(frame.1).unwrap_or(i32::MAX),
        );
        let on_screen = |(x0, y0, x1, y1): Region| {
            (
                x0.max(-x),
                y0.max(-y),
                x1.min(frame_w - x),
                y1.min(frame_h - y),
            )
        };
        let (cx0, cy0, cx1, cy1) = (self.x0 - x, self.y0 - y, self.x1 - x, self.y1 - y);
        let pieces = if self.inverse {
            vec![
                (0, 0, cx0.min(width), height),
                (cx0.max(0), 0, cx1.min(width), cy0.min(height)),
                (cx0.max(0), cy1.max(0), cx1.min(width), height),
                (cx1.max(0), 0, width, height),
            ]
        } else {
            vec![(cx0.max(0), cy0.max(0), cx1.min(width), cy1.min(height))]
        };
        pieces
            .into_iter()
            .map(on_screen)
            .filter(|&(x0, y0, x1, y1)| x1 > x0 && y1 > y0)
            .collect()
    }
}

/// Copy `region` out of a row-major `width`-wide buffer of `bpp`-byte pixels.
fn crop(data: &[u8], width: i32, bpp: usize, (x0, y0, x1, y1): Region) -> Arc<Vec<u8>> {
    let to_index = |v: i32| usize::try_from(v).unwrap_or(0);
    let (stride, row) = (to_index(width) * bpp, to_index(x1 - x0) * bpp);
    let mut out = Vec::with_capacity(row * to_index(y1 - y0));
    for y in to_index(y0)..to_index(y1) {
        let start = y * stride + to_index(x0) * bpp;
        out.extend_from_slice(&data[start..start + row]);
    }
    Arc::new(out)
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
            coverage: crop(coverage, stride, 1, region),
            x,
            y,
            color: *color,
        },
        RenderBitmap::Rgba { pixels, .. } => RenderBitmap::Rgba {
            width,
            height,
            pixels: crop(pixels, stride, 4, region),
            x,
            y,
        },
    }
}

/// The visible pieces of `bitmap` under `clip` in a `frame`-sized picture. A
/// bitmap the clip leaves whole is passed on without a copy.
#[must_use]
pub fn clip_bitmap(bitmap: RenderBitmap, clip: &ClipRect, frame: (u32, u32)) -> Vec<RenderBitmap> {
    let (x, y, width, height) = placement(&bitmap);
    let regions = clip.visible((x, y), (width, height), frame);
    if regions == [(0, 0, width, height)] {
        return vec![bitmap];
    }
    regions
        .into_iter()
        .map(|region| cut(&bitmap, region))
        .collect()
}

#[cfg(test)]
mod tests;
