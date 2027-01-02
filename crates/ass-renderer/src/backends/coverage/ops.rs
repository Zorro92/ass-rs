//! Per-pixel operations that combine positioned coverage tiles.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use self::combine::{AddTiles, Cut};
use self::shift::Shift;
use super::{CoverageTile, PixelArea};
use crate::backends::lanes;

mod combine;
mod shift;
#[cfg(test)]
mod tests;

/// A coverage tile plus the `(x, y)` of its top-left corner.
pub type Positioned = (CoverageTile, i32, i32);

/// The size of libass's masks is a multiple of this many pixels.
const SIZE_STEP: u32 = 16;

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
    lanes::run(AddTiles {
        tiles,
        data: &mut data,
        width: width as usize,
        left,
        top,
    });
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
    lanes::run(Cut {
        data: &mut data,
        size: (tb.width, tb.height),
        fill,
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

/// Whether nothing is covered. The last comparison may overlap the previous one.
fn is_empty(pixels: &[u8]) -> bool {
    if pixels.len() < 16 {
        return if pixels.len() >= 8 {
            pixels[..8] == [0; 8] && pixels[pixels.len() - 8..] == [0; 8]
        } else {
            pixels.iter().fold(0, |any, &coverage| any | coverage) == 0
        };
    }
    let mut blocks = pixels.chunks_exact(128);
    for block in &mut blocks {
        if (block[..32] != [0; 32])
            | (block[32..64] != [0; 32])
            | (block[64..96] != [0; 32])
            | (block[96..] != [0; 32])
        {
            return false;
        }
    }
    for block in blocks.remainder().chunks_exact(16) {
        if block != [0; 16] {
            return false;
        }
    }
    pixels[pixels.len() - 16..] == [0; 16]
}

/// Cut `tile` to `size`, unless something in it is outside of that.
pub(super) fn trim(tile: &mut CoverageTile, size: (u32, u32)) {
    let (width, height) = (size.0.min(tile.width), size.1.min(tile.height));
    if (width, height) == (tile.width, tile.height) {
        return;
    }
    let (row_size, columns) = (tile.width as usize, width as usize);
    let (kept, below) = tile.data.split_at(row_size * height as usize);
    let rows = kept.chunks_exact(row_size.max(1));
    if !is_empty(below) || !rows.map(|row| &row[columns..]).all(is_empty) {
        return;
    }
    let data = Arc::make_mut(&mut tile.data);
    for row in 1..height as usize {
        let start = row * row_size;
        data.copy_within(start..start + columns, row * columns);
    }
    data.truncate(columns * height as usize);
    if data.capacity() - data.len() > (data.len() / 8).min(1024) {
        data.shrink_to_fit();
    }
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
    let (width, height) = (
        tile.width + u32::from(room.0),
        tile.height + u32::from(room.1),
    );
    let row_size = (width as usize).max(1);
    let mut data = vec![0u8; width as usize * height as usize];
    lanes::run(Shift {
        tile,
        data: &mut data,
        row_size,
        part,
    });
    let data = Arc::new(data);
    let tile = CoverageTile {
        width,
        height,
        data,
    };
    (tile, *x, *y)
}
