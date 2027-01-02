//! Group edges by tile and accumulate winding along each row.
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

use super::fill::{self, Tile};
use super::output::Output;
use super::segment::Segment;
use super::tree::Region;

/// One side of a tile.
#[derive(Default, Clone, Copy)]
struct Bin {
    /// The number of its last part, counted from one. Zero without any.
    head: u32,
    /// How much the winding changes from its upper left corner to that of the
    /// next tile in the row.
    delta: i32,
}

/// The piece of a line inside a tile, relative to the tile's corner.
struct Part {
    line: Segment,
    /// The number of the part before it in the same tile, or zero.
    next: u32,
}

/// The lines of a shape sorted by tile, in memory that the next shape reuses.
#[derive(Default)]
pub(super) struct Bins {
    /// The tiles in row order, those of a second side after the first one's.
    tiles: Vec<Bin>,
    parts: Vec<Part>,
}

/// Visit the line in each strip that it crosses. A line on the cut
/// changes the winding but occupies neither strip.
#[inline(always)]
fn strips<const AXIS: usize>(mut line: Segment, mut visit: impl FnMut(usize, Segment, bool)) {
    let mut strip = line.min[AXIS] >> 10;
    let start = strip << 10;
    if line.min[AXIS] == start {
        if line.max[AXIS] == start {
            visit((strip - 1) as usize, line, false);
            return;
        }
        line.after::<AXIS>(start);
    }
    loop {
        let at = (strip + 1) << 10;
        if line.before::<AXIS>(at) {
            visit(strip as usize, line, true);
            return;
        }
        if !line.after::<AXIS>(at) {
            let next = line.divide::<AXIS>(at);
            visit(strip as usize, line, true);
            line = next;
        }
        strip += 1;
    }
}

impl Bins {
    /// Memory retained for the next shape.
    pub fn kept_bytes(&self) -> usize {
        self.tiles.capacity() * size_of::<Bin>() + self.parts.capacity() * size_of::<Part>()
    }

    /// A line wholly inside a tile cannot change another tile's winding.
    /// The grid starts strictly left of every edge, so every row starts
    /// at winding zero. Each crossing at its top changes the next tile.
    fn group(&mut self, lines: &[Segment], width: usize, base: usize, corner: [i32; 2]) {
        for mut line in lines.iter().copied() {
            line.translate(corner);
            let [x, y] = line.min;
            if x & 1023 != 0 && y & 1023 != 0 && (x ^ line.max[0]) | (y ^ line.max[1]) < 1024 {
                let index = base + (y as usize >> 10) * width + (x as usize >> 10);
                self.push(index, line, [x & !1023, y & !1023]);
                continue;
            }
            strips::<1>(line, |y, row, present| {
                if !present {
                    return;
                }
                strips::<0>(row, |x, part, present| {
                    let index = base + y * width + x;
                    let top = (y as i32) << 10;
                    self.tiles[index].delta += part.turns::<0>(top);
                    if present {
                        self.push(index, part, [(x as i32) << 10, top]);
                    }
                });
            });
        }
    }

    /// Prepend a line in tile coordinates. Zero ends the list.
    #[inline(always)]
    fn push(&mut self, index: usize, mut line: Segment, corner: [i32; 2]) {
        let bin = &mut self.tiles[index];
        line.translate(corner);
        self.parts.push(Part {
            line,
            next: bin.head,
        });
        bin.head = self.parts.len() as u32;
    }

    /// Draw one side from the winding at the tile's upper left corner.
    #[inline(always)]
    fn tile(&self, mut head: u32, winding: i32) -> Tile {
        let first = &self.parts[head as usize - 1];
        if first.next == 0 {
            let line = first.line;
            let Some(scale) = line.plane_scale(winding) else {
                return [[255; 16]; 16];
            };
            return fill::half_plane(line.ab, line.c, scale);
        }
        fill::generic(
            core::iter::from_fn(|| {
                if head == 0 {
                    return None;
                }
                let part = &self.parts[head as usize - 1];
                head = part.next;
                Some(part.line)
            }),
            winding,
        )
    }

    /// Skip grids too small to repay setup or too sparse to scan.
    /// A line makes at most one part plus one per crossed grid line.
    /// Each axis adds at most one crossing beyond its length in tiles,
    /// so two tiles of mean travel bound the parts to five per input line.
    fn fits(lines: &[Segment], count: usize) -> bool {
        if lines.len() < 16 || !(16..=1024).contains(&count) || count > lines.len() * 4 {
            return false;
        }
        let span: u64 = lines
            .iter()
            .map(|line| (line.max[0] - line.min[0] + line.max[1] - line.min[1]) as u64)
            .sum();
        span <= 2 * 1024 * lines.len() as u64
    }

    /// Draw closed contours, those from `second` on as the second side, or
    /// return `false` to leave them for the tree.
    pub fn draw(
        &mut self,
        output: &mut Output,
        lines: &[Segment],
        area: Region,
        second: usize,
    ) -> bool {
        let [width, height] = area.size.map(|n| (n >> 4) as usize);
        let count = width.saturating_mul(height);
        if !Self::fits(lines, count) {
            return false;
        }
        let two = second < lines.len();
        self.tiles.clear();
        self.tiles
            .resize(if two { count * 2 } else { count }, Bin::default());
        self.parts.clear();
        self.group(&lines[..second], width, 0, area.corner);
        if two {
            self.group(&lines[second..], width, count, area.corner);
        }
        let [left, top] = area.origin;
        for row in 0..height {
            let y = top.saturating_add(16 * row as i32);
            if y <= -16 || y >= output.height as i32 {
                continue;
            }
            let mut winding = [0, 0];
            for col in 0..width {
                let x = left.saturating_add(16 * col as i32);
                let index = row * width + col;
                let a = self.tiles[index];
                let b = if two {
                    self.tiles[index + count]
                } else {
                    Bin::default()
                };
                if x > -16 && x < output.width as i32 {
                    if (a.head == 0 && winding[0] != 0) || (b.head == 0 && winding[1] != 0) {
                        output.solid([x, y], [16, 16]);
                    } else if a.head != 0 {
                        let mut tile = self.tile(a.head, winding[0]);
                        if b.head != 0 {
                            let other = self.tile(b.head, winding[1]);
                            for (p, &q) in
                                tile.as_flattened_mut().iter_mut().zip(other.as_flattened())
                            {
                                *p = (*p).max(q);
                            }
                        }
                        output.tile(x, y, &tile);
                    } else if b.head != 0 {
                        output.tile(x, y, &self.tile(b.head, winding[1]));
                    }
                }
                winding[0] += a.delta;
                winding[1] += b.delta;
            }
        }
        true
    }
}
