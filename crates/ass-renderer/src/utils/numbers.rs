//! Numbers read from script text the way C reads them, and rounded the way
//! libass rounds them.

/// `pixels` as a whole number of 64ths, the unit libass lays text out in. A
/// half goes to the even one.
pub(crate) fn to_64ths(pixels: f64) -> f64 {
    (pixels * 64.0).round_ties_even() / 64.0
}

/// One and a half times the first number whose neighbours are a whole apart: what is
/// added to it is rounded to a whole number, a half to the even one.
const WHOLES: f64 = 6_755_399_441_055_744.0;

/// The whole number closest to `value`, which has to be one of an `i32`. A half goes
/// to the even one. This is `round_ties_even` without a call of the C library, which
/// processors without an instruction for it need.
pub(crate) fn nearest_whole(value: f64) -> i32 {
    (value + WHOLES).to_bits() as i32
}

/// C `atoi`: leading whitespace, an optional sign, then decimal digits;
/// 0 when there are none. A value too large for `i32` is clamped to it.
pub(crate) fn c_atoi(text: &str) -> i32 {
    take_int(text).map_or(0, |(value, _)| value)
}

/// The number that `text` starts with, read like [`c_atoi`], and what follows
/// it. `None` without a digit.
pub(super) fn take_int(text: &str) -> Option<(i32, &str)> {
    let (negative, unsigned) = take_sign(text);
    let digits = count_digits(unsigned.as_bytes());
    if digits == 0 {
        return None;
    }
    let (digits, rest) = unsigned.split_at(digits);
    let magnitude = digits.bytes().fold(0_i64, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'))
    });
    let value = if negative { -magnitude } else { magnitude };
    let limit = if negative { i32::MIN } else { i32::MAX };
    Some((i32::try_from(value).unwrap_or(limit), rest))
}

/// Whether a minus is before the number that `text` starts with, and the text
/// from its first digit on.
fn take_sign(text: &str) -> (bool, &str) {
    let text = match text.as_bytes().first() {
        Some(b'!'..=b'~') => text,
        _ => text.trim_start(),
    };
    match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    }
}

fn count_digits(text: &[u8]) -> usize {
    text.iter().take_while(|byte| byte.is_ascii_digit()).count()
}

/// C `atof` for decimal numbers: leading whitespace, then the longest number
/// the text starts with; 0 when there is none.
pub(crate) fn c_atof(text: &str) -> f64 {
    take_float(text).map_or(0.0, |(value, _)| value)
}

/// The number that `text` starts with, read like [`c_atof`], and what follows
/// it. `None` without a digit.
pub(crate) fn take_float(text: &str) -> Option<(f64, &str)> {
    let (negative, unsigned) = take_sign(text);
    let bytes = unsigned.as_bytes();
    let whole = count_digits(bytes);
    let (mut end, mut decimals) = (whole, 0);
    if bytes.get(end) == Some(&b'.') {
        decimals = count_digits(&bytes[end + 1..]);
        end += 1 + decimals;
    }
    if whole + decimals == 0 {
        return None;
    }
    let mut has_power = false;
    if let Some(b'e' | b'E') = bytes.get(end) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let power = count_digits(&bytes[end + 1 + sign..]);
        if power > 0 {
            has_power = true;
            end += 1 + sign + power;
        }
    }
    let (number, rest) = unsigned.split_at(end);
    let value = if has_power || whole + decimals > EXACT_DIGITS {
        number.parse().ok()?
    } else {
        short_decimal(number.as_bytes(), decimals)
    };
    Some((if negative { -value } else { value }, rest))
}

/// How many decimal digits make a whole number that an `f64` holds exactly.
const EXACT_DIGITS: usize = 15;

/// The value of a `number` with up to [`EXACT_DIGITS`] digits and a point,
/// `decimals` of them after it. Both numbers that are divided are exact, so that
/// the result is the nearest one there is, as is that of `str::parse`.
fn short_decimal(number: &[u8], decimals: usize) -> f64 {
    const POWERS: [f64; EXACT_DIGITS + 1] = [
        1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
    ];
    let digits = number.iter().filter(|byte| byte.is_ascii_digit());
    let whole = digits.fold(0_u64, |value, digit| value * 10 + u64::from(digit - b'0'));
    whole as f64 / POWERS[decimals]
}

/// Cut a number to an `i32` as libass does: one out of range, too large ones
/// included, and one that is no number become the lowest `i32`.
pub(crate) fn to_i32(value: f64) -> i32 {
    if value > f64::from(i32::MIN) && value < f64::from(i32::MAX) + 1.0 {
        value as i32
    } else {
        i32::MIN
    }
}

#[cfg(test)]
mod tests {
    use super::{c_atof, c_atoi, nearest_whole, to_i32};

    #[test]
    fn the_nearest_whole_of_a_half_is_even() {
        let halves = (-9..=9).map(|n| f64::from(n) / 2.0);
        let close = [0.49999999999999994, -0.49999999999999994, 1e-300, -1e-300];
        let far = [i32::MAX, i32::MIN, 1 << 28, -(1 << 28)].map(f64::from);
        let far = far.into_iter().flat_map(|n| [n, n * 0.999_999_9, n / 3.0]);
        for value in halves.chain(close).chain(far) {
            let whole = value.round_ties_even();
            assert_eq!(f64::from(nearest_whole(value)), whole, "{value}");
        }
    }

    #[test]
    fn numbers_out_of_range_become_the_lowest() {
        assert_eq!([2.9, -2.9, 2_147_483_647.9].map(to_i32), [2, -2, i32::MAX]);
        assert_eq!([3e9, -3e9, f64::NAN].map(to_i32), [i32::MIN; 3]);
    }

    #[test]
    fn reads_values_like_atoi() {
        assert_eq!(c_atoi(" 25px"), 25);
        assert_eq!(c_atoi("-3"), -3);
        assert_eq!(c_atoi("x"), 0);
    }

    #[test]
    fn reads_values_like_atof() {
        for (text, value) in [
            (" 1.5x", 1.5),
            ("-.25)", -0.25),
            ("+3.", 3.0),
            ("2e3", 2000.0),
            ("2e-1e", 0.2),
            ("2e+", 2.0),
            ("7é", 7.0),
            ("inf", 0.0),
            ("-", 0.0),
            (".", 0.0),
            ("", 0.0),
            (" -", 0.0),
            ("\u{a0}7", 7.0),
            (".5.5", 0.5),
        ] {
            assert_eq!(c_atof(text), value, "{text}");
        }
    }

    /// Numbers with few digits are not read by `str::parse`, which is right about
    /// all of them.
    #[test]
    fn short_numbers_are_the_nearest_ones() {
        let mut digits = 7_u64;
        for round in 0..20_000 {
            digits = digits
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let number = (digits % 10_u64.pow(1 + round % 17)).to_string();
            for point in 0..=number.len() {
                let (whole, decimals) = number.split_at(point);
                let text = format!("-{whole}.{decimals}");
                let expected: f64 = text.parse().unwrap();
                assert_eq!(c_atof(&text).to_bits(), expected.to_bits(), "{text}");
            }
        }
        assert_eq!(c_atof("-0").to_bits(), (-0.0_f64).to_bits());
    }
}
