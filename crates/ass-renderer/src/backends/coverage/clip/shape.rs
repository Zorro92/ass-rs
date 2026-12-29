//! `\clip` and `\iclip` with a drawing, as libass applies them
//! (`blend_vector_clip`): the drawing is rasterized once, and each bitmap is
//! multiplied by its coverage, or by what is left of it for `\iclip`.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use tiny_skia::Path;

use super::{cut, placement, Region};
use crate::backends::coverage::{CoverageTile, RenderBitmap};

/// The coverage of a clip drawing inside the frame.
pub struct ShapeMask {
    tile: CoverageTile,
    /// The frame pixel of the tile's top-left corner.
    origin: (i32, i32),
}

impl ShapeMask {
    /// Rasterize the part of `path` inside a `frame`-sized picture. Without a
    /// path, or with one beyond the frame, the mask is empty.
    #[must_use]
    pub fn new(path: Option<&Path>, frame: (u32, u32)) -> Self {
        path.and_then(|path| Self::rasterize(path, frame))
            .unwrap_or_else(|| Self {
                tile: CoverageTile {
                    width: 0,
                    height: 0,
                    data: Arc::default(),
                },
                origin: (0, 0),
            })
    }

    fn rasterize(path: &Path, (width, height): (u32, u32)) -> Option<Self> {
        let bounds = path.bounds();
        let x0 = (bounds.left().floor() as i32).max(0);
        let y0 = (bounds.top().floor() as i32).max(0);
        let x1 = (bounds.right().ceil() as i32).min(i32::try_from(width).ok()?);
        let y1 = (bounds.bottom().ceil() as i32).min(i32::try_from(height).ok()?);
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let (tile, x, y) = CoverageTile::rasterize_within(path, (x0, y0, x1, y1))?;
        Some(Self {
            tile,
            origin: (x, y),
        })
    }

    /// The memory the mask's coverage takes, in bytes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.tile.data.len()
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
        self.multiply(data, channels, (x, y), (width, height), inverse);
        Some(clipped)
    }

    /// Cut a `frame`-sized mask to the shape, or to what lies outside it
    /// (`inverse`).
    pub fn clip_frame_mask(&self, mask: &mut [u8], frame: (u32, u32), inverse: bool) {
        let size = (
            i32::try_from(frame.0).unwrap_or(i32::MAX),
            i32::try_from(frame.1).unwrap_or(i32::MAX),
        );
        if !inverse {
            let (x0, y0, x1, y1) = self.overlap((0, 0), size).unwrap_or_default();
            for (y, row) in (0..).zip(mask.chunks_exact_mut(frame.0 as usize)) {
                if (y0..y1).contains(&y) {
                    row[..x0 as usize].fill(0);
                    row[x1 as usize..].fill(0);
                } else {
                    row.fill(0);
                }
            }
        }
        self.multiply(mask, 1, (0, 0), size, inverse);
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
    /// coverage or (`inverse`) by the rest of it, rounded up as libass does.
    fn multiply(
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
        for (row, mask_row) in rows.zip(mask_rows) {
            let pixels = row[columns.clone()].chunks_exact_mut(channels);
            for (pixel, &covered) in pixels.zip(&mask_row[tile_x..]) {
                let kept = u16::from(if inverse { 255 - covered } else { covered });
                for channel in pixel {
                    *channel = ((u16::from(*channel) * kept + 255) >> 8) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
