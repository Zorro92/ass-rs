//! A run is as wide as libass makes it: every character's advance plus the
//! letter spacing (`\fsp`, after the last character too), scaled by `\fscx`
//! and not by `\fscy`. Lines align on that width and the next run starts
//! where it ends.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::{Event, Script, Section};
use ass_renderer::backends::BackendType;
use ass_renderer::pipeline::{IntermediateLayer, Pipeline, SoftwarePipeline};
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A script `play_res_x` wide with `text` in 40 px Arial, no border and
/// margins of 0.
fn script_of(play_res_x: u32, text: &str) -> String {
    format!(
        "[Script Info]\nPlayResX: {play_res_x}\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    )
}

/// Render `text` at 640x360 in a script `play_res_x` wide.
fn render_at(play_res_x: u32, text: &str) -> Vec<u8> {
    let script = script_of(play_res_x, text);
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// Leftmost and rightmost inked columns of `text`.
fn ink_columns(text: &str) -> (i32, i32) {
    columns(&render_at(640, text))
}

fn columns(frame: &[u8]) -> (i32, i32) {
    let inked: Vec<usize> = (0..frame.len() / 4)
        .filter(|i| frame[4 * i + 3] > 127)
        .map(|i| i % W)
        .collect();
    let edge = |column: Option<&usize>| i32::try_from(*column.expect("ink")).expect("column");
    (edge(inked.iter().min()), edge(inked.iter().max()))
}

/// Where each run of `text` starts, in pixels.
fn run_starts(text: &str) -> Vec<f64> {
    let script = script_of(640, text);
    let script = Script::parse(&script).expect("parse");
    let mut pipeline = SoftwarePipeline::default();
    pipeline.prepare_script(&script, None).expect("prepare");
    let events: Vec<&Event> = script
        .sections()
        .iter()
        .filter_map(|section| match section {
            Section::Events(events) => Some(events),
            _ => None,
        })
        .flatten()
        .collect();
    let layers = pipeline
        .process_events(&events, 100.into(), &RenderContext::new(640, 360))
        .expect("process");
    layers
        .iter()
        .filter_map(|layer| match layer {
            IntermediateLayer::Text(text) => Some(text.x),
            _ => None,
        })
        .collect()
}

fn assert_near(actual: i32, expected: i32, what: &str) {
    assert!(
        (actual - expected).abs() <= 1,
        "{what}: {actual}, expected {expected}"
    );
}

#[test]
fn right_aligned_text_leaves_room_for_the_last_spacing() {
    let plain = ink_columns(r"{\an9}HHH");
    let spaced = ink_columns(r"{\an9\fsp20}HHH");
    assert_near(spaced.1, plain.1 - 20, "right edge");
    assert_near(spaced.0, plain.0 - 60, "left edge");
}

#[test]
fn centred_text_counts_every_spacing() {
    let plain = ink_columns(r"{\an8}HHH");
    let spaced = ink_columns(r"{\an8\fsp20}HHH");
    assert_near(spaced.0, plain.0 - 30, "left edge");
}

#[test]
fn the_next_run_starts_after_the_spacing() {
    let plain = ink_columns(r"{\an7}HH{\fsp0}H");
    let spaced = ink_columns(r"{\an7\fsp20}HH{\fsp0}H");
    assert_near(spaced.1, plain.1 + 40, "right edge of the second run");
}

#[test]
fn spacing_scales_with_fscx() {
    let plain = ink_columns(r"{\an7\fscx200}HH{\fscx100}H");
    let spaced = ink_columns(r"{\an7\fscx200\fsp20}HH{\fscx100\fsp0}H");
    assert_near(spaced.1, plain.1 + 80, "right edge of the second run");
}

#[test]
fn spacing_does_not_scale_with_fscy() {
    let plain = ink_columns(r"{\an7\fscy200}HHH");
    let spaced = ink_columns(r"{\an7\fscy200\fsp20}HHH");
    assert_near(spaced.1, plain.1 + 40, "right edge");
}

#[test]
fn spacing_is_measured_in_playresx_pixels() {
    let plain = columns(&render_at(160, r"{\an7}HHH"));
    let spaced = columns(&render_at(160, r"{\an7\fsp5}HHH"));
    assert_near(spaced.1, plain.1 + 40, "right edge");
}

#[test]
fn fscx_stretches_from_the_start_of_the_run() {
    let one = ink_columns(r"{\an7}H");
    let wide = ink_columns(r"{\an7\fscx300}H");
    assert_near(wide.0, 3 * one.0, "left edge");
    let right = ink_columns(r"{\an9\fscx300}H");
    assert_near(639 - right.1, 3 * one.0, "gap on the right");
}

#[test]
fn a_run_after_fscx_starts_where_it_ends() {
    let four = ink_columns(r"{\an7}HHHH");
    let mixed = ink_columns(r"{\an7\fscx300}H{\fscx100}H");
    assert_near(mixed.1, four.1, "right edge");
}

#[test]
fn fscy_does_not_change_the_width() {
    let plain = ink_columns(r"{\an9}HHH");
    let flat = ink_columns(r"{\an9\fscy50}HHH");
    assert_near(flat.0, plain.0, "left edge");
    assert_near(flat.1, plain.1, "right edge");
    let plain = ink_columns(r"{\an7}HHH{\fscy100}H");
    let flat = ink_columns(r"{\an7\fscy50}HHH{\fscy100}H");
    assert_near(flat.1, plain.1, "right edge of the second run");
}

/// Each letter's advance is rounded to a 64th of a pixel as wide as it is
/// drawn, not as wide as its height would make it.
#[test]
fn the_next_run_starts_at_the_same_64th_whatever_the_fscy() {
    let plain = run_starts(r"{\an7\1c&H0000FF&}Hamburgefonstiv{\r}H");
    for scale in ["247.2", "60", "13"] {
        let tall = format!(r"{{\an7\fscy{scale}}}Hamburgefonstiv{{\r}}H");
        assert_eq!(run_starts(&tall), plain, "\\fscy{scale}");
    }
    assert_eq!((plain[1] * 64.0).fract(), 0.0);
}

/// At a size of 256, hinted letters are whole pixels wide, so at sizes such as
/// 70.8 one in ten or so ends halfway between two 64ths and goes to the even
/// one. The size has to be exact for that.
#[test]
fn half_a_64th_of_a_letters_width_goes_to_the_even_one() {
    for size in ["70.8", "101.2", "40.4"] {
        let scale: f64 = size.parse::<f64>().expect("size") / 256.0;
        for letter in 'a'..='z' {
            let width = |size: &str| {
                let starts = run_starts(&format!(r"{{\an7\fs{size}}}{letter}{{\r}}H"));
                starts[1] * 64.0
            };
            let expected = (width("256") * scale).round_ties_even();
            assert_eq!(width(size), expected, "{letter} at {size}");
        }
    }
}

/// libass spaces every character, so a mark moves away from its letter.
#[test]
fn a_mark_is_spaced_like_a_letter() {
    let plain = ink_columns("{\\an7}x\u{301}H");
    let spaced = ink_columns("{\\an7\\fsp20}x\u{301}H");
    assert_near(spaced.1, plain.1 + 40, "right edge");
}

/// Three words are 591 px wide with 20 px between the letters and fit on a
/// 640 px line; with 40 px, the `\fsp` value in frame pixels, they would not.
#[test]
fn wrapping_measures_spacing_in_playresx_pixels() {
    let line = columns(&render_at(1280, r"{\an7\fsp40}HHHH HHHH HHHH"));
    assert!(line.1 > 540, "the line ends at {}", line.1);
}

/// Text of no height is not seen, but the text around it keeps its place.
#[test]
fn text_without_height_takes_up_its_width() {
    let plain = ink_columns(r"{\an7}HHHH");
    let flat = ink_columns(r"{\an7}H{\fscy0}HH{\fscy100}H");
    assert_near(flat.1, plain.1, "right edge");
    let spaced = ink_columns(r"{\an7}H{\fscy0\fscx200\fsp5}H{\r}H");
    assert_near(spaced.1, plain.1 + 10, "right edge after wide flat text");
    let gap = render_at(640, r"{\an7}H{\fscy0}HH{\fscy100}H");
    let inside = |i: &usize| (45..75).contains(&(i % W));
    let mut pixels = (0..gap.len() / 4).filter(inside);
    assert!(pixels.all(|i| gap[4 * i + 3] == 0));
}

#[test]
fn text_without_height_adds_none_to_its_line() {
    let plain = render_at(640, r"{\an7}\h{\r}H");
    let flat = render_at(640, r"{\an7\fscy0\fscx10\fs400}\h{\r}H");
    let top = |frame: &[u8]| frame.iter().skip(3).step_by(4).position(|&a| a > 127);
    assert_eq!(top(&flat).map(|i| i / W), top(&plain).map(|i| i / W));
}
