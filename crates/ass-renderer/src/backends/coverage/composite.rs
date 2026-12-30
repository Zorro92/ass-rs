//! Compositing of coverage tiles and positioned bitmaps onto a frame buffer.
//!
//! Source-over blends an A8 coverage tile (with a straight colour) or a
//! [`RenderBitmap`] onto a premultiplied-RGBA8 frame, reusing the low-level
//! blend helpers in [`super::blend`].

use super::blend::{blend_row, mul255};
use super::{CoverageTile, RenderBitmap};

/// The first and the end of the rows or columns of a tile that lie in the
/// frame, when the tile is `size` pixels long and starts at `start`. None do
/// when the end isn't after the first.
fn shown(start: i32, size: u32, frame: u32) -> (i32, i32) {
    let end = (frame as i32).saturating_sub(start);
    (0_i32.saturating_sub(start).max(0), end.min(size as i32))
}

/// Source-over an A8 `cov` (`cov_w * cov_h`) onto a premultiplied-RGBA8 buffer at
/// `(x, y)` using a straight (non-premultiplied) `color`.
///
/// `dst` is `dst_w * dst_h * 4` bytes in tiny-skia's premultiplied RGBA layout.
/// The paint is premultiplied once, then scaled by each pixel's coverage — the
/// same result as filling the path directly with a solid-colour paint.
fn composite_coverage(
    dst: &mut [u8],
    dst_dim: (u32, u32),
    src: (&[u8], u32, u32),
    pos: (i32, i32),
    color: [u8; 4],
) {
    let pa = u16::from(color[3]);
    if pa == 0 {
        return;
    }
    let pr = mul255(u16::from(color[0]), pa);
    let pg = mul255(u16::from(color[1]), pa);
    let pb = mul255(u16::from(color[2]), pa);

    let (dst_w, dst_h) = dst_dim;
    let (cov, cov_w, cov_h) = src;
    let (x, y) = pos;

    // Clip the tile against the destination once so the row blend is bounds-free.
    let (tw, dw) = (cov_w as i32, dst_w as i32);
    let (ty0, ty1) = shown(y, cov_h, dst_h);
    let (tx0, tx1) = shown(x, cov_w, dst_w);
    if ty1 <= ty0 || tx1 <= tx0 {
        return;
    }
    let run = (tx1 - tx0) as usize;
    for ty in ty0..ty1 {
        let tile_base = (ty * tw + tx0) as usize;
        let cov_row = &cov[tile_base..tile_base + run];
        let dst_start = ((y + ty) * dw + x + tx0) as usize * 4;
        blend_row(dst, dst_start, cov_row, pr, pg, pb, pa);
    }
}

/// Composite an A8 coverage tile at `(x, y)` in `color` (see the private
/// `composite_coverage` helper).
pub fn composite(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    tile: &CoverageTile,
    x: i32,
    y: i32,
    color: [u8; 4],
) {
    composite_coverage(
        dst,
        (dst_w, dst_h),
        (&tile.data, tile.width, tile.height),
        (x, y),
        color,
    );
}

/// Composite a [`RenderBitmap`] at its own position onto a premultiplied-RGBA8
/// frame buffer with source-over blending.
pub fn composite_bitmap(dst: &mut [u8], dst_w: u32, dst_h: u32, bmp: &RenderBitmap) {
    match bmp {
        RenderBitmap::Coverage {
            width,
            height,
            coverage,
            x,
            y,
            color,
        } => composite_coverage(
            dst,
            (dst_w, dst_h),
            (coverage, *width, *height),
            (*x, *y),
            *color,
        ),
        RenderBitmap::Rgba {
            width,
            height,
            pixels,
            x,
            y,
        } => composite_rgba(dst, (dst_w, dst_h), (pixels, *width, *height), (*x, *y)),
    }
}

/// Source-over a premultiplied-RGBA `src` tile onto a premultiplied-RGBA frame.
fn composite_rgba(dst: &mut [u8], dst_dim: (u32, u32), src: (&[u8], u32, u32), pos: (i32, i32)) {
    let (dst_w, dst_h) = dst_dim;
    let (pixels, sw, sh) = src;
    let (x, y) = pos;
    let (tw, dw) = (sw as i32, dst_w as i32);
    let (ty0, ty1) = shown(y, sh, dst_h);
    let (tx0, tx1) = shown(x, sw, dst_w);
    if ty1 <= ty0 || tx1 <= tx0 {
        return;
    }
    for ty in ty0..ty1 {
        let mut si = ((ty * tw + tx0) as usize) * 4;
        let mut di = ((y + ty) * dw + x + tx0) as usize * 4;
        for _ in tx0..tx1 {
            let sa = u16::from(pixels[si + 3]);
            if sa != 0 {
                let inv = 255 - sa;
                dst[di] = (u16::from(pixels[si]) + mul255(u16::from(dst[di]), inv)) as u8;
                dst[di + 1] =
                    (u16::from(pixels[si + 1]) + mul255(u16::from(dst[di + 1]), inv)) as u8;
                dst[di + 2] =
                    (u16::from(pixels[si + 2]) + mul255(u16::from(dst[di + 2]), inv)) as u8;
                dst[di + 3] =
                    (u16::from(pixels[si + 3]) + mul255(u16::from(dst[di + 3]), inv)) as u8;
            }
            si += 4;
            di += 4;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{composite_coverage, composite_rgba};

    const PLACES: [i32; 8] = [i32::MIN, i32::MIN + 1, -2, -1, 0, 2, 3, i32::MAX];

    /// Draw a tile of 2 by 2 pixels at each place and expect the frame of 3 by
    /// 3 pixels to have only those of its pixels that lie in it.
    fn check(draw: impl Fn(&mut [u8], (i32, i32))) {
        for (x, y) in PLACES.iter().flat_map(|x| PLACES.map(|y| (*x, y))) {
            let mut frame = [0_u8; 3 * 3 * 4];
            draw(&mut frame, (x, y));
            for (index, pixel) in frame.chunks(4).enumerate() {
                let (column, row) = (index as i64 % 3, index as i64 / 3);
                let along = |start: i32, at: i64| (0..2).contains(&(at - i64::from(start)));
                let expected = if along(x, column) && along(y, row) {
                    255
                } else {
                    0
                };
                assert_eq!(pixel, [expected; 4], "{column},{row} of a tile at {x},{y}");
            }
        }
    }

    #[test]
    fn coverage_shows_only_where_it_lies_in_the_frame() {
        let tile = [255; 4];
        check(|frame, place| composite_coverage(frame, (3, 3), (&tile, 2, 2), place, [255; 4]));
    }

    #[test]
    fn a_picture_shows_only_where_it_lies_in_the_frame() {
        let tile = [255; 16];
        check(|frame, place| composite_rgba(frame, (3, 3), (&tile, 2, 2), place));
    }
}
