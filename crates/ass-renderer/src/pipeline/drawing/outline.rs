//! The outline of a drawing and its size, as libass's `ass_drawing_parse`
//! makes them (see the notice in the parent module).

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use tiny_skia::{PathBuilder, Rect};

use super::tokens::{tokenize, Place, Token, TokenKind};
use crate::pipeline::outline::SourceOutline;

/// The furthest a point can be from the origin, in 64ths of a drawing unit.
/// A drawing that goes further is not drawn at all.
const FURTHEST: i64 = (1 << 28) - 1;

/// What a `\p` drawing or a drawing `\clip` looks like.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingOutline {
    /// The contours in 64ths of a drawing unit, or `None` when nothing is
    /// drawn.
    pub outline: Option<Arc<SourceOutline>>,
    /// The room the drawing takes up in its line, in drawing units: all of its
    /// points count, drawn or not. A drawing without points is a 64th of a unit
    /// wide and high.
    pub bounds: Rect,
}

impl Default for DrawingOutline {
    fn default() -> Self {
        Self {
            outline: None,
            bounds: Rect::from_xywh(0.0, 0.0, 0.0, 0.0).expect("an empty rectangle is valid"),
        }
    }
}

impl DrawingOutline {
    /// Read a drawing's `commands`. Whatever libass cannot read is left out.
    #[must_use]
    pub fn parse(commands: &str) -> Self {
        let tokens = tokenize(commands);
        let mut contours = Contours::default();
        if contours.add_all(&tokens).is_none() {
            return Self::default();
        }
        bounds(&tokens).map_or_else(Self::default, |bounds| Self {
            outline: contours.finish(),
            bounds,
        })
    }
}

/// The smallest rectangle around the points. Without any, libass takes the
/// largest number from the smallest one, which overflows to a size of 1.
fn bounds(tokens: &[Token]) -> Option<Rect> {
    let sides = |axis: fn(&Token) -> i32| {
        let places = tokens.iter().map(axis);
        let ends = (places.clone().min(), places.max());
        (ends.0.unwrap_or(0).into(), ends.1.unwrap_or(1).into())
    };
    let (left, right) = sides(|token| token.place.0);
    let (top, bottom) = sides(|token| token.place.1);
    Rect::from_ltrb(units(left), units(top), units(right), units(bottom))
}

/// 64ths of a drawing unit as units.
fn units(length: i64) -> f32 {
    length as f32 / 64.0
}

/// The contours drawn so far.
#[derive(Default)]
struct Contours {
    builder: PathBuilder,
    /// Where the next contour starts.
    pen: Place,
    /// Whether a contour is open.
    is_open: bool,
}

impl Contours {
    /// Draw all points, or return `None` when one is too far away.
    fn add_all(&mut self, tokens: &[Token]) -> Option<()> {
        let mut index = 0;
        while let Some(token) = tokens.get(index) {
            let mut used = 1;
            match token.kind {
                TokenKind::Move => {
                    self.close();
                    self.pen = token.place;
                }
                TokenKind::MoveOpen => self.pen = token.place,
                TokenKind::Line => {
                    self.open(self.pen)?;
                    let (x, y) = place(token.place)?;
                    self.builder.line_to(x, y);
                }
                TokenKind::Curve => {
                    self.add_curve(four(tokens, index.checked_sub(1)?)?)?;
                    used = 3;
                }
                TokenKind::Spline => {
                    self.add_curve(spline_curve(four(tokens, index.checked_sub(1)?)?))?;
                    used = 3;
                }
                TokenKind::SplineOn => {
                    self.add_curve(spline_curve(four(tokens, index.checked_sub(3)?)?))?;
                }
            }
            index += used;
        }
        self.close();
        Some(())
    }

    /// Start a contour at `start` unless one is open.
    fn open(&mut self, start: Place) -> Option<()> {
        if !self.is_open {
            let (x, y) = place(start)?;
            self.builder.move_to(x, y);
            self.is_open = true;
        }
        Some(())
    }

    fn close(&mut self) {
        if self.is_open {
            self.builder.close();
            self.is_open = false;
        }
    }

    /// Draw a curve. It starts where the open contour ends, not at its own
    /// start, if there is one.
    fn add_curve(&mut self, [start, a, b, end]: [Place; 4]) -> Option<()> {
        self.open(start)?;
        let ((ax, ay), (bx, by), (x, y)) = (place(a)?, place(b)?, place(end)?);
        self.builder.cubic_to(ax, ay, bx, by, x, y);
        Some(())
    }

    fn finish(self) -> Option<Arc<SourceOutline>> {
        SourceOutline::new(&self.builder.finish()?).map(Arc::new)
    }
}

/// A place in 64ths of a drawing unit, unless it is too far away.
fn place((x, y): Place) -> Option<(f32, f32)> {
    let (x, y) = (i64::from(x), i64::from(y));
    (x.abs().max(y.abs()) <= FURTHEST).then_some((x as f32, y as f32))
}

/// The places of the four points from `start` on.
fn four(tokens: &[Token], start: usize) -> Option<[Place; 4]> {
    let points = tokens.get(start..start + 4)?;
    Some([0, 1, 2, 3].map(|index| points[index].place))
}

/// The Bézier curve of the piece of a uniform cubic B-spline that these four
/// points give, with libass's rounding.
fn spline_curve(points: [Place; 4]) -> [Place; 4] {
    let x = spline_axis(points.map(|(x, _)| x));
    let y = spline_axis(points.map(|(_, y)| y));
    [0, 1, 2, 3].map(|index| (x[index], y[index]))
}

fn spline_axis(points: [i32; 4]) -> [i32; 4] {
    let [p0, p1, p2, p3] = points.map(i64::from);
    let (before, along, after) = ((p1 - p0) / 3, (p2 - p1) / 3, (p3 - p2) / 3);
    [
        p1 + ((along - before) >> 1),
        p1 + along,
        p2 - along,
        p2 + ((after - along) >> 1),
    ]
    .map(|place| place as i32)
}
