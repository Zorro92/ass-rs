//! `\r` and `\rName` reset the override state the way libass does: to the
//! event's style or to the named one, keeping the tags that apply to the
//! whole event.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const FORMATS: &str = "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding";

/// `Default` plus styles that differ from it in one or more ways.
const STYLES: &str = "Style: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,20,20,20,1\n\
Style: Alt,Times New Roman,64,&H8000FFFF,&H000000FF,&H00FF0000,&H00000000,-1,-1,0,0,120,90,3,0,1,5,3,2,20,20,20,1\n\
Style: Box,Arial,40,&H00FFFFFF,&H000000FF,&H00FF0000,&H00000000,0,0,0,0,100,100,0,0,3,6,0,2,20,20,20,1\n\
Style: Tilt,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,30,1,2,0,2,20,20,20,1\n\
Style: Middle,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,5,20,20,20,1";

/// Render one event in `style` with `text` at 2 s on a 1280×720 frame.
fn render(style: &str, text: &str) -> Vec<u8> {
    let script_text = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\n{FORMATS}\n{STYLES}\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,{style},,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script_text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(1280, 720)).expect("renderer");
    renderer
        .render_frame(&script, 200)
        .expect("render")
        .data()
        .to_vec()
}

fn assert_same(left: &[u8], right: &[u8], what: &str) {
    assert!(left.iter().any(|&b| b != 0), "{what}: nothing was drawn");
    assert!(left == right, "{what}");
}

#[test]
fn named_reset_draws_in_that_style() {
    assert_same(
        &render("Default", "{\\rAlt}Reset"),
        &render("Alt", "Reset"),
        "\\rAlt draws like an Alt event (font, size, colours, alpha, weight, scale, spacing, border, shadow)",
    );
}

#[test]
fn named_reset_takes_the_border_style_of_that_style() {
    assert_same(
        &render("Default", "{\\rBox}Reset"),
        &render("Box", "Reset"),
        "\\rBox draws the opaque box of BorderStyle 3",
    );
}

#[test]
fn named_reset_takes_the_angle_of_that_style() {
    assert_same(
        &render("Default", "{\\rTilt}Reset"),
        &render("Default", "{\\frz30}Reset"),
        "\\rTilt rotates by the style's 30° angle",
    );
}

#[test]
fn overrides_after_a_named_reset_still_apply() {
    assert_same(
        &render("Default", "{\\rAlt\\c&H00FF00&\\bord1\\alpha&H00&}Reset"),
        &render("Alt", "{\\c&H00FF00&\\bord1\\alpha&H00&}Reset"),
        "tags after \\rAlt override the Alt style",
    );
}

#[test]
fn plain_reset_returns_to_the_event_style() {
    let plain = render("Default", "Reset");
    assert_same(
        &render(
            "Default",
            "{\\c&H0000FF&\\fs80\\bord8\\frz20\\fscx150\\blur2\\be1\\fax0.3\\t(\\fs10)\\r}Reset",
        ),
        &plain,
        "\\r drops every per-character override",
    );
    assert_same(
        &render("Default", "{\\rAlt\\r}Reset"),
        &plain,
        "\\r after \\rAlt returns to the event's style",
    );
}

#[test]
fn unknown_or_differently_cased_names_reset_to_the_event_style() {
    let plain = render("Default", "Reset");
    for tag in ["\\rMissing", "\\ralt", "\\rALT", "\\r Alt", "\\rAlt(1)"] {
        assert_same(
            &render("Default", &format!("{{\\fs80{tag}}}Reset")),
            &plain,
            &format!("{tag} names no style"),
        );
    }
}

#[test]
fn blanks_and_empty_parentheses_after_a_style_name_do_not_count() {
    let alt = render("Alt", "Reset");
    for tag in ["\\rAlt ", "\\rAlt  ", "\\rAlt( )", "\\r(Alt)"] {
        assert_same(
            &render("Default", &format!("{{{tag}}}Reset")),
            &alt,
            &format!("{tag:?} names Alt"),
        );
    }
}

#[test]
fn reset_keeps_event_wide_tags() {
    assert_same(
        &render(
            "Default",
            "{\\pos(300,200)\\an7\\fad(0,0)\\clip(0,0,1280,600)\\c&H0000FF&\\r}Reset",
        ),
        &render(
            "Default",
            "{\\pos(300,200)\\an7\\fad(0,0)\\clip(0,0,1280,600)}Reset",
        ),
        "\\r keeps \\pos, \\an, \\fad and \\clip",
    );
}

#[test]
fn reset_applies_only_to_the_text_after_it() {
    let mixed = render("Default", "{\\c&H0000FF&}red {\\r}white");
    let all_white = render("Default", "red white");
    assert!(mixed != all_white, "the text before \\r keeps its override");
}

#[test]
fn overrides_after_a_named_reset_replace_its_angle() {
    assert_same(
        &render("Default", "{\\rTilt\\frz10}Reset"),
        &render("Default", "{\\frz10}Reset"),
        "\\frz after \\rTilt wins over the style's angle",
    );
}

#[test]
fn each_named_reset_in_an_event_uses_its_own_style() {
    assert_same(
        &render("Default", "{\\rAlt}A{\\rTilt}B"),
        &render("Default", "{\\rAlt}A{\\r\\frz30}B"),
        "\\rTilt after \\rAlt still finds Tilt",
    );
}

/// A reset moves no event, but an alignment that does not exist after it
/// stands for the alignment of the style it names.
#[test]
fn an_invalid_alignment_takes_the_style_of_the_reset_before_it() {
    let bottom = render("Default", "Reset");
    let middle = render("Default", "{\\an5}Reset");
    assert!(bottom != middle);
    for (tags, expected) in [
        ("\\rMiddle", &bottom),
        ("\\rMiddle\\an0", &middle),
        ("\\rMiddle\\a", &middle),
        ("\\rMiddle\\an0\\r\\an2", &middle),
        ("\\an0\\rMiddle", &bottom),
        ("\\rMiddle\\r\\an0", &bottom),
        ("\\rNone\\an0", &bottom),
    ] {
        assert_same(
            &render("Default", &format!("{{{tags}}}Reset")),
            expected,
            tags,
        );
    }
}
