//! Non-zero winding rasterizer using the 16 by 16 tiles of libass.

mod curves;
mod fill;
mod grid;
mod segment;
mod tree;

use curves::{point, Point};
use grid::Grid;
use segment::Segment;
use tree::Output;

/// A set of directed edges and the size of the A8 bitmap to render.
pub struct Rasterizer {
    width: usize,
    height: usize,
    lines: Vec<Segment>,
}

impl Rasterizer {
    /// Create a rasterizer for a `width × height` coverage bitmap.
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            lines: Vec::new(),
        }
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
        let curve = [(x0, y0), (cx, cy), (x1, y1)].map(point);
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
        let curve = [(x0, y0), (c1x, c1y), (c2x, c2y), (x1, y1)].map(point);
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
        let grid = Grid::new(self.lines.iter());
        Self {
            width: self.width,
            height: self.height,
            lines: self.lines.clone(),
        }
        .render([0, 0], grid)
    }

    pub(crate) fn grid(&self, second: Option<&Self>) -> Option<Grid> {
        Grid::new(
            self.lines
                .iter()
                .chain(second.into_iter().flat_map(|s| &s.lines)),
        )
    }

    pub(crate) fn render(mut self, offset: [i32; 2], grid: Option<Grid>) -> Vec<u8> {
        if self.width == 0 || self.height == 0 {
            return Vec::new();
        }
        let mut output = Output {
            width: self.width,
            height: self.height,
            data: vec![0; self.width * self.height],
        };
        if let Some(grid) = grid {
            let area = grid.prepare(&mut self.lines, offset);
            output.draw(area, &mut self.lines, 0, &mut Vec::new(), 0);
        }
        output.data
    }
}

#[cfg(test)]
mod tests;
