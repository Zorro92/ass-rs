//! Tests of the stroker against the outlines that libass makes.

use tiny_skia::{Path, PathBuilder, PathSegment, Point};

use super::border_outlines;

/// Shapes with what `ass_outline_stroke` of libass 0.17.5 makes of them, which
/// together take every branch of it that random shapes do. A shape is a line
/// with the steps of the border across and down and the path; the two lines
/// after it are the outlines.
const CASES: &str = include_str!("tests/libass.txt");

/// The path in `words`: M, L, Q, C and Z with the points they take.
fn path<'a>(mut words: impl Iterator<Item = &'a str>) -> Option<Path> {
    let mut path = PathBuilder::new();
    while let Some(command) = words.next() {
        let mut number = || words.next().and_then(|word| word.parse::<f32>().ok());
        let mut point = || Some((number()?, number()?));
        match command {
            "M" => {
                let (x, y) = point()?;
                path.move_to(x, y);
            }
            "L" => {
                let (x, y) = point()?;
                path.line_to(x, y);
            }
            "Q" => {
                let ((a, b), (x, y)) = (point()?, point()?);
                path.quad_to(a, b, x, y);
            }
            "C" => {
                let ((a, b), (c, d), (x, y)) = (point()?, point()?, point()?);
                path.cubic_to(a, b, c, d, x, y);
            }
            _ => path.close(),
        }
    }
    path.finish()
}

/// `path` in the words that [`path`] reads.
fn words(path: Option<Path>) -> String {
    let mut words = Vec::new();
    let mut push = |command: &str, points: &[Point]| {
        words.push(command.to_owned());
        words.extend(
            points
                .iter()
                .flat_map(|p| [p.x.to_string(), p.y.to_string()]),
        );
    };
    for segment in path.iter().flat_map(Path::segments) {
        match segment {
            PathSegment::MoveTo(to) => push("M", &[to]),
            PathSegment::LineTo(to) => push("L", &[to]),
            PathSegment::QuadTo(a, to) => push("Q", &[a, to]),
            PathSegment::CubicTo(a, b, to) => push("C", &[a, b, to]),
            PathSegment::Close => push("Z", &[]),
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

fn square() -> Path {
    path("M 0 0 L 8 0 L 8 8 L 0 8 Z".split(' ')).expect("square")
}

#[test]
fn the_shape_becomes_larger_by_powers_of_two() {
    let [outer, inner] = border_outlines(&square(), (4, 5), (2, 3));
    let bounds = outer.expect("outer").bounds();
    assert_eq!((bounds.left(), bounds.right()), (-32.0, 160.0));
    assert_eq!((bounds.top(), bounds.bottom()), (-48.0, 304.0));
    let bounds = inner.expect("inner").bounds();
    assert_eq!((bounds.left(), bounds.right()), (0.0, 128.0));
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
