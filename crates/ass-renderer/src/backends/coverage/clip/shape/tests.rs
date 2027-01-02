//! Unit tests for drawing clips on positioned bitmaps.

use std::sync::Arc;

use tiny_skia::{PathBuilder, Rect};

use super::{Drawn, RenderBitmap, ShapeMask};
use crate::backends::pixel_memory::PixelMemory;
use crate::backends::raster::Rasterizer;
use crate::backends::whole_path::WholePath;

/// The mask of the rectangle `x0..x1`, `y0..y1` in a 10 by 10 frame.
fn rectangle(x0: f32, y0: f32, x1: f32, y1: f32) -> ShapeMask {
    let rect = Rect::from_ltrb(x0, y0, x1, y1).expect("rectangle");
    let columns = ((x0 as i32).max(0), (x1.ceil() as i32).min(10));
    let rows = ((y0 as i32).max(0), (y1.ceil() as i32).min(10));
    let area = (columns.0, rows.0, columns.1, rows.1);
    let path = WholePath::of(&PathBuilder::from_rect(rect), 64.0);
    let mut raster = Rasterizer::default();
    raster.set([&path].into_iter(), Some);
    let drawn = Drawn::new(&mut raster, Some(area)).expect("shape");
    ShapeMask::new(drawn, &mut raster)
}

/// The mask with this `coverage` in rows of `stride`, of which only the first
/// `width` belong to it, at `corner`.
fn mask(width: u32, stride: usize, coverage: Vec<u8>, corner: (i32, i32)) -> ShapeMask {
    let drawn = Drawn {
        size: (width, (coverage.len() / stride) as u32),
        stride,
        pixels: coverage,
        corner,
    };
    ShapeMask::new(drawn, &mut Rasterizer::default())
}

/// A `width`-wide coverage bitmap at `(x, y)`.
fn bitmap(x: i32, y: i32, width: u32, coverage: &[u8]) -> RenderBitmap {
    RenderBitmap::Coverage {
        width,
        height: coverage.len() as u32 / width,
        coverage: Arc::new(coverage.to_vec()),
        x,
        y,
        color: [1, 2, 3, 4],
    }
}

fn clipped(mask: &ShapeMask, bitmap: RenderBitmap, inverse: bool) -> Option<RenderBitmap> {
    mask.clip_bitmap(bitmap, inverse, &mut PixelMemory::default())
}

/// The position, width and coverage of a clipped bitmap.
fn parts(bitmap: Option<RenderBitmap>) -> Option<(i32, i32, u32, Vec<u8>)> {
    match bitmap? {
        RenderBitmap::Coverage {
            x,
            y,
            width,
            coverage,
            ..
        } => Some((x, y, width, coverage.to_vec())),
        RenderBitmap::Rgba {
            x,
            y,
            width,
            pixels,
            ..
        } => Some((x, y, width, pixels.to_vec())),
    }
}

#[test]
fn a_clip_crops_to_the_shape_and_multiplies_by_its_coverage() {
    let half = rectangle(2.0, 3.0, 4.5, 4.0);
    let out = clipped(&half, bitmap(1, 2, 4, &[200; 12]), false);
    assert_eq!(parts(out), Some((2, 3, 3, vec![199, 200, 100])));
}

#[test]
fn an_inverse_clip_keeps_the_bitmap_and_multiplies_by_the_rest() {
    let half = rectangle(2.0, 3.0, 4.5, 4.0);
    let out = clipped(&half, bitmap(1, 2, 4, &[200; 12]), true);
    let mut want = vec![200; 12];
    want[5..8].copy_from_slice(&[1, 0, 100]);
    assert_eq!(parts(out), Some((1, 2, 4, want)));
}

#[test]
fn a_bitmap_beside_the_shape_is_dropped_or_kept_whole() {
    let mask = rectangle(2.0, 3.0, 4.0, 4.0);
    let beside = || bitmap(4, 3, 2, &[9, 8]);
    assert_eq!(parts(clipped(&mask, beside(), false)), None);
    let kept = parts(clipped(&mask, beside(), true));
    assert_eq!(kept, Some((4, 3, 2, vec![9, 8])));
}

#[test]
fn all_channels_of_a_coloured_bitmap_are_multiplied() {
    let pixels = || RenderBitmap::Rgba {
        width: 2,
        height: 1,
        pixels: Arc::new(vec![10, 20, 30, 40, 50, 60, 70, 80]),
        x: 0,
        y: 0,
    };
    let mask = rectangle(0.0, 0.0, 1.5, 1.0);
    for (inverse, want) in [
        (false, vec![10, 20, 30, 40, 25, 30, 35, 40]),
        (true, vec![1, 1, 1, 1, 25, 30, 35, 40]),
    ] {
        let out = clipped(&mask, pixels(), inverse);
        assert_eq!(parts(out), Some((0, 0, 2, want)), "inverse: {inverse}");
    }
}

#[test]
fn a_shape_in_the_middle_of_a_coloured_bitmap_is_multiplied_in_place() {
    let bitmap = RenderBitmap::Rgba {
        width: 4,
        height: 3,
        pixels: Arc::new((1..=48).collect()),
        x: 5,
        y: 2,
    };
    let out = clipped(&mask(1, 1, vec![255], (7, 3)), bitmap, true);
    let mut want: Vec<u8> = (1..=48).collect();
    want[24..28].fill(0);
    assert_eq!(parts(out), Some((5, 2, 4, want)));
}

/// What is next to the mask in its rows is not a part of it.
#[test]
fn a_shape_ends_before_its_rows() {
    let shape = mask(2, 4, vec![255, 51, 9, 9, 0, 102, 9, 9], (1, 0));
    let all = || bitmap(0, 0, 5, &[200; 15]);
    let inside = parts(clipped(&shape, all(), false));
    assert_eq!(inside, Some((1, 0, 2, vec![200, 40, 0, 80])));
    let outside = parts(clipped(&shape, all(), true)).expect("the rest");
    assert_eq!(outside.3[..5], [200, 0, 160, 200, 200]);
    assert_eq!(outside.3[5..10], [200, 200, 120, 200, 200]);
    assert_eq!(outside.3[10..], [200; 5]);
}

#[test]
fn a_shape_without_coverage_has_nothing_inside() {
    let nothing = ShapeMask::default();
    assert_eq!(nothing.size(), 0);
    let all = || bitmap(4, 3, 2, &[9, 8]);
    assert_eq!(parts(clipped(&nothing, all(), false)), None);
    let kept = parts(clipped(&nothing, all(), true));
    assert_eq!(kept, Some((4, 3, 2, vec![9, 8])));
}

/// Blocks that the mask covers wholly, partly and not at all.
#[test]
fn every_pixel_of_a_long_row_is_multiplied() {
    let coverage: Vec<u8> = (0..70_u8)
        .map(|at| match at {
            0..=20 => 255,
            21..=40 | 48..=69 => 0,
            _ => at * 5,
        })
        .collect();
    let mask = mask(70, 70, coverage.clone(), (3, 0));
    let values: Vec<u8> = (0..70).map(|at| 255 - at).collect();
    for inverse in [false, true] {
        let out = parts(clipped(&mask, bitmap(4, 0, 70, &values), inverse)).expect("overlap");
        for (at, &value) in values[..69].iter().enumerate() {
            let covered = u16::from(coverage[at + 1]);
            let kept = if inverse { 255 - covered } else { covered };
            let want = (u16::from(value) * kept + 255) >> 8;
            assert_eq!(u16::from(out.3[at]), want, "{at} {inverse}");
        }
        assert_eq!(out.3.get(69), inverse.then_some(&values[69]));
    }
}
