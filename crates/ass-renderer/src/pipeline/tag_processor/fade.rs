//! `\fad` and `\fade`: how transparent the text is at a moment.

use crate::utils::{c_atoi, to_i32, Moment};

/// What a `\fad` or a `\fade` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fade {
    /// The ASS alphas (0 opaque) before, between and after the two changes.
    alphas: [i32; 3],
    /// When the first change starts and ends and when the second one does, in
    /// milliseconds after the start of the event. With -1 at both ends, the
    /// second change ends with the event and the third number is its length.
    times: [i32; 4],
}

impl Fade {
    /// The fade of a `\fad(in,out)` or a
    /// `\fade(alpha1,alpha2,alpha3,t1,t2,t3,t4)`. `None` for any other number
    /// of arguments.
    pub(super) fn parse(args: &[&str]) -> Option<Self> {
        let (alphas, times) = match args {
            [fade_in, fade_out] => ([255, 0, 255], [-1, c_atoi(fade_in), c_atoi(fade_out), -1]),
            [a1, a2, a3, t1, t2, t3, t4] => (
                [a1, a2, a3].map(|alpha| c_atoi(alpha)),
                [t1, t2, t3, t4].map(|time| c_atoi(time)),
            ),
            _ => return None,
        };
        Some(Self { alphas, times })
    }

    /// The ASS alpha at a `moment` of the event.
    pub(crate) fn alpha_at(self, moment: Moment) -> i32 {
        let (now_ms, duration_ms) = (moment.elapsed_ms, moment.duration_ms);
        let [before, during, after] = self.alphas;
        let [t1, t2, t3, t4] = self.times;
        let (t1, t3, t4) = if t1 == -1 && t4 == -1 {
            (0, duration_ms.wrapping_sub(t3), duration_ms)
        } else {
            (t1, t3, t4)
        };
        let between = |from: i32, to: i32, start: i32, end: i32| {
            let part = f64::from(now_ms.wrapping_sub(start)) / f64::from(end.wrapping_sub(start));
            to_i32(f64::from(from) * (1.0 - part) + f64::from(to) * part)
        };
        if now_ms < t1 {
            before
        } else if now_ms < t2 {
            between(before, during, t1, t2)
        } else if now_ms < t3 {
            during
        } else if now_ms < t4 {
            between(during, after, t3, t4)
        } else {
            after
        }
    }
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
    use super::{faded, Fade, Moment};

    /// The alphas of a fade at some times of an event of four seconds.
    fn alphas<const N: usize>(args: &[&str], times: [i32; N]) -> [i32; N] {
        let fade = Fade::parse(args).expect("a fade");
        times.map(|elapsed_ms| {
            fade.alpha_at(Moment {
                elapsed_ms,
                duration_ms: 4000,
            })
        })
    }

    #[test]
    fn a_simple_fade_takes_its_times_from_both_ends() {
        let times = [0, 500, 1000, 3500, 3750, 4000];
        let expected = [255, 127, 0, 0, 127, 255];
        assert_eq!(alphas(&["1000", "500"], times), expected);
    }

    #[test]
    fn a_full_fade_goes_through_three_alphas() {
        let args = ["10", "20", "300", "-100", "100", "200", "300"];
        assert_eq!(alphas(&args, [0, 100, 250, 300]), [15, 20, 160, 300]);
        assert_eq!(Fade::parse(&["1"]), None);
        assert_eq!(Fade::parse(&args[..6]), None);
    }

    #[test]
    fn times_of_minus_one_make_a_full_fade_simple() {
        let args = ["255", "0", "255", "-1", "1000", "500", "-1"];
        assert_eq!(alphas(&args, [3750]), [127]);
    }

    #[test]
    fn alphas_add_up_without_passing_transparent() {
        assert_eq!([0, 128, 255].map(|fade| faded(255, fade)), [255, 127, 0]);
        assert_eq!([0, 128, 255].map(|fade| faded(127, fade)), [127, 63, 0]);
        assert_eq!(faded(200, -5), 200);
    }
}
