//! Registers with sixteen numbers against those with eight. Where this processor
//! has no AVX2 there is nothing to compare.

use bytemuck::{bytes_of, cast};

use super::sixteen::Sixteen;
use super::{words, Block, Eight, Lanes, Work, BLOCK};

/// What every step makes of two blocks of numbers, one after the other.
struct AllSteps([Block; 2]);

impl Work for AllSteps {
    type Output = Vec<u8>;

    #[inline(always)]
    fn run<L: Lanes>(self, lanes: L) -> Vec<u8> {
        let [first, second] = self.0;
        let numbers = &second.0;
        let weights = [[first.0[0] / 4, second.0[0] / 4]; BLOCK / 2];
        let (weights, pair) = (cast::<_, Block>(weights), [first, second]);
        let weights = words::<L>(core::slice::from_ref(&weights))[0];
        let blocks = words::<L>(&pair);
        let (firsts, seconds) = blocks.split_at(blocks.len() / 2);
        let mut steps = vec![Vec::new(); 18];
        for (at, (&a, &b)) in firsts.iter().zip(seconds).enumerate() {
            let at = at * L::COUNT;
            let sums = lanes.add_products(lanes.sums(0x8000), [a, b], weights);
            let made = [
                lanes.load(&numbers[at..]),
                lanes.splat(numbers[5] as i16),
                lanes.add(a, b),
                lanes.sub(a, b),
                lanes.saturating_sub(a, b),
                lanes.mul(a, b),
                lanes.mul_high(a, b),
                lanes.min(a, b),
                lanes.max(a, b),
                lanes.abs(a),
                lanes.mean_up(a, b),
                lanes.shift_left::<7>(a),
                lanes.shift_right::<3>(a),
                lanes.upper_halves(lanes.add_products(sums, [b, a], weights)),
                lanes.upper_halves(lanes.add_product(sums, b, weights)),
            ];
            for (step, made) in steps.iter_mut().zip(&made) {
                step.extend_from_slice(bytes_of(made));
            }
            steps[15].extend_from_slice(bytes_of(&lanes.interleave(a, b)));
        }
        for pair in blocks.chunks_exact(2) {
            let bytes = lanes.narrow(pair[0], pair[1]);
            steps[16].extend_from_slice(bytes_of(&bytes));
            steps[17].extend_from_slice(bytes_of(&lanes.widen(bytes)));
        }
        steps.concat()
    }
}

#[test]
fn sixteen_numbers_become_what_two_times_eight_do() {
    let Some(sixteen) = Sixteen::find() else {
        return;
    };
    let mut state = 0x2545_f491_u32;
    let mut number = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        match state % 8 {
            0 => 0x8000,
            1 => 0x7fff,
            2 | 3 => (state >> 8) as u16 % 300,
            _ => (state >> 8) as u16,
        }
    };
    for _ in 0..2000 {
        let blocks = [(); 2].map(|()| Block(core::array::from_fn(|_| number())));
        let steps = sixteen.call(|| AllSteps(blocks).run(sixteen));
        assert_eq!(steps, AllSteps(blocks).run(Eight), "{blocks:?}");
    }
}
