//! libass kerns text only when the script's `Kerning` header asks for it,
//! and shapes letter-spaced text one character at a time, without kerning
//! or ligatures.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// Rightmost inked column of `text`, 40 px Arial at the top left of a
/// 640x360 frame, in a script with `header` in its `[Script Info]`.
fn right_edge(renderer: &mut Renderer, header: &str, text: &str) -> usize {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n{header}\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let frame = renderer.render_frame(&script, 100).expect("render");
    let data = frame.data();
    (0..data.len() / 4)
        .filter(|i| data[4 * i + 3] > 127)
        .map(|i| i % W)
        .max()
        .expect("ink")
}

fn renderer() -> Renderer {
    Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer")
}

/// "AVAVAVAV" has seven pairs that Arial kerns by 0.074 em each.
#[test]
fn text_is_kerned_only_when_the_script_asks() {
    let mut renderer = renderer();
    let plain = right_edge(&mut renderer, "", "AVAVAVAV");
    let off = right_edge(&mut renderer, "Kerning: no", "AVAVAVAV");
    let on = right_edge(&mut renderer, "Kerning: yes", "AVAVAVAV");
    assert_eq!(plain, off);
    assert!((12..=22).contains(&(plain - on)), "{plain} and {on}");
    assert_eq!(right_edge(&mut renderer, "", "AVAVAVAV"), plain);
}

#[test]
fn blurred_text_follows_the_kerning_header() {
    let mut renderer = renderer();
    let text = r"{\blur1}AVAVAVAV";
    let on = right_edge(&mut renderer, "Kerning: yes", text);
    let off = right_edge(&mut renderer, "", text);
    assert!((12..=22).contains(&(off - on)), "{off} and {on}");
}

#[test]
fn spaced_text_is_not_kerned() {
    let mut renderer = renderer();
    let text = r"{\fsp4}AVAVAVAV";
    let on = right_edge(&mut renderer, "Kerning: yes", text);
    assert_eq!(on, right_edge(&mut renderer, "", text));
}

/// Arial moves "A" closer to a space before it. The space after a Cyrillic
/// letter counts as Cyrillic, and nothing is kerned across two writing
/// systems.
#[test]
fn letters_are_not_kerned_across_writing_systems() {
    let mut renderer = renderer();
    let mut kerned = |text| {
        let off = right_edge(&mut renderer, "Kerning: no", text);
        off - right_edge(&mut renderer, "Kerning: yes", text)
    };
    assert_eq!(kerned("Ж AЖ AЖ AЖ AЖ A"), 0);
    let latin = kerned("H AH AH AH AH A");
    assert!((8..=14).contains(&latin), "{latin}");
}
