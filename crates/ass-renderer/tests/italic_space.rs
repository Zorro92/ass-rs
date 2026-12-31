//! Where italic text ends and upright text follows, the last italic letter
//! takes as much room as it covers, as in libass (`retrieve_glyphs`), so its
//! slant does not reach into the upright text.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::pipeline::font_set::FontSet;
use ass_renderer::pipeline::shaping::{shape_text_with_style, ShapeStyle, ShapedText};
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 1280;

/// Render `text` at 1280x720, 200 px Arial with no border and margins of 0.
fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,200,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(1280, 720)).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// First and last column of the blue ink of `text`, the letter to look for.
fn blue_columns(text: &str) -> (f32, f32) {
    let frame = render(text);
    let mut columns: Vec<usize> = (0..frame.len() / 4)
        .filter(|i| frame[4 * i + 3] > 127 && frame[4 * i] < 64)
        .map(|i| i % W)
        .collect();
    columns.sort_unstable();
    let first = *columns.first().expect("blue ink");
    let last = *columns.last().expect("blue ink");
    (first as f32, last as f32 + 1.0)
}

fn shape(text: &str, italic: bool) -> ShapedText {
    let style = ShapeStyle {
        italic,
        ..ShapeStyle::default()
    };
    shape_text_with_style(text, "Arial", 200.0, style, &FontSet::system()).expect("shape")
}

/// How far an italic `f` reaches over the room of the next letter.
fn overhang() -> f32 {
    let f = shape("f", true);
    let overhang = f.ink_max - f.width;
    assert!(overhang > 5.0, "the f reaches {overhang} px over");
    overhang
}

/// The left edge of an upright `H` whose run starts at `x`.
fn h_at(x: f32) -> f32 {
    x + shape("H", false).ink_min
}

#[track_caller]
fn assert_near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= 1.0,
        "{actual}, expected {expected}"
    );
}

const BLUE_H: &str = r"{\i0\c&HFF0000&}H";

#[test]
fn upright_text_starts_after_the_slant() {
    let (left, _) = blue_columns(&format!(r"{{\i1}}Hf{BLUE_H}"));
    assert_near(left, h_at(shape("Hf", true).ink_max));
}

#[test]
fn spaces_after_the_last_italic_letter_move_along() {
    let spaced = h_at(shape("f ", true).width + overhang());
    let (left, _) = blue_columns(&format!(r"{{\i1}}f {BLUE_H}"));
    assert_near(left, spaced);
    let (left, _) = blue_columns(&format!(r"{{\i1}}f{{\c&HFF&}} {BLUE_H}"));
    assert_near(left, spaced);
}

/// Characters without a width of their own are passed over, but not a space
/// with a line along it.
#[test]
fn the_last_character_with_ink_gets_the_room() {
    let f = shape("f", true).width;
    let empty = r"{\p1}m 10 10{\p0}";
    for unseen in ["\u{200b}", "\u{200c}", empty] {
        let (left, _) = blue_columns(&format!(r"{{\i1}}f{unseen}{BLUE_H}"));
        assert_near(left, h_at(f + overhang()));
    }
    let (left, _) = blue_columns(&format!(r"{{\i1}}f{{\u1}} {{\u0}}{BLUE_H}"));
    assert_near(left, h_at(shape("f ", true).width));
}

/// An underline is as long as its letter is wide without the letter spacing.
#[test]
fn lined_letters_take_as_much_room_as_their_line() {
    let width = |text| shape(text, true).width;
    let (left, _) = blue_columns(&format!(r"{{\i1\u1\fsp-30}}a {{\u0\fsp0}}{BLUE_H}"));
    assert_near(left, h_at(width("a ") - 30.0));
    let (left, _) = blue_columns(&format!(r"{{\i1\s1\fsp-30}}aa{{\s0\fsp0}}{BLUE_H}"));
    assert_near(left, h_at(width("aa") - 30.0));
}

/// A character that joined the letter before it is measured, but not placed.
#[test]
fn a_part_of_a_letter_keeps_the_room_from_it() {
    let (left, _) = blue_columns(&format!("{{\\i1}}f\u{301}{BLUE_H}"));
    assert_near(left, h_at(shape("f\u{301}", true).width));
}

#[test]
fn letters_that_stay_in_their_room_get_no_more() {
    let (left, _) = blue_columns(&format!(r"{{\i1}}a{BLUE_H}"));
    let a = shape("a", true);
    assert!(a.ink_max < a.width);
    assert_near(left, h_at(a.width));
}

#[test]
fn letter_spacing_makes_room_for_the_slant() {
    let (left, _) = blue_columns(&format!(r"{{\i1\fsp30}}f{{\fsp0}}{BLUE_H}"));
    assert_near(left, h_at(shape("f", true).width + 30.0));
    let (left, _) = blue_columns(&format!(r"{{\i1\fsp-10}}f{{\fsp0}}{BLUE_H}"));
    assert_near(left, h_at(shape("f", true).ink_max));
}

#[test]
fn fscx_stretches_the_room() {
    let (left, _) = blue_columns(&format!(r"{{\i1\fscx200}}f{{\fscx100}}{BLUE_H}"));
    assert_near(left, h_at(2.0 * shape("f", true).ink_max));
}

/// Only upright text that comes later makes room, wherever it is.
#[test]
fn italic_text_at_the_end_gets_no_room() {
    let (left, _) = blue_columns(r"{\an9\i1\c&HFF0000&}f");
    let (moved, _) = blue_columns(r"{\an9\i1\c&HFF0000&}f\N{\i0\c&HFFFFFF&}a");
    assert_near(left - moved, overhang());
}

/// A line break has a style of its own.
#[test]
fn an_upright_line_break_ends_italic_text() {
    let (left, _) = blue_columns(r"{\an9\i1\c&HFF0000&}f\N{\c&HFFFFFF&}a");
    let (moved, _) = blue_columns(r"{\an9\i1\c&HFF0000&}f{\i0}\N{\i1\c&HFFFFFF&}a");
    assert_near(left - moved, overhang());
}

/// Of the lines an italic run is cut into, only the last ends the italics.
#[test]
fn only_the_last_line_of_a_run_gets_room() {
    let (left, _) = blue_columns(r"{\an9\i1\c&HFF0000&}f\N{\c&HFFFFFF&}f{\i0}\Na");
    let (same, _) = blue_columns(r"{\an9\i1\c&HFF0000&}f\N{\c&HFFFFFF&}f");
    assert_near(left, same);
    let broken = blue_columns(r"{\an9\i1\c&HFF0000&}f\N ff{\i0\c&HFFFFFF&}\Na");
    assert_near(broken.1, 1280.0);
    let wrapped = r"{\an9\q1\i1\c&HFF0000&}Hnnnnnnnnnnnf f";
    let (plain, _) = blue_columns(wrapped);
    let (ended, _) = blue_columns(&format!(r"{wrapped}{{\i0\c&HFFFFFF&}}a"));
    assert_near(plain, ended);
}

/// A drawing counts as a letter. It is not slanted, but one that starts right
/// of the pen reaches over its room.
#[test]
fn an_italic_drawing_takes_the_room_it_covers() {
    let shifted = r"\p1}m 40 0 l 140 0 140 60 40 60{\p0";
    let (left, _) = blue_columns(&format!(r"{{\i1{shifted}}}{BLUE_H}"));
    assert_near(left, h_at(140.0));
    let (left, _) = blue_columns(&format!(r"{{\i1\fscx200{shifted}\fscx100}}{BLUE_H}"));
    assert_near(left, h_at(280.0));
    let (left, _) = blue_columns(&format!(r"{{{shifted}}}{BLUE_H}"));
    assert_near(left, h_at(100.0));
    let (left, _) = blue_columns(&format!(
        r"{{\i1\p1}}m -40 0 l 60 0 60 60 -40 60{{\p0}}{BLUE_H}"
    ));
    assert_near(left, h_at(100.0));
}
