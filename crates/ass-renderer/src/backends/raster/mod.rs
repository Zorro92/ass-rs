//! Scanline coverage rasterizer: glyph outline → 8-bit coverage bitmap.
//!
//! This is the in-house replacement for tiny-skia's general path filler on the
//! hot text path. It uses the signed-area accumulation technique (as in
//! FreeType's smooth rasterizer and Raph Levien's font-rs): each edge deposits
//! signed area/coverage deltas into an accumulation buffer, and a single per-row
//! prefix sum yields exact-area anti-aliased coverage. Fill uses the non-zero
//! winding rule (`coverage = min(|accumulated|, 1)`), which is what glyph
//! outlines need.
//!
//! Working in coverage (A8) rather than RGBA lets a layer's geometry be
//! rasterized once and cached, then colourized and blended cheaply every frame —
//! the basis for beating libass on animation-heavy content.

mod cells;

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use cells::Cells;

/// Accumulation-buffer scanline rasterizer producing an A8 coverage bitmap of a
/// fixed `width × height`.
pub struct Rasterizer {
    width: usize,
    height: usize,
    cells: Cells,
}

impl Rasterizer {
    /// Create a rasterizer for a `width × height` coverage bitmap.
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            cells: Cells::new(width, height),
        }
    }

    /// Add a straight edge between two points in pixel coordinates.
    ///
    /// Edges may be supplied in any order; their signed contributions combine so
    /// that a closed contour yields correct non-zero-winding coverage. What
    /// lies beyond the bitmap's sides counts as if it ran along them.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        for side in [0.0, self.width as f32] {
            if x0.min(x1) < side && x0.max(x1) > side {
                let y = y0 + (side - x0) / (x1 - x0) * (y1 - y0);
                self.line(x0, y0, side, y);
                self.line(side, y, x1, y1);
                return;
            }
        }
        // Orient the edge top-to-bottom; `dir` records the original winding.
        let (dir, mut x, top_y, bot_x, bot_y) = if y0 <= y1 {
            (1.0_f32, x0, y0, x1, y1)
        } else {
            (-1.0_f32, x1, y1, x0, y0)
        };
        let dy_total = bot_y - top_y;
        if dy_total <= 0.0 {
            return; // horizontal edge: no vertical coverage
        }
        let dxdy = (bot_x - x) / dy_total;

        // Clip to the top of the bitmap.
        let mut y_top = top_y;
        if y_top < 0.0 {
            x += -y_top * dxdy;
            y_top = 0.0;
        }
        let y_bot = bot_y.min(self.height as f32);
        if y_bot <= y_top {
            return;
        }

        let w = self.width as f32;
        // Nothing from here on is negative, so the conversions round down.
        let mut top = y_top;
        for y in y_top as i32..round_up(y_bot) {
            let bottom = ((y + 1) as f32).min(y_bot);
            let dy = bottom - top;
            top = bottom;
            let x_next = x + dxdy * dy;
            let d = dy * dir;

            // Clamp the x-span into the bitmap: an edge beyond a side runs
            // along it.
            let xc = x.clamp(0.0, w);
            let xnc = x_next.clamp(0.0, w);
            let (xa, xb) = if xc < xnc { (xc, xnc) } else { (xnc, xc) };

            let (first, last) = (xa as i32, round_up(xb));
            let (xa_floor, columns) = (first as f32, last - first);

            if columns <= 1 {
                // The edge stays within a single pixel column.
                let xmf = 0.5 * (xc + xnc) - xa_floor;
                let cells = self.cells.edge(y as usize, first as usize, 1);
                cells[0] += d * (1.0 - xmf);
                cells[1] += d * xmf;
            } else {
                // The edge spans several columns: split d into the entry-cell
                // area, a constant run, and the exit-cell area (trapezoid areas).
                let s = (xb - xa).recip();
                let x0f = xa - xa_floor;
                let a_m = 1.0 - x0f;
                let am = 0.5 * s * a_m * a_m;
                let x1f = xb - last as f32 + 1.0;
                let bm = 0.5 * s * x1f * x1f;

                let cells = self
                    .cells
                    .edge(y as usize, first as usize, columns as usize);
                cells[0] += d * am;
                if columns == 2 {
                    cells[1] += d * (1.0 - am - bm);
                } else {
                    let a0 = s * (1.5 - x0f);
                    cells[1] += d * (a0 - am);
                    let end = columns as usize - 1;
                    for cell in &mut cells[2..end] {
                        *cell += d * s;
                    }
                    let a1 = a0 + (columns as f32 - 3.0) * s;
                    cells[end] += d * (1.0 - a1 - bm);
                }
                cells[columns as usize] += d * bm;
            }

            x = x_next;
        }
    }

    /// Add a quadratic Bézier, flattened to line segments.
    pub fn quad(&mut self, x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32) {
        // Subdivisions from the control-point deviation (~0.2px flatness).
        let dev = ((x0 - 2.0 * cx + x1).powi(2) + (y0 - 2.0 * cy + y1).powi(2)).sqrt();
        let n = (1 + (dev / 0.8).sqrt() as usize).clamp(1, 64);
        let (mut px, mut py) = (x0, y0);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let mt = 1.0 - t;
            let a = mt * mt;
            let b = 2.0 * mt * t;
            let c = t * t;
            let nx = a * x0 + b * cx + c * x1;
            let ny = a * y0 + b * cy + c * y1;
            self.line(px, py, nx, ny);
            px = nx;
            py = ny;
        }
    }

    /// Add a cubic Bézier, flattened to line segments.
    #[allow(clippy::too_many_arguments)]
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
        let d1 = ((x0 - 2.0 * c1x + c2x).powi(2) + (y0 - 2.0 * c1y + c2y).powi(2)).sqrt();
        let d2 = ((c1x - 2.0 * c2x + x1).powi(2) + (c1y - 2.0 * c2y + y1).powi(2)).sqrt();
        let n = (1 + ((d1 + d2) / 0.8).sqrt() as usize).clamp(1, 96);
        let (mut px, mut py) = (x0, y0);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let mt = 1.0 - t;
            let a = mt * mt * mt;
            let b = 3.0 * mt * mt * t;
            let c = 3.0 * mt * t * t;
            let e = t * t * t;
            let nx = a * x0 + b * c1x + c * c2x + e * x1;
            let ny = a * y0 + b * c1y + c * c2y + e * y1;
            self.line(px, py, nx, ny);
            px = nx;
            py = ny;
        }
    }

    /// Resolve the accumulation buffer into an A8 coverage bitmap
    /// (`width * height` bytes, row-major).
    #[must_use]
    pub fn finish(&self) -> Vec<u8> {
        self.cells.coverage()
    }
}

/// `x`, which isn't negative, rounded up. Unlike `ceil`, this takes no call to
/// a library function on processors without SSE4.1.
fn round_up(x: f32) -> i32 {
    let down = x as i32;
    down + i32::from((down as f32) < x)
}

#[cfg(test)]
mod tests;
