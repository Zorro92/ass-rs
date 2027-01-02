//! Add glyph masks and cut the fill out of a border.

use bytemuck::cast;
use wide::{u16x8, u8x16};

use crate::backends::lanes::{Lanes, Work};

use super::{CoverageTile, Positioned};

/// Add each tile inside the combined bounds, where no clipping is needed.
pub(super) struct AddTiles<'a> {
    pub(super) tiles: &'a [Positioned],
    pub(super) data: &'a mut [u8],
    pub(super) width: usize,
    pub(super) left: i32,
    pub(super) top: i32,
}

impl Work for AddTiles<'_> {
    type Output = ();

    #[inline(always)]
    fn run<L: Lanes>(self, _: L) {
        for (tile, x, y) in self.tiles {
            let left = (x - self.left) as usize;
            let top = (y - self.top) as usize;
            let width = tile.width as usize;
            if width == 0 || tile.height == 0 {
                continue;
            }
            let rows = self.data.chunks_exact_mut(self.width).skip(top);
            for (row, src) in rows.zip(tile.data.chunks_exact(width).take(tile.height as usize)) {
                combine::<true>(&mut row[left..left + width], src);
            }
        }
    }
}

/// Cut only where the fill and border overlap.
pub(super) struct Cut<'a> {
    pub(super) data: &'a mut [u8],
    pub(super) size: (u32, u32),
    pub(super) fill: (&'a CoverageTile, i32, i32),
}

impl Work for Cut<'_> {
    type Output = ();

    #[inline(always)]
    fn run<L: Lanes>(self, _: L) {
        let Self {
            data: below,
            size,
            fill: (tile, x, y),
        } = self;
        let (left, right, skipped_columns) = span(x, tile.width, size.0);
        let (top, bottom, skipped_rows) = span(y, tile.height, size.1);
        if left >= right || top >= bottom {
            return;
        }
        let rows = below.chunks_exact_mut(size.0 as usize);
        let tile_rows = tile.data.chunks_exact(tile.width as usize);
        for (row, tile_row) in rows
            .take(bottom)
            .skip(top)
            .zip(tile_rows.skip(skipped_rows))
        {
            let row = &mut row[left..right];
            combine::<false>(row, &tile_row[skipped_columns..][..row.len()]);
        }
    }
}

/// The part of an axis inside the border and how much of the fill to skip.
#[inline(always)]
fn span(start: i32, length: u32, size: u32) -> (usize, usize, usize) {
    let end = (i64::from(start) + i64::from(length)).clamp(0, i64::from(size)) as usize;
    let skipped = start.min(0).unsigned_abs() as usize;
    (start.max(0) as usize, end, skipped)
}

/// Use whole registers, which overlap at the end of a row. Compilers don't find
/// them for short rows.
#[inline(always)]
fn combine<const ADD: bool>(row: &mut [u8], src: &[u8]) {
    match row.len() {
        0..8 => {
            for (pixel, &other) in row.iter_mut().zip(src) {
                *pixel = combined::<ADD>(*pixel, other);
            }
        }
        8..16 => both_ends::<ADD, 8>(row, src),
        16..32 => both_ends::<ADD, 16>(row, src),
        _ => blocks::<ADD, 32>(row, src),
    }
}

/// Combine the first `N` pixels and the last, which are all that there are.
#[inline(always)]
fn both_ends<const ADD: bool, const N: usize>(row: &mut [u8], src: &[u8]) {
    let start = row.len() - N;
    let first = register::<ADD, N>(&row[..N], &src[..N]);
    let last = register::<ADD, N>(&row[start..], &src[start..]);
    row[..N].copy_from_slice(&first);
    row[start..].copy_from_slice(&last);
}

/// Save the last block before the loop, since its first pixels may also
/// belong to the preceding block. Only combine blocks starting before it.
#[inline(always)]
fn blocks<const ADD: bool, const N: usize>(row: &mut [u8], src: &[u8]) {
    let start = row.len() - N;
    let mut last = [0; N];
    last.copy_from_slice(&row[start..]);
    let tail = &src[start..start + N];
    for (pixel, &other) in last.iter_mut().zip(tail) {
        *pixel = combined::<ADD>(*pixel, other);
    }
    let n = (row.len() - 1) / N * N;
    for (pixel, &other) in row[..n].iter_mut().zip(&src[..n]) {
        *pixel = combined::<ADD>(*pixel, other);
    }
    row[start..].copy_from_slice(&last);
}

/// Add coverage or remove the fill at one pixel.
#[inline(always)]
fn combined<const ADD: bool>(a: u8, b: u8) -> u8 {
    if ADD {
        a.saturating_add(b)
    } else if a > b {
        a - b / 2
    } else {
        0
    }
}

/// Combine the `N` pixels of `row` and `src`, up to sixteen, in one register.
#[inline(always)]
fn register<const ADD: bool, const N: usize>(row: &[u8], src: &[u8]) -> [u8; N] {
    let [a, b] = [row, src].map(
        #[inline(always)]
        |pixels| {
            let mut all = [0; 16];
            all[..N].copy_from_slice(&pixels[..N]);
            u8x16::new(all)
        },
    );
    let out = if ADD {
        a.saturating_add(b)
    } else {
        let half = cast::<_, u8x16>(cast::<_, u16x8>(b) >> 1_u32) & u8x16::splat(127);
        (a - half) & !a.max(b).cmp_eq(b)
    };
    let mut pixels = [0; N];
    pixels.copy_from_slice(&out.to_array()[..N]);
    pixels
}

#[cfg(test)]
mod tests {
    use super::combine;

    /// Neither the overlap nor a whole final block changes a pixel twice.
    #[test]
    fn both_sides_of_a_block_boundary() {
        for width in [31, 32, 33, 64] {
            let source = vec![22; width];
            let mut row = vec![50; width];
            combine::<true>(&mut row, &source);
            assert_eq!(row, vec![72; width]);
            combine::<false>(&mut row, &source);
            assert_eq!(row, vec![61; width]);
        }
    }
}
