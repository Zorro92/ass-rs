//! The order in which the parts of an event are drawn, as in libass
//! (`render_text`): the shadows of all its runs, then their borders, then
//! their fills. Events are drawn one after the other.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const WHITE: [u8; 4] = [255, 255, 255, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

/// Render `events` at the same place: white text, blue borders and green
/// shadows, none by default. The style `Box` has an opaque box of 5 px.
fn render(events: &[&str]) -> Vec<[u8; 4]> {
    let events: Vec<_> = events.iter().map(|text| ("0", *text)).collect();
    render_layers(&events)
}

/// [`render`] for events with their layers.
fn render_layers(events: &[(&str, &str)]) -> Vec<[u8; 4]> {
    let mut script = String::from(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,90,&H00FFFFFF,&H000000FF,&H00FF0000,&H0000FF00,0,0,0,0,100,100,0,0,1,0,0,5,10,10,10,1\nStyle: Box,Arial,90,&H00FFFFFF,&H000000FF,&H000000FF,&H0000FF00,0,0,0,0,100,100,0,0,3,5,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );
    for (layer, text) in events {
        script += &format!(
            "Dialogue: {layer},0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\pos(320,180)}}{text}\n"
        );
    }
    let script = Script::parse(&script).expect("parse");
    let frame = Renderer::new(BackendType::Software, RenderContext::new(640, 360))
        .expect("renderer")
        .render_frame(&script, 100)
        .expect("render");
    let pixels = frame.data().chunks_exact(4);
    pixels.map(|px| [px[0], px[1], px[2], px[3]]).collect()
}

/// Whether every pixel that is `colour` in `before` still is in `after`.
fn keeps(before: &[[u8; 4]], after: &[[u8; 4]], colour: [u8; 4]) -> bool {
    assert!(before.contains(&colour));
    let mut pixels = before.iter().zip(after);
    pixels.all(|(b, a)| *b != colour || *a == colour)
}

#[test]
fn a_border_does_not_cover_the_text_before_it() {
    let text = |tags: &str| render(&[&format!(r"{{{tags}}}HH{{\i1}}H{{\b1}}H")]);
    for tags in ["", r"\frx30"] {
        for softened in ["", r"\blur1", r"\be1"] {
            let bordered = format!(r"\bord12{tags}{softened}");
            assert!(keeps(&text(tags), &text(&bordered), WHITE), "{bordered}");
        }
    }
}

#[test]
fn a_shadow_does_not_cover_the_border_before_it() {
    let bordered = render(&[r"{\bord12}H{\b1}H"]);
    let shadowed = render(&[r"{\bord12}H{\b1\xshad-40}H"]);
    assert!(keeps(&bordered, &shadowed, BLUE));
    assert!(keeps(&bordered, &shadowed, WHITE));
    assert!(shadowed.contains(&GREEN), "the shadow shows elsewhere");
}

#[test]
fn an_opaque_box_does_not_cover_the_border_after_it() {
    let boxed = r"{\rBox}H{\rDefault\bord20}H";
    let bordered = r"{\rBox\3a&HFF&}H{\rDefault\bord20}H";
    assert!(keeps(&render(&[bordered]), &render(&[boxed]), BLUE));
}

#[test]
fn an_event_covers_the_one_before_it() {
    let below = render(&["H"]);
    let both = render(&["H", r"{\1a&HFF&\bord12}H"]);
    assert!(keeps(&below, &both, WHITE), "nothing under the fill");
    let both = render(&["H", r"{\bord40\1c&HFF0000&}I"]);
    assert!(!keeps(&below, &both, WHITE));
}

/// Layers are read like the other whole numbers of a script.
#[test]
fn a_higher_layer_is_drawn_later() {
    let (text, cover) = ("H", r"{\bord40\1c&HFF0000&}I");
    let below = render(&[text]);
    for (high, low) in [
        ("1", "0"),
        ("2x", "1"),
        ("&H10", "9"),
        ("0", "-1"),
        ("1", ""),
    ] {
        let both = render_layers(&[(high, text), (low, cover)]);
        assert!(keeps(&below, &both, WHITE), "{high} over {low}");
        let both = render_layers(&[(low, text), (high, cover)]);
        assert!(!keeps(&below, &both, WHITE), "{low} under {high}");
    }
}
