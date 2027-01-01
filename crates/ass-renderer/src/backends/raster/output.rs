//! Write whole or clipped tiles to the output bitmap.
//!
//! Copyright (C) 2014 Vabishchevich Nikolay <vabnick@gmail.com>
//!
//! Permission to use, copy, modify, and distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above
//! copyright notice and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
//! OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

use core::ops::Range;

use super::fill::{self, Tile};
use super::segment::Segment;
use super::tree::Region;

/// The coverage bitmap that is drawn.
pub(super) struct Output {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Output {
    /// Fill the visible part of a rectangle.
    #[inline(never)]
    pub(super) fn solid(&mut self, [x, y]: [i32; 2], [w, h]: [i32; 2]) {
        let left = x.max(0) as usize;
        let right = ((x + w) as usize).min(self.width);
        for row in y.max(0) as usize..((y + h) as usize).min(self.height) {
            let base = row * self.width;
            self.data[base + left..base + right].fill(255);
        }
    }

    /// Copy the visible part of a tile.
    pub(super) fn tile(&mut self, x: i32, y: i32, tile: &Tile) {
        let left = x.max(0) as usize;
        let skip = (-x).max(0) as usize;
        let n = (16 - skip).min(self.width - left);
        let top = y.max(0) as usize;
        let rows = self.data[top * self.width..].chunks_exact_mut(self.width);
        for (dst, src) in rows.zip(tile.iter().skip((-y).max(0) as usize)) {
            let dst = &mut dst[left..left + n];
            if let Ok(dst) = <&mut [u8; 16]>::try_from(&mut *dst) {
                *dst = *src;
            } else {
                dst.copy_from_slice(&src[skip..skip + n]);
            }
        }
    }

    /// Draw what is on one side of a line. The full tiles next to each other are
    /// filled at once.
    #[inline(never)]
    pub(super) fn half_plane(&mut self, area: Region, line: &Segment, scale: i32) {
        let [x, y] = area.origin;
        let [w, h] = area.size;
        let [a, b] = line.ab.map(i64::from);
        let radius = (a.abs() + b.abs()) << 9;
        let center = (a + b) << 9;
        let visible = |start: i32, size: i32, limit: usize| {
            ((-start).max(0) & !15..size.min((limit as i32).saturating_sub(start))).step_by(16)
        };
        for dy in visible(y, h, self.height) {
            let mut solid: Option<Range<i32>> = None;
            for dx in visible(x, w, self.width) {
                let c = line.c - ((a * i64::from(dx) + b * i64::from(dy)) << 6);
                let distance = center - c;
                if (w == 16 && h == 16) || distance.abs() < radius {
                    self.tile(x + dx, y + dy, &fill::half_plane(line.ab, c, scale));
                } else if (distance < 0) != (scale < 0) {
                    solid.get_or_insert(dx..dx).end = dx + 16;
                }
            }
            if let Some(Range { start, end }) = solid {
                self.solid([x + start, y + dy], [end - start, 16]);
            }
        }
    }
}
