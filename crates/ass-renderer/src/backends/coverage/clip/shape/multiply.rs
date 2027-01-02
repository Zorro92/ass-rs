//! Multiplying rows of a bitmap by the rows of a mask, as libass does
//! (`ass_mul_bitmaps` and `ass_imul_bitmaps`).

use bytemuck::{cast_slice, cast_slice_mut, pod_read_unaligned};

use crate::backends::lanes::{Eight, Lanes, Work};

/// Multiplies each row by the coverage in the one next to it, or by what is left
/// of it if `INVERSE`. Both are as long.
pub(super) struct Multiply<I, const INVERSE: bool>(pub(super) I);

impl<'a, I, const INVERSE: bool> Work for Multiply<I, INVERSE>
where
    I: Iterator<Item = (&'a mut [u8], &'a [u8])>,
{
    type Output = ();

    #[inline(always)]
    fn run<L: Lanes>(self, lanes: L) {
        for (row, mask) in self.0 {
            if row.len() >= size_of::<L::Bytes>() {
                multiply_row::<L, INVERSE>(lanes, row, mask);
            } else if row.len() >= size_of::<<Eight as Lanes>::Bytes>() {
                multiply_row::<Eight, INVERSE>(Eight, row, mask);
            } else {
                for (value, &covered) in row.iter_mut().zip(mask) {
                    multiply(value, if INVERSE { !covered } else { covered });
                }
            }
        }
    }
}

/// Multiply a row that fills registers. The last ones may overlap those before
/// them, so that they are made first and stored at the end.
#[inline(always)]
fn multiply_row<L: Lanes, const INVERSE: bool>(lanes: L, row: &mut [u8], mask: &[u8]) {
    let size = size_of::<L::Bytes>();
    let start = row.len() - size;
    let last = product::<L, INVERSE>(
        lanes,
        pod_read_unaligned(&row[start..]),
        pod_read_unaligned(&mask[start..row.len()]),
    );
    let before = start.next_multiple_of(size);
    let values = cast_slice_mut::<_, L::Bytes>(&mut row[..before]);
    for (values, &covered) in values.iter_mut().zip(cast_slice(&mask[..before])) {
        *values = product::<L, INVERSE>(lanes, *values, covered);
    }
    row[start..].copy_from_slice(bytemuck::bytes_of(&last));
}

/// What [`multiply`] makes of each value.
#[inline(always)]
fn product<L: Lanes, const INVERSE: bool>(
    lanes: L,
    values: L::Bytes,
    covered: L::Bytes,
) -> L::Bytes {
    let most = lanes.splat(255);
    let [values, covered] = [lanes.widen(values), lanes.widen(covered)];
    let [low, high] = [0, 1].map(
        #[inline(always)]
        |half| {
            let kept = if INVERSE {
                lanes.sub(most, covered[half])
            } else {
                covered[half]
            };
            lanes.shift_right::<8>(lanes.add(lanes.mul(values[half], kept), most))
        },
    );
    lanes.narrow(low, high)
}

/// Multiply `value` by what is `kept` of it, rounded up.
#[inline(always)]
pub(super) fn multiply(value: &mut u8, kept: u8) {
    *value = ((u16::from(*value) * u16::from(kept) + 255) >> 8) as u8;
}

#[cfg(test)]
mod tests {
    use core::iter::once;

    use super::{multiply, Eight, Multiply, Work};
    use crate::backends::lanes;

    /// Rows that fill registers of either size, overlap them or are too short, with
    /// each coverage over each value sooner or later.
    fn check<const INVERSE: bool>() {
        for width in 0..=300_u16 {
            let value = |at: u16, step: u16| (at * step + width * 7) as u8;
            let values: Vec<u8> = (0..width).map(|at| value(at, 1)).collect();
            let mask: Vec<u8> = (0..width).map(|at| value(at, 83)).collect();
            let mut expected = values.clone();
            for (value, &covered) in expected.iter_mut().zip(&mask) {
                multiply(value, if INVERSE { 255 - covered } else { covered });
            }
            let [mut widest, mut eight] = [values.clone(), values];
            lanes::run(Multiply::<_, INVERSE>(once((&mut widest[..], &mask[..]))));
            Multiply::<_, INVERSE>(once((&mut eight[..], &mask[..]))).run(Eight);
            assert_eq!(widest, expected, "{width}");
            assert_eq!(eight, expected, "{width}");
        }
    }

    #[test]
    fn rows_of_every_width_are_multiplied() {
        check::<false>();
        check::<true>();
    }
}
