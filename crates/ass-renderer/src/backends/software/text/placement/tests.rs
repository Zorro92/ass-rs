//! Tests of the places of glyphs on the screen.

use std::sync::Arc;

use tiny_skia::{PathBuilder, Point, Rect};

use super::{nearest_eighth, FirstGlyph, GlyphShape, Placement};
use crate::backends::software::text::effects::RunEffects;
use crate::pipeline::outline::{GlyphPlace, PlacedOutline, SourceOutline};
use crate::pipeline::shaping::ShapedText;
use crate::pipeline::TextEffect;

/// A box, 10 by 8 pixels, with its left end `x` pixels from the anchor.
fn glyph(x: f32) -> PlacedOutline {
    let rect = Rect::from_xywh(0.0, -512.0, 640.0, 512.0).expect("rect");
    let outline = SourceOutline::new(&PathBuilder::from_rect(rect)).expect("outline");
    PlacedOutline {
        outline: Arc::new(outline),
        place: GlyphPlace {
            scale: (1.0 / 64.0, 1.0 / 64.0),
            offset: (0.0, 0.0),
            pen: Point::from_xy(x, 0.0),
            ascent: 0.0,
        },
    }
}

fn placement(effects: &[TextEffect], anchor: (f64, f64)) -> Placement {
    let shaped = ShapedText {
        glyphs: Vec::new(),
        width: 30.0,
        height: 10.0,
        baseline: 8.0,
        font_size: 10.0,
        ascent: 8.0,
        descent: -2.0,
        ink_min: 0.0,
        ink_max: 30.0,
    };
    let run = RunEffects::with(effects);
    let first = glyph(0.0);
    let first = FirstGlyph::new(first.place, Some(&first.outline));
    Placement::new(&run, &shaped, anchor, 1.0, Some(first))
}

fn turned(x: f32, z: f32) -> TextEffect {
    TextEffect::Rotation {
        x,
        y: 0.0,
        z,
        origin: Some((50.0, 50.0)),
        camera: 300.0,
    }
}

/// The left and top edges of a shape from the pixel of its placement.
fn edges(shape: &GlyphShape) -> (f32, f32) {
    let bounds = shape.drawn().next().expect("outline").bounds();
    let (x, y) = shape.pixel;
    (x as f32 + bounds.left(), y as f32 + bounds.top())
}

/// The left and top edges of a glyph on the screen.
fn corner(placement: &Placement, glyph: &PlacedOutline) -> (f32, f32) {
    let shapes = placement.shapes(glyph, None).expect("shapes");
    let ((x, y), (left, top)) = (placement.pixel, edges(&shapes.fill));
    (x as f32 + left, y as f32 + top)
}

#[test]
fn halves_go_to_the_even_eighth() {
    assert_eq!(
        [10.0625, 10.1875, -10.0625].map(nearest_eighth),
        [80, 82, -80]
    );
}

/// The middle moves on by an eighth once the anchor is at five 64ths, as four
/// are half an eighth and go to the even one.
#[test]
fn the_anchor_counts_in_64ths() {
    let eighths = |x| placement(&[], (x, 30.0)).eighths.0;
    assert_eq!([0.054, 0.057, 0.0702, 0.0704].map(eighths), [0, 0, 0, 1]);
}

#[test]
fn glyphs_are_whole_eighths_from_the_first() {
    let here = placement(&[], (20.05, 30.0));
    assert_eq!(corner(&here, &glyph(0.0)), (20.0, 22.0));
    assert_eq!(corner(&here, &glyph(12.0)), (32.0, 22.0));
    assert_eq!(corner(&here, &glyph(12.1)), (32.125, 22.0));
}

#[test]
fn a_flat_run_has_the_same_shape_wherever_it_is() {
    for effects in [vec![], vec![turned(0.0, 30.0)]] {
        let key = |x: f64| {
            let placement = placement(&effects, (x, 30.0));
            (placement.key(), placement.pixel)
        };
        let ((here, (x, y)), (there, (far_x, far_y))) = (key(20.0), key(520.0));
        let (cos, sin) = if effects.is_empty() {
            (1.0, 0.0)
        } else {
            (30.0_f32.to_radians().cos(), 30.0_f32.to_radians().sin())
        };
        assert_eq!(here.0, there.0, "the map");
        assert!(((far_x - x) as f32 - 500.0 * cos).abs() <= 1.0);
        assert!(((far_y - y) as f32 + 500.0 * sin).abs() <= 1.0);
    }
    let tilted = |x| placement(&[turned(40.0, 0.0)], (x, 30.0)).key().0;
    assert_ne!(tilted(20.0), tilted(520.0), "seen from another side");
}

#[test]
fn places_far_outside_stay_in_range() {
    let far = placement(&[], (f64::MAX, f64::MIN));
    assert_eq!(far.pixel, (i32::MAX >> 3, i32::MIN >> 3));
    assert!(far.shapes(&glyph(0.0), Some((2.0, 2.0))).is_some());
}

#[test]
fn borders_grow_in_steps() {
    let here = placement(&[], (20.0, 30.0));
    let left = |width: f32| {
        let shapes = here.shapes(&glyph(0.0), Some((width, width)));
        edges(&shapes.expect("shapes").border.expect("border")).0
    };
    assert_eq!(left(0.0), 0.0 + left(0.01), "the glyph itself");
    assert_eq!(left(0.0) - left(2.25), 2.25);
    assert_eq!(left(2.25), left(2.27), "a sixteenth of a pixel is a step");
    assert_eq!(left(0.0) - left(2.5), 2.5);
}

#[test]
fn a_sweep_starts_where_the_glyph_belongs() {
    let here = placement(&[], (20.05, 30.0));
    let start = |x| here.sweep_start(here.left(&glyph(x)));
    assert_eq!(start(0.0), 20.0 + 3.0 / 64.0);
    assert_eq!(start(-3.0), 17.0 + 3.0 / 64.0);
}
