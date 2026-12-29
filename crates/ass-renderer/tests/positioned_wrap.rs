//! Text placed with `\pos` or `\move` wraps to the width between the
//! margins, as in libass, wherever it is placed.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const LONG: &str = "A line of text that is much too long for the frame";

/// Render `text`; its margins leave 600 of 640 pixels around x = 320.
fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,2,2,20,20,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 50).expect("render");
    frame.data().to_vec()
}

/// Placed where it would be anyway, the text looks as if it were not placed.
#[test]
fn placed_text_wraps_like_other_text() {
    let one_line = render(&format!(r"{{\q2}}{LONG}"));
    for (alignment, x, y) in [(2, 320, 350), (7, 20, 10), (6, 620, 180)] {
        for wrap in [0, 1] {
            let free = render(&format!(r"{{\q{wrap}\an{alignment}}}{LONG}"));
            assert!(free != one_line, "the text should wrap");
            let tags = format!(r"\q{wrap}\an{alignment}\pos({x},{y})");
            assert!(render(&format!("{{{tags}}}{LONG}")) == free, "{tags}");
            let tags = format!(r"\q{wrap}\an{alignment}\move({x},{y},{x},{y})");
            assert!(render(&format!("{{{tags}}}{LONG}")) == free, "{tags}");
        }
    }
}

#[test]
fn placed_text_does_not_wrap_with_wrap_style_2() {
    let placed = render(&format!(r"{{\q2\pos(320,350)}}{LONG}"));
    assert!(placed == render(&format!(r"{{\q2}}{LONG}")));
}
