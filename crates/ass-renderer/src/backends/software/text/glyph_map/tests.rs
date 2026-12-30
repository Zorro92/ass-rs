//! Tests of the steps that a glyph's size and shape change in.

use tiny_skia::{Path, PathBuilder, Rect};

use super::{power_above, whole_steps, Extent, GlyphMap, Matrix};

/// The map of an outline that is drawn `scale` times as large.
fn size(scale: f64) -> Matrix {
    Matrix([[scale, 0.0, 0.0], [0.0, scale, 0.0], [0.0, 0.0, 1.0]])
}

fn rect(width: f32, height: f32) -> Path {
    let rect = Rect::from_xywh(0.0, 0.0, width, height).expect("rect");
    PathBuilder::from_rect(rect)
}

/// What `matrix` makes of `path`, from its middle.
fn drawn(matrix: Matrix, path: &Path) -> Option<Path> {
    let extent = Extent::of([path])?;
    let steps = GlyphMap::new(&matrix, extent)?.steps()?;
    steps.projection(extent, (0, 0)).outline(path)
}

/// The edges of what `matrix` makes of a rectangle, from its middle.
fn edges(matrix: Matrix, (width, height): (f32, f32)) -> Option<[f32; 4]> {
    let path = rect(width, height);
    let bounds = drawn(matrix, &path)?.bounds();
    Some([bounds.left(), bounds.top(), bounds.right(), bounds.bottom()])
}

/// The stem of Liberation Sans's "i" at `\fs56`: its box is 19.37 steps
/// from the middle with the unit, which become 19.
#[test]
fn edges_are_at_whole_steps_of_the_box() {
    let at_56 = size(56.0 / 256.0);
    let [left, _, right, _] = edges(at_56, (1289.0, 10627.0)).expect("edges");
    assert_eq!((left, right), (-138.0 / 64.0, 138.0 / 64.0));
    let exact = edges(size(1.0), (640.0, 512.0)).expect("edges");
    assert_eq!(exact, [-5.0, -4.0, 5.0, 4.0]);
}

#[test]
fn a_half_goes_to_the_even_step() {
    let [left, ..] = edges(size(1.0), (520.0, 512.0)).expect("edges");
    assert_eq!(left, -257.0 / 64.0, "40.5 steps become 40");
}

#[test]
fn only_glyphs_of_some_size_in_front_of_the_camera_are_drawn() {
    let right = |scale| Some(edges(size(scale), (640.0, 640.0))?[2]);
    assert!(
        right(0.0105) > Some(0.0) && right(0.0103) == Some(0.0),
        "half a step"
    );
    assert!(
        right(20_833.0).is_some() && right(20_834.0).is_none(),
        "125,000 pixels"
    );
    let behind = Matrix([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]);
    assert!(edges(behind, (640.0, 640.0)).is_none());
}

/// The right end is behind the camera, where an edge counts as 16 times
/// closer than the middle.
#[test]
fn what_is_close_to_the_camera_is_cut_off() {
    let steep = Matrix([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-0.2 / 64.0, 0.0, 3.0]]);
    let [left, _, right, _] = edges(steep, (1280.0, 640.0)).expect("edges");
    assert!(left < 0.0 && right > 10.0, "{left} to {right}");
    assert!(right.is_finite());
}

#[test]
fn a_tilted_glyph_is_close_to_where_it_belongs() {
    let tilt = Matrix([[0.9, 0.1, 0.0], [-0.1, 1.1, 0.0], [3e-5, -2e-5, 1.0]]);
    let path = rect(2560.0, 1920.0);
    let map = GlyphMap::new(&tilt, Extent::of([&path]).expect("box")).expect("map");
    let drawn = drawn(tilt, &path).expect("outline");
    let middle = tilt.apply((1280.0, 960.0));
    let place = map.place((0.0, 0.0)).expect("place");
    let rest = map.rest(place);
    assert!((f64::from(place.0) + rest.0 - middle[0] / middle[2] / 8.0).abs() < 1e-9);
    for (point, seen) in path.points().iter().zip(drawn.points()) {
        let [x, y, depth] = tilt.apply((f64::from(point.x), f64::from(point.y)));
        let want = (
            x / depth - middle[0] / middle[2],
            y / depth - middle[1] / middle[2],
        );
        let off = (
            f64::from(seen.x) * 64.0 - want.0,
            f64::from(seen.y) * 64.0 - want.1,
        );
        assert!(off.0.abs() + off.1.abs() < 16.0, "{point:?} is {off:?} off");
    }
}

#[test]
fn a_glyph_is_placed_from_the_one_that_was_moved_first() {
    let at = |x: f64| {
        let matrix = Matrix([[1.0, 0.0, x], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        GlyphMap::new(&matrix, Extent::default()).expect("map")
    };
    let first = at(83.0);
    let place = first.place((0.0, 0.0)).expect("place");
    assert_eq!((place, first.rest(place)), ((10, 0), (0.375, 0.0)));
    assert_eq!(at(87.0).place((0.0, 0.0)), Some((11, 0)));
    assert_eq!(at(87.0).place(first.rest(place)), Some((10, 0)));
}

#[test]
fn halves_go_to_the_even_step_and_large_numbers_nowhere() {
    let steps = [0.5, 1.5, -80.5, 999_999.4, 1_000_000.0, f64::NAN];
    let expected = [Some(0), Some(2), Some(-80), Some(999_999), None, None];
    assert_eq!(steps.map(whole_steps), expected);
}

#[test]
fn borders_grow_in_steps_that_suit_the_size() {
    let steps = |scale: f64, width: f64| {
        let map = Matrix([[scale, 0.0, 0.0], [0.0, 0.125, 0.0], [0.0, 0.0, 1.0]]);
        let extent = Extent::of([&rect(640.0, 640.0)]).expect("box");
        let map = GlyphMap::new(&map, extent).expect("map");
        map.border_steps((width, width))
    };
    assert_eq!(steps(1.0, 128.0), Some(((2, -1), (32, 4))));
    assert_eq!(steps(0.99, 128.0), Some(((1, -1), (16, 4))));
    assert_eq!(steps(4.0, 128.0), Some(((4, -1), (128, 4))));
    assert_eq!(steps(1.0, 1.9), Some(((2, -1), (0, 0))));
    assert_eq!(steps(1.0, 1e8), None);
}

#[test]
fn the_power_of_two_is_above_the_value() {
    let powers = [0.0, 0.3, 0.5, 1.0, 1.9, 2.0, 100.0].map(power_above);
    assert_eq!(powers, [0, -1, 0, 1, 1, 2, 7]);
}
