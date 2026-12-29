//! Drawing commands as a list of points, read the way libass's
//! `drawing_tokenize` reads them (see the notice in the parent module).
//!
//! Everything that is no command is skipped, an incomplete point ends its
//! command, and nothing before the first `m` counts. There are no errors: what
//! can be read is drawn.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use crate::utils::take_float;

/// A place in 64ths of a drawing unit.
pub(super) type Place = (i32, i32);

/// What a point is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenKind {
    /// `m`: close the contour and start another here.
    Move,
    /// `n`: start the next contour here.
    MoveOpen,
    /// `l`: a line to here.
    Line,
    /// `b`: one of the three points of a curve from the point before them.
    Curve,
    /// `s`: one of the first three points of a B-spline that also uses the
    /// point before them.
    Spline,
    /// `s`, `p` or `c`: a B-spline goes on with this point and the three
    /// before it.
    SplineOn,
}

/// A point of a drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) kind: TokenKind,
    pub(super) place: Place,
}

/// The points of the drawing `commands`; none for a drawing that starts with
/// `n`, which VSFilter does not draw either.
pub(super) fn tokenize(commands: &str) -> Vec<Token> {
    let mut reader = Reader {
        rest: commands,
        tokens: Vec::new(),
    };
    let mut move_seen = false;
    let mut spline_start = None;
    while let Some(command) = reader.next_char() {
        let count = reader.tokens.len();
        match command {
            'm' => {
                move_seen = true;
                reader.read_points(TokenKind::Move, 1);
            }
            'n' => {
                reader.read_points(TokenKind::MoveOpen, 1);
                if !move_seen && count == 0 && !reader.tokens.is_empty() {
                    return Vec::new();
                }
            }
            'l' if count > 0 => reader.read_points(TokenKind::Line, 1),
            'b' if count > 0 => reader.read_points(TokenKind::Curve, 3),
            's' if count > 0 => {
                let is_spline = reader.read_group(TokenKind::Spline, 3);
                spline_start = is_spline.then_some(count - 1);
                if is_spline {
                    reader.read_points(TokenKind::SplineOn, 1);
                }
            }
            'p' if count >= 3 => reader.read_points(TokenKind::SplineOn, 1),
            'c' => {
                if let Some(start) = spline_start.take() {
                    reader.repeat(start..start + 3);
                }
            }
            _ => {}
        }
    }
    reader.tokens
}

struct Reader<'a> {
    rest: &'a str,
    tokens: Vec<Token>,
}

impl Reader<'_> {
    fn next_char(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let next = chars.next();
        self.rest = chars.as_str();
        next
    }

    fn number(&mut self) -> Option<i32> {
        let (value, rest) = take_float(self.rest)?;
        self.rest = rest;
        Some((value * 64.0).round_ties_even() as i64 as i32)
    }

    /// Read `count` points of one `kind`, or none if there are fewer.
    fn read_group(&mut self, kind: TokenKind, count: usize) -> bool {
        let before = self.tokens.len();
        for _ in 0..count {
            let (Some(x), Some(y)) = (self.number(), self.number()) else {
                self.tokens.truncate(before);
                return false;
            };
            let place = (x, y);
            self.tokens.push(Token { kind, place });
        }
        true
    }

    /// Read points of one `kind`, in groups of `count`, as long as there are
    /// any.
    fn read_points(&mut self, kind: TokenKind, count: usize) {
        while self.read_group(kind, count) {}
    }

    /// Go on with a B-spline through the points in `range` again.
    fn repeat(&mut self, range: core::ops::Range<usize>) {
        for index in range {
            self.tokens.push(Token {
                kind: TokenKind::SplineOn,
                place: self.tokens[index].place,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{tokenize, TokenKind};
    use TokenKind::{Curve, Line, Move, MoveOpen, Spline, SplineOn};

    /// The kinds of the points of `commands` and their x in whole units.
    fn read(commands: &str) -> Vec<(TokenKind, i32)> {
        let tokens = tokenize(commands);
        let points = tokens.iter().map(|token| (token.kind, token.place.0 / 64));
        points.collect()
    }

    #[test]
    fn what_can_be_read_is_kept() {
        let square = [(Move, 0), (Line, 9), (Line, 8)];
        assert_eq!(read("m 0 0 l 9 0 8 9"), square);
        assert_eq!(read("m0 0l9 0 8 9 7"), square, "half a point");
        assert_eq!(read("m 0 0 l 9 0 8 9 b 1 1 2 2"), square, "half a curve");
        assert_eq!(read(r"x m 0 0 \l 9 0 L 8 9 l 8 9 z 5"), square);
        assert_eq!(read("m 0 0 l 9 0 x 7 7 l 8 9"), square);
    }

    #[test]
    fn nothing_counts_before_the_first_place() {
        assert_eq!(
            read("l 1 1 b 1 1 2 2 3 3 m 5 0 6 0"),
            [(Move, 5), (Move, 6)]
        );
        assert_eq!(read("n 1 1 m 5 0 l 6 0"), []);
        assert_eq!(read("n x m 5 0"), [(Move, 5)]);
        assert_eq!(read("m x n 5 0"), [(MoveOpen, 5)]);
        assert_eq!(read("hello"), []);
    }

    #[test]
    fn splines_need_three_points_and_close_with_their_first() {
        let spline = [(Move, 1), (Spline, 2), (Spline, 3), (Spline, 4)];
        assert_eq!(read("m 1 0 s 2 0 3 0 4 0"), spline);
        assert_eq!(read("m 1 0 s 2 0 3 0 c"), [(Move, 1)]);
        let more = [(SplineOn, 5), (SplineOn, 1), (SplineOn, 2), (SplineOn, 3)];
        let closed = [&spline[..], &more].concat();
        assert_eq!(read("m 1 0 s 2 0 3 0 4 0 5 0 c c"), closed);
        assert_eq!(read("m 1 0 s 2 0 3 0 4 0 p 5 0 c"), closed);
    }

    #[test]
    fn a_spline_goes_on_after_three_points() {
        assert_eq!(read("m 1 0 l 2 0 p 3 0"), [(Move, 1), (Line, 2)]);
        let long = [(Move, 1), (Line, 2), (Line, 3), (SplineOn, 4)];
        assert_eq!(read("m 1 0 l 2 0 3 0 p 4 0"), long);
        assert_eq!(read("m 1 0 b 2 0 3 0 4 0").len(), 4);
        assert_eq!(read("m 1 0 b 2 0 3 0 4 0")[3], (Curve, 4));
    }
}
