//! Work on several 16-bit numbers at once: sixteen with AVX2, which is looked for
//! while the program runs, and eight everywhere else.

mod eight;
#[cfg(all(feature = "avx2", target_arch = "x86_64"))]
mod sixteen;
#[cfg(all(test, feature = "avx2", target_arch = "x86_64"))]
mod tests;

use bytemuck::{cast_slice, cast_slice_mut, Pod, Zeroable};

pub(crate) use eight::Eight;
#[cfg(all(feature = "avx2", target_arch = "x86_64"))]
use sixteen::Sixteen;

/// How many numbers a [`Block`] has.
pub(crate) const BLOCK: usize = 16;

/// Numbers in memory that fill registers of either size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
#[repr(C, align(32))]
pub(crate) struct Block(pub [u16; BLOCK]);

impl Block {
    pub(crate) const ZERO: Self = Self([0; BLOCK]);
}

/// Registers full of 16-bit numbers, which are signed unless it says otherwise.
/// What doesn't fit in a number wraps around.
pub(crate) trait Lanes: Copy {
    /// How many numbers a register has.
    const COUNT: usize;
    type Words: Pod;
    /// As many bytes as two registers have numbers.
    type Bytes: Pod;
    /// A 32-bit sum for each number.
    type Sums: Copy;

    /// Do `work` in this kind of registers. All that it calls has to be inlined.
    fn call<R>(self, work: impl FnOnce() -> R) -> R;

    /// The first numbers of a line.
    fn load(self, line: &[u16]) -> Self::Words;
    fn widen(self, bytes: Self::Bytes) -> [Self::Words; 2];
    /// The closest bytes.
    fn narrow(self, a: Self::Words, b: Self::Words) -> Self::Bytes;

    fn splat(self, number: i16) -> Self::Words;
    fn add(self, a: Self::Words, b: Self::Words) -> Self::Words;
    fn sub(self, a: Self::Words, b: Self::Words) -> Self::Words;
    /// The difference, or the number closest to it if it doesn't fit.
    fn saturating_sub(self, a: Self::Words, b: Self::Words) -> Self::Words;
    fn mul(self, a: Self::Words, b: Self::Words) -> Self::Words;
    /// The upper halves of the products.
    fn mul_high(self, a: Self::Words, b: Self::Words) -> Self::Words;
    fn min(self, a: Self::Words, b: Self::Words) -> Self::Words;
    fn max(self, a: Self::Words, b: Self::Words) -> Self::Words;
    fn abs(self, a: Self::Words) -> Self::Words;
    /// Half the sum of unsigned numbers, rounded up.
    fn mean_up(self, a: Self::Words, b: Self::Words) -> Self::Words;
    fn shift_left<const BITS: i32>(self, a: Self::Words) -> Self::Words;
    /// Divide unsigned numbers by a power of two, rounded down.
    fn shift_right<const BITS: i32>(self, a: Self::Words) -> Self::Words;
    /// The first number of `a`, the first of `b`, the second of `a` and so on.
    fn interleave(self, a: Self::Words, b: Self::Words) -> [Self::Words; 2];

    fn sums(self, start: i32) -> Self::Sums;
    /// Add `a` and `b` times the first and the second of two `weights`, which
    /// repeat.
    fn add_products(
        self,
        sums: Self::Sums,
        factors: [Self::Words; 2],
        weights: Self::Words,
    ) -> Self::Sums;
    /// Add the `factor` times both of two `weights`, which repeat.
    #[inline(always)]
    fn add_product(
        self,
        sums: Self::Sums,
        factor: Self::Words,
        weights: Self::Words,
    ) -> Self::Sums {
        self.add_products(sums, [factor; 2], weights)
    }

    /// The upper halves of the sums.
    fn upper_halves(self, sums: Self::Sums) -> Self::Words;
}

/// The `blocks` as they are in registers.
#[inline(always)]
pub(crate) fn words<L: Lanes>(blocks: &[Block]) -> &[L::Words] {
    cast_slice(blocks)
}

/// The `blocks` as they are in registers.
#[inline(always)]
pub(crate) fn words_mut<L: Lanes>(blocks: &mut [Block]) -> &mut [L::Words] {
    cast_slice_mut(blocks)
}

/// Something to do with whichever registers there are. All that it calls has to
/// be inlined, or done with [`Lanes::call`]. Closures that are called more than
/// once may not be.
pub(crate) trait Work {
    type Output;

    fn run<L: Lanes>(self, lanes: L) -> Self::Output;
}

/// Do `work` with the widest registers of this processor.
#[inline(always)]
pub(crate) fn run<W: Work>(work: W) -> W::Output {
    #[cfg(all(feature = "avx2", target_arch = "x86_64"))]
    if let Some(lanes) = Sixteen::find() {
        return lanes.call(
            #[inline(always)]
            || work.run(lanes),
        );
    }
    work.run(Eight)
}
