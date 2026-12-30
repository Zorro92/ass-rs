//! A8 coverage tiles for the software backend.
//!
//! A text layer's fill and outline are rasterized to 8-bit coverage once, then
//! composited with the current colour/alpha at the current screen position. This
//! separates the expensive vector rasterization (which depends only on the
//! glyph *geometry*) from the cheap per-frame compositing (which carries colour,
//! alpha and position). Layers whose geometry is unchanged between frames — the
//! common animated case (`\move`, `\fad`, colour `\t`, karaoke) — can then reuse
//! a cached tile and only re-composite, the way libass does, instead of
//! re-rasterizing every frame.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use tiny_skia::{Path, PathSegment};

use crate::backends::raster::{has_mask, Grid, Rasterizer};

mod blend;
pub(crate) mod clip;
mod composite;
pub(crate) mod ops;

pub use composite::{composite, composite_bitmap};

/// An area of whole pixels: its first column and row, and the ones after its
/// last.
pub(crate) type PixelArea = (i32, i32, i32, i32);

/// An 8-bit coverage tile: `width * height` alpha samples, row-major.
///
/// The coverage is `Arc`-shared so a cached tile can be emitted as a
/// [`RenderBitmap`] (or composited) without copying the buffer.
#[derive(Clone)]
pub struct CoverageTile {
    /// Tile width in pixels.
    pub width: u32,
    /// Tile height in pixels.
    pub height: u32,
    /// `width * height` coverage bytes (0 = empty, 255 = fully covered).
    pub data: Arc<Vec<u8>>,
}

/// A positioned bitmap — the renderer's libass-`ASS_Image`-style output unit. A
/// frame is a list of these; the caller (or [`composite_bitmap`]) blends them.
///
/// Text and drawings are `Coverage` (A8 + one colour): producing it from a cached
/// tile is an `Arc` clone, so geometry-static animated layers cost almost nothing
/// per frame. Raster layers and [`crate::pipeline::VectorData`] with a border mix
/// colours and are `Rgba` tiles.
#[derive(Clone)]
pub enum RenderBitmap {
    /// An 8-bit coverage mask plus a single straight RGBA colour.
    Coverage {
        /// Bitmap width in pixels.
        width: u32,
        /// Bitmap height in pixels.
        height: u32,
        /// `width * height` A8 coverage bytes.
        coverage: Arc<Vec<u8>>,
        /// Destination x of the top-left, in frame pixels.
        x: i32,
        /// Destination y of the top-left, in frame pixels.
        y: i32,
        /// Straight (non-premultiplied) RGBA colour applied through the coverage.
        color: [u8; 4],
    },
    /// A pre-composited premultiplied-RGBA tile (`width * height * 4` bytes).
    Rgba {
        /// Bitmap width in pixels.
        width: u32,
        /// Bitmap height in pixels.
        height: u32,
        /// `width * height * 4` premultiplied RGBA bytes.
        pixels: Arc<Vec<u8>>,
        /// Destination x of the top-left, in frame pixels.
        x: i32,
        /// Destination y of the top-left, in frame pixels.
        y: i32,
    },
}

impl RenderBitmap {
    /// Move the bitmap down by `rows` pixels, or up if negative.
    pub(crate) fn move_down(&mut self, rows: i32) {
        let (Self::Coverage { y, .. } | Self::Rgba { y, .. }) = self;
        *y = y.saturating_add(rows);
    }
}

impl CoverageTile {
    /// Rasterize a screen-space `path` to a coverage tile.
    ///
    /// Returns the tile plus the integer `(x, y)` at which it must be
    /// composited. The path's sub-pixel position is baked into the coverage, so
    /// compositing at the returned integer offset reproduces the anti-aliasing
    /// of a direct fill at the original position. Returns `None` for an empty or
    /// unrasterizable path.
    #[must_use]
    pub fn rasterize(path: &Path) -> Option<(Self, i32, i32)> {
        Self::rasterize_pair(path, None, None)
    }

    /// The pixels of libass's whole mask of `path`, or of a border whose other
    /// side is the `second` one. `None` for one that it does not make.
    pub(crate) fn area(path: &Path, second: Option<&Path>) -> Option<PixelArea> {
        Some(grid(&outline(path), second.map(outline).as_ref())?.tiles())
    }

    /// Rasterize what either `path` or the `second` one covers, or the part of
    /// it in the area `cut`.
    ///
    /// A border has two independent windings on one grid. Both outlines
    /// determine the grid even if only one intersects the requested area.
    ///
    /// The tile ends at the outlines, unless there is something left of their
    /// lines in the rest of the last tile of libass's grid.
    pub(crate) fn rasterize_pair(
        path: &Path,
        second: Option<&Path>,
        cut: Option<PixelArea>,
    ) -> Option<ops::Positioned> {
        let first = outline(path);
        let second = second.map(outline);
        let grid = grid(&first, second.as_ref())?;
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
        let render = |side: Rasterizer| {
            let tile = Self {
                width: (right - left) as u32,
                height: (bottom - top) as u32,
                data: Arc::new(side.render((left, top, right, bottom), grid)),
            };
            (tile, left, top)
        };
        let mut tile = render(first);
        if let Some(side) = second {
            tile = ops::union(&tile, &render(side));
        }
        ops::trim(&mut tile.0, size);
        Some(tile)
    }
}

/// The grid that two sides of a shape are drawn on, or `None` for nothing and
/// for a shape that is too large to be drawn.
fn grid(first: &Rasterizer, second: Option<&Rasterizer>) -> Option<Grid> {
    first
        .grid(second)
        .filter(|grid| has_mask(size(grid.tiles())))
}

/// The width and height of an area.
pub(crate) fn size((left, top, right, bottom): PixelArea) -> (i64, i64) {
    let length = |start: i32, end: i32| i64::from(end) - i64::from(start);
    (length(left, right), length(top, bottom))
}

/// Close each contour in screen coordinates before clipping to a window.
fn outline(path: &Path) -> Rasterizer {
    let mut raster = Rasterizer::default();
    let mut start = tiny_skia::Point::zero();
    let mut cur = start;
    for segment in path.segments() {
        cur = match segment {
            PathSegment::MoveTo(p) => {
                raster.line(cur.x, cur.y, start.x, start.y);
                start = p;
                p
            }
            PathSegment::LineTo(p) => {
                raster.line(cur.x, cur.y, p.x, p.y);
                p
            }
            PathSegment::QuadTo(c, p) => {
                raster.quad(cur.x, cur.y, c.x, c.y, p.x, p.y);
                p
            }
            PathSegment::CubicTo(a, b, p) => {
                raster.cubic(cur.x, cur.y, a.x, a.y, b.x, b.y, p.x, p.y);
                p
            }
            PathSegment::Close => {
                raster.line(cur.x, cur.y, start.x, start.y);
                start
            }
        };
    }
    raster.line(cur.x, cur.y, start.x, start.y);
    raster
}

#[cfg(test)]
mod golden;

#[cfg(test)]
mod tests {
    use super::{composite, Arc, CoverageTile};

    /// A window of a shape holds the same coverage as the whole tile, also
    /// where shallow and steep edges cross its sides.
    #[test]
    fn a_window_of_a_path_matches_the_whole_tile() {
        let mut builder = tiny_skia::PathBuilder::new();
        builder.move_to(-7.0, 9.5);
        builder.line_to(33.0, 4.25);
        builder.cubic_to(60.0, 20.0, 20.0, 30.0, 11.0, 38.0);
        builder.line_to(2.0, -6.0);
        builder.close();
        let path = builder.finish().expect("path");
        let (whole, x, y) = CoverageTile::rasterize(&path).expect("tile");
        let (window, ..) =
            CoverageTile::rasterize_pair(&path, None, Some((3, 2, 25, 20))).expect("tile");
        assert_eq!((window.width, window.height), (22, 18));
        for row in 0..18 {
            for column in 0..22 {
                let at = (row + 2 - y) * whole.width as i32 + column + 3 - x;
                let (want, got) = (
                    whole.data[at as usize],
                    window.data[(row * 22 + column) as usize],
                );
                assert_eq!(got, want, "({column}, {row})");
            }
        }
    }

    #[test]
    fn composite_blends_known_pixel() {
        // 1x1 tile, half coverage, opaque red over opaque black.
        let tile = CoverageTile {
            width: 1,
            height: 1,
            data: Arc::new(vec![128]),
        };
        let mut dst = vec![0u8, 0, 0, 255]; // premultiplied black, opaque
        composite(&mut dst, 1, 1, &tile, 0, 0, [255, 0, 0, 255]);
        // src alpha = 255*128/255 = 128; inv = 127.
        // r = 128 + 0; a = 128 + 255*127/255 = 128 + 127 = 255.
        assert_eq!(dst[0], 128, "red");
        assert_eq!(dst[1], 0, "green");
        assert_eq!(dst[2], 0, "blue");
        assert_eq!(dst[3], 255, "alpha");
    }

    #[test]
    fn composite_clips_offscreen() {
        let tile = CoverageTile {
            width: 4,
            height: 4,
            data: Arc::new(vec![255; 16]),
        };
        let mut dst = vec![0u8; 2 * 2 * 4];
        // Place mostly off the top-left; only the bottom-right tile pixel lands.
        composite(&mut dst, 2, 2, &tile, -3, -3, [10, 20, 30, 255]);
        assert_eq!(&dst[0..3], &[10, 20, 30], "the one in-bounds pixel blended");
        assert_eq!(&dst[4..8], &[0, 0, 0, 0], "neighbours untouched");
    }

    /// libass rounds masks up to tiles of 16 pixels. The lines at the bottom of
    /// this shape do not cancel out entirely in the pixel after its last one.
    #[test]
    fn a_tile_keeps_what_is_left_next_to_a_shape() {
        let mut builder = tiny_skia::PathBuilder::new();
        builder.move_to(-915.0 / 64.0, -1328.0 / 64.0);
        for (x, y) in [(-525, 1044), (942, 1042), (942, 1327), (-915, 1328)] {
            builder.line_to(x as f32 / 64.0, y as f32 / 64.0);
        }
        builder.close();
        let path = builder.finish().expect("path");
        let (tile, x, y) = CoverageTile::rasterize(&path).expect("tile");
        assert_eq!((x, y, tile.width, tile.height), (-15, -21, 32, 48));
        assert_eq!(tile.data[37 * 32 + 29..][..3], [130, 2, 2]);
    }
}
