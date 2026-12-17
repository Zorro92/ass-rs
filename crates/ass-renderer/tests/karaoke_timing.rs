//! Karaoke syllables are timed once, from the karaoke tags, however the text
//! is split into runs by other tag blocks or line breaks.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const FORMATS: &str = "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding";

/// Render a centred event starting at 0 with `text` at `time_cs` on a
/// 1280×720 frame. Sung text is white, unsung text red; with `\\k` a
/// syllable is sung from its start.
fn render(text: &str, time_cs: u32) -> Vec<u8> {
    let script_text = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\n{FORMATS}\nStyle: Default,Arial,48,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script_text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(1280, 720)).expect("renderer");
    renderer
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

/// Pixels of unsung (red) text.
fn unsung(frame: &[u8]) -> usize {
    frame
        .chunks_exact(4)
        .filter(|px| px[3] > 200 && px[0] > 200 && px[1] < 60)
        .count()
}

/// Pixels of sung (white) text.
fn sung(frame: &[u8]) -> usize {
    frame
        .chunks_exact(4)
        .filter(|px| px[3] > 200 && px[0] > 200 && px[1] > 200)
        .count()
}

#[test]
fn a_syllable_split_by_a_tag_block_is_timed_once() {
    let frame = render("{\\k100}ab{\\i0}cd{\\k100}ef", 50);
    let only_ef = render("{\\k100}{\\alpha&HFF&}abcd{\\alpha&H00&\\k100}ef", 50);
    assert!(sung(&frame) > 0, "\"abcd\" is sung");
    assert_eq!(
        unsung(&frame),
        unsung(&only_ef),
        "only \"ef\" is unsung: \"cd\" belongs to the first syllable"
    );
}

#[test]
fn a_syllable_split_by_a_reset_is_timed_once() {
    let frame = render("{\\k100}ab{\\r}cd{\\k100}ef", 50);
    let only_ef = render("{\\k100}{\\alpha&HFF&}abcd{\\alpha&H00&\\k100}ef", 50);
    assert_eq!(
        unsung(&frame),
        unsung(&only_ef),
        "\\r keeps the running syllable"
    );
}

#[test]
fn syllables_on_later_lines_continue_the_timing() {
    let text = "{\\k100}ab\\N{\\k100}cd";
    let second_line = |time_cs| unsung(&render(text, time_cs)[1280 * 360 * 4..]);
    assert!(
        second_line(50) > 0,
        "the second line's syllable starts at 1 s, so it is unsung at 0.5 s"
    );
    assert_eq!(second_line(150), 0, "and sung once it starts");
}

#[test]
fn every_karaoke_tag_starts_a_syllable() {
    for tag in ["k", "K", "kf", "ko"] {
        let text = format!("{{\\bord3\\{tag}100}}ab{{\\{tag}100}}cd");
        assert!(
            render(&text, 50) != render(&text, 250),
            "\\{tag}: the second syllable changes once it is sung"
        );
    }
}
