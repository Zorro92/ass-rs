//! How events and `\r` find their style, as in libass (`ass_lookup_style`).
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// The frame of an event with `text` that asks for the style `asked`, in a
/// script with `styles`: names and font sizes.
fn render(styles: &[(&str, u8)], asked: &str, text: &str) -> Vec<u8> {
    let style = |(name, size): &(&str, u8)| {
        format!("Style: {name},Arial,{size},&H00FFFFFF,&H000000FF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,2,3,2,20,20,20,1\n")
    };
    let styles: String = styles.iter().map(style).collect();
    let script = format!(
        "[Script Info]\nPlayResX: 320\nPlayResY: 180\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n{styles}\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,{asked},,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(320, 180);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    frame.data().to_vec()
}

/// `text` in a style of its own with this font size.
fn sized(size: u8, text: &str) -> Vec<u8> {
    render(&[("Own", size)], "Own", text)
}

/// Assert that an event that asks for `asked` is drawn at the font size `size`.
fn assert_size(styles: &[(&str, u8)], asked: &str, size: u8) {
    let drawn = render(styles, asked, "gText");
    assert!(
        drawn == sized(size, "gText"),
        "{asked} is not of size {size}"
    );
}

const STYLES: &[(&str, u8)] = &[("Sign", 50), ("Default", 30), ("Small", 12)];

#[test]
fn an_unknown_name_stands_for_the_default_style() {
    for name in ["Nothing", "", "sign", "Default"] {
        assert_size(STYLES, name, 30);
    }
}

#[test]
fn stars_before_a_name_mean_nothing() {
    assert_size(STYLES, "*Sign", 50);
    assert_size(STYLES, "**Default", 30);
    let starred = [("Sign", 50), ("**Default", 30)];
    assert_size(&starred, "Default", 30);
    assert_size(&starred, "Nothing", 30);
}

/// Spaces before a name do not.
#[test]
fn spaces_after_a_name_belong_to_it() {
    let styles = [("Default", 30), ("Sign", 50), ("  Sign  ", 12)];
    assert_size(&styles, "Sign", 50);
    assert_size(&styles, " Sign  ", 12);
    assert_size(&styles, "Sign ", 30);
}

#[test]
fn default_can_be_written_in_any_case() {
    for name in ["default", "*DEFAULT"] {
        assert_size(STYLES, name, 30);
        assert_size(&[("default", 50), ("Default", 30)], name, 30);
    }
}

#[test]
fn a_style_without_a_name_is_the_default_one() {
    assert_size(&[("Sign", 50), ("", 30)], "Nothing", 30);
}

#[test]
fn the_last_of_equal_names_counts() {
    let styles = [("Sign", 50), ("Default", 30), ("Sign", 12), ("Default", 40)];
    assert_size(&styles, "Sign", 12);
    assert_size(&styles, "Default", 40);
}

/// It is Arial at a size of 18, however many other styles there are.
#[test]
fn a_script_without_a_default_style_has_the_built_in_one() {
    for styles in [&[][..], &[("Sign", 50), ("Small", 12), ("default", 40)]] {
        assert_size(styles, "Nothing", 18);
        assert_size(styles, "default", 18);
    }
}

#[test]
fn a_reset_takes_only_exact_names() {
    let reset = |styles, name: &str| render(styles, "Small", &format!("{{\\r{name}}}gText"));
    for name in ["*Sign", "sign", "default", "Nothing"] {
        assert!(reset(STYLES, name) == sized(12, "gText"), "{name}");
    }
    assert!(reset(STYLES, "Sign") == sized(50, "gText"));
    assert!(
        reset(&STYLES[2..], "Default") == sized(18, "gText"),
        "built in"
    );
}
