//! A border reaches the same distance from the glyph in every direction, as in
//! libass: it goes round outer corners instead of filling them out, along an
//! ellipse when `\xbord` and `\ybord` differ.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A 100 by 100 box with its top-left corner at (200, 200).
const BOX: &str = r"\an7\pos(200,200)\p1}m 0 0 l 100 0 100 100 0 100";

/// Render `tags` and the text after them with a white fill, a red border and
/// no shadow.
fn render(tags_and_text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 480\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,160,&H00FFFFFF,&H0000FFFF,&H000000FF,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{tags_and_text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 480)).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    frame.data().to_vec()
}

fn alpha(frame: &[u8], (x, y): (usize, usize)) -> u8 {
    frame[(y * W + x) * 4 + 3]
}

#[test]
fn a_border_is_round_at_the_corners() {
    let frame = render(&format!(r"\bord20{BOX}"));
    assert_eq!(alpha(&frame, (181, 250)), 255, "20 px to the left");
    assert_eq!(alpha(&frame, (187, 187)), 255, "18 px from the corner");
    for corner in [(183, 183), (316, 183), (316, 316), (183, 316)] {
        assert_eq!(alpha(&frame, corner), 0, "23 px from the corner {corner:?}");
    }
}

#[test]
fn a_border_with_two_widths_is_an_ellipse_at_the_corners() {
    let frame = render(&format!(r"\xbord40\ybord10{BOX}"));
    assert_eq!(alpha(&frame, (161, 250)), 255, "40 px to the left");
    assert_eq!(alpha(&frame, (250, 191)), 255, "10 px above");
    assert_eq!(alpha(&frame, (174, 194)), 255, "inside the ellipse");
    assert_eq!(alpha(&frame, (166, 191)), 0, "beyond the ellipse");
}

/// The rows of the picture that hold ink, each with its number of opaque
/// enough pixels.
fn row_widths(frame: &[u8]) -> Vec<usize> {
    frame
        .chunks_exact(W * 4)
        .map(|row| row.chunks_exact(4).filter(|pixel| pixel[3] > 40).count())
        .filter(|&width| width > 0)
        .collect()
}

/// Every way a border is drawn rounds the top of an `l`, a plain bar.
#[test]
fn text_borders_are_round_however_they_are_drawn() {
    for style in ["", r"\be1", r"\blur1", r"\u1"] {
        let widths = row_widths(&render(&format!(r"\bord20{style}}}l")));
        let full = widths[40];
        assert!(widths[0] + 20 < full, "{style}: {} of {full}", widths[0]);
    }
}
