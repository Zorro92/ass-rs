//! The Dialogue Effect field moves events as libass moves them: `Banner`
//! slides an unwrapped line across the frame, and `Scroll up`/`Scroll down`
//! move the text through a band it is cut to. The delay is milliseconds per
//! pixel of the layout resolution, at least one.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

fn render(effect: &str, text: &str, time_cs: u32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nLayoutResX: 640\nLayoutResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,8,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,{effect},{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

/// Leftmost, topmost, rightmost and bottommost inked pixels, if any.
fn ink_box(frame: &[u8]) -> Option<(usize, usize, usize, usize)> {
    let inked: Vec<(usize, usize)> = (0..frame.len() / 4)
        .filter(|i| frame[4 * i + 3] > 0)
        .map(|i| (i % W, i / W))
        .collect();
    Some((
        inked.iter().map(|p| p.0).min()?,
        inked.iter().map(|p| p.1).min()?,
        inked.iter().map(|p| p.0).max()?,
        inked.iter().map(|p| p.1).max()?,
    ))
}

#[test]
fn a_banner_enters_from_the_right() {
    let frame = render("Banner;10", "MMMM", 100);
    let (left, ..) = ink_box(&frame).expect("ink");
    assert!(
        (538..=546).contains(&left),
        "left edge at {left}, expected ~540"
    );
}

#[test]
fn a_left_to_right_banner_enters_from_the_left() {
    let (.., right, _) = ink_box(&render("Banner;10;1", "MMMM", 100)).expect("ink");
    assert!(
        (94..=101).contains(&right),
        "right edge at {right}, expected ~100"
    );
}

#[test]
fn a_banner_is_not_wrapped() {
    let text = "a line far too long to fit across the frame without any wrapping at all";
    let (_, top, _, bottom) = ink_box(&render("Banner;1", text, 10)).expect("ink");
    assert!(bottom - top < 45, "one line expected, ink {top}..{bottom}");
}

#[test]
fn scroll_up_rises_from_the_band_bottom_and_is_cut_to_it() {
    let (_, top, _, bottom) = ink_box(&render("Scroll up;100;300;10", "MMMM", 50)).expect("ink");
    assert!(
        (250..=262).contains(&top),
        "top at {top}, expected ~250 plus bearing"
    );
    assert!(bottom < 300, "cut at the band bottom, ink to {bottom}");
}

#[test]
fn scroll_down_falls_from_the_band_top_and_is_cut_to_it() {
    let (_, top, _, bottom) = ink_box(&render("Scroll down;300;100;10", "MMMM", 50)).expect("ink");
    assert!(top >= 100, "cut at the band top, ink from {top}");
    assert!(
        (140..=150).contains(&bottom),
        "bottom at {bottom}, expected near 150"
    );
}

#[test]
fn a_zero_delay_is_one_millisecond_per_pixel() {
    let (left, ..) = ink_box(&render("Banner;0", "MMMM", 10)).expect("ink");
    assert!(
        (538..=546).contains(&left),
        "left edge at {left}, expected ~540"
    );
}

#[test]
fn unknown_effects_change_nothing() {
    assert_eq!(render("Karaoke", "MMMM", 100), render("", "MMMM", 100));
}

/// The rotated box in libass has a one-pixel fringe of coverage 2.
#[test]
fn a_moved_event_turns_about_where_it_is() {
    let turned = |effect, tags| {
        let text = format!(r"{{\an7\pos(100,100){tags}\p1}}m 0 0 l 100 0 100 50 0 50");
        ink_box(&render(effect, &text, 100)).expect("ink")
    };
    assert_eq!(
        turned("Scroll down;0;360;10", r"\frz-90"),
        (49, 49, 100, 150)
    );
    assert_eq!(turned("Banner;10", r"\frz-90"), (489, 99, 540, 200));
    assert_eq!(
        turned("Banner;10", r"\org(540,150)\frz-90"),
        (539, 149, 590, 250)
    );
}
