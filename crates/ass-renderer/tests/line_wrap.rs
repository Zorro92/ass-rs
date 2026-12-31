//! Where a line that is too wide for the frame breaks, checked against the
//! same text with the breaks written out. The expected breaks are libass's.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render `text` in a frame of 1280 pixels, 1240 of them between the margins.
fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,60,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,5,20,20,30,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(1280, 720);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 50).expect("render");
    frame.data().to_vec()
}

/// Whether `text` wraps by itself at the `|` characters in it, and only there.
fn wraps_at(wrap_style: u8, text: &str) -> bool {
    let wrapped = render(&format!("{{\\q{wrap_style}}}{}", text.replace('|', " ")));
    wrapped == render(&format!("{{\\q2}}{}", text.replace('|', r"\N")))
}

#[test]
fn a_line_of_several_font_sizes_wraps() {
    assert!(wraps_at(
        0,
        r"{\fs40}Small words and {\fs120}much larger|words{\fs40} then small again until the very end of it all"
    ));
    assert!(wraps_at(
        1,
        r"{\fs40}small letters at the very first {\fs110}and large letters|after them"
    ));
}

#[test]
fn a_line_with_a_drawing_wraps() {
    assert!(wraps_at(
        0,
        r"Words with a {\p1}m 0 0 l 300 0 300 60 0 60{\p0} drawing|between them that are long"
    ));
}

/// The word is too long for any line, so the space before it ends a line.
#[test]
fn a_space_before_a_long_word_makes_a_line() {
    let long = "Averylongwordthatisalone";
    let wrapped = render(&format!(r"{{\q0\fs200}} {long} next"));
    assert!(wrapped == render(&format!(r"{{\q2\fs200}} \N{long}\Nnext")));
}

/// Directions are worked out before a line breaks: between two Hebrew words, the
/// exclamation marks at the end of the first line read right to left. A
/// written break ends the paragraph, which puts them behind the word.
#[test]
fn a_line_keeps_the_directions_it_had_before_it_broke() {
    let word = "אבגדהוזחטאבגדהוזחטאבגדהוזחטאבג";
    let wrapped = render(&format!(r"{{\q1}}{word}!! {word}"));
    let far_off = |text: String| {
        let written = render(&text);
        let pairs = wrapped.iter().zip(&written);
        pairs.filter(|(a, b)| a.abs_diff(**b) > 99).count()
    };
    assert_eq!(far_off(format!(r"{{\q2}}!!{word}\N{word}")), 0);
    assert!(far_off(format!(r"{{\q2}}{word}!!\N{word}")) > 1000);
}
