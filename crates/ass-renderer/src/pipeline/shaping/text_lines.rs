//! Underline and strikeout, which libass adds to the outline of each glyph
//! (`ass_get_glyph_outline`).

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use tiny_skia::{Path, PathBuilder, PathSegment, Point};
use ttf_parser::{Face, LineMetrics};

use super::shaping_fonts::StyledFont;

/// The lines drawn along a text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TextLines {
    /// The text is underlined.
    pub underline: bool,
    /// The text is struck out.
    pub strikeout: bool,
}

impl TextLines {
    /// `outline` of a glyph of `font`, which is parsed as `face`, with these lines,
    /// each a bar from the glyph's origin to its `advance`. Place and thickness
    /// are the font's; a font that puts a line on the wrong side of the baseline
    /// gets none.
    /// The outline has y pointing down, and is `None` for a glyph without ink. A
    /// font unit of the place and the thickness is `steps` of its units.
    pub(super) fn add_to(
        self,
        outline: Option<Path>,
        (face, font): (&Face<'_>, &StyledFont),
        advance: f32,
        steps: f64,
    ) -> Option<Path> {
        let underline = font
            .underline(face)
            .filter(|line| self.underline && line.position <= 0);
        let strikeout = font
            .strikeout(face)
            .filter(|line| self.strikeout && line.position >= 0);
        let bars: Vec<(f32, f32)> = [underline, strikeout]
            .into_iter()
            .flatten()
            .filter(|line| line.thickness > 0 && advance > 0.0)
            .map(|line| bar_rows(line, steps))
            .collect();
        if bars.is_empty() {
            return outline;
        }
        with_bars(outline.as_ref(), &bars, advance)
    }
}

/// Top and bottom of a line, which its position is the middle of, at whole
/// units.
fn bar_rows(line: LineMetrics, steps: f64) -> (f32, f32) {
    let units = |length: i16| (f64::from(length) * steps + 0.5).floor();
    let thickness = units(line.thickness);
    let top = -units(line.position) - (thickness / 2.0).floor();
    (top as f32, (top + thickness) as f32)
}

/// `outline` together with `bars` (top, bottom) from 0 to `width`. They run
/// around their area the way the outline does, so that crossing it they add
/// to its winding number instead of cancelling it.
fn with_bars(outline: Option<&Path>, bars: &[(f32, f32)], width: f32) -> Option<Path> {
    let mut builder = PathBuilder::new();
    let mut clockwise = true;
    if let Some(outline) = outline {
        clockwise = signed_area(outline) >= 0.0;
        builder.push_path(outline);
    }
    for &(top, bottom) in bars {
        let (first, last) = if clockwise {
            (top, bottom)
        } else {
            (bottom, top)
        };
        builder.move_to(0.0, first);
        builder.line_to(width, first);
        builder.line_to(width, last);
        builder.line_to(0.0, last);
        builder.close();
    }
    builder.finish()
}

/// Twice the area inside the polygon of the outline's points, positive when
/// they run clockwise on the screen.
fn signed_area(outline: &Path) -> f32 {
    let cross = |a: Point, b: Point| a.x * b.y - a.y * b.x;
    let mut area = 0.0;
    let (mut start, mut last) = (Point::zero(), Point::zero());
    for segment in outline.segments() {
        let points = match segment {
            PathSegment::MoveTo(point) => {
                area += cross(last, start);
                (start, last) = (point, point);
                continue;
            }
            PathSegment::LineTo(point) => [Some(point), None, None],
            PathSegment::QuadTo(control, point) => [Some(control), Some(point), None],
            PathSegment::CubicTo(first, second, point) => [Some(first), Some(second), Some(point)],
            PathSegment::Close => [Some(start), None, None],
        };
        for point in points.into_iter().flatten() {
            area += cross(last, point);
            last = point;
        }
    }
    area + cross(last, start)
}

#[cfg(test)]
mod tests {
    use super::{bar_rows, signed_area, with_bars};
    use tiny_skia::{FillRule, Mask, Path, PathBuilder, Transform};

    /// An upright bar from (10, 0) to (20, 40), either way around.
    fn stem(clockwise: bool) -> Path {
        let mut points = [(10.0, 0.0), (20.0, 0.0), (20.0, 40.0), (10.0, 40.0)];
        if !clockwise {
            points.reverse();
        }
        let mut builder = PathBuilder::new();
        builder.move_to(points[0].0, points[0].1);
        for (x, y) in &points[1..] {
            builder.line_to(*x, *y);
        }
        builder.close();
        builder.finish().expect("path")
    }

    #[test]
    fn a_bar_does_not_cut_the_outline() {
        for clockwise in [true, false] {
            let stem = stem(clockwise);
            assert_eq!(signed_area(&stem) > 0.0, clockwise);
            let path = with_bars(Some(&stem), &[(30.0, 34.0)], 40.0).expect("path");
            let mut mask = Mask::new(40, 40).expect("mask");
            mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
            let covered = mask.data().iter().filter(|&&alpha| alpha == 255).count();
            assert_eq!(covered, 10 * 40 + 4 * 30);
        }
    }

    #[test]
    fn a_glyph_without_ink_gets_the_bars_alone() {
        let path = with_bars(None, &[(1.0, 3.0), (5.0, 6.0)], 7.0).expect("path");
        let bounds = path.bounds();
        let edges = (bounds.left(), bounds.top(), bounds.right(), bounds.bottom());
        assert_eq!(edges, (0.0, 1.0, 7.0, 6.0));
    }

    #[test]
    fn a_bar_is_centred_on_its_position() {
        let line = ttf_parser::LineMetrics {
            position: -100,
            thickness: 50,
        };
        assert_eq!(bar_rows(line, 1.0), (75.0, 125.0));
        assert_eq!(bar_rows(line, 0.1), (8.0, 13.0), "whole units");
    }
}
