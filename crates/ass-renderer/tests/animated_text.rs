//! A `\t` animates from the values the text has without it, and the text is
//! laid out with the values it has at that moment, as in libass.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render an event of ten seconds at `time_cs`. Its style is 200 % wide and
/// 60 % high with a spacing of 10, a border of 8 and a shadow of 6.
fn render(text: &str, time_cs: u32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00FF0000,&H0000FF00,0,0,0,0,200,60,10,0,1,8,6,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    Renderer::new(BackendType::Software, RenderContext::new(640, 360))
        .expect("renderer")
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

#[test]
fn an_animation_starts_from_the_style() {
    for (target, halfway) in [
        (r"\fscx100", r"\fscx150"),
        (r"\fscy100", r"\fscy80"),
        (r"\fsp0", r"\fsp5"),
        (r"\bord0", r"\bord4"),
        (r"\shad0", r"\shad3"),
    ] {
        let animated = render(&format!(r"{{\t(0,1000,{target})}}Text"), 50);
        assert!(
            animated == render(&format!("{{{halfway}}}Text"), 50),
            "{target}"
        );
    }
}

#[test]
fn an_animation_after_a_named_reset_starts_from_that_style() {
    let animated = render(r"{\bord2\rDefault\t(0,1000,\bord0)}Text", 50);
    assert!(animated == render(r"{\bord4}Text", 50));
}

#[test]
fn text_wraps_at_the_width_it_is_animated_to() {
    let words = "Words that fit on one line";
    let animated = |time_cs| {
        render(
            &format!(r"{{\fscx60\t(1000,2000,\fscx200)}}{words}"),
            time_cs,
        )
    };
    let narrow = render(&format!(r"{{\fscx60}}{words}"), 0);
    let wide = render(&format!(r"{{\fscx200}}{words}"), 0);
    assert!(animated(50) == narrow, "before the animation");
    assert!(animated(300) == wide, "after the animation");
}
