//! Tests of the stroker against the outlines that libass makes.

use super::border_outlines;
use crate::backends::whole_path::{Part, Place, WholePath};

/// Shapes with what `ass_outline_stroke` of libass 0.17.5 makes of them, which
/// together take every branch of it that random shapes do. A shape is a line
/// with the steps of the border across and down and the path; the two lines
/// after it are the outlines.
const CASES: &str = include_str!("tests/libass.txt");

/// The path in `words`: M, L, Q, C and Z with the points they take.
fn path<'a>(mut words: impl Iterator<Item = &'a str>) -> Option<WholePath> {
    let mut path = WholePath::default();
    while let Some(command) = words.next() {
        let mut number = || words.next().and_then(|word| word.parse::<i32>().ok());
        let mut point = || Some((number()?, number()?));
        match command {
            "M" => path.move_to(point()?),
            "L" => path.line_to(point()?),
            "Q" => path.quad_to(point()?, point()?),
            "C" => path.cubic_to(point()?, point()?, point()?),
            _ => path.close(),
        }
    }
    Some(path)
}

/// `path` in the words that [`path`] reads.
fn words(path: Option<WholePath>) -> String {
    let mut words = Vec::new();
    let mut push = |command: &str, points: &[Place]| {
        words.push(command.to_owned());
        words.extend(points.iter().map(|(x, y)| format!("{x} {y}")));
    };
    for part in path.iter().flat_map(WholePath::parts) {
        match part {
            Part::MoveTo(to) => push("M", &[to]),
            Part::LineTo(to) => push("L", &[to]),
            Part::QuadTo(a, to) => push("Q", &[a, to]),
            Part::CubicTo(a, b, to) => push("C", &[a, b, to]),
            Part::Close => push("Z", &[]),
        }
    }
    words.join(" ")
}

#[test]
fn borders_have_the_outlines_of_libass() {
    let mut lines = CASES.lines();
    let mut count = 0;
    while let Some(shape) = lines.next() {
        let mut rest = shape.split(' ');
        let mut steps = || rest.next().and_then(|word| word.parse().ok());
        let steps = (steps().expect("across"), steps().expect("down"));
        let path = path(rest).expect("path");
        let sides = border_outlines(&path, (0, 0), steps).map(words);
        let expected = [lines.next(), lines.next()].map(Option::unwrap_or_default);
        assert_eq!(sides, expected, "{shape}");
        lines.next();
        count += 1;
    }
    assert_eq!(count, 22);
}

fn square() -> WholePath {
    path("M 0 0 L 8 0 L 8 8 L 0 8 Z".split(' ')).expect("square")
}

#[test]
fn the_shape_becomes_larger_by_powers_of_two() {
    let [outer, inner] = border_outlines(&square(), (4, 5), (2, 3));
    let bounds = outer.expect("outer").bounds();
    assert_eq!(bounds, Some([-32, -48, 160, 304]));
    let [left, _, right, _] = inner.expect("inner").bounds().expect("bounds");
    assert_eq!((left, right), (0, 128));
}

#[test]
fn a_shape_too_large_for_whole_numbers_has_no_border() {
    let is_drawn = |power: i32| {
        let [outer, _] = border_outlines(&square(), (power, power), (4, 4));
        outer.is_some()
    };
    assert!(is_drawn(24));
    assert!(!is_drawn(25));
}

/// Numbers above 2^24 are only whole in `f32` if they are even.
#[test]
fn far_points_are_at_every_whole_number() {
    let slope = path("M 0 0 L 9 0 L 7 5 Z".split(' ')).expect("slope");
    let [outer, _] = border_outlines(&slope, (21, 21), (3, 3));
    let outer = outer.expect("outer");
    let is_odd = |(x, _): &Place| *x > 1 << 24 && x % 2 != 0;
    assert!(outer.points().iter().any(is_odd), "{outer:?}");
}
