//! `\be` (edge blur) values.
//!
//! libass applies `\be` as a whole number of box-blur passes. This helper
//! turns a value into that pass count the way libass does, so the tags and the
//! backends agree on it.

/// Largest `\be` pass count libass accepts; larger values are clamped to it.
pub const MAX_PASSES: u32 = 127;

/// Convert a `\be` value to a pass count: add 0.5, truncate toward zero and
/// clamp to `0..=MAX_PASSES`, as libass does. Values that do not fit an
/// `i32` after rounding (and NaN) give 0, matching libass's conversion.
///
/// ```
/// use ass_renderer::pipeline::edge_blur::passes;
///
/// assert_eq!(passes(1.0), 1);
/// assert_eq!(passes(1.4), 1);
/// assert_eq!(passes(1.5), 2);
/// assert_eq!(passes(-3.0), 0);
/// assert_eq!(passes(500.0), 127);
/// ```
#[must_use]
pub fn passes(value: f32) -> u32 {
    let rounded = f64::from(value) + 0.5;
    if rounded.is_nan() || rounded >= f64::from(i32::MAX) + 1.0 || rounded < 1.0 {
        return 0;
    }
    let whole = rounded.trunc();
    if whole >= f64::from(MAX_PASSES) {
        MAX_PASSES
    } else {
        whole as u32
    }
}

#[cfg(test)]
mod tests {
    use super::{passes, MAX_PASSES};

    #[test]
    fn rounds_half_up_and_clamps() {
        assert_eq!(passes(0.0), 0);
        assert_eq!(passes(0.49), 0);
        assert_eq!(passes(0.5), 1);
        assert_eq!(passes(2.5), 3);
        assert_eq!(passes(-0.4), 0);
        assert_eq!(passes(126.6), MAX_PASSES);
        assert_eq!(passes(127.0), MAX_PASSES);
        assert_eq!(passes(126.4), 126);
    }

    #[test]
    fn out_of_range_values_give_zero() {
        assert_eq!(passes(f32::NAN), 0);
        assert_eq!(passes(3.0e9), 0);
        assert_eq!(passes(f32::INFINITY), 0);
        assert_eq!(passes(2.0e9), MAX_PASSES);
    }
}
