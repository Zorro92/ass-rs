//! `\clip` and `\iclip` with a drawing, as libass applies them
//! (`blend_vector_clip`): the drawing is rasterized once, and each bitmap is
//! multiplied by its coverage, or by what is left of it for `\iclip`.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::{crop, part, placement, Region};
use crate::backends::coverage::{ops::Positioned, CoverageTile, RenderBitmap};
use crate::backends::lanes;
use crate::backends::pixel_memory::PixelMemory;

mod multiply;
use multiply::{multiply, Multiply};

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

    /// `bitmap` cut to the shape, or to what lies outside it (`inverse`), in
    /// this `memory`. `None` when nothing of it is left.
    #[must_use]
    pub(crate) fn clip_bitmap(
        &self,
        bitmap: RenderBitmap,
        inverse: bool,
        memory: &mut PixelMemory,
    ) -> Option<RenderBitmap> {
        let (x, y, width, height) = placement(&bitmap);
        let Some(overlap) = self.overlap((x, y), (width, height)) else {
            return inverse.then_some(bitmap);
        };
        let region = if inverse {
            (0, 0, width, height)
        } else {
            overlap
        };
        let (left, top, right, bottom) = region;
        Some(part(&bitmap, region, |pixels, stride, channels| {
            let mut pixels = crop(pixels, stride, channels, region, |bytes| {
                memory.empty(bytes)
            });
            let (corner, size) = ((x + left, y + top), (right - left, bottom - top));
            self.multiply_under(&mut pixels, channels, corner, size, inverse);
            memory.share(pixels)
        }))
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
        let parts = rows.zip(mask_rows).map(|(row, mask_row)| {
            let (row, mask_row) = (&mut row[columns.clone()], &mask_row[tile_x..]);
            let pixels = row.len() / channels;
            (row, &mask_row[..pixels])
        });
        if channels > 1 {
            for (row, mask_row) in parts {
                for (pixel, &covered) in row.chunks_exact_mut(channels).zip(mask_row) {
                    let kept = if inverse { !covered } else { covered };
                    pixel.iter_mut().for_each(|value| multiply(value, kept));
                }
            }
        } else if inverse {
            lanes::run(Multiply::<_, true>(parts));
        } else {
            lanes::run(Multiply::<_, false>(parts));
        }
    }
}

#[cfg(test)]
mod tests;
