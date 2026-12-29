//! A border reaches the same distance from the glyph in every direction, as in
//! libass: it goes round outer corners instead of filling them out, along an
//! ellipse when `\xbord` and `\ybord` differ. It belongs to the glyph, which is
//! sheared, turned and tilted with it.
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

/// `\xbord` or `\ybord` alone grows the glyph along that axis only.
#[test]
fn a_border_along_one_axis_leaves_the_other_alone() {
    let wide = render(&format!(r"\xbord30{BOX}"));
    assert_eq!(alpha(&wide, (171, 201)), 255, "30 px to the left");
    assert_eq!(alpha(&wide, (250, 197)), 0, "3 px above");
    let tall = render(&format!(r"\ybord30{BOX}"));
    assert_eq!(alpha(&tall, (201, 171)), 255, "30 px above");
    assert_eq!(alpha(&tall, (197, 250)), 0, "3 px to the left");
}

/// Along one axis, a round shape grows by the border's width everywhere.
#[test]
fn a_border_along_one_axis_has_no_gaps_on_curves() {
    let circle = r"\an7\pos(200,200)\p1}m 50 0 b 78 0 100 22 100 50 100 78 78 100 50 100 22 100 0 78 0 50 0 22 22 0 50 0";
    let bare = render(circle);
    let wide = render(&format!(r"\xbord30{circle}"));
    let tall = render(&format!(r"\ybord30{circle}"));
    let inked = |frame: &[u8], pixels: &[(usize, usize)]| {
        let covered = |&&at: &&(usize, usize)| alpha(frame, at) > 127;
        pixels.iter().filter(covered).count()
    };
    for line in 205..295 {
        let row: Vec<_> = (0..W).map(|x| (x, line)).collect();
        let column: Vec<_> = (0..480).map(|y| (line, y)).collect();
        let grown = inked(&wide, &row) - inked(&bare, &row);
        assert!((58..=62).contains(&grown), "row {line} grew by {grown}");
        let grown = inked(&tall, &column) - inked(&bare, &column);
        assert!((58..=62).contains(&grown), "column {line} grew by {grown}");
    }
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

/// The first and last ink of `row`.
fn ink(frame: &[u8], row: usize) -> (usize, usize) {
    let mut covered = (0..W).filter(|&x| alpha(frame, (x, row)) > 127);
    let first = covered.next().expect("ink");
    (first, covered.next_back().unwrap_or(first))
}

/// How far the border sticks out of a drawing on the left of `row`.
fn left_border(tags: &str, row: usize) -> usize {
    let bare = render(&format!("{tags}{BOX}"));
    let bordered = render(&format!(r"\bord20{tags}{BOX}"));
    ink(&bare, row).0 - ink(&bordered, row).0
}

#[test]
fn a_border_is_sheared_with_the_text() {
    assert_eq!(left_border("", 250), 20);
    let sheared = left_border(r"\fax1", 250);
    assert!((19..=21).contains(&sheared), "{sheared}, not 28");
}

#[test]
fn a_border_with_two_widths_turns_with_the_text() {
    let turned = render(&format!(r"\org(250,250)\frz90\xbord40\ybord0.1{BOX}"));
    assert_eq!(alpha(&turned, (250, 161)), 255, "40 px above");
    assert_eq!(alpha(&turned, (197, 250)), 0, "3 px to the left");
}

/// Turned by 60 degrees about its middle, the box ends 29 px left of it and
/// 20 px of border another 14 px further.
#[test]
fn a_border_is_tilted_with_the_text() {
    let tilted = left_border(r"\org(250,250)\fry60", 250);
    assert!((13..=15).contains(&tilted), "{tilted}, not 20");
    for soft in [r"\blur1", r"\be1"] {
        let soft = left_border(&format!(r"\org(250,250)\fry60{soft}"), 250);
        assert!(soft.abs_diff(tilted) <= 1, "{soft} {tilted}");
    }
}
