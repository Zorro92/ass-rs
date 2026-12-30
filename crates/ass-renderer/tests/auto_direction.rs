//! `Encoding: -1` and `\fe-1` work out the reading direction over the whole
//! text of an event, as libass does for text that was not written for `VSFilter`.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::coverage::RenderBitmap;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A script with `text` in 40 px Arial at the corner of the frame, in a style
/// with this `encoding`. The style `Auto` has the encoding -1 and `Plain` the
/// encoding 1.
fn script(encoding: &str, text: &str) -> String {
    let style = |name: &str, encoding: &str| {
        format!("Style: {name},Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,{encoding}\n")
    };
    let styles = [
        style("Default", encoding),
        style("Auto", "-1"),
        style("Plain", "1"),
    ];
    format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nWrapStyle: 1\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n{}\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n",
        styles.concat()
    )
}

fn renderer() -> Renderer {
    Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer")
}

fn render(encoding: &str, text: &str) -> Vec<u8> {
    let source = script(encoding, text);
    let script = Script::parse(&source).expect("parse");
    let frame = renderer().render_frame(&script, 100).expect("render");
    frame.data().to_vec()
}

/// The columns that the bitmaps of `text` start in, in the order they are
/// drawn.
fn drawn(text: &str) -> Vec<i32> {
    let source = script("-1", text);
    let script = Script::parse(&source).expect("parse");
    let bitmaps = renderer().render_frame_bitmaps(&script, 100);
    let left = |bitmap: &RenderBitmap| match bitmap {
        RenderBitmap::Coverage { x, .. } | RenderBitmap::Rgba { x, .. } => *x,
    };
    bitmaps.expect("render").iter().map(left).collect()
}

fn auto(text: &str) -> Vec<u8> {
    render("-1", text)
}

/// Whether the letters of both frames are at the same places, but for the eighth
/// of a pixel that a run can be off with another letter first in its text.
fn is_alike(a: &[u8], b: &[u8]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 48)
}

/// The columns that pixels of the `colour` start and end in, in the rows given.
fn columns(frame: &[u8], colour: [u8; 3], rows: core::ops::Range<usize>) -> (usize, usize) {
    let pixels = frame.chunks_exact(4).enumerate();
    let hits: Vec<usize> = pixels
        .filter(|(at, pixel)| rows.contains(&(at / W)) && pixel[..3] == colour)
        .map(|(at, _)| at % W)
        .collect();
    let first = *hits.iter().min().expect("pixels");
    (first, *hits.iter().max().expect("pixels"))
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const ALL_ROWS: core::ops::Range<usize> = 0..360;

#[test]
fn a_hebrew_sentence_ends_on_the_left() {
    let frame = auto("שלום עולם.");
    assert!(is_alike(&frame, &render("1", ".שלום עולם")));
    assert!(!is_alike(&frame, &render("1", "שלום עולם.")));
}

#[test]
fn the_first_letter_decides() {
    for text in ["Hello שלום.", "12:30.", "... world"] {
        assert!(is_alike(&auto(text), &render("1", text)), "{text}");
    }
    assert!(is_alike(&auto("- שלום"), &render("1", "שלום -")));
}

#[test]
fn every_paragraph_has_a_direction_of_its_own() {
    let frame = auto(r"שלום!\NHello!");
    assert!(is_alike(&frame, &render("1", r"!שלום\NHello!")));
}

#[test]
fn style_runs_are_put_in_the_order_of_the_line() {
    let frame = auto(r"{\c&H0000FF&}שלום {\c&H00FF00&}עולם {\c&HFF0000&}Hello");
    let [red, green, blue] = [RED, GREEN, BLUE].map(|colour| columns(&frame, colour, ALL_ROWS));
    assert!(
        blue.1 < green.0 && green.1 < red.0,
        "{blue:?} {green:?} {red:?}"
    );
    let plain = render("1", r"{\c&H0000FF&}שלום {\c&H00FF00&}עולם");
    let [red, green] = [RED, GREEN].map(|colour| columns(&plain, colour, ALL_ROWS));
    assert!(red.1 < green.0, "{red:?} {green:?}");
}

#[test]
fn every_line_is_ordered_once_it_is_broken() {
    let word = "שלום שלום שלום שלום שלום ";
    let text = format!(r"{{\c&H0000FF&}}{word}{{\c&H00FF00&}}{word}{{\c&HFF0000&}}Hello");
    let frame = auto(&text);
    let first = [RED, GREEN].map(|colour| columns(&frame, colour, 0..40));
    assert!(first[1].1 < first[0].0, "{first:?}");
    let second = [GREEN, BLUE].map(|colour| columns(&frame, colour, 50..90));
    assert!(second[1].1 < second[0].0, "{second:?}");
}

#[test]
fn drawings_have_a_place_in_the_order() {
    let square = r"{\p1\c&H0000FF&}m 0 0 l 30 0 30 30 0 30{\p0\c&H00FF00&}";
    let frame = auto(&format!("שלום {square} עולם"));
    let [drawing, last] = [RED, GREEN].map(|colour| columns(&frame, colour, ALL_ROWS));
    assert!(last.1 < drawing.0, "{last:?} {drawing:?}");
}

#[test]
fn the_last_encoding_of_the_event_counts() {
    let auto_text = auto("שלום!");
    let plain_text = render("1", "שלום!");
    for (encoding, tags, is_auto) in [
        ("1", r"{\fe-1}", true),
        ("-1", r"{\fe1}", false),
        ("1", r"{\fe-1\fe1}", false),
        ("-1", r"{\fe1\fe}", true),
        ("1", r"{\rAuto}", true),
        ("-1", r"{\rPlain}", false),
        ("-1", r"{\rPlain\fe-1}", true),
        ("1", r"{\rAuto\fe1\fe}", true),
        ("-1", r"{\t(\fe1)}", false),
    ] {
        for text in [format!("{tags}שלום!"), format!("שלום!{tags}")] {
            let expected = if is_auto { &auto_text } else { &plain_text };
            assert!(&render(encoding, &text) == expected, "{encoding} {text}");
        }
    }
}

#[test]
fn runs_are_drawn_in_the_order_of_the_text() {
    let columns = drawn(r"{\c&H0000FF&}שלום {\c&H00FF00&}עולם {\c&HFF0000&}Hello");
    assert_eq!(columns.len(), 3);
    assert!(
        columns[0] > columns[1] && columns[1] > columns[2],
        "{columns:?}"
    );
}

/// The pieces of a run that read in different directions share their masks: no
/// seams show in a border that is not opaque.
#[test]
fn a_run_is_drawn_as_one() {
    let tags = r"{\bord4\shad3\3a&H80&}";
    assert_eq!(drawn(&format!("{tags}שלום עולם, Hello 12!")).len(), 3);
    assert_eq!(drawn(&format!("{tags}שלום Hello{{\\i1}} Hi שלום")).len(), 6);
    assert_eq!(drawn(&format!(r"{tags}שלום Hello\NHello שלום")).len(), 6);
}

/// How many rows of the frame `text` covers.
fn rows(text: &str) -> usize {
    let frame = auto(text);
    let is_drawn = |row: &&[u8]| row.iter().any(|&value| value > 0);
    frame.chunks_exact(4 * W).filter(is_drawn).count()
}

/// The baseline goes on where the piece of a run to the left ends.
#[test]
fn a_sheared_run_climbs_over_all_directions() {
    let (one, both) = (rows(r"{\fay0.5}Hello"), rows(r"{\fay0.5}Hello שלום"));
    assert!(both > one + 25, "{one} {both}");
    let restarted = rows(r"{\fay0.5}Hello{\fay0.499} שלום");
    assert!(restarted < both - 25, "{restarted} {both}");
}

/// As in libass, the baseline starts over at the place that a run would start at
/// if all of the line read from left to right. The space or the letter before
/// that place makes it the second letter from the left here, and the newline is
/// the leftmost character of its line.
#[test]
fn a_sheared_baseline_starts_over_by_the_order_of_the_text() {
    let whole = rows(r"{\fay1}םםםם");
    let letter = (whole - rows(r"{\fay1}ם")) / 3;
    let lost = |text: &str| (whole + letter / 2 - rows(text)) / letter;
    assert_eq!(lost(r"{\fay1} םםםם"), 1);
    assert_eq!(lost(r"{\fay1}   םםםם"), 1);
    assert_eq!(lost(r"{\fay1}ם{\fay0.999}םםם"), 1);
    assert_eq!(lost(r"{\fay1}ם{\fay0.999}םםם\N"), 0);
    assert_eq!(lost(r"{\fay1}םם{\fay0.999}םם"), 2);
}

/// A line starts in the script of its own text, whatever stood before it.
#[test]
fn letters_join_after_a_space_at_the_start_of_a_line() {
    for start in ["Hello", r"{\i1}ب{\i0}ب"] {
        let line = |space: &str| auto(&format!(r"{start}\N{space}مرحبا"));
        assert!(line(" ") == line(""), "{start}");
    }
    let alone = auto(r"{\an1}ب");
    let last = |text: &str| -> Vec<u8> { auto(text)[4 * W * 320..].to_vec() };
    assert!(last(r"{\an1}{\i1}ب{\i0}ب\Nب") == alone[4 * W * 320..]);
}

/// Once a run lost the spaces at the start of a line or was broken there, no
/// piece of the rest belongs to its karaoke syllable.
#[test]
fn every_piece_after_a_cut_follows_the_syllable() {
    let colours = |text: &str| {
        let source = script("-1", text);
        let script = Script::parse(&source).expect("parse");
        let bitmaps = renderer().render_frame_bitmaps(&script, 100);
        let colour = |bitmap: &RenderBitmap| match bitmap {
            RenderBitmap::Coverage { color, .. } => *color,
            RenderBitmap::Rgba { .. } => [0; 4],
        };
        let colours = bitmaps.expect("render");
        colours.iter().map(colour).collect::<Vec<_>>()
    };
    let (sung, unsung) = ([255; 4], [255, 0, 0, 255]);
    assert_eq!(colours(r"{\k200}12 שלום"), [sung]);
    assert_eq!(colours(r"{\k200} 12 שלום"), [unsung]);
    assert_eq!(colours(r"{\k200}\N 12 שלום"), [unsung]);
    let words = "Hello ".repeat(6);
    assert_eq!(
        colours(&format!(r"{{\k200}}{words}שלום Hello")),
        [sung, unsung]
    );
}
