//! Tests of the masks that are cut to what shows of them.

use std::sync::Arc;

use tiny_skia::{PathBuilder, Point};

use super::{RunEffects, Window};
use crate::backends::cascade_blur::BlurMemory;
use crate::backends::coverage::ops::Positioned;
use crate::backends::software::text::glyph_mask::GlyphMasks;
use crate::backends::software::text::placement::{Placement, RunGlyph};
use crate::backends::software::text::run_masks::RunMasks;
use crate::backends::software::text::run_projection::RunProjection;
use crate::pipeline::outline::{GlyphPlace, PlacedOutline, SourceOutline};
use crate::pipeline::{RunView, TextEffect};

const FRAME: (u32, u32) = (90, 60);

/// The effects of a softened run with a border and a shadow.
fn effects() -> RunEffects {
    let color = [255; 4];
    RunEffects::with(&[
        TextEffect::Outline {
            color,
            width_x: 9.0,
            width_y: 9.0,
        },
        TextEffect::Shadow {
            color,
            x_offset: 25.5,
            y_offset: -14.0,
        },
        TextEffect::Blur {
            radius_x: 4.0,
            radius_y: 4.0,
        },
    ])
}

/// A wheel with a hub, 800 pixels across.
fn wheel() -> PlacedOutline {
    let mut builder = PathBuilder::new();
    let middle = 400.0 * 64.0;
    builder.push_circle(middle, middle, 400.0 * 64.0);
    builder.push_circle(middle, middle, 30.0 * 64.0);
    let outline = SourceOutline::new(&builder.finish().expect("wheel")).expect("outline");
    PlacedOutline {
        outline: Some(Arc::new(outline)),
        place: GlyphPlace {
            scale: (1.0 / 64.0, 1.0 / 64.0),
            offset: (0.0, 0.0),
            pen: Point::zero(),
            ascent: 0.0,
        },
    }
}

/// The masks of the wheel at `(x, y)` in a `frame`-sized picture, and the pixel
/// they are placed from.
fn masks(origin: (f64, f64), frame: (u32, u32)) -> (RunMasks, (i32, i32)) {
    let run = effects();
    let wheel = [RunGlyph {
        glyph: wheel(),
        backdrop: None,
        starts_sweep: true,
    }];
    let view = RunView {
        origin,
        camera: 300.0,
        ..RunView::default()
    };
    let projection = RunProjection::new(&view, 1.0, &run);
    let mut kept = GlyphMasks::default();
    let placement = Placement::new(&wheel, &projection, Some((9.0, 9.0)), &mut kept);
    let placement = placement.expect("a glyph that is drawn");
    let window = Window::new(&run, placement.pixel, frame);
    let masks = RunMasks::new(&placement.shapes, &run, &window, &mut kept);
    (masks, placement.pixel)
}

/// What shows of `mask` in the frame when the run is placed from `pixel`.
fn shown(mask: Option<&Positioned>, pixel: (i32, i32)) -> Vec<u8> {
    let (width, height) = (FRAME.0 as i32, FRAME.1 as i32);
    let coverage = |column: i32, row: i32| {
        let (tile, x, y) = mask?;
        let column = u32::try_from(column - pixel.0 - x).ok()?;
        let row = u32::try_from(row - pixel.1 - y).ok()?;
        let is_inside = column < tile.width && row < tile.height;
        is_inside.then(|| tile.data[(row * tile.width + column) as usize])
    };
    (0..height)
        .flat_map(|row| (0..width).map(move |column| (column, row)))
        .map(|(column, row)| coverage(column, row).unwrap_or(0))
        .collect()
}

#[test]
fn a_cut_mask_shows_what_the_whole_one_does() {
    for (x, y) in [
        (-20, -30),
        (-355, -385),
        (-771, -300),
        (-300, -771),
        (40, 25),
        (-770, -300),
        (60, -790),
    ] {
        let place = (f64::from(x), f64::from(y));
        let (cut, pixel) = masks(place, FRAME);
        let (whole, _) = masks(place, (4000, 4000));
        assert!(cut.cut.is_some() && whole.cut.is_none());
        let soften = |masks: &RunMasks| masks.softened(&effects(), &mut BlurMemory::default());
        let (cut, whole) = (soften(&cut), soften(&whole));
        for (kind, under_fill) in [
            ("fill", true),
            ("border", true),
            ("border", false),
            ("shadow", true),
        ] {
            let mask = |masks: &RunMasks| match kind {
                "fill" => masks.fill.clone(),
                "border" => masks.border(under_fill).cloned(),
                _ => masks.shadow((25 * 64 + 32, -14 * 64), under_fill),
            };
            let (got, want) = (mask(&cut), mask(&whole));
            let got_size = got.as_ref().map_or(0, |(tile, ..)| tile.data.len());
            assert!(
                got_size < 200 * 200,
                "{kind} at {place:?}: {got_size} pixels"
            );
            let (got, want) = (shown(got.as_ref(), pixel), shown(want.as_ref(), pixel));
            assert!(
                got == want,
                "{kind} at {place:?}, under the fill: {under_fill}"
            );
        }
    }
}

#[test]
fn a_small_mask_is_whole_and_serves_every_window() {
    let run = effects();
    let window = |pixel| Window::new(&run, pixel, FRAME);
    let (whole, _) = masks((0.0, 0.0), (4000, 4000));
    assert!(whole.cut.is_none() && window((7, 7)).shows(whole.cut));
    let (cut, (x, y)) = masks((0.0, 0.0), FRAME);
    assert!(window((x, y)).shows(cut.cut));
    assert!(!window((x + 1, y)).shows(cut.cut));
}

/// The mask of the wheel has about 820 by 820 pixels with its border.
#[test]
fn a_mask_of_up_to_four_frames_is_whole() {
    let is_whole = |frame| masks((0.0, 0.0), frame).0.cut.is_none();
    for (width, height) in [(1000, 180), (420, 420), (180, 1000)] {
        assert!(is_whole((width, height)), "{width}x{height}");
        let (width, height) = (width * 19 / 20, height * 19 / 20);
        assert!(!is_whole((width, height)), "{width}x{height}");
    }
}

/// The blur and the `\\be` spread equally far, but only the blur needs a mask
/// that starts at the right pixel.
#[test]
fn a_mask_cut_for_soft_edges_does_not_serve_a_blur() {
    let run = |effect| RunEffects::with(&[effect]);
    let blur = run(TextEffect::Blur {
        radius_x: 1.0,
        radius_y: 1.0,
    });
    let edges = run(TextEffect::EdgeBlur { radius: 4.0 });
    let [blurred, soft] = [&blur, &edges].map(|run| Window::new(run, (0, 0), FRAME));
    let (blurred_part, soft_part) = (blurred.part_in_frame(), soft.part_in_frame());
    assert_eq!(blurred_part.area, soft_part.area);
    assert!(blurred.shows(Some(blurred_part)) && soft.shows(Some(soft_part)));
    assert!(!blurred.shows(Some(soft_part)));
}

#[test]
fn the_size_of_masks_counts_those_that_the_run_needs() {
    let (masks, _) = masks((0.0, 0.0), (4000, 4000));
    let bytes = |mask: Option<Positioned>| mask.expect("mask").0.data.len();
    let whole = bytes(masks.fill.clone()) + bytes(masks.border(true).cloned());
    let cut = bytes(masks.border(false).cloned());
    let moved = bytes(masks.shadow((32, 32), true));
    let size = |under_fill, shadow: Option<(f64, f64)>| {
        masks.size(&RunEffects {
            under_fill,
            shadow: shadow.map(|(x, y)| ([255; 4], x, y)),
            ..effects()
        })
    };
    for (run, expected) in [
        (size((true, true), None), whole),
        (size((true, false), None), whole),
        (size((true, true), Some((3.0, 0.0))), whole),
        (size((false, true), None), whole + cut),
        (size((true, false), Some((3.0, 0.0))), whole + cut),
        (size((true, true), Some((3.5, 0.0))), whole + moved),
        (size((true, true), Some((3.5, 3.5))), whole + moved),
        (size((false, false), Some((3.5, 0.0))), whole + cut + moved),
    ] {
        assert!(
            run.abs_diff(expected) < expected / 100,
            "{run}, not {expected}"
        );
    }
}
