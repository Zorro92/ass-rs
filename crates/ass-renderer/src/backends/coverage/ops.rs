//! Per-pixel operations that combine positioned coverage tiles.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::{CoverageTile, PixelArea};

/// A coverage tile plus the `(x, y)` of its top-left corner.
pub type Positioned = (CoverageTile, i32, i32);

/// The size of libass's masks is a multiple of this many pixels.
const SIZE_STEP: u32 = 16;

/// Call `apply` with each row of `below`, a picture `size.0` pixels wide and
/// `size.1` high, that has a part of `tile` over it: the pixels under the tile
/// and the tile's. The tile's top-left corner is at `(x, y)` of the picture.
fn under_tile(
    below: &mut [u8],
    size: (u32, u32),
    (tile, x, y): (&CoverageTile, i32, i32),
    mut apply: impl FnMut(&mut [u8], &[u8]),
) {
    let span = |start: i32, length: u32, size: u32| {
        let end = (i64::from(start) + i64::from(length)).clamp(0, i64::from(size)) as usize;
        let skipped = start.min(0).unsigned_abs() as usize;
        (start.max(0) as usize, end, skipped)
    };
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
        apply(&mut row[left..right], &tile_row[skipped_columns..]);
    }
}

/// The coverage of `tiles` added up over their combined bounds, as libass adds
/// the glyphs of a run, or `None` without a tile.
#[must_use]
pub fn sum(tiles: &[Positioned]) -> Option<Positioned> {
    if let [tile] = tiles {
        return Some(tile.clone());
    }
    let sides = |(tile, x, y): &Positioned| (*x, *y, x + tile.width as i32, y + tile.height as i32);
    let (left, top, right, bottom) = tiles.iter().map(sides).reduce(|a, b| {
        let (left, top) = (a.0.min(b.0), a.1.min(b.1));
        (left, top, a.2.max(b.2), a.3.max(b.3))
    })?;
    let (width, height) = ((right - left).unsigned_abs(), (bottom - top).unsigned_abs());
    let mut data = vec![0u8; width as usize * height as usize];
    for (tile, x, y) in tiles {
        let tile = (tile, x - left, y - top);
        under_tile(&mut data, (width, height), tile, |row, tile_row| {
            for (coverage, &other) in row.iter_mut().zip(tile_row) {
                *coverage = coverage.saturating_add(other);
            }
        });
    }
    let data = Arc::new(data);
    let tile = CoverageTile {
        width,
        height,
        data,
    };
    Some((tile, left, top))
}

/// Whether `tile` fills the whole of `area`, so that nothing can be added to it.
pub(crate) fn covers((tile, x, y): &Positioned, area: PixelArea) -> bool {
    let end = |start: i32, size: u32| i64::from(start) + i64::from(size);
    let is_around = *x <= area.0
        && *y <= area.1
        && end(*x, tile.width) >= i64::from(area.2)
        && end(*y, tile.height) >= i64::from(area.3);
    is_around && tile.data.iter().all(|&coverage| coverage == 255)
}

/// Per-pixel maximum of two positioned tiles over their combined bounds.
///
/// The border of a glyph is what either of its two outlines covers.
#[must_use]
pub fn union(a: &Positioned, b: &Positioned) -> Positioned {
    let (ta, ax, ay) = a;
    let (tb, bx, by) = b;
    let left = (*ax).min(*bx);
    let top = (*ay).min(*by);
    let right = (ax + ta.width as i32).max(bx + tb.width as i32);
    let bottom = (ay + ta.height as i32).max(by + tb.height as i32);
    let width = (right - left).unsigned_abs();
    let height = (bottom - top).unsigned_abs();
    let mut data = vec![0u8; width as usize * height as usize];
    for (tile, x, y) in [a, b] {
        let tile = (tile, x - left, y - top);
        under_tile(&mut data, (width, height), tile, |row, tile_row| {
            for (coverage, &other) in row.iter_mut().zip(tile_row) {
                *coverage = other.max(*coverage);
            }
        });
    }
    (
        CoverageTile {
            width,
            height,
            data: Arc::new(data),
        },
        left,
        top,
    )
}

/// Remove the fill's coverage from a border tile, keeping the border's position.
///
/// Mirrors libass's outline fix-up: where the border is denser than the fill,
/// half the fill's coverage is subtracted (keeping a soft seam at the glyph
/// edge); elsewhere the border is cleared.
#[must_use]
pub fn cut_fill(border: &Positioned, fill: &Positioned) -> Positioned {
    let (tb, bx, by) = border;
    let (tf, fx, fy) = fill;
    let mut data = tb.data.to_vec();
    let fill = (tf, fx - bx, fy - by);
    under_tile(&mut data, (tb.width, tb.height), fill, |row, fill_row| {
        for (coverage, &filled) in row.iter_mut().zip(fill_row) {
            *coverage = if *coverage > filled {
                *coverage - filled / 2
            } else {
                0
            };
        }
    });
    (
        CoverageTile {
            width: tb.width,
            height: tb.height,
            data: Arc::new(data),
        },
        *bx,
        *by,
    )
}

/// `tile` with `pad` empty pixels added on every side, in the same place.
#[must_use]
pub fn pad((tile, x, y): &Positioned, pad: u32) -> Positioned {
    let (width, height) = (tile.width + 2 * pad, tile.height + 2 * pad);
    let (left, inner) = (pad as usize, tile.width as usize);
    let mut data = vec![0u8; width as usize * height as usize];
    for (from, to) in tile.data.chunks_exact(inner.max(1)).zip(
        data.chunks_exact_mut((width as usize).max(1))
            .skip(pad as usize),
    ) {
        to[left..left + inner].copy_from_slice(from);
    }
    let data = Arc::new(data);
    let offset = i32::try_from(pad).unwrap_or(0);
    let tile = CoverageTile {
        width,
        height,
        data,
    };
    (tile, x - offset, y - offset)
}

/// Cut `tile` to `size`, unless something in it is outside of that.
pub(super) fn trim(tile: &mut CoverageTile, size: (u32, u32)) {
    let (width, height) = (size.0.min(tile.width), size.1.min(tile.height));
    let (row_size, columns) = (tile.width as usize, width as usize);
    let is_empty = |pixels: &[u8]| pixels.iter().all(|&coverage| coverage == 0);
    let (kept, below) = tile.data.split_at(row_size * height as usize);
    let is_trimmable = |row: &[u8]| is_empty(&row[columns..]);
    if !is_empty(below) || !kept.chunks_exact(row_size.max(1)).all(is_trimmable) {
        return;
    }
    let data = Arc::make_mut(&mut tile.data);
    for row in 1..height as usize {
        let start = row * row_size;
        data.copy_within(start..start + columns, row * columns);
    }
    data.truncate(columns * height as usize);
    data.shrink_to_fit();
    (tile.width, tile.height) = (width, height);
}

/// Whether libass's mask of these `tiles` together has a column to the right of
/// theirs, and a row below them. It rounds the size of every tile up to a
/// multiple of [`SIZE_STEP`].
pub(crate) fn has_room(tiles: &[Positioned]) -> (bool, bool) {
    let is_longer = |side: fn(&Positioned) -> (i32, u32)| {
        let ends = tiles.iter().map(side).map(|(start, size)| {
            let end = |size: u32| i64::from(start) + i64::from(size);
            (end(size), end(size.next_multiple_of(SIZE_STEP)))
        });
        ends.reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
            .is_some_and(|(end, whole)| whole > end)
    };
    (
        is_longer(|(tile, x, _)| (*x, tile.width)),
        is_longer(|(tile, _, y)| (*y, tile.height)),
    )
}

/// `tile` moved right and down by `part` 64ths of a pixel, as libass moves a
/// shadow (`ass_shift_bitmap`): every pixel hands that share of its coverage
/// to the next one. The result is a pixel wider and taller where there is
/// `room` for that. Elsewhere the last pixels keep what they have.
#[must_use]
pub fn shift((tile, x, y): &Positioned, part: (u8, u8), room: (bool, bool)) -> Positioned {
    let share = |coverage: u8, part: u8| ((u16::from(coverage) * u16::from(part)) >> 6) as u8;
    let (width, height) = (
        tile.width + u32::from(room.0),
        tile.height + u32::from(room.1),
    );
    let row_size = (width as usize).max(1);
    let mut data = vec![0u8; width as usize * height as usize];
    let rows = tile.data.chunks_exact((tile.width as usize).max(1));
    for (from, to) in rows.zip(data.chunks_exact_mut(row_size)) {
        let (mut handed, mut kept) = (0, 0);
        for (coverage, moved) in from.iter().chain(&[0]).zip(&mut *to) {
            kept = share(*coverage, part.0);
            *moved = coverage - kept + handed;
            handed = kept;
        }
        if let Some(last) = to.last_mut() {
            *last = last.saturating_add(kept);
        }
    }
    let mut handed = vec![0u8; row_size];
    for row in data.chunks_exact_mut(row_size) {
        for (coverage, handed) in row.iter_mut().zip(&mut handed) {
            let next = share(*coverage, part.1);
            *coverage = *coverage - next + *handed;
            *handed = next;
        }
    }
    if let Some(last) = data.chunks_exact_mut(row_size).last() {
        for (coverage, kept) in last.iter_mut().zip(handed) {
            *coverage = coverage.saturating_add(kept);
        }
    }
    let data = Arc::new(data);
    let tile = CoverageTile {
        width,
        height,
        data,
    };
    (tile, *x, *y)
}

#[cfg(test)]
mod tests {
    use super::{covers, cut_fill, has_room, pad, shift, sum, trim, union, Arc, CoverageTile};

    fn tile(width: u32, height: u32, data: &[u8]) -> CoverageTile {
        CoverageTile {
            width,
            height,
            data: Arc::new(data.to_vec()),
        }
    }

    #[test]
    fn a_sum_adds_up_to_full_coverage() {
        let a = (tile(2, 1, &[10, 200]), 0, 0);
        let b = (tile(2, 2, &[50, 60, 70, 80]), 1, 0);
        let (sum, x, y) = sum(&[a, b]).expect("tile");
        assert_eq!((sum.width, sum.height, x, y), (3, 2, 0, 0));
        assert_eq!(sum.data.as_slice(), &[10, 250, 60, 0, 70, 80]);
        let full = (tile(1, 1, &[200]), 4, -3);
        let (twice, x, y) = super::sum(&[full.clone(), full]).expect("tile");
        assert_eq!((twice.data.as_slice(), x, y), ([255].as_slice(), 4, -3));
        assert!(super::sum(&[]).is_none());
    }

    #[test]
    fn a_full_tile_covers_what_it_is_around() {
        let full = (tile(3, 2, &[255; 6]), -1, 4);
        assert!(covers(&full, (-1, 4, 2, 6)));
        assert!(covers(&full, (0, 5, 1, 6)));
        for area in [(-2, 4, 2, 6), (-1, 3, 2, 6), (-1, 4, 3, 6), (-1, 4, 2, 7)] {
            assert!(!covers(&full, area), "{area:?}");
        }
        let holed = (tile(3, 2, &[255, 255, 255, 255, 254, 255]), -1, 4);
        assert!(!covers(&holed, (-1, 4, 2, 6)));
    }

    #[test]
    fn union_takes_maximum_over_combined_bounds() {
        let a = (tile(2, 1, &[10, 200]), 0, 0);
        let b = (tile(2, 1, &[50, 60]), 1, 0);
        let (t, x, y) = union(&a, &b);
        assert_eq!((t.width, t.height, x, y), (3, 1, 0, 0));
        assert_eq!(t.data.as_slice(), &[10, 200, 60]);
    }

    #[test]
    fn union_handles_tiles_overhanging_on_different_sides() {
        let a = (tile(2, 2, &[1, 2, 3, 4]), 4, 1);
        let b = (tile(3, 3, &[10, 11, 12, 13, 14, 15, 16, 17, 18]), 2, 2);
        let (t, x, y) = union(&a, &b);
        assert_eq!((t.width, t.height, x, y), (4, 4, 2, 1));
        assert_eq!(
            t.data.as_slice(),
            &[0, 0, 1, 2, 10, 11, 12, 4, 13, 14, 15, 0, 16, 17, 18, 0]
        );
        let (swapped, sx, sy) = union(&b, &a);
        assert_eq!((swapped.width, swapped.height, sx, sy), (4, 4, 2, 1));
        assert_eq!(swapped.data, t.data);
    }

    #[test]
    fn cut_fill_aligns_offset_tiles() {
        let border = (tile(2, 2, &[200, 200, 200, 200]), 5, 7);
        let fill = (tile(1, 1, &[255]), 6, 8);
        let (t, x, y) = cut_fill(&border, &fill);
        assert_eq!((x, y), (5, 7));
        assert_eq!(t.data.as_slice(), &[200, 200, 200, 0]);
    }

    #[test]
    fn cut_fill_clears_border_under_solid_fill() {
        let border = (tile(3, 1, &[255, 255, 255]), 0, 0);
        let fill = (tile(1, 1, &[255]), 1, 0);
        let (t, x, y) = cut_fill(&border, &fill);
        assert_eq!((x, y), (0, 0));
        assert_eq!(t.data.as_slice(), &[255, 0, 255]);
    }

    #[test]
    fn pad_adds_empty_pixels_around_the_tile() {
        let (t, x, y) = pad(&(tile(2, 1, &[7, 9]), 5, -3), 1);
        assert_eq!((t.width, t.height, x, y), (4, 3, 4, -4));
        assert_eq!(t.data.as_slice(), &[0, 0, 0, 0, 0, 7, 9, 0, 0, 0, 0, 0]);
        let (same, x, y) = pad(&(tile(2, 1, &[7, 9]), 5, -3), 0);
        assert_eq!((same.data.as_slice(), x, y), (&[7, 9][..], 5, -3));
    }

    #[test]
    fn shift_hands_part_of_each_pixel_to_the_next() {
        let source = (tile(2, 1, &[255, 100]), 3, 4);
        let (t, x, y) = shift(&source, (16, 0), (true, true));
        assert_eq!((t.width, t.height, x, y), (3, 2, 3, 4));
        assert_eq!(t.data.as_slice(), &[192, 138, 25, 0, 0, 0]);
        let (t, _, _) = shift(&source, (0, 32), (true, true));
        assert_eq!(t.data.as_slice(), &[128, 50, 0, 127, 50, 0]);
    }

    #[test]
    fn shift_leaves_the_last_pixels_what_they_have_without_room() {
        let source = (tile(2, 2, &[255, 100, 8, 4]), 3, 4);
        let (t, x, y) = shift(&source, (32, 32), (false, false));
        assert_eq!((t.width, t.height, x, y), (2, 2, 3, 4));
        assert_eq!(t.data.as_slice(), &[64, 114, 68, 121]);
        let (t, _, _) = shift(&source, (32, 0), (false, true));
        assert_eq!((t.width, t.height), (2, 3));
        assert_eq!(t.data.as_slice(), &[128, 227, 4, 8, 0, 0]);
    }

    #[test]
    fn there_is_room_beside_a_tile_whose_size_is_rounded_up() {
        let empty =
            |width: u32, height: u32| tile(width, height, &vec![0; (width * height) as usize]);
        assert_eq!(has_room(&[]), (false, false));
        assert_eq!(has_room(&[(empty(16, 15), 0, 0)]), (false, true));
        let tiles = [(empty(16, 32), 0, 0), (empty(4, 16), 2, 16)];
        assert_eq!(has_room(&tiles), (true, false));
    }

    #[test]
    fn cut_fill_halves_partial_fill_at_edges() {
        let border = (tile(2, 1, &[200, 100]), 0, 0);
        let fill = (tile(2, 1, &[100, 100]), 0, 0);
        let (t, _, _) = cut_fill(&border, &fill);
        assert_eq!(t.data.as_slice(), &[150, 0]);
    }

    #[test]
    fn only_empty_sides_are_trimmed() {
        let trimmed = |data: [u8; 9], size| {
            let mut tile = tile(3, 3, &data);
            trim(&mut tile, size);
            (tile.width, tile.height, tile.data.to_vec())
        };
        let corner = [1, 2, 0, 3, 4, 0, 0, 0, 0];
        assert_eq!(trimmed(corner, (2, 2)), (2, 2, vec![1, 2, 3, 4]));
        assert_eq!(trimmed(corner, (3, 9)), (3, 3, corner.to_vec()));
        assert_eq!(trimmed(corner, (1, 2)), (3, 3, corner.to_vec()));
        assert_eq!(trimmed(corner, (2, 1)), (3, 3, corner.to_vec()));
    }
}
