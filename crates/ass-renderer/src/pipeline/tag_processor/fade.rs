//! `\fad` and `\fade`: how transparent the text is at a moment.

use crate::utils::{c_atoi, to_i32};

/// The ASS alpha (0 opaque) of a `\fad(in,out)` or a
/// `\fade(alpha1,alpha2,alpha3,t1,t2,t3,t4)` at `now_ms` into an event of
/// `duration_ms`. `None` for any other number of arguments.
pub(super) fn fade_alpha(args: &[&str], now_ms: i32, duration_ms: i32) -> Option<i32> {
    let ([before, during, after], [t1, t2, t3, t4]) = match args {
        [fade_in, fade_out] => ([255, 0, 255], [-1, c_atoi(fade_in), c_atoi(fade_out), -1]),
        [a1, a2, a3, t1, t2, t3, t4] => (
            [a1, a2, a3].map(|alpha| c_atoi(alpha)),
            [t1, t2, t3, t4].map(|time| c_atoi(time)),
        ),
        _ => return None,
    };
    let (t1, t3, t4) = if t1 == -1 && t4 == -1 {
        (0, duration_ms.wrapping_sub(t3), duration_ms)
    } else {
        (t1, t3, t4)
    };
    let between = |from: i32, to: i32, start: i32, end: i32| {
        let part = f64::from(now_ms.wrapping_sub(start)) / f64::from(end.wrapping_sub(start));
        to_i32(f64::from(from) * (1.0 - part) + f64::from(to) * part)
    };
    Some(if now_ms < t1 {
        before
    } else if now_ms < t2 {
        between(before, during, t1, t2)
    } else if now_ms < t3 {
        during
    } else if now_ms < t4 {
        between(during, after, t3, t4)
    } else {
        after
    })
}

/// `opacity` (255 opaque) with a fade's ASS alpha on top, which counts only
/// above 0.
pub(crate) fn faded(opacity: u8, fade_alpha: i32) -> u8 {
    let Ok(fade) = u64::try_from(fade_alpha) else {
        return opacity;
    };
    let alpha = u64::from(255 - opacity);
    let alpha = alpha + fade - (alpha * fade + 127) / 255;
    255 - alpha.to_le_bytes()[0]
}

#[cfg(test)]
mod tests {
    use super::{fade_alpha, faded};

    #[test]
    fn a_simple_fade_takes_its_times_from_both_ends() {
        let at = |now_ms| fade_alpha(&["1000", "500"], now_ms, 4000);
        assert_eq!([0, 500, 1000, 3500].map(at), [255, 127, 0, 0].map(Some));
        assert_eq!([3750, 4000].map(at), [127, 255].map(Some));
    }

    #[test]
    fn a_full_fade_goes_through_three_alphas() {
        let args = ["10", "20", "300", "-100", "100", "200", "300"];
        let at = |now_ms| fade_alpha(&args, now_ms, 4000);
        assert_eq!([0, 100, 250, 300].map(at), [15, 20, 160, 300].map(Some));
        assert_eq!(fade_alpha(&["1"], 0, 1), None);
        assert_eq!(fade_alpha(&args[..6], 0, 1), None);
    }

    #[test]
    fn times_of_minus_one_make_a_full_fade_simple() {
        let args = ["255", "0", "255", "-1", "1000", "500", "-1"];
        assert_eq!(fade_alpha(&args, 3750, 4000), Some(127));
    }

    #[test]
    fn alphas_add_up_without_passing_transparent() {
        assert_eq!([0, 128, 255].map(|fade| faded(255, fade)), [255, 127, 0]);
        assert_eq!([0, 128, 255].map(|fade| faded(127, fade)), [127, 63, 0]);
        assert_eq!(faded(200, -5), 200);
    }
}
