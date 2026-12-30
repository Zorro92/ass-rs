//! Tests of the steps that a glyph's size and shape change in.

use tiny_skia::{Path, PathBuilder, Rect};

use super::{power_above, Extent, GlyphMap, Matrix};

/// The scale of an outline with 64 units to a pixel.
const PIXEL: f64 = 1.0 / 64.0;

fn size(scale: f64) -> Matrix {
    Matrix::scale((scale, scale), (0.0, 0.0))
}

fn rect(width: f32, height: f32) -> Path {
    let rect = Rect::from_xywh(0.0, 0.0, width, height).expect("rect");
    PathBuilder::from_rect(rect)
}

/// What `matrix` makes of `path`, from its middle.
fn drawn(matrix: Matrix, path: &Path) -> Option<Path> {
    let extent = Extent::of([path])?;
    let steps = GlyphMap::new(&matrix, extent)?.steps()?;
    steps.projection(extent).outline(path, (0, 0))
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
    let at_56 = size(56.0 / 256.0 * PIXEL);
    let [left, _, right, _] = edges(at_56, (1289.0, 10627.0)).expect("edges");
    assert_eq!((left, right), (-138.0 / 64.0, 138.0 / 64.0));
    let exact = edges(size(PIXEL), (640.0, 512.0)).expect("edges");
    assert_eq!(exact, [-5.0, -4.0, 5.0, 4.0]);
}

#[test]
fn a_half_goes_to_the_even_step() {
    let [left, ..] = edges(size(PIXEL), (520.0, 512.0)).expect("edges");
    assert_eq!(left, -257.0 / 64.0, "40.5 steps become 40");
}

#[test]
fn only_glyphs_of_some_size_in_front_of_the_camera_are_drawn() {
    let right = |scale| Some(edges(size(scale * PIXEL), (640.0, 640.0))?[2]);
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
    let steep = Matrix([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-0.2, 0.0, 3.0]]);
    let steep = size(PIXEL).then(&steep);
    let [left, _, right, _] = edges(steep, (1280.0, 640.0)).expect("edges");
    assert!(left < 0.0 && right > 10.0, "{left} to {right}");
    assert!(right.is_finite());
}

#[test]
fn a_tilted_glyph_is_close_to_where_it_belongs() {
    let tilt = Matrix([[0.9, 0.1, 0.0], [-0.1, 1.1, 0.0], [0.002, -0.001, 1.0]]);
    let tilt = size(PIXEL).then(&tilt);
    let path = rect(2560.0, 1920.0);
    let map = GlyphMap::new(&tilt, Extent::of([&path]).expect("box")).expect("map");
    let drawn = drawn(tilt, &path).expect("outline");
    let (x, y) = map.centre();
    for (point, seen) in path.points().iter().zip(drawn.points()) {
        let (want_x, want_y) = tilt.point((f64::from(point.x), f64::from(point.y)));
        let off = (f64::from(seen.x) + x - want_x).abs() + (f64::from(seen.y) + y - want_y).abs();
        assert!(off < 0.25, "{point:?} is {off} off");
    }
}

#[test]
fn borders_grow_in_steps_that_suit_the_size() {
    let powers = |scale: f64| {
        let map = Matrix::scale((scale * PIXEL, PIXEL / 8.0), (0.0, 0.0));
        let extent = Extent::of([&rect(640.0, 640.0)]).expect("box");
        let map = GlyphMap::new(&map, extent).expect("map");
        map.border_powers((128.0, 128.0))
    };
    assert_eq!(powers(1.0), (2, -1));
    assert_eq!(powers(0.99), (1, -1));
    assert_eq!(powers(4.0), (4, -1));
}

#[test]
fn the_power_of_two_is_above_the_value() {
    let powers = [0.0, 0.3, 0.5, 1.0, 1.9, 2.0, 100.0].map(power_above);
    assert_eq!(powers, [0, -1, 0, 1, 1, 2, 7]);
}
