//! Tests of the outlines and sizes of drawings.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use tiny_skia::{PathSegment, Point};

use super::DrawingOutline;
use crate::pipeline::outline::SourceOutline;

fn segments(commands: &str) -> Vec<PathSegment> {
    let outline = outline(commands).expect("an outline");
    let path = outline.path().expect("a path");
    path.segments().collect()
}

fn outline(commands: &str) -> Option<Arc<SourceOutline>> {
    let drawing = DrawingOutline::parse(commands).expect("a drawing");
    drawing.outline
}

/// The place in 64ths of a unit.
fn at(x: f32, y: f32) -> Point {
    Point::from_xy(x * 64.0, y * 64.0)
}

/// Left, top, right and bottom of the room a drawing takes up.
fn room(commands: &str) -> [f32; 4] {
    let bounds = DrawingOutline::parse(commands).expect("a drawing").bounds;
    [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]
}

#[test]
fn every_contour_is_closed() {
    let closes = |commands| {
        let is_close = |segment: &&PathSegment| matches!(segment, PathSegment::Close);
        segments(commands).iter().filter(is_close).count()
    };
    assert_eq!(closes("m 0 0 l 100 0 100 100 0 100"), 1);
    assert_eq!(closes("m 0 0 l 10 0 10 10 m 20 20 l 30 20 30 30"), 2);
    assert_eq!(closes("m 0 0 l 10 0 n 50 50 l 10 10"), 1);
}

#[test]
fn more_places_after_a_move_are_moves() {
    let line = segments("m 0 0 5 5 l 9 5 9 9");
    assert_eq!(line[0], PathSegment::MoveTo(at(5.0, 5.0)));
    assert_eq!(line[1], PathSegment::LineTo(at(9.0, 5.0)));
}

#[test]
fn a_spline_is_a_uniform_b_spline() {
    let spline = segments("m 0 0 s 6 0 12 6 12 12");
    let curve = PathSegment::CubicTo(at(8.0, 2.0), at(10.0, 4.0), at(11.0, 6.0));
    assert_eq!(spline[0], PathSegment::MoveTo(at(6.0, 1.0)));
    assert_eq!(spline[1], curve);
}

#[test]
fn an_open_contour_goes_on_from_its_end() {
    let shape = segments("m 0 0 l 1 1 s 6 0 12 6 12 12 p 12 18");
    assert_eq!(shape[1], PathSegment::LineTo(at(1.0, 1.0)));
    assert!(matches!(shape[2], PathSegment::CubicTo(..)));
    assert!(matches!(shape[3], PathSegment::CubicTo(..)));
    assert_eq!(shape.len(), 5);
}

#[test]
fn a_drawing_without_points_takes_up_a_64th() {
    let side = 1.0 / 64.0;
    for commands in ["", "m", "M 0 0 L 100 0 100 60", "hello"] {
        assert_eq!(room(commands), [0.0, 0.0, side, side], "{commands}");
        assert_eq!(outline(commands), None);
    }
}

#[test]
fn every_point_takes_up_room() {
    assert_eq!(
        room("m 10 10 l 20 10 20 20 m 50 60"),
        [10.0, 10.0, 50.0, 60.0]
    );
    assert_eq!(room("m 0 0 b 0 40 40 40 40 0"), [0.0, 0.0, 40.0, 40.0]);
    assert_eq!(room("m -5 3"), [-5.0, 3.0, -5.0, 3.0]);
}

#[test]
fn places_are_rounded_to_64ths() {
    let line = segments("m 0.01 0.005 l 1e2 .5");
    assert_eq!(line[0], PathSegment::MoveTo(at(1.0 / 64.0, 0.0)));
    assert_eq!(line[1], PathSegment::LineTo(at(100.0, 0.5)));
}

#[test]
fn a_drawing_that_goes_too_far_is_not_drawn() {
    assert!(outline("m 0 0 l 4194303 0 0 9").is_some());
    let too_far = DrawingOutline::parse("m 0 0 l 4194304 0 0 9");
    assert_eq!(too_far, None);
}

#[test]
fn a_tag_without_braces_does_no_harm() {
    let square = "m 0 0 l 100 0 l 100 100 l 0 100";
    let with_tag = DrawingOutline::parse(&format!("{square}\\p0}}"));
    assert_eq!(with_tag, DrawingOutline::parse(square));
}
