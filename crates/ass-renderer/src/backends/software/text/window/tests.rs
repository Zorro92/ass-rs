//! Tests of the masks that are cut to what shows of them.

use std::sync::Arc;

use tiny_skia::{PathBuilder, Point};

use super::{RunEffects, Window};
use crate::backends::coverage::ops::Positioned;
use crate::backends::software::text::glyph_mask::GlyphMasks;
use crate::backends::software::text::placement::{FirstGlyph, Placement};
use crate::backends::software::text::run_masks::RunMasks;
use crate::pipeline::outline::{GlyphPlace, PlacedOutline, SourceOutline};
use crate::pipeline::shaping::ShapedText;
use crate::pipeline::TextEffect;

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
        outline: Arc::new(outline),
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
fn masks((x, y): (f64, f64), frame: (u32, u32)) -> (RunMasks, (i32, i32)) {
    let run = effects();
    let shaped = ShapedText {
        glyphs: Vec::new(),
        width: 800.0,
        height: 800.0,
        baseline: 0.0,
        font_size: 800.0,
        ascent: 0.0,
        descent: 800.0,
        ink_min: 0.0,
        ink_max: 800.0,
    };
    let wheel = wheel();
    let first = FirstGlyph::new(wheel.place, Some(&wheel.outline));
    let placement = Placement::new(&run, &shaped, (x, y), 1.0, [Ok(first)]);
    let placement = placement.expect("outlines").expect("a glyph that is drawn");
    let window = Window::new(&run, placement.pixel, frame);
    let masks = RunMasks::new(
        &[wheel],
        None,
        &run,
        &placement,
        &window,
        &mut GlyphMasks::default(),
    );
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

/// One pixel may differ by more than rounding: the fill is cut out of a border
/// where it is as dense, and only halved where the border is a hair denser.
#[test]
fn a_cut_mask_shows_what_the_whole_one_does() {
    for (x, y) in [(-20, -30), (-355, -385), (40, 25), (-770, -300), (60, -790)] {
        let place = (f64::from(x), f64::from(y));
        let (cut, pixel) = masks(place, FRAME);
        let (whole, _) = masks(place, (4000, 4000));
        assert!(cut.cut.is_some() && whole.cut.is_none());
        for (kind, under_fill) in [
            ("fill", true),
            ("border", true),
            ("border", false),
            ("shadow", true),
        ] {
            let mask = |masks: &RunMasks| match kind {
                "fill" => masks.fill.clone(),
                "border" => masks.border(under_fill).cloned(),
                _ => masks.shadow((25.5, -14.0), under_fill),
            };
            let (got, want) = (mask(&cut), mask(&whole));
            let got_size = got.as_ref().map_or(0, |(tile, ..)| tile.data.len());
            assert!(
                got_size < 200 * 200,
                "{kind} at {place:?}: {got_size} pixels"
            );
            let (got, want) = (shown(got.as_ref(), pixel), shown(want.as_ref(), pixel));
            let differ = got
                .iter()
                .zip(&want)
                .filter(|(a, b)| a.abs_diff(**b) > 2)
                .count();
            assert!(
                differ <= 1,
                "{kind} at {place:?}, under the fill: {under_fill}: {differ} pixels differ"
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

#[test]
fn the_size_of_masks_counts_the_ones_made_later() {
    let (masks, _) = masks((0.0, 0.0), (4000, 4000));
    let most = masks.max_size();
    let later = [masks.border(false).cloned(), masks.shadow((0.5, 0.5), true)];
    let made = [masks.fill.clone(), masks.border(true).cloned()];
    let all = made.iter().chain(&later).flatten();
    let bytes: usize = all.map(|(tile, ..)| tile.data.len()).sum();
    assert!(
        most > bytes * 99 / 100 && most < bytes * 11 / 10,
        "{most}, not {bytes}"
    );
}
