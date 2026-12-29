//! Numbers read from script text the way C reads them, and rounded the way
//! libass rounds them.

/// `pixels` as a whole number of 64ths, the unit libass lays text out in. A
/// half goes to the even one.
pub(crate) fn to_64ths(pixels: f32) -> f32 {
    (pixels * 64.0).round_ties_even() / 64.0
}

/// C `atoi`: leading whitespace, an optional sign, then decimal digits;
/// 0 when there are none. A value too large for `i32` is clamped to it.
pub(crate) fn c_atoi(text: &str) -> i32 {
    take_int(text).map_or(0, |(value, _)| value)
}

/// The number that `text` starts with, read like [`c_atoi`], and what follows
/// it. `None` without a digit.
pub(super) fn take_int(text: &str) -> Option<(i32, &str)> {
    let text = text.trim_start();
    let (negative, unsigned) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let rest = unsigned.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = &unsigned[..unsigned.len() - rest.len()];
    if digits.is_empty() {
        return None;
    }
    let magnitude = digits.bytes().fold(0_i64, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'))
    });
    let value = if negative { -magnitude } else { magnitude };
    let limit = if negative { i32::MIN } else { i32::MAX };
    Some((i32::try_from(value).unwrap_or(limit), rest))
}

/// C `atof` for decimal numbers: leading whitespace, then the longest number
/// the text starts with; 0 when there is none.
pub(crate) fn c_atof(text: &str) -> f64 {
    take_float(text).map_or(0.0, |(value, _)| value)
}

/// The number that `text` starts with, read like [`c_atof`], and what follows
/// it. `None` without a digit.
pub(crate) fn take_float(text: &str) -> Option<(f64, &str)> {
    let text = text.trim_start();
    let digits_from = |start: usize| {
        let digits = text.as_bytes()[start..].iter();
        start + digits.take_while(|byte| byte.is_ascii_digit()).count()
    };
    let mut end = digits_from(usize::from(text.starts_with(['+', '-'])));
    if text[end..].starts_with('.') {
        end = digits_from(end + 1);
    }
    if !text[..end].contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    if text[end..].starts_with(['e', 'E']) {
        let power = end + 1 + usize::from(text[end + 1..].starts_with(['+', '-']));
        if digits_from(power) > power {
            end = digits_from(power);
        }
    }
    let value = text[..end].parse().ok()?;
    Some((value, &text[end..]))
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
    use super::{c_atof, c_atoi, to_i32};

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
        ] {
            assert_eq!(c_atof(text), value, "{text}");
        }
    }
}
