//! Non-zero winding rasterizer using the 16 by 16 tiles of libass.

mod bins;
mod curves;
mod fill;
mod grid;
mod output;
mod segment;
mod split;
mod tree;

use std::sync::Arc;

use super::coverage::PixelArea;
use super::pixel_memory::{PixelMemory, SMALL};
use super::whole_path::{Part, Place, WholePath};
use curves::{point, Point};
pub(crate) use grid::{has_mask, Grid};
use output::Output;
use segment::{Segment, Sides};

/// A set of directed edges and the size of the A8 bitmap to render.
#[derive(Default)]
pub struct Rasterizer {
    width: usize,
    height: usize,
    lines: Vec<Segment>,
    /// Extents before the first cut.
    bounds: grid::Bounds,
    /// Where the lines of the second side of a border start, if it has one.
    second: Option<usize>,
    /// The lines of the area that is drawn.
    list: Vec<u32>,
    /// Those of the areas that wait until then.
    waiting: Vec<u32>,
    /// The lines sorted by tile, for shapes with many short ones.
    bins: bins::Bins,
    /// Where small shapes are drawn.
    pixels: Vec<u8>,
    /// Where large ones and other large bitmaps are.
    pub(crate) memory: PixelMemory,
}

/// About as many lines as a part of a path is drawn with.
const LINES_OF_PART: usize = 4;

impl Rasterizer {
    /// Create a rasterizer for a `width × height` coverage bitmap.
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            ..Self::default()
        }
    }

    /// Go on with the edges of the one or two `sides` of a shape, with each of
    /// their contours closed. What either side covers is drawn. `place` says
    /// where a point is, in 64ths of a pixel. A side with a point that is nowhere
    /// is left out.
    pub(crate) fn set<'a>(
        &mut self,
        sides: impl Iterator<Item = &'a WholePath>,
        place: impl Fn(Place) -> Option<Place>,
    ) {
        self.lines.clear();
        self.bounds = grid::Bounds::default();
        let mut starts = [None; 2];
        for side in sides {
            let start = self.lines.len();
            let bounds = self.bounds;
            if self.add(side, &place).is_some() {
                starts = [starts[1], Some(start)];
            } else {
                self.lines.truncate(start);
                self.bounds = bounds;
            }
        }
        self.second = starts[0].and(starts[1]);
    }

    /// The bytes that are kept for the next shapes, without those for large
    /// bitmaps.
    pub(crate) fn kept_bytes(&self) -> usize {
        let lists = self.list.capacity() + self.waiting.capacity();
        self.lines.capacity() * size_of::<Segment>()
            + lists * size_of::<u32>()
            + self.bins.kept_bytes()
            + self.pixels.capacity()
    }

    /// Give back what is kept for the next shapes, but for the memory of large
    /// bitmaps.
    pub(crate) fn drop_lists(&mut self) {
        *self = Self {
            memory: core::mem::take(&mut self.memory),
            ..Self::default()
        };
    }

    /// Make a mask of `pixels` that were drawn here. Those of a small shape are
    /// copied, which leaves their memory for the next one.
    pub(crate) fn share(&mut self, mut pixels: Vec<u8>) -> Arc<Vec<u8>> {
        if pixels.capacity() <= SMALL {
            let mask = Arc::new(pixels.as_slice().to_vec());
            self.pixels = pixels;
            return mask;
        }
        if pixels.capacity() - pixels.len() > pixels.len() / 2 {
            pixels.shrink_to_fit();
        }
        self.memory.share(pixels)
    }

    /// Memory for `count` pixels without any coverage.
    fn empty_pixels(&mut self, count: usize) -> Vec<u8> {
        if count > SMALL {
            return self.memory.zeroed(count);
        }
        let mut pixels = core::mem::take(&mut self.pixels);
        pixels.clear();
        pixels.resize(count, 0);
        pixels
    }

    /// Add the edges of `path`, or some of them and return `None` if one of its
    /// points is nowhere.
    fn add(&mut self, path: &WholePath, place: impl Fn(Place) -> Option<Place>) -> Option<()> {
        self.lines.reserve(path.part_count() * LINES_OF_PART);
        let at = |point: Place| place(point).map(|(x, y)| (i64::from(x), i64::from(y)));
        let mut start = (0, 0);
        let mut pen = start;
        for part in path.parts() {
            pen = match part {
                Part::MoveTo(to) => {
                    self.edge(pen, start);
                    start = at(to)?;
                    start
                }
                Part::LineTo(to) => {
                    let to = at(to)?;
                    self.edge(pen, to);
                    to
                }
                Part::QuadTo(a, to) => {
                    let to = at(to)?;
                    self.quad_curve([pen, at(a)?, to]);
                    to
                }
                Part::CubicTo(a, b, to) => {
                    let to = at(to)?;
                    self.cubic_curve([pen, at(a)?, at(b)?, to]);
                    to
                }
                Part::Close => {
                    self.edge(pen, start);
                    start
                }
            };
        }
        self.edge(pen, start);
        Some(())
    }

    fn edge(&mut self, start: Point, end: Point) {
        if let Some(line) = Segment::new(start, end) {
            self.bounds.include(&line);
            self.lines.push(line);
        }
    }

    /// Add a directed edge in pixels, rounded to the nearest 64th.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.edge(point((x0, y0)), point((x1, y1)));
    }

    /// Add a quadratic Bézier as the lines that libass draws it with.
    pub fn quad(&mut self, x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32) {
        self.quad_curve([(x0, y0), (cx, cy), (x1, y1)].map(point));
    }

    fn quad_curve(&mut self, curve: [Point; 3]) {
        let mut pen = curve[0];
        curves::split_quad(curve, &mut |to| {
            self.edge(pen, to);
            pen = to;
        });
        self.edge(pen, curve[2]);
    }

    /// Add a cubic Bézier as the lines that libass draws it with.
    #[expect(
        clippy::too_many_arguments,
        reason = "Preserve the public coordinate API"
    )]
    pub fn cubic(
        &mut self,
        x0: f32,
        y0: f32,
        c1x: f32,
        c1y: f32,
        c2x: f32,
        c2y: f32,
        x1: f32,
        y1: f32,
    ) {
        self.cubic_curve([(x0, y0), (c1x, c1y), (c2x, c2y), (x1, y1)].map(point));
    }

    fn cubic_curve(&mut self, curve: [Point; 4]) {
        let mut pen = curve[0];
        curves::split_cubic(curve, &mut |to| {
            self.edge(pen, to);
            pen = to;
        });
        self.edge(pen, curve[3]);
    }

    /// Resolve the edges to `width * height` coverage bytes in row order.
    #[must_use]
    pub fn finish(&self) -> Vec<u8> {
        let size = [self.width, self.height];
        let Some(grid) = self.grid() else {
            return vec![0; self.width * self.height];
        };
        let mut shape = Self {
            lines: self.lines.clone(),
            second: self.second,
            ..Self::default()
        };
        shape.draw(grid, [0, 0], size, false)
    }

    /// The grid that libass draws the edges in, or `None` without any.
    pub(crate) fn grid(&self) -> Option<Grid> {
        self.bounds.grid()
    }

    /// The coverage of the pixels in `area`, in row order. The edges are used up.
    pub(crate) fn render(&mut self, area: PixelArea, grid: Grid) -> Vec<u8> {
        let (left, top, right, bottom) = area;
        let size = [right - left, bottom - top].map(|length| length.max(0) as usize);
        self.draw(grid, [left, top], size, true)
    }

    /// The coverage of a bitmap of this `size` whose corner is at `offset`.
    /// Only closed contours have a winding independent of the order of cuts.
    fn draw(&mut self, grid: Grid, offset: [i32; 2], size: [usize; 2], closed: bool) -> Vec<u8> {
        let [width, height] = size;
        if width == 0 || height == 0 {
            return Vec::new();
        }
        let mut output = Output {
            width,
            height,
            data: self.empty_pixels(width * height),
        };
        let lines = &mut self.lines;
        let area = grid.region(offset);
        let second = self.second.unwrap_or(lines.len());
        if closed && self.bins.draw(&mut output, lines, area, second) {
            return output.data;
        }
        self.list.clear();
        self.list.extend(0..lines.len() as u32);
        let sides = Sides {
            second,
            winding: [0, 0],
        };
        output.draw(lines, area, (&mut self.list, 0), sides, &mut self.waiting);
        output.data
    }
}

#[cfg(test)]
mod tests;
