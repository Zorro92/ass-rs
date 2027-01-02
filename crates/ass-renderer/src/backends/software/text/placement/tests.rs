//! Tests of the places and shapes of a run's glyphs on the screen.

use std::sync::Arc;

use tiny_skia::{PathBuilder, Point, Rect};

use super::{GlyphMasks, GlyphShape, Placement, RunGlyph};
use crate::backends::software::text::effects::RunEffects;
use crate::backends::software::text::run_projection::RunProjection;
use crate::pipeline::outline::{GlyphPlace, PlacedOutline, SourceOutline};
use crate::pipeline::{RunView, TextEffect};

/// The outline `[left, top, right, bottom]` in 64ths of a pixel, `x` pixels
/// from the start of its run.
fn outlined([left, top, right, bottom]: [f32; 4], x: f32) -> PlacedOutline {
    let rect = Rect::from_ltrb(left, top, right, bottom).expect("rect");
    let outline = SourceOutline::new(&PathBuilder::from_rect(rect)).expect("outline");
    PlacedOutline {
        outline: Some(Arc::new(outline)),
        place: GlyphPlace {
            scale: (1.0 / 64.0, 1.0 / 64.0),
            pen: Point::from_xy(x, 0.0),
            ..GlyphPlace::default()
        },
    }
}

/// A box, 10 by 8 pixels, with its left end `x` pixels from the start of its
/// run.
fn glyph(x: f32) -> RunGlyph {
    RunGlyph {
        glyph: outlined([0.0, -512.0, 640.0, 0.0], x),
        backdrop: None,
        cluster: 0,
        starts_sweep: true,
    }
}

/// A space with a box behind it that is as large as a [`glyph`].
fn boxed_space(x: f32) -> RunGlyph {
    let mut space = glyph(x);
    space.backdrop = Some(space.glyph.clone());
    space.glyph.outline = None;
    space
}

/// The way to `anchor` that its event is turned about `(50, 50)`.
fn view(anchor: (f64, f64)) -> RunView {
    RunView {
        origin: anchor,
        pen: (0.0, 0.0),
        from_centre: (anchor.0 - 50.0, anchor.1 - 50.0),
        camera: 300.0,
    }
}

fn placed(effects: &[TextEffect], view: &RunView, glyphs: &[RunGlyph]) -> Option<Placement> {
    let run = RunEffects::with(effects);
    let projection = RunProjection::new(view, 1.0, &run);
    let width = run.border.map(|(_, x, y)| (x, y));
    let mut placement = Placement::default();
    placement.place(glyphs, &projection, width, &mut GlyphMasks::default())?;
    Some(placement)
}

/// The placement of these `glyphs` from `(x, 30)` on.
fn from(x: f64, glyphs: &[RunGlyph]) -> Placement {
    placed(&[], &view((x, 30.0)), glyphs).expect("a glyph that is drawn")
}

fn turned(x: f64, z: f64) -> TextEffect {
    TextEffect::Rotation { x, y: 0.0, z }
}

fn border(width: f64) -> TextEffect {
    TextEffect::Outline {
        color: [255; 4],
        width_x: width,
        width_y: width,
    }
}

/// The left and top edges of a shape from the pixel of its placement.
fn edges(shape: Option<&GlyphShape>) -> (f32, f32) {
    let shape = shape.expect("a shape");
    let [left, top, ..] = shape.bounds().expect("outline");
    let (x, y) = shape.pixel;
    (x as f32 + left as f32 / 64.0, y as f32 + top as f32 / 64.0)
}

/// The left and top edges of the fills on the screen.
fn corners(placement: &Placement) -> Vec<(f32, f32)> {
    let (x, y) = placement.pixel;
    let corner = |(left, top): (f32, f32)| (x as f32 + left, y as f32 + top);
    let shapes = placement.shapes.iter();
    let fills = shapes.map(|shapes| corner(edges(shapes.fill.as_ref())));
    fills.collect()
}

/// The middle moves on by an eighth once the anchor is at five 64ths, as four
/// are half an eighth and go to the even one.
#[test]
fn the_anchor_counts_in_64ths() {
    let left = |x| corners(&from(x, &[glyph(0.0)]))[0].0;
    assert_eq!(
        [0.054, 0.057, 0.0702, 0.0704].map(left),
        [0.0, 0.0, 0.0, 0.125]
    );
}

#[test]
fn glyphs_are_whole_eighths_from_the_first() {
    let here = from(20.05, &[glyph(0.0), glyph(12.0), glyph(12.1)]);
    assert_eq!(corners(&here), [(20.0, 22.0), (32.0, 22.0), (32.125, 22.0)]);
}

/// The run is turned about a place on its right so far that its start is behind
/// the camera.
#[test]
fn a_glyph_behind_the_camera_does_not_line_up_the_run() {
    let away = TextEffect::Rotation {
        x: 0.0,
        y: 80.0,
        z: 0.0,
    };
    let view = RunView {
        origin: (0.0, 30.0),
        from_centre: (-400.0, 0.0),
        camera: 300.0,
        ..RunView::default()
    };
    let key = |glyphs: &[RunGlyph]| {
        let placement = placed(std::slice::from_ref(&away), &view, glyphs)?;
        let shapes: Vec<_> = placement
            .shapes
            .iter()
            .map(super::GlyphShapes::key)
            .collect();
        Some((placement.pixel, shapes))
    };
    let (behind, shown) = (glyph(0.0), glyph(390.3));
    assert!(key(std::slice::from_ref(&behind)).is_none());
    assert!(key(std::slice::from_ref(&shown)).is_some());
    assert!(key(&[behind, shown.clone()]) == key(&[shown]));
}

/// A space draws nothing, so it lines up the run only if it has a box.
#[test]
fn a_space_lines_up_the_run_with_its_box() {
    let space = |x| RunGlyph {
        backdrop: None,
        ..boxed_space(x)
    };
    let lefts = |first: RunGlyph| {
        let here = from(20.0, &[first, glyph(3.05)]);
        let last = here.shapes.last().expect("the glyph");
        (
            here.shapes.len(),
            here.pixel.0 as f32 + edges(last.fill.as_ref()).0,
        )
    };
    assert_eq!(lefts(space(0.0)), (1, 23.0));
    assert_eq!(lefts(space(0.04)), (1, 23.0));
    assert_eq!(lefts(boxed_space(0.0)), (2, 23.0));
    assert_eq!(lefts(boxed_space(0.04)), (2, 23.125 - 0.125));
}

#[test]
fn a_flat_run_has_the_same_shape_wherever_it_is() {
    let glyphs = [glyph(0.0), glyph(12.1)];
    let key = |effect: &TextEffect, x: f64| {
        let effect = std::slice::from_ref(effect);
        let placement = placed(effect, &view((x, 30.0)), &glyphs).expect("glyphs");
        let shapes: Vec<_> = placement
            .shapes
            .iter()
            .map(super::GlyphShapes::key)
            .collect();
        (shapes, placement.pixel)
    };
    for degrees in [0.0, 90.0, 180.0] {
        let flat = turned(0.0, degrees);
        let ((here, (x, y)), (there, (far_x, far_y))) = (key(&flat, 20.0), key(&flat, 520.0));
        let (sin, cos) = degrees.to_radians().sin_cos();
        assert!(here == there, "the shapes at {degrees}");
        assert_eq!(f64::from(far_x - x), (500.0 * cos).round());
        assert_eq!(f64::from(far_y - y), (-500.0 * sin).round());
    }
    let tilted = turned(40.0, 0.0);
    let is_same = key(&tilted, 20.0).0 == key(&tilted, 520.0).0;
    assert!(!is_same, "seen from another side");
}

#[test]
fn a_run_far_outside_is_not_placed() {
    let is_placed = |x: f64| placed(&[], &view((x, 30.0)), &[glyph(0.0)]).is_some();
    assert!(is_placed(124_990.0));
    assert!(!is_placed(125_000.0));
    assert!(!is_placed(f64::MIN));
}

#[test]
fn borders_grow_in_steps() {
    let left = |width: f64| {
        let here = placed(&[border(width)], &view((20.0, 30.0)), &[glyph(0.0)]);
        edges(here.expect("a glyph").shapes[0].border.as_ref()).0
    };
    let fill = edges(from(20.0, &[glyph(0.0)]).shapes[0].fill.as_ref()).0;
    assert_eq!(left(0.01), fill, "the glyph itself");
    assert_eq!(fill - left(2.25), 2.25);
    assert_eq!(left(2.25), left(2.27), "a sixteenth of a pixel is a step");
    assert_eq!(fill - left(2.5), 2.5);
}
