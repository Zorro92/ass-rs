//! Where an event's lines go: they are lined up with each other in the room
//! between the margins, and the box around them is then put at the event's
//! place, at the margins, or where its transition effect has it. As in libass,
//! the lines keep whole 64ths of a pixel between them.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
use core::iter::once;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use super::super::{margins::Margins, scale::Scales, transition::Transition};
use super::line_measure::LineMeasure;
use crate::utils::to_64ths;

/// The box around an event's lines in square pixels, from the point that the
/// event is laid out from: the left margin on the baseline of the first line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct EventBox {
    pub(super) left: f64,
    pub(super) right: f64,
    pub(super) top: f64,
    pub(super) bottom: f64,
}

impl EventBox {
    /// The box of `lines`, as high as all of them and as wide as the letters on
    /// those that have any.
    pub(super) fn around(lines: &[LineMeasure]) -> Self {
        let sides = |line: &LineMeasure| {
            let (left, right) = line.span.unwrap_or((0.0, line.width));
            (line.start + f64::from(left), line.start + f64::from(right))
        };
        let height: f64 = lines.iter().map(LineMeasure::height).sum();
        let top = lines.first().map_or(0.0, |line| -f64::from(line.ascent));
        let (left, right) = lines
            .iter()
            .filter(|line| !line.is_blank)
            .map(sides)
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .or_else(|| lines.first().map(sides))
            .unwrap_or_default();
        Self {
            left,
            right,
            top,
            bottom: top + height,
        }
    }

    /// The point of the box that numpad `alignment` names: left, centre or
    /// right, and bottom (1-3), middle (4-6) or top (7-9).
    pub(super) fn point(&self, alignment: u8) -> (f64, f64) {
        let x = match alignment % 3 {
            1 => self.left,
            0 => self.right,
            _ => (self.right + self.left) / 2.0,
        };
        let y = match alignment {
            7..=9 => self.top,
            4..=6 => (self.bottom + self.top) / 2.0,
            _ => self.bottom,
        };
        (x, y)
    }
}

/// Start each of the `lines` where numpad `alignment` puts it in a `room` that
/// is this wide.
pub(super) fn align_lines(lines: &mut [LineMeasure], room: f64, alignment: u8) {
    for line in lines {
        let rest = room - f64::from(line.width);
        line.start = to_64ths(match alignment % 3 {
            1 => 0.0,
            0 => rest,
            _ => rest / 2.0,
        });
    }
}

/// How far below the first of the `lines` the baseline of each one is. What a
/// line has below its baseline and what the next one has above it are rounded
/// to 64ths of a pixel each: those of an empty line can end in a half.
pub(super) fn baselines(lines: &[LineMeasure]) -> Vec<f64> {
    let steps = lines
        .windows(2)
        .map(|pair| to_64ths(pair[0].descent.into()) + to_64ths(pair[1].ascent.into()));
    once(0.0)
        .chain(steps)
        .scan(0.0, |baseline, step| {
            *baseline += step;
            Some(*baseline)
        })
        .collect()
}

/// What puts an event at its place on the screen.
pub(super) struct EventPlace<'a> {
    pub(super) alignment: u8,
    /// The point of its `\pos` or `\move` in script pixels.
    pub(super) position: Option<(f64, f64)>,
    pub(super) margins: Margins,
    pub(super) transition: Option<Transition>,
    pub(super) scales: &'a Scales,
}

impl EventPlace<'_> {
    /// Where the point is on the screen, in square pixels, that an event with
    /// this `box` is laid out from. A `Banner` or `Scroll` effect moves the
    /// event on its axis whatever its place: a banner puts its left edge at
    /// `PlayResX - shift` (or its right edge at `shift`), a scroll its top at
    /// `bottom - shift` (or its bottom at `top + shift`).
    pub(super) fn origin(&self, event: &EventBox) -> (f64, f64) {
        (self.column(event), self.row(event))
    }

    fn column(&self, event: &EventBox) -> f64 {
        let scales = self.scales;
        match (self.transition, self.position) {
            (
                Some(Transition::Banner {
                    left_to_right,
                    shift,
                }),
                _,
            ) => {
                if left_to_right {
                    scales.column(shift) - (event.right - event.left)
                } else {
                    scales.column(scales.play_res.0 - shift)
                }
            }
            (_, Some((x, _))) => scales.column(x) - event.point(self.alignment).0,
            _ => scales.column(self.margins.left.into()),
        }
    }

    fn row(&self, event: &EventBox) -> f64 {
        let scales = self.scales;
        let margin = f64::from(self.margins.vertical);
        let height = scales.play_res.1;
        match (self.transition, self.position) {
            (
                Some(Transition::Scroll {
                    down: true,
                    top,
                    shift,
                    ..
                }),
                _,
            ) => scales.row(top + shift) - event.bottom,
            (Some(Transition::Scroll { bottom, shift, .. }), _) => {
                scales.row(bottom - shift) - event.top
            }
            (_, Some((_, y))) => scales.row(y) - event.point(self.alignment).1,
            _ => {
                let row = match self.alignment {
                    7..=9 => margin,
                    4..=6 => height / 2.0,
                    _ => height - margin,
                };
                scales.row(row) - event.point(self.alignment).1
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{align_lines, baselines, EventBox, LineMeasure};

    /// A line that is `width` 64ths of a pixel wide.
    fn line(width: u8, is_blank: bool) -> LineMeasure {
        LineMeasure {
            width: f32::from(width) / 64.0,
            ascent: 30.0,
            descent: 10.0,
            is_blank,
            ..LineMeasure::default()
        }
    }

    /// Where lines of these widths start in the `room`, in 64ths of a pixel.
    fn starts(widths: [u8; 3], room: f64, alignment: u8) -> [f64; 3] {
        let mut lines = widths.map(|width| line(width, false));
        align_lines(&mut lines, room / 64.0, alignment);
        lines.map(|line| line.start * 64.0)
    }

    #[test]
    fn lines_start_at_whole_64ths_of_a_pixel() {
        let widths = [100, 97, 95];
        assert_eq!(starts(widths, 200.4, 7), [0.0, 0.0, 0.0]);
        assert_eq!(starts(widths, 200.4, 6), [100.0, 103.0, 105.0]);
        assert_eq!(starts(widths, 200.4, 2), [50.0, 52.0, 53.0]);
    }

    #[test]
    fn halves_of_a_64th_go_to_the_even_one() {
        assert_eq!(starts([99, 97, 95], 200.0, 2), [50.0, 52.0, 52.0]);
    }

    #[test]
    fn what_is_above_and_below_a_baseline_is_rounded_by_itself() {
        let line = |ascent: f32, descent: f32| LineMeasure {
            ascent: ascent / 64.0,
            descent: descent / 64.0,
            ..LineMeasure::default()
        };
        let empty = line(100.5, 20.5);
        let text = line(201.0, 41.0);
        let steps = |lines: &[LineMeasure]| -> Vec<f64> {
            baselines(lines).iter().map(|step| step * 64.0).collect()
        };
        assert_eq!(steps(&[empty, text, text]), [0.0, 221.0, 463.0]);
        assert_eq!(steps(&[text, empty, text]), [0.0, 141.0, 362.0]);
    }

    #[test]
    fn the_box_is_as_wide_as_the_lines_with_text() {
        let mut lines = [line(128, false), line(0, true), line(64, false)];
        align_lines(&mut lines, 10.0, 3);
        let event = EventBox::around(&lines);
        assert_eq!((event.left, event.right), (8.0, 10.0));
        assert_eq!((event.top, event.bottom), (-30.0, 90.0));
        lines[2].span = Some((-0.5, 3.0));
        let event = EventBox::around(&lines);
        assert_eq!((event.left, event.right), (8.0, 12.0));
        lines[0].span = Some((0.25, 1.5));
        let event = EventBox::around(&lines);
        assert_eq!((event.left, event.right), (8.25, 12.0));
    }

    #[test]
    fn alignment_points_follow_the_numpad() {
        let event = EventBox {
            left: 10.0,
            right: 110.0,
            top: 20.0,
            bottom: 100.0,
        };
        assert_eq!(event.point(1), (10.0, 100.0));
        assert_eq!(event.point(2), (60.0, 100.0));
        assert_eq!(event.point(6), (110.0, 60.0));
        assert_eq!(event.point(7), (10.0, 20.0));
        assert_eq!(event.point(9), (110.0, 20.0));
    }
}
