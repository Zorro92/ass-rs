//! The way through the cascade blur: one pass over the picture, which works on
//! a few rows at a time. Each step takes the rows it needs from the one before,
//! so that nearly all memory it uses stays close to the processor.

use core::slice::ChunksExact;

use wide::u16x8;

use super::coeff::Method;
use super::filters::Blur;
use super::line::Line;
use super::resize::{double_down, halve_down};
use super::samples::{blocks, pack, unpack, LANES};
use super::window::Window;

/// How a picture is blurred in one direction.
pub(super) struct Axis {
    /// How often it is halved first, and doubled at the end.
    level: u32,
    blur: Blur,
    /// Its length once it was halved and blurred.
    blurred: usize,
    /// Its length at the end.
    pub(super) length: usize,
}

impl Axis {
    /// The `blur` of this `method` for a picture of this `length`.
    pub(super) fn new(method: Method, blur: Blur, length: usize) -> Self {
        let halved = (0..method.level).fold(length, |length, _| halved(length));
        let blurred = halved + 2 * method.radius;
        Self {
            level: method.level,
            blur,
            blurred,
            length: (0..method.level).fold(blurred, |length, _| doubled(length)),
        }
    }
}

/// The length of a picture of this `length` once it is halved.
pub(super) const fn halved(length: usize) -> usize {
    (length + 5) >> 1
}

/// The length of a picture of this `length` once it is doubled.
pub(super) const fn doubled(length: usize) -> usize {
    2 * (length + 2)
}

/// Halve rows of coverage down as often as there are `levels`, for the next row
/// `out`.
fn halve(levels: &mut [Window], rows: &mut ChunksExact<u8>, out: &mut [u16x8]) {
    if let Some((level, finer)) = levels.split_last_mut() {
        level.push(|[upper, lower]| {
            halve(finer, rows, upper);
            halve(finer, rows, lower);
        });
        halve_down(level.rows().take(), out);
    } else if let Some(row) = rows.next() {
        unpack(row, out);
    } else {
        out.fill(u16x8::ZERO);
    }
}

/// The rows to double, and how many of the last two still have to be.
#[derive(Default)]
struct Doubling {
    rows: Window,
    waiting: usize,
}

/// Double the rows that `next` makes in pairs as often as there are `levels`, for the next
/// `pair`.
fn double(
    levels: &mut [Doubling],
    next: &mut impl FnMut([&mut [u16x8]; 2]),
    pair: [&mut [u16x8]; 2],
) {
    let Some((level, coarser)) = levels.split_first_mut() else {
        return next(pair);
    };
    if level.waiting == 0 {
        level.rows.push(|pair| double(coarser, next, pair));
        level.waiting = 2;
    }
    level.waiting -= 1;
    let mut rows = level.rows.rows();
    if level.waiting == 0 {
        let [_] = rows.take();
    }
    double_down(rows.take(), pair);
}

/// The memory for the rows that the steps work on.
#[derive(Default)]
pub(super) struct Pass {
    /// The rows to halve, the whole ones first.
    halvings: Vec<Window>,
    /// The rows to blur down.
    blurred: Window,
    /// The rows to double, those that make whole ones first.
    doublings: Vec<Doubling>,
    line: Line,
    /// Two rows that were blurred, but not doubled.
    narrow: [Vec<u16x8>; 2],
    /// Two whole rows.
    pair: [Vec<u16x8>; 2],
    packed: Vec<u8>,
}

impl Pass {
    /// Blur coverage in rows of this `width`.
    pub(super) fn run(&mut self, src: &[u8], width: usize, x: &Axis, y: &Axis) -> Vec<u8> {
        self.start((width, src.len() / width), x, y);
        let Self { halvings, line, .. } = self;
        let mut rows = src.chunks_exact(width);
        let mut next = |pair: [&mut [u16x8]; 2]| {
            self.blurred.push(|pair| {
                for out in pair {
                    line.draw(width, |out| halve(halvings, &mut rows, out));
                    (0..x.level).for_each(|_| line.halve());
                    x.blur.across(line.samples(), out);
                }
            });
            if x.level == 0 {
                return y.blur.down(&self.blurred, pair);
            }
            let narrow = self.narrow.each_mut().map(Vec::as_mut_slice);
            y.blur.down(&self.blurred, narrow);
            for (out, row) in pair.into_iter().zip(&self.narrow) {
                line.draw(x.blurred, |line| line.copy_from_slice(row));
                (0..x.level).for_each(|_| line.double());
                out.copy_from_slice(line.row());
            }
        };
        let mut blurred = Vec::with_capacity(x.length * y.length);
        for first in (0..y.length).step_by(2) {
            double(
                &mut self.doublings,
                &mut next,
                self.pair.each_mut().map(Vec::as_mut_slice),
            );
            for (row, y) in self.pair.iter().zip(first..y.length) {
                pack(row, y, &mut self.packed);
                blurred.extend_from_slice(&self.packed[..x.length]);
            }
        }
        blurred
    }

    /// Get ready for a picture of this size.
    fn start(&mut self, (width, mut height): (usize, usize), x: &Axis, y: &Axis) {
        let levels = y.level as usize;
        self.halvings.resize_with(levels, Window::default);
        for rows in &mut self.halvings {
            rows.start(height, blocks(width), 6);
            height = halved(height);
        }
        self.blurred
            .start(height, blocks(x.blurred), 2 * y.blur.radius() + 2);
        height = y.blurred;
        let whole = blocks(x.length);
        self.doublings.resize_with(levels, Doubling::default);
        for doubling in self.doublings.iter_mut().rev() {
            doubling.rows.start(height, whole, 4);
            doubling.waiting = 0;
            height = doubled(height);
        }
        self.line.start(width.max(x.length));
        for row in &mut self.narrow {
            row.resize(blocks(x.blurred), u16x8::ZERO);
        }
        for row in &mut self.pair {
            row.resize(whole, u16x8::ZERO);
        }
        self.packed.resize(whole * LANES, 0);
    }

    /// The bytes that the memory takes.
    pub(super) fn kept_bytes(&self) -> usize {
        let doublings = self.doublings.iter().map(|doubling| &doubling.rows);
        let windows = self.halvings.iter().chain([&self.blurred]).chain(doublings);
        let rows = self.narrow.iter().chain(&self.pair);
        let blocks: usize = rows.map(Vec::capacity).sum();
        windows.map(Window::kept_bytes).sum::<usize>()
            + self.line.kept_bytes()
            + blocks * size_of::<u16x8>()
            + self.packed.capacity()
    }
}
