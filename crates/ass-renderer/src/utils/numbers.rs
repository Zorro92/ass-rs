//! Numbers read from script text the way C reads them.

/// C `atoi`: leading whitespace, an optional sign, then decimal digits;
/// 0 when there are none. A value too large for `i32` is clamped to it.
pub(crate) fn c_atoi(text: &str) -> i32 {
    let text = text.trim_start();
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let magnitude = digits
        .chars()
        .map_while(|c| c.to_digit(10))
        .fold(0_i64, |value, digit| {
            value.saturating_mul(10).saturating_add(i64::from(digit))
        });
    let value = if negative { -magnitude } else { magnitude };
    i32::try_from(value).unwrap_or(if negative { i32::MIN } else { i32::MAX })
}

#[cfg(test)]
mod tests {
    use super::c_atoi;

    #[test]
    fn reads_values_like_atoi() {
        assert_eq!(c_atoi(" 25px"), 25);
        assert_eq!(c_atoi("-3"), -3);
        assert_eq!(c_atoi("x"), 0);
    }
}
