//! Registers with eight numbers, which every processor has.

use bytemuck::cast;
use wide::{i16x8, i32x4, i32x8, u16x8, u8x16};

use super::Lanes;

#[derive(Clone, Copy)]
pub(crate) struct Eight;

/// Sums of products for the numbers of a register.
type Sums = [i32x4; 2];

/// Multiply and add one factor at a time, which is one instruction of ARM.
#[inline(always)]
fn add_each(mut sums: Sums, [a, b]: [i16x8; 2], weights: i16x8) -> Sums {
    let [first, second, ..] = weights.to_array();
    for (factors, weight) in [(a, first), (b, second)] {
        let products = factors.mul_widen(i16x8::splat(weight)).to_array();
        let [a, b, c, d, e, f, g, h] = products;
        sums[0] += i32x4::new([a, b, c, d]);
        sums[1] += i32x4::new([e, f, g, h]);
    }
    sums
}

/// Multiply by the sum of both weights, which may not fit 16 bits. It takes ARM
/// fewer multiplications than [`add_each`].
#[inline(always)]
fn add_once([low, high]: Sums, factor: i16x8, weights: i16x8) -> Sums {
    let [first, second, ..] = weights.to_array().map(i32::from);
    let weight = i32x4::splat(first + second);
    let [a, b, c, d, e, f, g, h] = factor.to_array().map(i32::from);
    [
        low + i32x4::new([a, b, c, d]) * weight,
        high + i32x4::new([e, f, g, h]) * weight,
    ]
}

/// Multiply both factors and add the products in one instruction of x86.
#[inline(always)]
fn add_both([low, high]: Sums, [a, b]: [i16x8; 2], weights: i16x8) -> Sums {
    let [first, second] = Eight.interleave(a, b);
    [low + first.dot(weights), high + second.dot(weights)]
}

/// Widen the lower bytes and the upper ones, which is one instruction of x86
/// each.
#[inline(always)]
fn widen_halves(bytes: [u8; 16]) -> [i16x8; 2] {
    let bytes = u8x16::new(bytes);
    cast([u16x8::from_u8x16_low(bytes), u16x8::from_u8x16_high(bytes)])
}

/// Take every other byte of pairs and put them in their order again. Compilers
/// write [`widen_halves`] with many more instructions for ARM.
#[inline(always)]
fn widen_pairs(bytes: [u8; 16]) -> [i16x8; 2] {
    let pairs: u16x8 = cast(bytes);
    let (even, odd) = (pairs & u16x8::splat(255), pairs >> 8);
    Eight.interleave(cast(even), cast(odd))
}

impl Lanes for Eight {
    const COUNT: usize = 8;
    type Words = i16x8;
    type Bytes = [u8; 16];
    type Sums = Sums;

    #[inline(always)]
    fn call<R>(self, work: impl FnOnce() -> R) -> R {
        work()
    }

    #[inline(always)]
    fn load(self, line: &[u16]) -> i16x8 {
        let mut numbers = [0; Self::COUNT];
        numbers.copy_from_slice(&line[..Self::COUNT]);
        cast(numbers)
    }

    #[inline(always)]
    fn widen(self, bytes: [u8; 16]) -> [i16x8; 2] {
        if cfg!(all(target_arch = "aarch64", target_endian = "little")) {
            widen_pairs(bytes)
        } else {
            widen_halves(bytes)
        }
    }

    #[inline(always)]
    fn narrow(self, a: i16x8, b: i16x8) -> [u8; 16] {
        u8x16::narrow_i16x8(a, b).to_array()
    }

    #[inline(always)]
    fn splat(self, number: i16) -> i16x8 {
        i16x8::splat(number)
    }

    #[inline(always)]
    fn add(self, a: i16x8, b: i16x8) -> i16x8 {
        a + b
    }

    #[inline(always)]
    fn sub(self, a: i16x8, b: i16x8) -> i16x8 {
        a - b
    }

    #[inline(always)]
    fn saturating_sub(self, a: i16x8, b: i16x8) -> i16x8 {
        a.saturating_sub(b)
    }

    #[inline(always)]
    fn mul(self, a: i16x8, b: i16x8) -> i16x8 {
        a * b
    }

    #[inline(always)]
    fn mul_high(self, a: i16x8, b: i16x8) -> i16x8 {
        i16x8::mul_keep_high(a, b)
    }

    #[inline(always)]
    fn min(self, a: i16x8, b: i16x8) -> i16x8 {
        a.min(b)
    }

    #[inline(always)]
    fn max(self, a: i16x8, b: i16x8) -> i16x8 {
        a.max(b)
    }

    #[inline(always)]
    fn abs(self, a: i16x8) -> i16x8 {
        a.abs()
    }

    /// Compilers know this way to write it as one instruction.
    #[inline(always)]
    fn mean_up(self, a: i16x8, b: i16x8) -> i16x8 {
        let (a, b): ([u16; 8], [u16; 8]) = (cast(a), cast(b));
        let mean = |k: usize| (u32::from(a[k]) + u32::from(b[k]) + 1) >> 1;
        cast(core::array::from_fn::<u16, 8, _>(|k| mean(k) as u16))
    }

    #[inline(always)]
    fn shift_left<const BITS: i32>(self, a: i16x8) -> i16x8 {
        a << BITS
    }

    #[inline(always)]
    fn shift_right<const BITS: i32>(self, a: i16x8) -> i16x8 {
        cast(cast::<_, u16x8>(a) >> BITS)
    }

    #[inline(always)]
    fn interleave(self, a: i16x8, b: i16x8) -> [i16x8; 2] {
        let [a0, a1, a2, a3, a4, a5, a6, a7] = a.to_array();
        let [b0, b1, b2, b3, b4, b5, b6, b7] = b.to_array();
        [
            i16x8::new([a0, b0, a1, b1, a2, b2, a3, b3]),
            i16x8::new([a4, b4, a5, b5, a6, b6, a7, b7]),
        ]
    }

    #[inline(always)]
    fn sums(self, start: i32) -> Sums {
        [i32x4::splat(start); 2]
    }

    /// This takes the fewest instructions on each kind of processor.
    #[inline(always)]
    fn add_products(self, sums: Sums, factors: [i16x8; 2], weights: i16x8) -> Sums {
        if cfg!(target_arch = "aarch64") {
            add_each(sums, factors, weights)
        } else {
            add_both(sums, factors, weights)
        }
    }

    #[inline(always)]
    fn add_product(self, sums: Sums, factor: i16x8, weights: i16x8) -> Sums {
        if cfg!(target_arch = "aarch64") {
            add_once(sums, factor, weights)
        } else {
            add_both(sums, [factor; 2], weights)
        }
    }

    #[inline(always)]
    fn upper_halves(self, sums: Sums) -> i16x8 {
        let [[a, b, c, d], [e, f, g, h]] = sums.map(|sums| (sums >> 16_i32).to_array());
        i16x8::from_i32x8_saturate(i32x8::new([a, b, c, d, e, f, g, h]))
    }
}

#[cfg(test)]
mod tests {
    use super::{add_both, add_each, add_once, i16x8, i32x4, widen_halves, widen_pairs, Sums};

    const FACTOR: i16x8 = i16x8::new([i16::MIN, -0x4000, -300, -1, 0, 1, 12_345, i16::MAX]);

    /// The sums that each of `ways` makes with several weights.
    fn sums(ways: [fn(Sums, i16x8) -> Sums; 2]) -> [Vec<[[i32; 4]; 2]>; 2] {
        let weights = [[0, 0], [1, -1], [9000, -1234], [i16::MAX, 3]];
        ways.map(|add| {
            let add = |[a, b]: [i16; 2]| {
                let weights = i16x8::new([a, b, a, b, a, b, a, b]);
                add([i32x4::splat(0x8000); 2], weights).map(i32x4::to_array)
            };
            weights.map(add).to_vec()
        })
    }

    #[test]
    fn both_ways_to_add_products_are_the_same() {
        let [each, both] = sums([
            |sums, weights| add_each(sums, [FACTOR, i16x8::splat(77)], weights),
            |sums, weights| add_both(sums, [FACTOR, i16x8::splat(77)], weights),
        ]);
        assert_eq!(each, both);
        let [each, both] = sums([
            |sums, weights| add_each(sums, [i16x8::splat(i16::MIN), FACTOR], weights),
            |sums, weights| add_both(sums, [i16x8::splat(i16::MIN), FACTOR], weights),
        ]);
        assert_eq!(each, both);
    }

    #[test]
    fn a_factor_times_the_sum_of_two_weights_is_the_same_as_times_each() {
        let [once, both] = sums([
            |sums, weights| add_once(sums, FACTOR, weights),
            |sums, weights| add_both(sums, [FACTOR; 2], weights),
        ]);
        assert_eq!(once, both);
    }

    #[cfg(target_endian = "little")]
    #[test]
    fn both_ways_to_widen_bytes_are_the_same() {
        for start in (0..=240_u8).step_by(16) {
            let bytes = core::array::from_fn(|k| start + k as u8);
            let numbers =
                [0, 8].map(|half| i16x8::new(core::array::from_fn(|k| i16::from(bytes[half + k]))));
            assert_eq!(widen_halves(bytes), numbers);
            assert_eq!(widen_pairs(bytes), numbers);
        }
    }
}
