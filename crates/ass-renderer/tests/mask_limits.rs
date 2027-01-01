//! libass makes no mask of more than 2 GB, and blurs none that has more than a
//! quarter of that once it is blurred.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// The red parts of the pixels in the middle row of a frame of 100 by 100 pixels
/// that shows white `text`.
fn middle_row(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 100\nPlayResY: 100\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, Outline, Shadow, Alignment\nStyle: Default,Arial,20,&H00FFFFFF,&H000000FF,0,0,7\n\n[Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,{text}\n"
    );
    let parsed = Script::parse(&script).expect("parse");
    let context = RenderContext::new(100, 100);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&parsed, 500).expect("render");
    let row = &frame.data()[50 * 400..51 * 400];
    row.chunks_exact(4).map(|pixel| pixel[0]).collect()
}

/// The middle row over a white rectangle of this size that starts at its middle,
/// 20 pixels above it.
fn rectangle(tags: &str, width: u32, height: u32) -> Vec<u8> {
    middle_row(&format!(
        r"{{\pos(50,30)\p1{tags}}}m 0 0 l {width} 0 {width} {height} 0 {height}"
    ))
}

/// Black up to the middle and white from there on.
fn sharp() -> Vec<u8> {
    [[0; 50], [255; 50]].concat()
}

/// Whether two rows look the same: the edges of large shapes are placed less
/// precisely.
fn is_like(row: &[u8], other: &[u8]) -> bool {
    row.iter().zip(other).all(|(a, b)| a.abs_diff(*b) < 4)
}

/// The masks have a pixel more on every side, and their sizes are multiples of
/// 16 pixels.
#[test]
fn a_blur_ends_at_a_size() {
    let blurred = rectangle(r"\blur1", 100, 100);
    assert!(!is_like(&blurred, &sharp()));
    assert!(is_like(&rectangle(r"\blur1", 15_998, 33_502), &blurred));
    assert!(is_like(&rectangle(r"\blur1", 15_998, 33_503), &sharp()));
    assert!(is_like(&rectangle(r"\blur1", 15_999, 33_502), &sharp()));
}

#[test]
fn edges_are_softened_at_any_size() {
    let softened = rectangle(r"\be3", 100, 100);
    assert!(!is_like(&softened, &sharp()));
    for tags in [r"\be3", r"\be3\blur5"] {
        assert!(is_like(&rectangle(tags, 30_000, 30_000), &softened));
    }
}

#[test]
fn a_mask_that_is_too_large_is_not_drawn() {
    assert!(is_like(&rectangle("", 46_334, 46_334), &sharp()));
    assert_eq!(rectangle("", 46_335, 46_334), [0; 100]);
    assert_eq!(rectangle("", 46_334, 46_335), [0; 100]);
    assert_eq!(rectangle(r"\be1", 46_334, 46_334), [0; 100]);
    let bordered = rectangle(r"\bord3\3c&HFFFFFF&", 46_334, 46_334);
    assert!(is_like(&bordered, &sharp()));
}

/// The room for a `\be` counts on both sides. This width and height are the
/// largest multiples of 16 without it.
#[test]
fn a_mask_without_room_for_soft_edges_is_not_drawn() {
    let softened = rectangle(r"\be1", 100, 100);
    assert!(is_like(&rectangle("", 30_062, 71_390), &sharp()));
    assert!(is_like(&rectangle(r"\be1", 30_062, 71_374), &softened));
    assert_eq!(rectangle(r"\be1", 30_062, 71_390), [0; 100]);
}

#[test]
fn nothing_is_left_by_a_clip_that_is_too_large() {
    let clipped = |size: u32, tag: &str| {
        let shape = format!("m 50 0 l {size} 0 {size} {size} 50 {size}");
        middle_row(&format!(
            r"{{\pos(0,0)\p1\{tag}({shape})}}m 0 0 l 100 0 100 100 0 100"
        ))
    };
    assert!(is_like(&clipped(40_000, "clip"), &sharp()));
    assert_eq!(clipped(50_000, "clip"), [0; 100]);
    assert!(is_like(&clipped(50_000, "iclip"), &[255; 100]));
}
