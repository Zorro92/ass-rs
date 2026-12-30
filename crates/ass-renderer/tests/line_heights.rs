//! Each line of an event is as tall as what is on it, as in libass: the
//! tallest ascent plus the deepest descent of its runs, so lines of small
//! drawings stack closer than lines of text. Lines stack the same way with
//! `\pos`/`\move` as without.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A 20 by 20 square drawing.
const SQUARE: &str = r"{\p1}m 0 0 l 20 0 20 20 0 20{\p0}";

fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nWrapStyle: 2\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

fn alpha(frame: &[u8], x: usize, y: usize) -> u8 {
    frame[4 * (y * W + x) + 3]
}

/// First and last rows with any ink.
fn ink_rows(frame: &[u8]) -> (usize, usize) {
    let rows: Vec<usize> = (0..frame.len() / (4 * W))
        .filter(|&y| (0..W).any(|x| alpha(frame, x, y) > 0))
        .collect();
    (rows[0], rows[rows.len() - 1])
}

#[test]
fn positioned_drawing_lines_stack_by_their_own_height() {
    let frame = render(&format!(r"{{\an7\pos(100,100)}}{SQUARE}\N{SQUARE}"));
    assert_eq!(alpha(&frame, 110, 110), 255, "first line");
    assert_eq!(alpha(&frame, 110, 130), 255, "second line right below");
    assert_eq!(alpha(&frame, 110, 145), 0, "nothing below the second line");
}

#[test]
fn bottom_aligned_drawing_lines_stack_by_their_own_height() {
    let frame = render(&format!(r"{{\an1}}{SQUARE}\N{SQUARE}"));
    assert_eq!(ink_rows(&frame), (310, 349));
}

#[test]
fn positioned_text_lines_do_not_overlap() {
    let one = ink_rows(&render(r"{\an7\pos(100,50)}I"));
    let two = ink_rows(&render(r"{\an7\pos(100,50)}I\NI"));
    assert_eq!(two.0, one.0);
    assert!(
        (39..=41).contains(&(two.1 - one.1)),
        "second line {} px lower, expected one font size",
        two.1 - one.1
    );
}

#[test]
fn lines_are_measured_after_t_animations() {
    let animated = ink_rows(&render(r"{\an1\pos(100,300)\t(0,1000,\fs80)}I"));
    let fixed = ink_rows(&render(r"{\an1\pos(100,300)\fs80}I"));
    assert_eq!(animated, fixed);
}

#[test]
fn an_empty_line_is_half_a_line_high() {
    let one = ink_rows(&render(r"{\an7\pos(100,50)}I\NI"));
    let two = ink_rows(&render(r"{\an7\pos(100,50)}I\N\NI"));
    assert_eq!(two.0, one.0);
    assert!(
        (19..=21).contains(&(two.1 - one.1)),
        "the empty line added {} px, expected half a font size",
        two.1 - one.1
    );
}

#[test]
fn a_leading_empty_line_counts_and_a_trailing_newline_does_not() {
    let plain = ink_rows(&render(r"{\an7\pos(100,50)}I"));
    let leading = ink_rows(&render(r"{\an7\pos(100,50)}\NI"));
    let trailing = ink_rows(&render(r"{\an7\pos(100,50)}I\N"));
    assert!(
        (19..=21).contains(&(leading.0 - plain.0)),
        "{leading:?} vs {plain:?}"
    );
    assert_eq!(trailing, plain);
}

#[test]
fn an_empty_line_takes_the_size_of_the_newline_ending_it() {
    let one = ink_rows(&render(r"{\an7\pos(100,50)}I\NI"));
    let two = ink_rows(&render(r"{\an7\pos(100,50)}I\N{\fs80}\N{\fs40}I"));
    assert!(
        (39..=41).contains(&(two.1 - one.1)),
        "the empty line added {} px, expected half of size 80",
        two.1 - one.1
    );
}

#[test]
fn a_line_of_spaces_is_as_tall_as_the_newline_ending_it() {
    let same = ink_rows(&render(r"{\an7\pos(100,50)}I\N \N{\fs40}I"));
    let taller = ink_rows(&render(r"{\an7\pos(100,50)}I\N {\fs80}\N{\fs40}I"));
    assert!(
        (39..=41).contains(&(taller.1 - same.1)),
        "the newline of size 80 added {} px, expected 40",
        taller.1 - same.1
    );
    let smaller = ink_rows(&render(r"{\an7\pos(100,50)}I\N {\fs20}\N{\fs40}I"));
    assert_eq!(smaller, same);
}
