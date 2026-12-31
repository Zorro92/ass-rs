//! Non-zero winding rasterizer using the 16 by 16 tiles of libass.

mod curves;
mod fill;
mod grid;
mod segment;
mod tree;

use super::coverage::PixelArea;
use super::whole_path::{Part, Place, WholePath};
use curves::{point, Point};
pub(crate) use grid::{has_mask, Grid};
use segment::{Segment, Sides};
use tree::Output;

/// A set of directed edges and the size of the A8 bitmap to render.
#[derive(Default)]
pub struct Rasterizer {
    width: usize,
    height: usize,
    lines: Vec<Segment>,
    /// Where the lines of the second side of a border start, if it has one.
    second: Option<usize>,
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

    /// The edges of `path`, which is in 64ths of a pixel, with each of its
    /// contours closed, and those of the `second` side of a border. What either
    /// one covers is drawn.
    pub(crate) fn of(path: &WholePath, second: Option<&WholePath>) -> Self {
        let mut raster = Self::default();
        raster.add(path);
        if let Some(second) = second {
            raster.second = Some(raster.lines.len());
            raster.add(second);
        }
        raster
    }

    fn add(&mut self, path: &WholePath) {
        self.lines.reserve(path.parts().count() * LINES_OF_PART);
        let at = |(x, y): Place| (i64::from(x), i64::from(y));
        let mut start = (0, 0);
        let mut pen = start;
        for part in path.parts() {
            pen = match part {
                Part::MoveTo(to) => {
                    self.edge(pen, start);
                    start = at(to);
                    start
                }
                Part::LineTo(to) => {
                    self.edge(pen, at(to));
                    at(to)
                }
                Part::QuadTo(a, to) => {
                    self.quad_curve([pen, at(a), at(to)]);
                    at(to)
                }
                Part::CubicTo(a, b, to) => {
                    self.cubic_curve([pen, at(a), at(b), at(to)]);
                    at(to)
                }
                Part::Close => {
                    self.edge(pen, start);
                    start
                }
            };
        }
        self.edge(pen, start);
    }

    fn edge(&mut self, start: Point, end: Point) {
        if let Some(line) = Segment::new(start, end) {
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
        draw(self.lines.clone(), self.second, grid, [0, 0], size)
    }

    /// The grid that libass draws the edges in, or `None` without any.
    pub(crate) fn grid(&self) -> Option<Grid> {
        Grid::new(self.lines.iter())
    }

    /// The coverage of the pixels in `area`, in row order.
    pub(crate) fn render(self, area: PixelArea, grid: Grid) -> Vec<u8> {
        let (left, top, right, bottom) = area;
        let size = [right - left, bottom - top].map(|length| length.max(0) as usize);
        draw(self.lines, self.second, grid, [left, top], size)
    }
}

/// The coverage of a bitmap of this `size` whose corner is at `offset`. The
/// lines of another side start at `second`.
fn draw(
    mut lines: Vec<Segment>,
    second: Option<usize>,
    grid: Grid,
    offset: [i32; 2],
    size: [usize; 2],
) -> Vec<u8> {
    let [width, height] = size;
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let mut output = Output {
        width,
        height,
        data: vec![0; width * height],
    };
    let area = grid.prepare(&mut lines, offset);
    let sides = Sides {
        second: second.unwrap_or(lines.len()),
        winding: [0, 0],
    };
    output.draw(area, &mut lines, 0, sides, &mut Vec::new());
    output.data
}

#[cfg(test)]
mod tests;
