//! Registers with sixteen numbers, which processors with AVX2 have.

use bytemuck::cast;
use core::arch::x86_64::{__m128i, __m256i};
use pulp::x86::V3;

use super::Lanes;

/// Proof that the processor has AVX2 and what came with it.
#[derive(Clone, Copy)]
pub(super) struct Sixteen(V3);

impl Sixteen {
    #[inline(always)]
    pub fn find() -> Option<Self> {
        V3::try_new().map(Self)
    }

    /// The halves of both registers that have the numbers in the right order,
    /// after a step that worked on each half alone.
    #[inline(always)]
    fn in_order(self, [low, high]: [__m256i; 2]) -> [__m256i; 2] {
        let avx2 = self.0.avx2;
        [
            avx2._mm256_permute2x128_si256::<0x20>(low, high),
            avx2._mm256_permute2x128_si256::<0x31>(low, high),
        ]
    }

    /// Interleave in each half of the registers alone.
    #[inline(always)]
    fn interleave_halves(self, a: __m256i, b: __m256i) -> [__m256i; 2] {
        let avx2 = self.0.avx2;
        [
            avx2._mm256_unpacklo_epi16(a, b),
            avx2._mm256_unpackhi_epi16(a, b),
        ]
    }
}

impl Lanes for Sixteen {
    const COUNT: usize = 16;
    type Words = __m256i;
    type Bytes = [u8; 32];
    type Sums = [__m256i; 2];

    #[inline(always)]
    fn call<R>(self, work: impl FnOnce() -> R) -> R {
        self.0.vectorize(work)
    }

    #[inline(always)]
    fn load(self, line: &[u16]) -> __m256i {
        let mut numbers = [0; Self::COUNT];
        numbers.copy_from_slice(&line[..Self::COUNT]);
        cast(numbers)
    }

    #[inline(always)]
    fn widen(self, bytes: [u8; 32]) -> [__m256i; 2] {
        let [low, high]: [__m128i; 2] = cast(bytes);
        let avx2 = self.0.avx2;
        [
            avx2._mm256_cvtepu8_epi16(low),
            avx2._mm256_cvtepu8_epi16(high),
        ]
    }

    #[inline(always)]
    fn narrow(self, a: __m256i, b: __m256i) -> [u8; 32] {
        let quarters = self.0.avx2._mm256_packus_epi16(a, b);
        cast(
            self.0
                .avx2
                ._mm256_permute4x64_epi64::<0b11_01_10_00>(quarters),
        )
    }

    #[inline(always)]
    fn splat(self, number: i16) -> __m256i {
        self.0.avx._mm256_set1_epi16(number)
    }

    #[inline(always)]
    fn add(self, a: __m256i, b: __m256i) -> __m256i {
        self.0.avx2._mm256_add_epi16(a, b)
    }

    #[inline(always)]
    fn sub(self, a: __m256i, b: __m256i) -> __m256i {
        self.0.avx2._mm256_sub_epi16(a, b)
    }

    #[inline(always)]
    fn saturating_sub(self, a: __m256i, b: __m256i) -> __m256i {
        self.0.avx2._mm256_subs_epi16(a, b)
    }

    #[inline(always)]
    fn mul(self, a: __m256i, b: __m256i) -> __m256i {
        self.0.avx2._mm256_mullo_epi16(a, b)
    }

    #[inline(always)]
    fn mul_high(self, a: __m256i, b: __m256i) -> __m256i {
        self.0.avx2._mm256_mulhi_epi16(a, b)
    }

    #[inline(always)]
    fn min(self, a: __m256i, b: __m256i) -> __m256i {
        self.0.avx2._mm256_min_epi16(a, b)
    }

    #[inline(always)]
    fn max(self, a: __m256i, b: __m256i) -> __m256i {
        self.0.avx2._mm256_max_epi16(a, b)
    }

    #[inline(always)]
    fn abs(self, a: __m256i) -> __m256i {
        self.0.avx2._mm256_abs_epi16(a)
    }

    #[inline(always)]
    fn mean_up(self, a: __m256i, b: __m256i) -> __m256i {
        self.0.avx2._mm256_avg_epu16(a, b)
    }

    #[inline(always)]
    fn shift_left<const BITS: i32>(self, a: __m256i) -> __m256i {
        self.0.avx2._mm256_slli_epi16::<BITS>(a)
    }

    #[inline(always)]
    fn shift_right<const BITS: i32>(self, a: __m256i) -> __m256i {
        self.0.avx2._mm256_srli_epi16::<BITS>(a)
    }

    #[inline(always)]
    fn interleave(self, a: __m256i, b: __m256i) -> [__m256i; 2] {
        self.in_order(self.interleave_halves(a, b))
    }

    #[inline(always)]
    fn sums(self, start: i32) -> [__m256i; 2] {
        [self.0.avx._mm256_set1_epi32(start); 2]
    }

    /// The sums stay in the order that [`Self::interleave_halves`] has the numbers
    /// in, which [`Self::upper_halves`] undoes.
    #[inline(always)]
    fn add_products(
        self,
        sums: [__m256i; 2],
        [a, b]: [__m256i; 2],
        weights: __m256i,
    ) -> [__m256i; 2] {
        let avx2 = self.0.avx2;
        let [low, high] = self.interleave_halves(a, b);
        [
            avx2._mm256_add_epi32(sums[0], avx2._mm256_madd_epi16(low, weights)),
            avx2._mm256_add_epi32(sums[1], avx2._mm256_madd_epi16(high, weights)),
        ]
    }

    #[inline(always)]
    fn upper_halves(self, [low, high]: [__m256i; 2]) -> __m256i {
        let avx2 = self.0.avx2;
        avx2._mm256_packs_epi32(
            avx2._mm256_srai_epi32::<16>(low),
            avx2._mm256_srai_epi32::<16>(high),
        )
    }
}
