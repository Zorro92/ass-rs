//! `BorderStyle: 4`: one upright box behind the whole event instead of its
//! shadows, in the shadow's colour and grown by its offset.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const WIDTH: usize = 640;

/// The frame with `text` in the style `Boxed` or `Plain`, half a second into
/// an event of one second. Text is white and shadows are green.
fn render(style: &str, text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Plain,Arial,60,&H00FFFFFF,&H00FFFFFF,&H000000FF,&H0000FF00,0,0,0,0,100,100,0,0,1,0,10,7,0,0,0,1\nStyle: Boxed,Arial,60,&H00FFFFFF,&H00FFFFFF,&H000000FF,&H0000FF00,0,0,0,0,100,100,0,0,4,0,10,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:01.00,{style},,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(WIDTH as u32, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 50).expect("render");
    frame.data().to_vec()
}

fn pixel(frame: &[u8], (x, y): (usize, usize)) -> [u8; 4] {
    let at = (y * WIDTH + x) * 4;
    [frame[at], frame[at + 1], frame[at + 2], frame[at + 3]]
}

/// The first and last column and row that have something drawn on them.
fn bounds(frame: &[u8]) -> Option<[usize; 4]> {
    let drawn = frame
        .chunks(4)
        .enumerate()
        .filter(|(_, pixel)| pixel[3] > 0);
    let places = drawn.map(|(at, _)| (at % WIDTH, at / WIDTH));
    places.fold(None, |bounds, (x, y)| {
        let [left, right, top, bottom] = bounds.unwrap_or([x, x, y, y]);
        Some([left.min(x), right.max(x), top.min(y), bottom.max(y)])
    })
}

/// How many pixels of `bounds` are drawn on.
fn filled(frame: &[u8], [left, right, top, bottom]: [usize; 4]) -> usize {
    let rows = (top..=bottom).flat_map(|y| (left..=right).map(move |x| (x, y)));
    rows.filter(|place| pixel(frame, *place)[3] == 255).count()
}

const GREEN: [u8; 4] = [0, 255, 0, 255];

#[test]
fn one_box_lies_behind_all_lines() {
    let frame = render("Boxed", r"{\pos(100,50)}Wide line\NI");
    let bounds = bounds(&frame).expect("box");
    let [left, right, top, bottom] = bounds;
    assert_eq!(
        [left, top],
        [90, 40],
        "the box starts the shadow's offset out"
    );
    assert!((230..250).contains(&(right - left)), "{bounds:?}");
    assert_eq!(bottom - top + 1, 2 * 60 + 2 * 10, "{bounds:?}");
    assert_eq!(
        filled(&frame, bounds),
        (right - left + 1) * (bottom - top + 1)
    );
    let green = frame.chunks(4).filter(|pixel| *pixel == GREEN).count();
    let white = frame.chunks(4).filter(|pixel| *pixel == [255; 4]).count();
    assert!(
        green > 30_000 && white > 2_000,
        "{green} green, {white} white"
    );
}

#[test]
fn the_box_is_neither_turned_nor_clipped() {
    let plain = bounds(&render("Boxed", r"{\pos(100,150)}HHHH")).expect("box");
    let hidden = r"{\pos(100,150)\1a&HFF&\frz40\clip(0,0,20,20)\blur5}HHHH";
    let frame = render("Boxed", hidden);
    assert_eq!(bounds(&frame), Some(plain));
    let [left, right, top, bottom] = plain;
    let area = (right - left + 1) * (bottom - top + 1);
    assert_eq!(
        frame.chunks(4).filter(|pixel| *pixel == GREEN).count(),
        area
    );
}

#[test]
fn a_shadow_to_the_left_does_not_grow_the_box() {
    let bounds =
        |tags: &str| bounds(&render("Boxed", &format!(r"{{\pos(100,50){tags}}}HH"))).expect("box");
    let [left, right, top, bottom] = bounds(r"\shad0");
    assert_eq!([left, top], [100, 50]);
    assert_eq!(
        bounds(r"\xshad-20\yshad4.5"),
        [left, right, top - 5, bottom + 5]
    );
    assert_eq!(
        bounds(r"\shad0\bord3"),
        [left - 3, right + 3, top - 3, bottom + 3]
    );
}

#[test]
fn the_end_of_the_text_decides() {
    let has_box = |style, text: &str| {
        let frame = render(style, text);
        let bounds = bounds(&frame).expect("text");
        filled(&frame, bounds) == (bounds[1] - bounds[0] + 1) * (bounds[3] - bounds[2] + 1)
    };
    assert!(has_box("Boxed", "Text"));
    assert!(!has_box("Plain", "Text"));
    assert!(has_box("Plain", r"Text {\rBoxed}and more"));
    assert!(has_box("Plain", r"Text{\rBoxed}"));
    assert!(!has_box("Boxed", r"Text {\rPlain}and more"));
    assert!(!has_box("Boxed", r"Text{\rPlain}"));
}

#[test]
fn the_box_takes_the_last_shadow_colour_and_the_fade() {
    let corner = |text: &str| pixel(&render("Boxed", text), (91, 41));
    assert_eq!(
        corner(r"{\pos(100,50)}Te{\4c&HFF0000&}xt"),
        [0, 0, 255, 255]
    );
    assert_eq!(
        corner(r"{\pos(100,50)}Text{\4c&HFF0000&}"),
        [0, 0, 255, 255]
    );
    assert_eq!(corner(r"{\pos(100,50)\4a&HFF&}Text"), [0; 4]);
    let [_, green, _, alpha] = corner(r"{\pos(100,50)\fad(1000,0)}Text");
    assert!(
        (126..=129).contains(&green) && green == alpha,
        "{green}, {alpha}"
    );
}

/// The shadow's offset is all that is left of the box around text that is not
/// high, or that spacing puts to the left of where it starts.
#[test]
fn the_box_of_text_without_area_is_as_large_as_the_shadow() {
    let flat = bounds(&render("Boxed", r"{\pos(100,50)\fscy0}HHH")).expect("box");
    assert_eq!([flat[0], flat[2], flat[3]], [90, 40, 59]);
    let width = |text: &str| {
        let frame = render("Boxed", &format!(r"{{\pos(100,50)\1a&HFF&{text}"));
        bounds(&frame).map_or(0, |[left, right, ..]| right + 1 - left)
    };
    let letter = width("}H") - 20;
    let narrow = width(&format!(r"\fsp-{}}}H", letter + 5));
    assert!(
        (15..=16).contains(&narrow),
        "{narrow} pixels, cut to whole ones"
    );
    assert_eq!(width(&format!(r"\fsp-{}}}H", letter + 30)), 0);
}

#[test]
fn an_event_without_text_has_no_box() {
    assert_eq!(bounds(&render("Boxed", r"{\pos(100,50)}")), None);
}

/// Spaces at the ends of a line are not drawn, underlined or not.
#[test]
fn an_event_of_spaces_or_empty_lines_has_no_box() {
    for text in [r"{\bord3}   {\b0}", r"\N\N", r"{\u1}   {\u0}", r" \N "] {
        assert_eq!(bounds(&render("Boxed", text)), None, "{text}");
    }
    assert!(bounds(&render("Boxed", r"\h")).is_some(), "a hard space");
    assert!(bounds(&render("Boxed", r" \Na")).is_some(), "a letter");
}
