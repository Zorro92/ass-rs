//! The shadow lies `\shad` pixels to the right of and below the text on the
//! screen, whichever way the text is turned or stretched, as in libass, which
//! shifts the finished bitmap.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::coverage::RenderBitmap;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A 60 px shadow. It also moves the point the text turns about, so `\org`
/// puts that back to the `\pos` point.
const SHADOW: &str = r"\shad60\org(360,210)";

/// A script with `text` at (300, 150) with a white fill and a green shadow, 40
/// px Arial, no border.
fn script(text: &str) -> String {
    format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H0000FF00,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\an7\\pos(300,150)}}{text}\n"
    )
}

fn renderer() -> Renderer {
    Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer")
}

fn render(text: &str) -> Vec<u8> {
    let source = script(text);
    let script = Script::parse(&source).expect("parse");
    renderer()
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// Columns and rows (first, last) of the pixels whose blue channel is `blue`:
/// 255 in the fill, 0 in the shadow.
fn extent(frame: &[u8], blue: u8) -> [i32; 4] {
    let hits: Vec<(i32, i32)> = frame
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, px)| px[3] == 255 && px[2] == blue)
        .map(|(i, _)| ((i % W) as i32, (i / W) as i32))
        .collect();
    let edges = |pick: fn(&(i32, i32)) -> i32| {
        let min = hits.iter().map(pick).min().expect("pixels");
        (min, hits.iter().map(pick).max().expect("pixels"))
    };
    let ((x0, x1), (y0, y1)) = (edges(|p| p.0), edges(|p| p.1));
    [x0, x1, y0, y1]
}

/// The shadow of a 40 px square, clear of the square itself.
fn assert_shadow_is_down_right(tags: &str) {
    let frame = render(&format!(r"{{{tags}{SHADOW}\p1}}m 0 0 l 40 0 40 40 0 40"));
    let (fill, shadow) = (extent(&frame, 255), extent(&frame, 0));
    let moved: Vec<i32> = shadow.iter().zip(fill).map(|(s, f)| s - f).collect();
    assert!(
        moved.iter().all(|d| (59..=61).contains(d)),
        "{tags}: shadow moved by {moved:?}, expected 60 each way"
    );
}

#[test]
fn a_plain_shadow_falls_down_and_right() {
    assert_shadow_is_down_right("");
}

#[test]
fn a_turned_run_keeps_its_shadow_direction() {
    assert_shadow_is_down_right(r"\frz90");
    assert_shadow_is_down_right(r"\frz180");
}

#[test]
fn a_sheared_run_keeps_its_shadow_distance() {
    assert_shadow_is_down_right(r"\fax0.5");
}

/// The shadow is that of the letter and its underline.
#[test]
fn stretched_and_underlined_text_keep_the_shadow_distance() {
    for (tags, underline) in [
        (r"\fscx300", ""),
        (r"\fscx300", r"\u1"),
        (r"\frz90", r"\u1"),
    ] {
        let text = extent(&render(&format!("{{{tags}{underline}}}I")), 255);
        let shadow = extent(&render(&format!(r"{{{tags}{underline}{SHADOW}}}I")), 0);
        for (s, t) in shadow.iter().zip(text) {
            assert!(
                (59..=61).contains(&(s - t)),
                "{tags}{underline}: shadow at {shadow:?}, text at {text:?}"
            );
        }
    }
}

/// The right edge of the shadow of a square of `size` pixels, half a pixel away
/// from it: across the middle of the square and in the last row with ink.
fn shadow_edge(size: u32) -> [Vec<u8>; 2] {
    let text = format!(r"{{\shad0.5\p1}}m 0 0 l {size} 0 {size} {size} 0 {size}");
    let source = script(&text);
    let script = Script::parse(&source).expect("parse");
    let bitmaps = renderer().render_frame_bitmaps(&script, 100);
    let bitmaps = bitmaps.expect("render");
    let shadow = bitmaps.iter().find_map(|bitmap| match bitmap {
        RenderBitmap::Coverage {
            width,
            coverage,
            color: [_, _, 0, _],
            ..
        } => Some(coverage.chunks_exact(*width as usize)),
        _ => None,
    });
    let rows: Vec<_> = shadow.expect("shadow").collect();
    let ink = |row: &[u8]| row.iter().rposition(|&coverage| coverage > 0);
    let last = rows.iter().rfind(|row| ink(row).is_some()).expect("ink");
    [rows[8], last].map(|row| row[size as usize..=ink(row).expect("ink")].to_vec())
}

/// libass rounds the size of a mask up to a multiple of 16 pixels and moves a
/// shadow within it. The mask of a square of 14 pixels has 16, and its last
/// column has no other to pass coverage on to.
#[test]
fn a_shadow_stays_within_the_mask_of_libass() {
    assert_eq!(shadow_edge(13), [vec![253, 128, 1], vec![126, 64]]);
    assert_eq!(shadow_edge(14), [vec![253, 128], vec![126, 64]]);
}
