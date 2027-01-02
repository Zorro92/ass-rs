//! `\clip` and `\iclip` with a drawing, as libass applies them
//! (`blend_vector_clip`): the drawing is rasterized once, and each bitmap is
//! multiplied by its coverage, or by what is left of it for `\iclip`.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::{cut, placement, Region};
use crate::backends::coverage::{ops::Positioned, CoverageTile, RenderBitmap};

/// The coverage of a clip drawing inside the frame.
pub struct ShapeMask {
    tile: CoverageTile,
    /// The frame pixel of the tile's top-left corner.
    origin: (i32, i32),
}

impl ShapeMask {
    /// The mask with the coverage of a tile at its place in the frame, or of
    /// nothing.
    #[must_use]
    pub fn new(tile: Option<Positioned>) -> Self {
        let (tile, x, y) = tile.unwrap_or_else(|| {
            let nothing = CoverageTile {
                width: 0,
                height: 0,
                data: Arc::default(),
            };
            (nothing, 0, 0)
        });
        Self {
            tile,
            origin: (x, y),
        }
    }

    /// The memory the mask's coverage takes, in bytes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.tile.data.capacity()
    }

    /// `bitmap` cut to the shape, or to what lies outside it (`inverse`).
    /// `None` when nothing of it is left.
    #[must_use]
    pub fn clip_bitmap(&self, bitmap: RenderBitmap, inverse: bool) -> Option<RenderBitmap> {
        let (x, y, width, height) = placement(&bitmap);
        let Some(region) = self.overlap((x, y), (width, height)) else {
            return inverse.then_some(bitmap);
        };
        let mut clipped = if inverse {
            bitmap
        } else {
            cut(&bitmap, region)
        };
        let (x, y, width, height) = placement(&clipped);
        let (data, channels) = match &mut clipped {
            RenderBitmap::Coverage { coverage, .. } => (coverage, 1),
            RenderBitmap::Rgba { pixels, .. } => (pixels, 4),
        };
        let data = Arc::make_mut(data);
        self.multiply_under(data, channels, (x, y), (width, height), inverse);
        Some(clipped)
    }

    /// The part of the bitmap at `(x, y)` that lies under the mask's tile, in
    /// the bitmap's own pixels.
    fn overlap(&self, (x, y): (i32, i32), (width, height): (i32, i32)) -> Option<Region> {
        let (left, top) = (self.origin.0 - x, self.origin.1 - y);
        let region = (
            left.max(0),
            top.max(0),
            (left + self.tile.width as i32).min(width),
            (top + self.tile.height as i32).min(height),
        );
        (region.0 < region.2 && region.1 < region.3).then_some(region)
    }

    /// Multiply the pixels under the tile, of `channels` bytes each, by its
    /// coverage or (`inverse`) by the rest of it.
    fn multiply_under(
        &self,
        data: &mut [u8],
        channels: usize,
        (x, y): (i32, i32),
        size: (i32, i32),
        inverse: bool,
    ) {
        let Some((x0, y0, x1, y1)) = self.overlap((x, y), size) else {
            return;
        };
        let (stride, tile_stride) = (size.0 as usize * channels, self.tile.width as usize);
        let columns = x0 as usize * channels..x1 as usize * channels;
        let tile_x = (x0 + x - self.origin.0) as usize;
        let tile_y = (y0 + y - self.origin.1) as usize;
        let rows = data
            .chunks_exact_mut(stride)
            .skip(y0 as usize)
            .take((y1 - y0) as usize);
        let mask_rows = self.tile.data.chunks_exact(tile_stride).skip(tile_y);
        let flipped = if inverse { u8::MAX } else { 0 };
        for (row, mask_row) in rows.zip(mask_rows) {
            let (row, mask_row) = (&mut row[columns.clone()], &mask_row[tile_x..]);
            if channels == 1 {
                multiply_row(row, mask_row, flipped);
                continue;
            }
            for (pixel, &covered) in row.chunks_exact_mut(channels).zip(mask_row) {
                for value in pixel {
                    multiply(value, covered ^ flipped);
                }
            }
        }
    }
}

/// How many pixels are looked at together.
const BLOCK: usize = 16;

/// Multiply each value by the `mask`'s coverage over it with the bits `flipped`.
/// Most of a mask covers all or nothing.
fn multiply_row(row: &mut [u8], mask: &[u8], flipped: u8) {
    let (blocks, rest) = row.split_at_mut(row.len() / BLOCK * BLOCK);
    let (mask, last) = mask.split_at(blocks.len());
    for (values, mask) in blocks.chunks_exact_mut(BLOCK).zip(mask.chunks_exact(BLOCK)) {
        let kept: [u8; BLOCK] = core::array::from_fn(|k| mask[k] ^ flipped);
        match u128::from_ne_bytes(kept) {
            u128::MAX => {}
            0 => values.fill(0),
            _ => {
                for (value, kept) in values.iter_mut().zip(kept) {
                    multiply(value, kept);
                }
            }
        }
    }
    for (value, &covered) in rest.iter_mut().zip(last) {
        multiply(value, covered ^ flipped);
    }
}

/// Multiply `value` by what is `kept` of it, rounded up as libass does.
fn multiply(value: &mut u8, kept: u8) {
    *value = ((u16::from(*value) * u16::from(kept) + 255) >> 8) as u8;
}

#[cfg(test)]
mod tests;
