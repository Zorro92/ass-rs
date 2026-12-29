//! Unit tests for drawing clips on positioned bitmaps.

use std::sync::Arc;

use tiny_skia::{PathBuilder, Rect};

use super::{RenderBitmap, ShapeMask};

/// The mask of the rectangle `x0..x1`, `y0..y1` in a 10 by 10 frame.
fn rectangle(x0: f32, y0: f32, x1: f32, y1: f32) -> ShapeMask {
    let rect = Rect::from_ltrb(x0, y0, x1, y1).expect("rectangle");
    ShapeMask::new(Some(&PathBuilder::from_rect(rect)), (10, 10))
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
    let out = half.clip_bitmap(bitmap(1, 2, 4, &[200; 12]), false);
    assert_eq!(parts(out), Some((2, 3, 3, vec![200, 200, 100])));
}

#[test]
fn an_inverse_clip_keeps_the_bitmap_and_multiplies_by_the_rest() {
    let half = rectangle(2.0, 3.0, 4.5, 4.0);
    let out = half.clip_bitmap(bitmap(1, 2, 4, &[200; 12]), true);
    let mut want = vec![200; 12];
    want[5..8].copy_from_slice(&[0, 0, 100]);
    assert_eq!(parts(out), Some((1, 2, 4, want)));
}

#[test]
fn a_bitmap_beside_the_shape_is_dropped_or_kept_whole() {
    let mask = rectangle(2.0, 3.0, 4.0, 4.0);
    let beside = || bitmap(4, 3, 2, &[9, 8]);
    assert_eq!(parts(mask.clip_bitmap(beside(), false)), None);
    let kept = parts(mask.clip_bitmap(beside(), true));
    assert_eq!(kept, Some((4, 3, 2, vec![9, 8])));
}

#[test]
fn all_channels_of_a_coloured_bitmap_are_multiplied() {
    let pixels = RenderBitmap::Rgba {
        width: 2,
        height: 1,
        pixels: Arc::new(vec![10, 20, 30, 40, 50, 60, 70, 80]),
        x: 0,
        y: 0,
    };
    let out = rectangle(0.0, 0.0, 1.5, 1.0).clip_bitmap(pixels, false);
    let want = vec![10, 20, 30, 40, 25, 30, 35, 40];
    assert_eq!(parts(out), Some((0, 0, 2, want)));
}

#[test]
fn a_shape_is_kept_only_inside_the_frame() {
    assert_eq!(rectangle(-50.0, 4.0, 500.0, 6.0).size(), 20);
    assert_eq!(rectangle(10.0, 0.0, 20.0, 5.0).size(), 0);
    assert_eq!(ShapeMask::new(None, (10, 10)).size(), 0);
}

#[test]
fn a_frame_mask_is_cut_like_a_bitmap() {
    let mask = rectangle(1.0, 1.0, 2.5, 2.0);
    let mut kept = vec![255; 100];
    mask.clip_frame_mask(&mut kept, (10, 10), false);
    let mut rest = vec![255; 100];
    mask.clip_frame_mask(&mut rest, (10, 10), true);
    assert_eq!((kept[11], kept[12]), (255, 128));
    assert_eq!((rest[11], rest[12]), (0, 127));
    assert_eq!(kept.iter().filter(|&&value| value > 0).count(), 2);
    assert_eq!(rest.iter().filter(|&&value| value == 255).count(), 98);
}
