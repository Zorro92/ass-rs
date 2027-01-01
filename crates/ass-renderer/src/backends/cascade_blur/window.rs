//! The last rows of a picture, for the steps of a blur that work down.

use core::mem::take;

use crate::backends::lanes::Block;

/// The last rows of a picture that is given from the top down, two at a time.
/// What is above and below it is zero.
#[derive(Default)]
pub(super) struct Window {
    /// The rows, each in the place of the one that was `count` rows before it.
    data: Vec<Block>,
    /// How many blocks a row has.
    blocks: usize,
    /// How many rows are kept, which is an even number.
    count: usize,
    /// The place of the next row.
    next: usize,
    /// How many rows of the picture are still to come.
    left: usize,
}

impl Window {
    /// Start a picture of this `height`, whose rows have this many `blocks`, and
    /// keep the last `count` of them.
    pub(super) fn start(&mut self, height: usize, blocks: usize, count: usize) {
        self.data.clear();
        self.data.resize(blocks * count, Block::ZERO);
        (self.blocks, self.count) = (blocks, count);
        (self.next, self.left) = (0, height);
    }

    /// Go on by two rows, which `draw` makes if the first is in the picture.
    pub(super) fn push(&mut self, draw: impl FnOnce([&mut [Block]; 2])) {
        let start = self.next * self.blocks;
        let rows = &mut self.data[start..start + 2 * self.blocks];
        self.next += 2;
        if self.next >= self.count {
            self.next = 0;
        }
        if self.left > 0 {
            self.left = self.left.saturating_sub(2);
            let (upper, lower) = rows.split_at_mut(self.blocks);
            draw([upper, lower]);
        } else {
            rows.fill(Block::ZERO);
        }
    }

    /// The rows that are kept, from the top down.
    pub(super) fn rows(&self) -> Rows<'_> {
        let (last, first) = self.data.split_at(self.next * self.blocks);
        Rows {
            first,
            last,
            blocks: self.blocks,
        }
    }

    /// The bytes that the rows take.
    pub(super) fn kept_bytes(&self) -> usize {
        self.data.capacity() * size_of::<Block>()
    }
}

/// Rows of a [`Window`], from the top down.
pub(super) struct Rows<'a> {
    first: &'a [Block],
    /// Those that follow the `first` ones.
    last: &'a [Block],
    /// How many blocks a row has.
    blocks: usize,
}

impl<'a> Rows<'a> {
    /// The next `N` rows.
    #[inline(always)]
    pub(super) fn take<const N: usize>(&mut self) -> [&'a [Block]; N] {
        let mut rows = [&[][..]; N];
        for row in &mut rows {
            if self.first.is_empty() {
                self.first = take(&mut self.last);
            }
            (*row, self.first) = self.first.split_at(self.blocks);
        }
        rows
    }
}
