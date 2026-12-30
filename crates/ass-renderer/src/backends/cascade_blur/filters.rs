//! The cascade blur's 16-bit main filter, ported from libass's
//! `c/blur_template.h` (ISC licence, notice in `mod.rs`). Pixels hold coverage
//! scaled to `0..=0x4000`; everything outside a plane reads as zero. libass
//! stores the planes as vertical stripes for SIMD; these work on rows and give
//! the same values.

use super::plane::{plane, rows, Plane, PAD};

/// How many pixels are filtered at once.
const LANES: usize = 16;
type Lanes = [i16; LANES];

/// The middle of the range of two pixels' sum.
const MIDDLE: i16 = 0x4000;

/// The main filter. Its weights are for pairs of pixels at the same distance
/// before and after the centre, from the nearest pair on.
struct Filter<'a> {
    weights: &'a [i16],
    /// The sum of the weights.
    sum: i32,
}

impl<'a> Filter<'a> {
    fn new(weights: &'a [i16]) -> Self {
        Self {
            weights,
            sum: weights.iter().map(|&weight| i32::from(weight)).sum(),
        }
    }

    /// `center` plus the weights times the differences of their `pairs` from
    /// it, rounded like libass.
    ///
    /// The differences are taken from [`MIDDLE`], and that of the centre is
    /// weighted once with the sum. This adds up to the same, and the factors
    /// of the pairs fit 16 bits, which multiplies much faster without AVX2.
    #[inline(always)]
    fn apply(&self, center: Lanes, pairs: impl Iterator<Item = (Lanes, Lanes)>) -> Lanes {
        let mut sums = center.map(|c| {
            let from_center = i32::from(MIDDLE) - 2 * i32::from(c);
            from_center.wrapping_mul(self.sum).wrapping_add(0x8000)
        });
        for (&weight, (mut pair, after)) in self.weights.iter().zip(pairs) {
            for (value, after) in pair.iter_mut().zip(&after) {
                *value = value.wrapping_add(*after).wrapping_sub(MIDDLE);
            }
            for (sum, &factor) in sums.iter_mut().zip(&pair) {
                *sum = sum.wrapping_add(i32::from(factor) * i32::from(weight));
            }
        }
        let mut filtered = center;
        for (value, sum) in filtered.iter_mut().zip(&sums) {
            *value = value.wrapping_add((sum >> 16) as i16);
        }
        filtered
    }

    /// Filter the middle one of `lines` into `out`. There are as many lines
    /// before and after it as weights, all as long as `out`.
    fn line(&self, lines: &[&[i16]], out: &mut [i16]) {
        let Some(last) = out.len().checked_sub(LANES) else {
            return self.short_line(lines, out);
        };
        for at in (0..out.len()).step_by(LANES) {
            let at = at.min(last);
            let filtered = self.block(lines, |line| {
                let line = &line[at..at + LANES];
                core::array::from_fn(|k| line[k])
            });
            out[at..at + LANES].copy_from_slice(&filtered);
        }
    }

    /// [`Self::line`] for lines shorter than a block.
    fn short_line(&self, lines: &[&[i16]], out: &mut [i16]) {
        let filtered = self.block(lines, |line| {
            let mut lanes = [0; LANES];
            lanes[..line.len()].copy_from_slice(line);
            lanes
        });
        out.copy_from_slice(&filtered[..out.len()]);
    }

    /// Filter the block that `load` takes from each of the `lines`.
    #[inline(always)]
    fn block(&self, lines: &[&[i16]], load: impl Fn(&[i16]) -> Lanes) -> Lanes {
        let (before, others) = lines.split_at(self.weights.len());
        let (center, after) = others.split_at(1);
        let pairs = before.iter().rev().zip(after);
        self.apply(
            load(center[0]),
            pairs.map(|(before, after)| (load(before), load(after))),
        )
    }
}

pub(super) fn blur_horz(src: &Plane, param: &[i16]) -> Plane {
    let n = param.len();
    let width = src.width + 2 * n;
    let filter = Filter::new(param);
    let mut padded = vec![0; src.width + 2 * PAD];
    let mut data = vec![0; width * src.height];
    let lines = src.data.chunks_exact(src.width.max(1));
    for (line, out) in lines.zip(data.chunks_exact_mut(width)) {
        padded[PAD..PAD + src.width].copy_from_slice(line);
        let shifted: [&[i16]; 17] = core::array::from_fn(|k| {
            let start = PAD - 2 * n + k;
            &padded[start..start + width]
        });
        filter.line(&shifted[..=2 * n], out);
    }
    plane(width, src.height, data)
}

pub(super) fn blur_vert(src: &Plane, param: &[i16]) -> Plane {
    let n = param.len();
    let filter = Filter::new(param);
    let zero = vec![0; src.width];
    let height = src.height + 2 * n;
    let mut data = vec![0; src.width * height];
    for (y, out) in data.chunks_exact_mut(src.width.max(1)).enumerate() {
        let lines: [&[i16]; 17] = rows(src, &zero, y as isize - 2 * n as isize);
        filter.line(&lines[..=2 * n], out);
    }
    plane(src.width, height, data)
}
