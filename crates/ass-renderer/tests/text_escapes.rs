//! Escapes and override blocks in event text are read as libass reads them
//! (`ass_get_next_char`, `parse_events`): a `{` opens a block only when a `}`
//! follows, the first `}` closes it, and `\n` breaks the line only while the
//! wrap style is 2.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::pipeline::tag_processor::TagContext;
use ass_renderer::pipeline::text_segmenter::segment_text_with_tags;
use ass_renderer::renderer::{RenderContext, Renderer};

fn render_event(headers: &str, effect: &str, text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n{headers}\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,{effect},{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    assert!(
        frame.data().iter().any(|&b| b != 0),
        "{text}: nothing drawn"
    );
    frame.data().to_vec()
}

/// Render `text` in a script with this `WrapStyle`.
fn render(wrap_style: u8, text: &str) -> Vec<u8> {
    render_event(&format!("WrapStyle: {wrap_style}"), "", text)
}

fn assert_same(wrap_style: u8, left: &str, right: &str) {
    assert!(
        render(wrap_style, left) == render(wrap_style, right),
        "WrapStyle {wrap_style}: {left} differs from {right}"
    );
}

#[test]
fn a_brace_that_is_never_closed_is_text() {
    assert_same(0, "H{M", r"{\b0}H{M");
    assert!(render(0, "H{M") != render(0, "HM"));
    assert!(render(0, "H{M") != render(0, "H"));
}

#[test]
fn the_first_closing_brace_ends_a_block() {
    assert_same(0, "{a{b}H", "H");
    assert_same(0, r"{\fs80{\fs60}H}", r"{\fs60}H}");
}

#[test]
fn a_comment_does_not_split_the_text() {
    let kerned = |text| render_event("Kerning: yes", "", text);
    assert!(kerned(r"{\fs80}A{note}V") == kerned(r"{\fs80}AV"));
}

#[test]
fn a_backslash_at_the_end_is_text() {
    assert_same(0, r"H\", r"{\b0}H\");
    assert!(render(0, r"H\") != render(0, "H"));
}

const LONG: &str = "HHHHHHHH HHHHHHHH HHHHHHHH HHHHHHHH";

#[test]
fn a_soft_newline_is_a_space() {
    for wrap_style in [0, 1, 3] {
        assert_same(wrap_style, r"H\nM", "H M");
        assert_same(wrap_style, r"{\b1}H\nM", r"{\b1}H M");
    }
}

#[test]
fn a_soft_newline_breaks_the_line_with_wrap_style_2() {
    assert_same(2, r"H\nM", r"H\NM");
    assert_same(2, r"{\b1}H\nM", r"{\b1}H\NM");
    assert_same(0, r"{\q2}H\nM", r"{\q2}H\NM");
}

#[test]
fn a_wrap_tag_rules_only_the_soft_newlines_after_it() {
    assert_same(0, r"H\nM{\q2}H\nM", r"H M{\q2}H\NM");
    assert_same(0, r"{\q2}H\nM{\q1}H\nM", r"{\q2}H\NM{\q1}H M");
}

#[test]
fn a_wrap_tag_without_a_valid_style_goes_back_to_the_script() {
    for tag in [r"\q9", r"\q-1", r"\q"] {
        assert_same(2, &format!(r"{{\q0{tag}}}H\nM"), r"H\NM");
        assert_same(0, &format!(r"{{\q2{tag}}}H\nM"), "H M");
    }
}

#[test]
fn a_banner_starts_with_wrap_style_2() {
    let banner = |text| render_event("WrapStyle: 0", "Banner;10", text);
    assert!(banner(r"H\nM") == banner(r"H\NM"));
    assert!(banner(r"{\q0}H\nM") == banner(r"{\q0}H M"));
    assert!(banner(r"{\q9}H\nM") == banner(r"{\q9}H M"));
}

#[test]
fn the_last_wrap_tag_rules_the_wrapping() {
    assert!(render(0, LONG) != render(2, LONG), "the text is too short");
    assert_same(
        0,
        &format!(r"{{\q2}}{LONG}{{\q0}} H"),
        &format!(r"{{\q0}}{LONG}{{\q0}} H"),
    );
    assert_same(0, &format!(r"{LONG}{{\q2}}"), &format!(r"{{\q2}}{LONG}"));
}

#[test]
fn an_escaped_brace_is_drawn_without_its_backslash() {
    assert_same(0, r"\{H", "{H");
    assert_same(0, r"\}H", "}H");
}

#[test]
fn a_tab_is_a_space() {
    assert_same(0, "H\tM", "H M");
}

#[test]
fn a_backslash_that_escapes_nothing_is_text() {
    for (text, read) in [
        (r"H\\NM", "H\\\nM"),
        (r"H\\{\b1}M", r"H\{\b1}M"),
        (r"\x", r"\x"),
    ] {
        let segments = segment_text_with_tags(text, &TagContext::default(), false);
        assert_eq!(segments.len(), 1, "{text}");
        assert_eq!(&*segments[0].text, read);
    }
}

/// The text of the segments that `text` is split into.
fn texts(text: &str) -> Vec<String> {
    let segments = segment_text_with_tags(text, &TagContext::default(), false);
    segments
        .into_iter()
        .map(|segment| segment.text.to_string())
        .collect()
}

#[test]
fn a_drawing_has_no_escapes() {
    let raw = r"m 0 0 l 9 0\N 9 9\h\p0} z";
    let drawing = format!(r"a\Nb{{\p1}}{raw}{{\p0}}c\N");
    assert_eq!(texts(&drawing), ["a\nb", raw, "c\n"]);
}

#[test]
fn every_block_ends_a_drawing() {
    assert_eq!(texts(r"{\p1}m 0 0{comment}m 5 5"), ["m 0 0", "m 5 5"]);
    assert_eq!(texts(r"{\p1}m 0 0{comment}"), ["m 0 0", ""]);
    assert_eq!(texts(r"{\p1}m 0 0{m 5 5"), ["m 0 0", "{m 5 5"]);
    assert_eq!(texts(r"{\p1}{{m 5 5"), ["{", "{m 5 5"]);
}
