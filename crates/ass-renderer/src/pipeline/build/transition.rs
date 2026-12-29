//! The Dialogue Effect field's transitions, as libass reads them
//! (`ass_apply_transition_effects`): `Banner;delay[;lefttoright]` slides
//! the event across the frame on one line, and
//! `Scroll up;y1;y2;delay` / `Scroll down;y1;y2;delay` move it through the
//! band between the two heights. Other effects do nothing.
//!
//! The delay is milliseconds per pixel. VSFilter takes it per storage pixel,
//! truncated and at least one, so libass converts it to layout pixels,
//! truncates, and converts back; delay 0 moves one layout pixel per
//! millisecond.

use ass_core::parser::Event;

use crate::renderer::RenderContext;

impl super::SoftwarePipeline {
    /// The transition of `event` at `time_cs`, if its Effect field has one.
    pub(super) fn event_transition(
        &self,
        event: &Event,
        time_cs: u32,
        context: &RenderContext,
    ) -> Option<Transition> {
        let elapsed_cs = time_cs.saturating_sub(event.start_time_cs().unwrap_or(0));
        let (layout_x, layout_y) = self
            .layout_res
            .unwrap_or((context.storage_res_x(), context.storage_res_y()));
        let layout_per_play = (
            f64::from(layout_x) / f64::from(self.play_res_x),
            f64::from(layout_y) / f64::from(self.play_res_y),
        );
        Transition::parse(event.effect, f64::from(elapsed_cs) * 10.0, layout_per_play)
    }
}

/// A transition effect at one moment, in script (`PlayRes`) pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Transition {
    /// The event slides sideways by `shift` from the right edge (or from
    /// the left edge, `left_to_right`), and is not wrapped.
    Banner { left_to_right: bool, shift: f32 },
    /// The event moves by `shift` through the band from `top` to `bottom`:
    /// down from the top (`down`) or up from the bottom, cut to the band.
    Scroll {
        down: bool,
        top: f32,
        bottom: f32,
        shift: f32,
    },
}

impl Transition {
    /// Read `effect` at `elapsed_ms` after the event's start. `layout_per_play`
    /// is the layout resolution over `PlayRes` on each axis. `None` for an
    /// empty or unknown effect, or one with too few values.
    pub(crate) fn parse(
        effect: &str,
        elapsed_ms: f64,
        layout_per_play: (f64, f64),
    ) -> Option<Self> {
        let values: Vec<i32> = effect.split(';').skip(1).take(4).map(c_atoi).collect();
        if effect.starts_with("Banner;") {
            let delay = *values.first()?;
            let shift = elapsed_ms / storage_delay(delay, layout_per_play.0);
            return Some(Self::Banner {
                left_to_right: values.get(1).is_some_and(|&v| v != 0),
                shift: shift as f32,
            });
        }
        let down = if effect.starts_with("Scroll up;") {
            false
        } else if effect.starts_with("Scroll down;") {
            true
        } else {
            return None;
        };
        let [first, second, delay] = [*values.first()?, *values.get(1)?, *values.get(2)?];
        let shift = elapsed_ms / storage_delay(delay, layout_per_play.1);
        Some(Self::Scroll {
            down,
            top: first.min(second) as f32,
            bottom: first.max(second) as f32,
            shift: shift as f32,
        })
    }
}

/// The delay VSFilter uses, back in layout pixels: `delay` converted to
/// storage pixels, at least one and truncated, then converted back.
fn storage_delay(delay: i32, layout_per_play: f64) -> f64 {
    (f64::from(delay) / layout_per_play).max(1.0).trunc() * layout_per_play
}

/// C `atoi`: leading whitespace, an optional sign, then decimal digits;
/// 0 when there are none.
fn c_atoi(text: &str) -> i32 {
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
    use super::{c_atoi, Transition};

    #[test]
    fn reads_values_like_atoi() {
        assert_eq!(c_atoi(" 25px"), 25);
        assert_eq!(c_atoi("-3"), -3);
        assert_eq!(c_atoi("x"), 0);
    }

    #[test]
    fn small_delays_are_one_storage_pixel_per_millisecond() {
        let banner = Transition::parse("Banner;0", 80.0, (8.0, 8.0));
        assert_eq!(
            banner,
            Some(Transition::Banner {
                left_to_right: false,
                shift: 10.0
            })
        );
    }

    #[test]
    fn delays_are_truncated_in_storage_pixels() {
        let Some(Transition::Scroll { shift, .. }) =
            Transition::parse("Scroll up;0;90;25", 240.0, (8.0, 8.0))
        else {
            panic!("scroll expected");
        };
        assert!(
            (shift - 10.0).abs() < 1e-6,
            "delay 25 acts as 24, shift {shift}"
        );
    }

    #[test]
    fn scroll_bands_are_sorted_and_need_three_values() {
        assert_eq!(
            Transition::parse("Scroll down;90;10;1", 0.0, (1.0, 1.0)),
            Some(Transition::Scroll {
                down: true,
                top: 10.0,
                bottom: 90.0,
                shift: 0.0
            })
        );
        assert_eq!(Transition::parse("Scroll up;10;90", 0.0, (1.0, 1.0)), None);
        assert_eq!(Transition::parse("Banner", 0.0, (1.0, 1.0)), None);
        assert_eq!(Transition::parse("Karaoke", 0.0, (1.0, 1.0)), None);
    }
}
