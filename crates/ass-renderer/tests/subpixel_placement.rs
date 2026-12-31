//! The middle of a run's first letter, or of its drawing, stands at the nearest
//! eighth of a pixel and the other letters whole eighths away from it, as in
//! libass (`quantize_transform`), so slow movement is smooth.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 320;

/// A square of 20 px in the top-left corner of its line.
const SQUARE: &str = r"\an7\p1}m 0 0 l 20 0 20 20 0 20";

/// Render `text` in white without a border or shadow.
fn render(text: &str, time_cs: u32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 320\nPlayResY: 180\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00FFFFFF,&H00FFFFFF,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    Renderer::new(BackendType::Software, RenderContext::new(W as u32, 180))
        .expect("renderer")
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

fn alpha(frame: &[u8], x: usize, y: usize) -> u8 {
    frame[4 * (y * W + x) + 3]
}

/// Alpha in the left and the right column of a square drawn with `tags`.
fn sides(tags: &str) -> (u8, u8) {
    let frame = render(&format!("{{{tags}{SQUARE}"), 0);
    assert_eq!(alpha(&frame, 110, 60), 255, "{tags}: inside");
    (alpha(&frame, 100, 60), alpha(&frame, 120, 60))
}

#[test]
fn a_drawing_covers_part_of_a_pixel() {
    assert_eq!(sides(r"\pos(100,50)"), (255, 0));
    for tags in [r"\pos(100.5,50)", r"\pos(100.5,50)\blur0.001"] {
        let (left, right) = sides(tags);
        assert!(left.abs_diff(128) <= 2, "{tags}: {left}");
        assert!(right.abs_diff(128) <= 2, "{tags}: {right}");
    }
    let frame = render(&format!(r"{{\pos(100,50.25){SQUARE}"), 0);
    assert!(alpha(&frame, 110, 50).abs_diff(191) <= 2, "top row");
    assert!(alpha(&frame, 110, 70).abs_diff(64) <= 2, "bottom row");
}

#[test]
fn the_place_is_rounded_to_an_eighth() {
    assert_eq!(sides(r"\pos(100.05,50)"), sides(r"\pos(100,50)"));
    assert_eq!(sides(r"\pos(100.1,50)"), sides(r"\pos(100.125,50)"));
    assert_ne!(sides(r"\pos(100.1,50)"), sides(r"\pos(100,50)"));
}

/// The square is an eighth of a pixel wider than ten, so its middle lies
/// between two eighths, of which the even one is taken. Its edges are 41.5
/// eighths from the middle with the room that libass adds, which become 42.
#[test]
fn the_middle_is_rounded_and_not_the_edge() {
    let frame = render(r"{\an7\pos(100,50)\p4}m 0 0 l 81 0 81 160 0 160", 0);
    let edges = [99, 100, 109, 110].map(|x| alpha(&frame, x, 60));
    assert_eq!(edges, [32, 255, 255, 32]);
}

/// The size of a shape changes in steps too, as in libass.
#[test]
fn a_little_wider_is_as_wide() {
    let square = sides(r"\pos(100.5,50)");
    assert_eq!(sides(r"\pos(100.5,50)\fscx100.5"), square);
    assert_ne!(sides(r"\pos(100.5,50)\fscx102"), square);
}

/// The left edges of equal letters differ by whole eighths of a pixel, though
/// the letters are as wide as the font says. These are the two stem
/// coverages for each H from libass 0.17.5. The tile approximation
/// makes an eighth of a pixel differ slightly from 32 coverage units.
#[test]
fn letters_are_whole_eighths_apart() {
    let frame = render(r"{\an7\fs37\pos(10.3,50)}HHHHHHHHHH", 0);
    let row: Vec<u8> = (0..W).map(|x| alpha(&frame, x, 65)).collect();
    let edges: Vec<u8> = (1..W - 1)
        .filter(|&x| row[x - 1] == 0 && row[x] > 0 && row[x + 1] == 255)
        .map(|x| row[x])
        .collect();
    assert_eq!(edges.len(), 20, "two stems for each letter: {edges:?}");
    assert_eq!(
        edges,
        [
            251, 154, 29, 188, 60, 220, 124, 26, 155, 58, 187, 90, 251, 154, 29, 188, 60, 220, 92,
            252
        ]
    );
}

#[test]
fn text_moves_by_less_than_a_pixel() {
    let text = |time_cs| render(r"{\an5\move(100,90,110,90)}HOH", time_cs);
    let frames: Vec<_> = (0..4).map(|quarter| text(quarter * 25)).collect();
    for (a, b) in frames.iter().zip(&frames[1..]) {
        assert!(a != b, "a quarter of a pixel between them");
    }
    let shifted: Vec<u8> = text(100);
    let moved_by_one = |i: usize| shifted[i + 4] == frames[0][i];
    assert!((0..shifted.len() - 4).all(moved_by_one));
}

/// The whole and the turned part of a run stay together.
#[test]
fn a_turned_drawing_keeps_its_fraction() {
    let plain = sides(r"\pos(100.5,50)");
    let turned = sides(r"\pos(100.5,50)\org(110.5,60)\frz180");
    assert!(plain.0.abs_diff(turned.0) <= 2 && plain.1.abs_diff(turned.1) <= 2);
    let turned = sides(r"\pos(100.5,50)\org(110.5,60)\fry180");
    assert!(plain.0.abs_diff(turned.0) <= 2 && plain.1.abs_diff(turned.1) <= 2);
}

/// The drawing is about 7/9 as wide as without the tag, which makes it exactly
/// 52.5 steps from the middle to its edges. libass works with fractions, not
/// percentages, and comes out a last digit above that.
#[test]
fn a_moving_scale_is_worked_out_as_a_fraction() {
    let drawn = |tags: &str| {
        let text = format!(r"{{\an5\pos(160,90){tags}\p1}}m 0 0 l 16 0 16 16 0 16");
        render(&text, 100)
    };
    let moving = drawn(r"\t(0,1500,\fscx59.375)");
    assert!(moving == drawn(r"\fscx73"));
    assert!(moving != drawn(r"\fscx72.9"));
}
