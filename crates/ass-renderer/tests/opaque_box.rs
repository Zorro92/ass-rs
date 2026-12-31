//! `BorderStyle: 3` puts an opaque box behind the text as libass does: every
//! glyph gets a box as wide as its advance and as tall as its line, grown by
//! the border, that is turned, stretched and blurred with the text.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

fn render(text: &str) -> Vec<u8> {
    render_at(200.0, text)
}

/// Render `text` at the column `x` with white 40 px Arial over blue boxes, 4 px
/// bigger than the text on each side, with green shadows.
fn render_at(x: f32, text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes\nWrapStyle: 2\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00FF0000,&H0000FF00,0,0,0,0,100,100,0,0,3,4,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\an7\\pos({x},150)}}{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// A colour of the test style, told from its three channels.
#[derive(Clone, Copy)]
enum Part {
    Text,
    Box,
    Shadow,
}

fn pixels(frame: &[u8], part: Part) -> Vec<(i32, i32)> {
    let colour = match part {
        Part::Text => [255, 255, 255, 255],
        Part::Box => [0, 0, 255, 255],
        Part::Shadow => [0, 255, 0, 255],
    };
    frame
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, px)| *px == colour)
        .map(|(i, _)| ((i % W) as i32, (i / W) as i32))
        .collect()
}

/// First and last columns and rows of the solid pixels of `part`.
fn extent(frame: &[u8], part: Part) -> [i32; 4] {
    let hits = pixels(frame, part);
    let edges = |pick: fn(&(i32, i32)) -> i32| {
        let min = hits.iter().map(pick).min().expect("pixels");
        (min, hits.iter().map(pick).max().expect("pixels"))
    };
    let ((x0, x1), (y0, y1)) = (edges(|p| p.0), edges(|p| p.1));
    [x0, x1, y0, y1]
}

fn assert_near(actual: [i32; 4], expected: [i32; 4], what: &str) {
    assert!(
        actual.iter().zip(expected).all(|(a, e)| (a - e).abs() <= 1),
        "{what}: {actual:?}, expected {expected:?}"
    );
}

/// The advance of `H` in 40 px Arial: 1479 of 2048 units, whose ascent and
/// descent add up to 2288.
const H: i32 = 26;

#[test]
fn the_box_covers_the_advance_and_the_line_height() {
    let expected = [196, 200 + H + 3, 146, 193];
    assert_near(extent(&render("H"), Part::Box), expected, "H");
    let dash = extent(&render("-"), Part::Box);
    assert_eq!(dash[2..], extent(&render("H"), Part::Box)[2..], "rows of -");
}

#[test]
fn hard_spaces_are_boxed_and_trimmed_spaces_are_not() {
    let plain = extent(&render("H"), Part::Box);
    let hard = extent(&render(r"H\h\h"), Part::Box);
    assert!(hard[1] > plain[1] + 15, "{hard:?} vs {plain:?}");
    assert!(render("H   ") == render("H"), "trailing spaces");
}

#[test]
fn the_box_turns_with_the_text() {
    let long = r"HHHHHHHH";
    let frame = render(&format!(r"{{\frz-30}}{long}"));
    let [x0, x1, y0, y1] = extent(&frame, Part::Box);
    assert!(x1 - x0 > 150 && y1 - y0 > 100, "{:?}", (x0, x1, y0, y1));
    let boxed = pixels(&frame, Part::Box);
    for corner in [(x1 - 20, y0 + 10), (x0 + 20, y1 - 10)] {
        assert!(!boxed.contains(&corner), "{corner:?} is inside the box");
    }
    let turned = extent(&render(r"{\frz-90}HHHHHH"), Part::Box);
    assert_near(turned, [156, 203, 146, 150 + 6 * H + 2], "a quarter turn");
}

#[test]
fn the_box_shears_with_the_text() {
    let frame = render(r"{\fax0.5}H");
    let [x0, x1, ..] = extent(&frame, Part::Box);
    assert_near([x0, x1, 0, 0], [195, 200 + H + 24, 0, 0], "columns");
}

/// libass scales the box by `\fscx`/`\fscy` once more than the text, as
/// VSFilter does.
#[test]
fn the_box_scales_twice() {
    let wide = extent(&render(r"{\fscx200}H"), Part::Box);
    assert_near(wide, [192, 200 + 4 * H + 7, 146, 193], "fscx");
    let tall = extent(&render(r"{\fscy200}H"), Part::Box);
    assert_near(tall, [196, 200 + H + 3, 142, 150 + 160 + 7], "fscy");
}

#[test]
fn letter_spacing_is_boxed() {
    let spaced = extent(&render(r"{\fsp20}HH"), Part::Box);
    assert_near(spaced, [196, 200 + 2 * H + 40 + 3, 146, 193], "HH");
}

#[test]
fn a_box_casts_the_shadow_of_the_box() {
    let frame = render(r"{\shad60}H");
    let shadow = extent(&frame, Part::Shadow);
    assert_near(shadow, [256, 260 + H + 3, 206, 253], "shadow");
    assert_eq!(extent(&frame, Part::Box), extent(&render("H"), Part::Box));
}

/// The box and its shadow turn about (140, 90), not (200, 150).
#[test]
fn a_box_too_large_to_be_drawn_casts_no_shadow() {
    let frame = render("{\\shad6\\bord99999999999}H");
    assert!(!pixels(&frame, Part::Text).is_empty());
    assert!(pixels(&frame, Part::Box).is_empty());
    assert!(pixels(&frame, Part::Shadow).is_empty());
}

#[test]
fn a_shadow_moves_the_centre_a_box_turns_about() {
    let frame = render(r"{\shad60\frz-90}H");
    let boxed = [36, 83, 146, 150 + H + 3];
    assert_near(extent(&frame, Part::Box), boxed, "box");
    let shadow = boxed.map(|edge| edge + 60);
    assert_near(extent(&frame, Part::Shadow), shadow, "shadow");
}

#[test]
fn without_a_border_only_the_shadow_has_a_box() {
    let bare = render(r"{\bord0}H");
    assert!(
        pixels(&bare, Part::Box).is_empty(),
        "a box without a border"
    );
    let frame = render(r"{\bord0\shad60}H");
    assert!(
        pixels(&frame, Part::Box).is_empty(),
        "a box beside the shadow"
    );
    let shadow = extent(&frame, Part::Shadow);
    assert_near(shadow, [259, 260 + H, 209, 250], "shadow");
}

#[test]
fn boxes_lie_under_the_text_of_every_run_and_line() {
    let white = |text: &str| pixels(&render(text), Part::Text).len();
    let one = white(r"{\bord12}HH");
    assert_eq!(white(r"{\bord12}H{\bord12}H"), one, "runs");
    let line = white(r"{\bord12}gg");
    assert_eq!(white(r"{\bord12}gg\Ngg"), 2 * line, "lines");
}

#[test]
fn a_transparent_box_shows_no_seams() {
    let frame = render(r"{\1a&HFF&\3a&H80&}HHHH");
    let alphas: Vec<u8> = (190..310).map(|x| frame[4 * (170 * W + x) + 3]).collect();
    let solid = alphas[20];
    assert!((126..=128).contains(&solid), "alpha {solid}");
    let inside = alphas.iter().filter(|&&a| a == solid).count();
    assert!(inside >= 109, "{inside} even columns in {alphas:?}");
}

#[test]
fn blur_softens_the_box_and_the_text() {
    let frame = render(r"{\blur3}H");
    let sharp = render("H");
    let solid = |frame: &[u8], part| pixels(frame, part).len();
    assert!(
        solid(&frame, Part::Text) * 4 < solid(&sharp, Part::Text),
        "text"
    );
    let row = |frame: &[u8]| {
        (180..200)
            .filter(|x| (1..255).contains(&frame[4 * (170 * W + x) + 3]))
            .count()
    };
    let edge = [194, 195, 196, 197].map(|x| sharp[4 * (170 * W + x) + 3]);
    assert_eq!(edge, [0, 2, 254, 255]);
    assert!(row(&frame) > 5 && row(&sharp) == 2, "box edge");
}

#[test]
fn a_drawing_gets_a_box_of_its_own_size() {
    let frame = render(r"{\p1}m 0 0 l 100 0 100 50 0 50");
    let boxed = extent(&frame, Part::Box);
    assert_near(boxed, [196, 303, 146, 203], "box");
    assert_near(extent(&frame, Part::Text), [200, 299, 150, 199], "drawing");
}

/// One with a point too far away takes up no room, but one of a single point
/// has a box.
#[test]
fn a_drawing_that_cannot_be_read_gets_no_box() {
    let boxed = |drawing| {
        let frame = render(&format!(r"{{\pbo20\p1}}{drawing}"));
        !pixels(&frame, Part::Box).is_empty()
    };
    assert!(boxed("m 0 0"));
    assert!(!boxed("m 0 0 l 4194304 0"));
}

/// Upright text keeps clear of an italic drawing that starts right of the pen.
/// The box of the drawing does not cover that room.
#[test]
fn a_box_leaves_out_the_room_before_upright_text() {
    let frame = render(r"{\i1\p1}m 40 0 l 140 0 140 30 40 30{\p0\i0}H");
    let boxed = pixels(&frame, Part::Box);
    let is_boxed = |columns: core::ops::Range<i32>| boxed.iter().any(|(x, _)| columns.contains(x));
    assert_eq!(
        [196..305, 305..336, 336..340].map(is_boxed),
        [true, false, true]
    );
}

/// The box of a space at the start counts as drawn, so libass lines the run up
/// by the place of the space. That moves in eighths of a pixel, and the letters
/// only move along with it.
#[test]
fn a_run_is_lined_up_by_the_space_it_starts_with() {
    for letter in 'a'..='p' {
        let text = format!(r"\h{letter}");
        assert!(
            render_at(200.0, &text) == render_at(200.03125, &text),
            "{letter}"
        );
    }
}
