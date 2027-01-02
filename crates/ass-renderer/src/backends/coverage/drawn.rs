//! Shapes as the rasterizer leaves them, in rows of whole tiles.

use super::{grid, ops, PixelArea};
use crate::backends::raster::Rasterizer;

/// A drawn shape, which may end before its rows do.
pub(crate) struct Drawn {
    pub(crate) pixels: Vec<u8>,
    /// How many pixels are from one row to the next.
    pub(crate) stride: usize,
    /// The width and height of the shape.
    pub(crate) size: (u32, u32),
    /// The pixel of its top-left corner.
    pub(crate) corner: (i32, i32),
}

impl Drawn {
    /// Draw the `shape`, or the part of it in the area `cut`.
    ///
    /// A border has two independent windings on one grid. Both outlines
    /// determine the grid even if only one intersects the requested area.
    ///
    /// The shape ends at the outlines, unless there is something left of their
    /// lines in the rest of the last tile of libass's grid.
    pub(crate) fn new(shape: &mut Rasterizer, cut: Option<PixelArea>) -> Option<Self> {
        let grid = grid(shape)?;
        let within_cut = |area: PixelArea| {
            let cut = cut.unwrap_or(area);
            let (left, top) = (area.0.max(cut.0), area.1.max(cut.1));
            (left, top, area.2.min(cut.2), area.3.min(cut.3))
        };
        let (left, top, right, bottom) = within_cut(grid.area());
        if left >= right || top >= bottom {
            return None;
        }
        let size = ((right - left) as u32, (bottom - top) as u32);
        let (.., right, bottom) = within_cut(grid.tiles());
        let whole = ((right - left) as u32, (bottom - top) as u32);
        let pixels = shape.render((left, top, right, bottom), grid);
        Some(Self {
            size: ops::trimmed(&pixels, whole, size),
            stride: whole.0 as usize,
            pixels,
            corner: (left, top),
        })
    }

    /// The pixels of the shape alone.
    pub(crate) fn packed(mut self) -> Vec<u8> {
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        if width < self.stride {
            for row in 1..height {
                let start = row * self.stride;
                let pixels = start..start + width;
                self.pixels.copy_within(pixels, row * width);
            }
        }
        self.pixels.truncate(width * height);
        self.pixels
    }
}
