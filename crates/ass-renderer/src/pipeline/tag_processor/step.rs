//! Changing a value by a tag, all the way or, in a `\t`, a part of it.
//!
//! An override that is `None` stands for the style's value, which a tag
//! without a value goes back to at once.

use super::hex_value::{ass_alpha_to_opacity, parse_ass_alpha, parse_color};
use crate::utils::{c_atof, c_atoi, to_i32};

/// The value of a tag and how much of the way to it is done.
#[derive(Clone, Copy)]
pub(super) struct Step<'a> {
    pub(super) value: Option<&'a str>,
    pub(super) progress: f64,
}

impl Step<'_> {
    /// Move a number, which is `style` while it is not overridden.
    pub(super) fn number(self, current: &mut Option<f64>, style: f64) {
        *current = self
            .value
            .map(|value| self.between(current.unwrap_or(style), c_atof(value)));
    }

    /// Move a number that cannot be below 0.
    pub(super) fn length(self, current: &mut Option<f64>, style: f64) {
        self.number(current, style);
        *current = current.map(|length| length.max(0.0));
    }

    /// Move a scale, which is given in percent.
    pub(super) fn scale(self, current: &mut Option<f64>, style: f64) {
        *current = self.value.map(|value| {
            let scale = c_atof(value) / 100.0;
            self.between(current.unwrap_or(style), scale).max(0.0)
        });
    }

    /// Move a font size. A value with a sign is relative, in tenths of the
    /// current size, and a size that is not above 0 is the style's.
    pub(super) fn font_size(self, current: &mut Option<f64>, style: f64) {
        let from = current.unwrap_or(style);
        let size = self.value.map_or(0.0, |value| {
            if value.starts_with(['+', '-']) {
                from * (1.0 + self.progress * c_atof(value) / 10.0)
            } else {
                self.between(from, c_atof(value))
            }
        });
        *current = (size > 0.0).then_some(size);
    }

    /// Move a colour and leave its alpha, which has tags of its own.
    pub(super) fn color(self, current: &mut Option<[u8; 4]>, style: [u8; 4]) {
        *current = self.value.map(|value| {
            let from = current.unwrap_or(style);
            let to = parse_color(value);
            core::array::from_fn(|channel| {
                let (from, to) = (f64::from(from[channel]), f64::from(to[channel]));
                to_i32(self.between(from, to)).to_le_bytes()[0]
            })
        });
    }

    /// Move an opacity (255 opaque) to a value given as an ASS alpha of any
    /// size (255 transparent), of whose result only the low byte is kept.
    pub(super) fn opacity(self, current: &mut Option<u8>, style: u8) {
        *current = self.value.map(|value| {
            let from = f64::from(255 - current.unwrap_or(style));
            let to = f64::from(parse_ass_alpha(value) as u32);
            ass_alpha_to_opacity(to_i32(self.between(from, to)))
        });
    }

    /// Switch something on or off. Any value but 0 and 1 is the style's.
    pub(super) fn flag(self, current: &mut Option<bool>) {
        *current = match self.value.map(c_atoi) {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        };
    }

    /// The value that is `progress` of the way between two.
    pub(super) fn between(self, from: f64, to: f64) -> f64 {
        from * (1.0 - self.progress) + to * self.progress
    }
}

#[cfg(test)]
mod tests {
    use super::Step;

    fn step(value: &str, progress: f64) -> Step<'_> {
        Step {
            value: Some(value),
            progress,
        }
    }

    #[test]
    fn each_channel_of_a_colour_moves_alone() {
        let mut color = None;
        step("&H00FF10&", 0.5).color(&mut color, [255, 0, 101, 7]);
        assert_eq!(color, Some([135, 127, 50, 3]));
    }

    #[test]
    fn an_opacity_moves_in_ass_alpha_and_wraps() {
        let moved = |from, value, progress| {
            let mut opacity = Some(from);
            step(value, progress).opacity(&mut opacity, 0);
            opacity.unwrap()
        };
        assert_eq!(moved(255, "&HFF&", 0.5), 128);
        assert_eq!(moved(155, "0", 0.5), 205);
        assert_eq!(moved(255, "&H1FF&", 0.51), 251);
        assert_eq!(moved(9, "&H1FF&", 1.0), 0);
    }

    #[test]
    fn a_step_without_a_value_is_the_styles() {
        let step = Step {
            value: None,
            progress: 0.25,
        };
        let (mut number, mut opacity, mut flag) = (Some(3.0), Some(3), Some(true));
        step.number(&mut number, 5.0);
        step.opacity(&mut opacity, 5);
        step.flag(&mut flag);
        assert_eq!((number, opacity, flag), (None, None, None));
    }
}
