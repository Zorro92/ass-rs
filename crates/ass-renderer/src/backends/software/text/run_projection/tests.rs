//! Tests of the way of a run's glyphs to the screen.

use tiny_skia::{PathBuilder, Point, Rect};

use super::{RunEffects, RunProjection};
use crate::backends::software::text::glyph_map::{Extent, GlyphMap};
use crate::pipeline::outline::GlyphPlace;
use crate::pipeline::{RunView, Shear, TextEffect};

/// Where the `point` of a glyph lands on the screen, in 64ths of a pixel, that
/// starts at `pen` and is kept in 64ths of a pixel.
fn placed(
    effects: &[TextEffect],
    view: &RunView,
    aspect: f64,
    (pen, point): ((f32, f32), (f64, f64)),
) -> (f64, f64) {
    let place = GlyphPlace {
        scale: (1.0 / 64.0, 1.0 / 64.0),
        pen: Point::from_xy(pen.0, pen.1),
        ascent: 8.0,
        ..GlyphPlace::default()
    };
    let projection = RunProjection::new(view, aspect, &RunEffects::with(effects));
    let [x, y, depth] = projection.matrix(&place).apply(point);
    (x / depth, y / depth)
}

/// The column that a glyph `x` 64ths from the start of a run at `start` begins
/// at, in 64ths of a pixel of the screen.
fn column(start: f64, x: u8, aspect: f64) -> f64 {
    let view = RunView {
        origin: (start / 64.0, 30.0),
        camera: 300.0,
        ..RunView::default()
    };
    let pen = (f32::from(x) / 64.0, 0.0);
    placed(&[], &view, aspect, (pen, (0.0, 0.0))).0
}

#[test]
fn every_glyph_starts_at_a_whole_64th_of_the_screen() {
    for (start, aspect) in [(640.0, 1.2), (641.3, 1.2), (99.9, 0.8), (640.3, 1.0)] {
        for x in [0, 1, 2, 3, 100, 101] {
            let expected = ((start + f64::from(x)) * aspect).round_ties_even();
            let column = column(start, x, aspect);
            assert!(
                (column - expected).abs() < 1e-6,
                "{column}, expected {expected}"
            );
        }
    }
}

#[test]
fn a_run_that_starts_at_half_a_64th_has_its_glyphs_at_even_ones() {
    let columns = |start: f64| [0, 1, 2, 3].map(|x| column(start, x, 1.0).round());
    assert_eq!(columns(640.5), [640.0, 642.0, 642.0, 644.0]);
    assert_eq!(columns(641.5), [642.0, 642.0, 644.0, 644.0]);
}

/// The run is at `(100, 50)` in its event, which is turned about its origin.
#[test]
fn a_run_turns_about_the_centre_of_its_event() {
    let view = RunView {
        origin: (200.0, 100.0),
        pen: (100.0, 50.0),
        from_centre: (0.0, 0.0),
        camera: 300.0,
    };
    let seen = |x: f64, y: f64, z: f64| {
        let turn = TextEffect::Rotation { x, y, z };
        let place = placed(&[turn], &view, 1.0, ((0.0, 0.0), (0.0, 0.0)));
        ((place.0 / 64.0).round(), (place.1 / 64.0).round())
    };
    assert_eq!(seen(0.0, 0.0, 0.0), (300.0, 150.0));
    assert_eq!(seen(0.0, 0.0, 90.0), (250.0, 0.0), "anticlockwise");
    assert_eq!(seen(0.0, 0.0, 180.0), (100.0, 50.0));
    let further: f64 = 300.0 / (300.0 - 50.0);
    assert_eq!(
        seen(90.0, 0.0, 0.0),
        ((200.0 + 100.0 * further).round(), 100.0)
    );
    let closer: f64 = 300.0 / (300.0 + 100.0);
    assert_eq!(
        seen(0.0, 90.0, 0.0),
        (200.0, (100.0 + 50.0 * closer).round())
    );
}

/// The line at the ascent, 8 pixels up, stays in place.
#[test]
fn glyphs_are_sheared_about_their_ascent() {
    let shear = TextEffect::Shear(Shear {
        x: 0.5,
        y: 0.25,
        scale: (100.0, 100.0),
    });
    let view = RunView {
        origin: (20.0, 30.0),
        camera: 300.0,
        ..RunView::default()
    };
    let seen = |point| {
        let place = placed(
            std::slice::from_ref(&shear),
            &view,
            1.0,
            ((0.0, 0.0), point),
        );
        (place.0 / 64.0, place.1 / 64.0)
    };
    assert_eq!(seen((0.0, -512.0)), (20.0, 22.0));
    assert_eq!(seen((0.0, 0.0)), (24.0, 30.0));
    assert_eq!(seen((640.0, 0.0)), (34.0, 32.5));
}

/// A letter of Liberation Sans whose middle is halfway between two eighths of a
/// pixel, at 3113.5 of them. In libass, the sum comes out a hair less, so the
/// letter goes to the lower one and not to the even one.
#[test]
fn the_last_digits_are_the_ones_of_libass() {
    let scale = 60.0 / 256.0 / 64.0;
    let place = GlyphPlace {
        scale: (scale, scale),
        pen: Point::from_xy(5025.0 / 64.0, 0.0),
        ascent: 3112.0 / 64.0,
        ..GlyphPlace::default()
    };
    let view = RunView {
        origin: (14_768.0 / 64.0, 42_792.0 / 64.0),
        pen: (0.0, 0.0),
        from_centre: (-19_600.0 / 64.0, -536.0 / 64.0),
        camera: 30_000.0 / 64.0,
    };
    let aspect = (1280.0 / 720.0) / (720.0 / 480.0);
    let projection = RunProjection::new(&view, aspect, &RunEffects::with(&[]));
    let letter = Rect::from_ltrb(365.0, -8786.0, 10_075.0, 72.0).expect("box");
    let letter = Extent::of([&PathBuilder::from_rect(letter)]).expect("extent");
    let map = GlyphMap::new(&projection.matrix(&place), letter).expect("map");
    assert_eq!(map.place((0.0, 0.0)), Some((3113, 5221)));
}
