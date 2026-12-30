//! `\fax`/`\fay` shear a run as libass does (`calc_transform_matrix` and
//! `apply_baseline_shear`): `\fax` moves x by `fax * (y + ascent)`, so the
//! run's ascender line stays put, `\fay` moves y by `fay * x` from the run's
//! start, and both apply before `\fscx`/`\fscy`. Letter spacing does not count
//! for `\fay`.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A 100 by 100 box with its top-left corner at (100, 100); as a glyph its
/// ascent is its height, so its baseline is its bottom edge.
const BOX: &str = r"\an7\pos(100,100)\p1}m 0 0 l 100 0 100 100 0 100{\p0";

fn render(tags: &str) -> Vec<u8> {
    render_at(tags, 100)
}

fn render_at(tags: &str, time_cs: u32) -> Vec<u8> {
    render_text(&format!("{{{tags}{BOX}}}"), time_cs)
}

fn render_text(text: &str, time_cs: u32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

fn alpha(frame: &[u8], x: usize, y: usize) -> u8 {
    frame[4 * (y * W + x) + 3]
}

#[test]
fn fax_keeps_the_ascender_line_and_moves_the_baseline() {
    let frame = render(r"\fax0.5");
    assert_eq!(alpha(&frame, 110, 103), 255, "top edge stays");
    assert_eq!(alpha(&frame, 240, 197), 255, "bottom edge moved 50 right");
    assert_eq!(alpha(&frame, 110, 197), 0, "bottom left corner left behind");
}

#[test]
fn fay_alone_shears_from_the_run_start() {
    let frame = render(r"\fay0.5");
    assert_eq!(alpha(&frame, 103, 105), 255, "left edge stays");
    assert_eq!(alpha(&frame, 197, 240), 255, "right edge moved 50 down");
    assert_eq!(alpha(&frame, 197, 110), 0, "top right corner left behind");
}

#[test]
fn fax_applies_before_fscx() {
    let frame = render(r"\fscx200\fax0.5");
    assert_eq!(alpha(&frame, 390, 197), 255, "bottom edge moved 100 right");
    assert_eq!(alpha(&frame, 190, 197), 0, "bottom left corner left behind");
}

#[test]
fn t_animates_fax_and_fay() {
    let animated = r"\t(0,1000,\fax0.5\fay0.2)";
    assert!(
        render_at(animated, 50) == render_at(r"\fax0.25\fay0.1", 50),
        "half way"
    );
    assert!(
        render_at(animated, 200) == render_at(r"\fax0.5\fay0.2", 200),
        "at the end"
    );
}

#[test]
fn a_sheared_line_does_not_climb_between_spaced_letters() {
    let lowest = |tags: &str| {
        let frame = render_text(&format!("{{\\an7\\fay0.5{tags}}}HH"), 100);
        let row = (0..360).rfind(|&y| (0..W).any(|x| alpha(&frame, x, y) > 0));
        row.expect("nothing drawn")
    };
    assert_eq!(lowest(r"\fsp60"), lowest(""));
}
