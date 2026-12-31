//! Blurred masks have the same bytes as libass's. It blurs in steps of a few
//! pixels and dithers the result in squares of two, counted from the corner of
//! a mask, so the corner has to be the same.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::coverage::RenderBitmap;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// The place of the ink that libass and ass-rs draw for a drawing at (20.5,
/// 20.5) without a border, and its rows.
fn ink(tags: &str, drawing: &str) -> ((i32, i32), Vec<Vec<u8>>) {
    let script = format!(
        "[Script Info]\nPlayResX: 64\nPlayResY: 48\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\pos(20.5,20.5){tags}\\p1}}{drawing}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut context = RenderContext::new(64, 48);
    context.set_storage_resolution(64, 48);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let bitmaps = renderer.render_frame_bitmaps(&script, 100).expect("render");
    let [RenderBitmap::Coverage {
        width,
        coverage,
        x,
        y,
        ..
    }] = bitmaps.as_slice()
    else {
        panic!("{} bitmaps", bitmaps.len());
    };
    let rows: Vec<_> = coverage.chunks_exact(*width as usize).collect();
    let is_inked = |row: &&[u8]| row.iter().any(|&coverage| coverage > 0);
    let top = rows.iter().position(is_inked).expect("ink");
    let bottom = rows.iter().rposition(is_inked).expect("ink");
    let column = |column: usize| rows.iter().any(|row| row[column] > 0);
    let left = (0..*width as usize).find(|&at| column(at)).expect("ink");
    let right = (0..*width as usize).rfind(|&at| column(at)).expect("ink");
    let rows = rows[top..=bottom].iter();
    (
        (x + left as i32, y + top as i32),
        rows.map(|row| row[left..=right].to_vec()).collect(),
    )
}

#[rustfmt::skip]
#[test]
fn a_mask_starts_at_the_pixel_of_its_edge() {
    let expected = [
        [0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0],
        [0, 1, 2, 4, 4, 5, 4, 3, 0, 0, 0],
        [1, 6, 20, 34, 40, 39, 34, 20, 7, 1, 0],
        [2, 20, 63, 108, 125, 125, 107, 63, 19, 3, 0],
        [4, 33, 106, 178, 207, 206, 178, 105, 33, 4, 1],
        [4, 33, 105, 178, 206, 206, 177, 105, 32, 4, 0],
        [3, 20, 64, 108, 125, 125, 108, 63, 20, 2, 0],
        [0, 6, 20, 34, 39, 39, 33, 20, 6, 1, 0],
        [0, 1, 3, 4, 5, 5, 5, 2, 1, 0, 0],
    ];
    let (place, rows) = ink("\\blur1", "m 0 0 l 5 0 5 3 0 3");
    assert_eq!(place, (18, 17));
    assert_eq!(rows, expected);
}

/// The control points of this curve are 4 pixels to the left of it.
#[rustfmt::skip]
#[test]
fn a_mask_starts_where_a_curve_does() {
    let expected = [
        [0, 0, 0, 0, 1, 0, 1, 0, 1, 0, 1, 0, 0, 0, 0],
        [0, 0, 1, 3, 4, 5, 5, 5, 5, 5, 4, 4, 2, 1, 0],
        [0, 1, 9, 24, 36, 39, 40, 40, 40, 40, 39, 31, 16, 4, 1],
        [0, 7, 35, 86, 118, 127, 127, 128, 127, 127, 120, 91, 41, 10, 1],
        [2, 17, 75, 160, 206, 215, 216, 215, 215, 211, 189, 127, 49, 9, 1],
        [2, 25, 97, 194, 241, 249, 249, 250, 246, 231, 182, 99, 30, 4, 0],
        [3, 20, 84, 177, 233, 247, 249, 246, 231, 189, 120, 48, 11, 1, 0],
        [0, 9, 45, 115, 175, 204, 208, 197, 164, 108, 50, 15, 2, 0, 0],
        [1, 2, 14, 43, 81, 109, 116, 99, 69, 35, 12, 2, 1, 0, 0],
        [0, 0, 1, 8, 18, 30, 33, 26, 13, 5, 1, 0, 0, 0, 0],
        [0, 0, 0, 0, 2, 3, 4, 3, 2, 0, 0, 0, 0, 0, 0],
    ];
    let (place, rows) = ink("\\blur1", "m 0 0 b -4 4 5 9 9 0");
    assert_eq!(place, (17, 17));
    assert_eq!(rows, expected);
}

/// `\be` adds a pixel on every side, before `\blur`.
#[rustfmt::skip]
#[test]
fn a_mask_has_the_room_of_an_edge_blur_first() {
    let expected = [
        [0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0],
        [0, 0, 2, 6, 9, 11, 11, 9, 6, 2, 0],
        [0, 2, 11, 26, 42, 50, 50, 41, 26, 10, 2],
        [0, 6, 26, 63, 100, 119, 119, 99, 62, 26, 6],
        [1, 9, 39, 95, 150, 179, 179, 150, 94, 39, 9],
        [1, 9, 39, 94, 150, 179, 179, 150, 94, 39, 9],
        [0, 6, 26, 63, 100, 119, 119, 99, 62, 26, 6],
        [0, 2, 11, 26, 42, 50, 50, 41, 26, 10, 2],
        [0, 0, 2, 6, 10, 11, 11, 9, 6, 2, 0],
        [0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0],
    ];
    let (place, rows) = ink("\\blur1\\be1", "m 0 0 l 5 0 5 3 0 3");
    assert_eq!(place, (17, 17));
    assert_eq!(rows, expected);
}
