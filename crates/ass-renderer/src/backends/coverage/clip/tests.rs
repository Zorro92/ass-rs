//! Unit tests for rectangular clips on positioned bitmaps.

use std::sync::Arc;

use super::{clip_bitmap, ClipRect, RenderBitmap};

fn numbered(width: u32, height: u32) -> RenderBitmap {
    RenderBitmap::Coverage {
        width,
        height,
        coverage: Arc::new((0..width * height).map(|v| v as u8).collect()),
        x: 10,
        y: 20,
        color: [1, 2, 3, 4],
    }
}

fn parts(bitmaps: &[RenderBitmap]) -> Vec<(i32, i32, u32, u32, Vec<u8>)> {
    bitmaps
        .iter()
        .map(|b| match b {
            RenderBitmap::Coverage {
                x,
                y,
                width,
                height,
                coverage,
                ..
            } => (*x, *y, *width, *height, coverage.to_vec()),
            RenderBitmap::Rgba {
                x,
                y,
                width,
                height,
                pixels,
            } => (*x, *y, *width, *height, pixels.to_vec()),
        })
        .collect()
}

#[test]
fn corners_round_like_lround() {
    let clip = ClipRect::from_corners(1.5, 2.49, -0.5, 7.5, false);
    assert_eq!((clip.x0, clip.y0, clip.x1, clip.y1), (2, 2, -1, 8));
}

#[test]
fn a_clip_crops_the_bitmap_with_hard_edges() {
    let clip = ClipRect::from_corners(11.0, 21.0, 13.0, 22.0, false);
    let out = clip_bitmap(numbered(4, 3), &clip, (100, 100));
    assert_eq!(parts(&out), [(11, 21, 2, 1, vec![5, 6])]);
}

#[test]
fn a_bitmap_inside_the_clip_is_passed_on_without_a_copy() {
    let bitmap = numbered(4, 3);
    let RenderBitmap::Coverage { coverage, .. } = &bitmap else {
        unreachable!();
    };
    let source = Arc::clone(coverage);
    let clip = ClipRect::from_corners(0.0, 0.0, 50.0, 50.0, false);
    let out = clip_bitmap(bitmap, &clip, (100, 100));
    let [RenderBitmap::Coverage { coverage, .. }] = out.as_slice() else {
        panic!("one piece expected");
    };
    assert!(Arc::ptr_eq(coverage, &source));
}

#[test]
fn an_inverse_clip_keeps_the_four_sides_around_the_hole() {
    let clip = ClipRect::from_corners(11.0, 21.0, 13.0, 22.0, true);
    let out = clip_bitmap(numbered(4, 3), &clip, (100, 100));
    assert_eq!(
        parts(&out),
        [
            (10, 20, 1, 3, vec![0, 4, 8]),
            (11, 20, 2, 1, vec![1, 2]),
            (11, 22, 2, 1, vec![9, 10]),
            (13, 20, 1, 3, vec![3, 7, 11]),
        ]
    );
}

#[test]
fn pieces_outside_the_frame_are_dropped() {
    let clip = ClipRect::from_corners(0.0, 0.0, 100.0, 100.0, false);
    let out = clip_bitmap(numbered(4, 3), &clip, (12, 21));
    assert_eq!(parts(&out), [(10, 20, 2, 1, vec![0, 1])]);
    let none = ClipRect::from_corners(50.0, 50.0, 60.0, 60.0, false);
    assert!(clip_bitmap(numbered(4, 3), &none, (100, 100)).is_empty());
}

#[test]
fn rgba_bitmaps_are_cropped_four_bytes_a_pixel() {
    let bitmap = RenderBitmap::Rgba {
        width: 2,
        height: 1,
        pixels: Arc::new(vec![1, 2, 3, 4, 5, 6, 7, 8]),
        x: 0,
        y: 0,
    };
    let clip = ClipRect::from_corners(1.0, 0.0, 2.0, 1.0, false);
    assert_eq!(
        parts(&clip_bitmap(bitmap, &clip, (10, 10))),
        [(1, 0, 1, 1, vec![5, 6, 7, 8])]
    );
}

#[test]
fn a_frame_mask_keeps_what_the_clip_keeps() {
    let mask = |x1, y1, x2, y2, inverse| {
        ClipRect::from_corners(x1, y1, x2, y2, inverse).frame_mask((3, 2))
    };
    assert_eq!(mask(1.0, 0.0, 9.0, 1.0, false), [0, 255, 255, 0, 0, 0]);
    assert_eq!(
        mask(1.0, -4.0, 2.0, 1.0, true),
        [255, 0, 255, 255, 255, 255]
    );
    assert_eq!(
        mask(2.0, 0.0, 1.0, 2.0, false),
        [0; 6],
        "corners the wrong way round"
    );
}
