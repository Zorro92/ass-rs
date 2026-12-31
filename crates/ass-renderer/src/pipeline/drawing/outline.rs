//! The outline of a drawing and its size, as libass's `ass_drawing_parse`
//! makes them (see the notice in the parent module).

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use tiny_skia::Rect;

use super::tokens::{tokenize, Place, Token, TokenKind};
use crate::backends::whole_path::{WholePath, MAX_PLACE};
use crate::pipeline::outline::SourceOutline;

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

impl DrawingOutline {
    /// The memory that the outline takes, in bytes.
    pub(crate) fn size(&self) -> usize {
        let points = |outline: &Arc<SourceOutline>| outline.whole().size();
        size_of::<Self>() + self.outline.as_ref().map_or(0, points)
    }

    /// Read a drawing's `commands`. Whatever libass cannot read is left out.
    /// `None` when a point is too far away: the drawing then takes up no room.
    #[must_use]
    pub fn parse(commands: &str) -> Option<Self> {
        let tokens = tokenize(commands);
        let mut contours = Contours::default();
        contours.add_all(&tokens)?;
        Some(Self {
            outline: contours.finish(),
            bounds: bounds(&tokens)?,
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
    done: WholePath,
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
                    self.done.line_to(near(token.place)?);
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
            self.done.move_to(near(start)?);
            self.is_open = true;
        }
        Some(())
    }

    fn close(&mut self) {
        if self.is_open {
            self.done.close();
            self.is_open = false;
        }
    }

    /// Draw a curve. It starts where the open contour ends, not at its own
    /// start, if there is one.
    fn add_curve(&mut self, [start, a, b, end]: [Place; 4]) -> Option<()> {
        self.open(start)?;
        self.done.cubic_to(near(a)?, near(b)?, near(end)?);
        Some(())
    }

    fn finish(self) -> Option<Arc<SourceOutline>> {
        SourceOutline::of(self.done).map(Arc::new)
    }
}

/// A place in 64ths of a drawing unit, unless it is too far away. A drawing
/// that goes further is not drawn at all.
fn near((x, y): Place) -> Option<Place> {
    let furthest = x.unsigned_abs().max(y.unsigned_abs());
    (furthest <= MAX_PLACE.unsigned_abs()).then_some((x, y))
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
