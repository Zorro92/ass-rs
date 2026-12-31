//! Choice of the cascade blur's levels and main-filter coefficients for a given
//! variance, ported from libass's `ass_blur.c` (ISC licence, notice in
//! `mod.rs`): the main filter's taps solve a least-squares fit of the cascade's
//! frequency response to the Gaussian's.

/// How one axis is blurred: halve it `level` times, run a symmetric main
/// filter with `radius` taps on each side (4 to 8), and expand back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Method {
    pub(super) level: u32,
    pub(super) radius: usize,
}

/// `res[i] = exp(-i² / (2 r2)) / sqrt(2π r2)` for `i < res.len()`.
fn calc_gauss(res: &mut [f64], r2: f64) {
    let alpha = 0.5 / r2;
    let mut mul = (-alpha).exp();
    let mul2 = mul * mul;
    let mut cur = (alpha / core::f64::consts::PI).sqrt();
    res[0] = cur;
    cur *= mul;
    res[1] = cur;
    for value in &mut res[2..] {
        mul *= mul2;
        cur *= mul;
        *value = cur;
    }
}

/// Convolve the first `n` entries of the symmetric sequence `coeff` with the
/// symmetric `kernel`, in place.
fn coeff_filter(coeff: &mut [f64], n: usize, kernel: &[f64; 4]) {
    let (mut prev1, mut prev2, mut prev3) = (coeff[1], coeff[2], coeff[3]);
    for i in 0..n {
        let res = coeff[i] * kernel[0]
            + (prev1 + coeff[i + 1]) * kernel[1]
            + (prev2 + coeff[i + 2]) * kernel[2]
            + (prev3 + coeff[i + 3]) * kernel[3];
        prev3 = prev2;
        prev2 = prev1;
        prev1 = coeff[i];
        coeff[i] = res;
    }
}

/// The inverse of the least-squares normal matrix built from `mat_freq`.
fn calc_matrix(mat_freq: &[f64; 17], n: usize) -> [[f64; 8]; 8] {
    let mut mat = [[0.0; 8]; 8];
    for i in 0..n {
        mat[i][i] = mat_freq[2 * i + 2] + 3.0 * mat_freq[0] - 4.0 * mat_freq[i + 1];
        for j in i + 1..n {
            let value = mat_freq[i + j + 2]
                + mat_freq[j - i]
                + 2.0 * (mat_freq[0] - mat_freq[i + 1] - mat_freq[j + 1]);
            mat[i][j] = value;
            mat[j][i] = value;
        }
    }
    for k in 0..n {
        let z = 1.0 / mat[k][k];
        mat[k][k] = 1.0;
        for i in 0..n {
            if i == k {
                continue;
            }
            let mul = mat[i][k] * z;
            mat[i][k] = 0.0;
            for j in 0..n {
                mat[i][j] -= mat[k][j] * mul;
            }
        }
        for value in &mut mat[k][..n] {
            *value *= z;
        }
    }
    mat
}

/// Main-filter taps for radius `n`, variance `r2` and level scale `mul`.
fn calc_coeff(n: usize, r2: f64, mul: f64) -> [f64; 8] {
    let w = 12096.0;
    let kernel = [
        (((3280.0 / w) * mul + 1092.0 / w) * mul + 2520.0 / w) * mul + 5204.0 / w,
        (((-2460.0 / w) * mul - 273.0 / w) * mul - 210.0 / w) * mul + 2943.0 / w,
        (((984.0 / w) * mul - 546.0 / w) * mul - 924.0 / w) * mul + 486.0 / w,
        (((-164.0 / w) * mul + 273.0 / w) * mul - 126.0 / w) * mul + 17.0 / w,
    ];
    let mut mat_freq = [0.0; 17];
    mat_freq[..4].copy_from_slice(&kernel);
    coeff_filter(&mut mat_freq, 7, &kernel);

    let mut vec_freq = [0.0; 12];
    calc_gauss(&mut vec_freq[..n + 4], r2 * mul);
    coeff_filter(&mut vec_freq, n + 1, &kernel);

    let mat = calc_matrix(&mat_freq, n);
    let vec: [f64; 8] = core::array::from_fn(|i| {
        let difference = |i: usize| mat_freq[0] - mat_freq[i + 1] - vec_freq[0] + vec_freq[i + 1];
        if i < n {
            difference(i)
        } else {
            0.0
        }
    });
    let mut mu = [0.0; 8];
    for (i, value) in mu.iter_mut().enumerate().take(n) {
        let res: f64 = (0..n).map(|j| mat[i][j] * vec[j]).sum();
        *value = res.max(0.0);
    }
    mu
}

/// C's `frexp` for a positive normal `x`: `(frac, exp)` with `x = frac * 2^exp`
/// and `frac` in `[0.5, 1)`.
fn frexp(x: f64) -> (f64, u32) {
    let bits = x.to_bits();
    let exponent = (bits >> 52) & 0x7ff;
    let frac = f64::from_bits((bits & !(0x7ff << 52)) | (1022 << 52));
    (
        frac,
        u32::try_from(exponent).unwrap_or(0).saturating_sub(1022),
    )
}

impl Method {
    /// The cheapest cascade that approximates a Gaussian of variance `r2`.
    pub(super) fn of(r2: f64) -> Self {
        if r2 < 0.5 {
            return Self {
                level: 0,
                radius: 4,
            };
        }
        let (frac, level) = frexp((0.115_69 * r2 + 0.205_910_47).sqrt());
        let shrink = ((10.1525 + 0.8335 * scale(level)) * (1.0 - frac)) as i32;
        let radius = usize::try_from((8 - shrink).max(4)).unwrap_or(4);
        Self { level, radius }
    }

    /// The weights of the main filter's taps for the variance `r2` that the
    /// method was chosen for, from the nearest on, and zeros after them.
    pub(super) fn weights(self, r2: f64) -> [i16; 8] {
        let mu = if r2 < 0.5 {
            let mu1 = 0.085 * r2 * r2 * r2;
            [0.5 * r2 - 4.0 * mu1, mu1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        } else {
            calc_coeff(self.radius, r2, scale(self.level))
        };
        mu.map(|value| (0x10000 as f64 * value + 0.5) as i32 as i16)
    }

    /// How far the picture grows on each side.
    pub(super) fn spread(self) -> i32 {
        i32::try_from(((self.radius + 4) << self.level) - 4).unwrap_or(i32::MAX)
    }

    /// The length of a picture that was `length` pixels long.
    pub(super) const fn grown(self, length: i64) -> i64 {
        let room = ((2 * self.radius as i64 + 9) << self.level) - 5;
        ((length + room) & (-1 << self.level)) - 4
    }
}

/// The part of the variance that is left once a picture is halved `level` times.
fn scale(level: u32) -> f64 {
    0.25_f64.powi(i32::try_from(level).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::Method;

    /// What libass's `find_best_method` chooses for some variances: each
    /// radius, and 0.5, where the way to choose changes.
    #[test]
    fn methods_are_the_ones_libass_chooses() {
        let chosen = [
            (0.2, 0, 4, [6375, 45, 0, 0, 0, 0, 0, 0]),
            (0.5, 0, 4, [13601, 676, 4, 0, 0, 0, 0, 0]),
            (1.5, 0, 4, [15297, 5628, 1064, 104, 0, 0, 0, 0]),
            (4.0, 0, 6, [11542, 7934, 4249, 1774, 580, 150, 0, 0]),
            (5.5, 0, 8, [10181, 7751, 4920, 2604, 1150, 424, 131, 34]),
            (11.0, 1, 4, [14137, 7034, 2085, 502, 0, 0, 0, 0]),
            (100.0, 2, 7, [10232, 7726, 4948, 2539, 1200, 349, 192, 0]),
            (1_000.0, 4, 5, [12764, 7680, 3549, 1003, 350, 0, 0, 0]),
            (20_000.0, 6, 6, [11441, 7980, 4211, 1873, 521, 219, 0, 0]),
        ];
        for (variance, level, radius, coeff) in chosen {
            let method = Method::of(variance);
            assert_eq!(method, Method { level, radius }, "{variance}");
            assert_eq!(method.weights(variance), coeff, "{variance}");
        }
    }
}
