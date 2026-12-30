//! How karaoke text is coloured before and while it is sung, as in libass
//! (`render_text` and `ass_process_karaoke_effects`).
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const WIDTH: usize = 640;

/// Render an event of ten seconds at `time_cs`: green when sung and red
/// before, with a blue border of 6 and a shadow of 6 in the same blue.
fn render(text: &str, time_cs: u32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,90,&H0000FF00,&H000000FF,&H00FF0000,&H00FF0000,0,0,0,0,100,100,0,0,1,6,6,5,10,10,10,1\nStyle: Box,Arial,90,&H0000FF00,&H000000FF,&H00FF0000,&HFF000000,0,0,0,0,100,100,0,0,3,6,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    Renderer::new(BackendType::Software, RenderContext::new(WIDTH as u32, 360))
        .expect("renderer")
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

/// The first and last column where `channel` is strong and the others weak.
fn columns(frame: &[u8], channel: usize) -> Option<(usize, usize)> {
    let is_pure = |px: &[u8]| {
        (0..3).all(|c| (px[c] > 200) == (c == channel) && (px[c] < 40) != (c == channel))
    };
    let found = || {
        frame
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, px)| is_pure(px))
            .map(|(i, _)| i % WIDTH)
    };
    Some((found().min()?, found().max()?))
}

const RED: usize = 0;
const GREEN: usize = 1;
const BLUE: usize = 2;

/// Text that is not sung yet at the start of the event.
fn unsung(tags: &str) -> Vec<u8> {
    render(&format!(r"{{{tags}\kt500\k10}}Text"), 0)
}

#[test]
fn unsung_text_has_the_secondary_alpha() {
    let as_primary = |alpha| {
        render(
            &format!(r"{{\1c&H0000FF&\1a&H{alpha}&\2a&H{alpha}&}}Text"),
            0,
        )
    };
    assert!(unsung(r"\2a&H60&\1a&H60&") == as_primary("60"));
    assert!(unsung(r"\alpha&HFF&") == render(r"{\alpha&HFF&}Text", 0));
}

#[test]
fn unsung_text_fades() {
    let faded = r"\fade(128,128,128,0,0,0,0)";
    let red = render(&format!(r"{{\1c&H0000FF&{faded}}}Text"), 0);
    assert!(unsung(faded) == red);
}

#[test]
fn ko_shows_the_border_once_the_text_is_sung() {
    let ko = |time_cs| render(r"{\4c&H00FFFF&\kt100\ko50}Text", time_cs);
    let k = |time_cs| render(r"{\4c&H00FFFF&\kt100\k50}Text", time_cs);
    assert_eq!(columns(&ko(99), BLUE), None, "no border yet");
    assert!(columns(&ko(99), RED).is_some(), "the text in red");
    assert!(columns(&ko(100), GREEN).is_some(), "the text in green");
    assert!(ko(100) == k(100), "like \\k from the start of the syllable");
    let yellow = |frame: &[u8]| {
        let is_yellow = |px: &&[u8]| px[0] > 200 && px[1] > 200 && px[2] < 40;
        frame.chunks_exact(4).filter(is_yellow).count()
    };
    assert!(yellow(&ko(99)) > yellow(&k(99)), "the shadow is not hidden");
}

#[test]
fn ko_shows_the_opaque_box_once_the_text_is_sung() {
    let boxed = r"{\rBox\kt100\ko50}Text";
    assert_eq!(columns(&render(boxed, 99), BLUE), None);
    assert!(columns(&render(boxed, 100), BLUE).is_some());
}

/// Tags that take a run through each way of drawing it.
const PATHS: [&str; 6] = [
    r"\blur0",
    r"\blur0.6",
    r"\u1",
    r"\u1\clip(0,0,640,360)",
    r"\frx0.01",
    r"\be1",
];

/// A sweep starts at the leftmost ink and crosses the advance width: the
/// spaces after a letter are part of the way. (An underline would show it.)
#[test]
fn a_sweep_crosses_the_spaces_after_the_text() {
    for tags in PATHS.into_iter().filter(|tags| !tags.contains(r"\u1")) {
        let at = |time_cs| render(&format!(r"{{{tags}\kf100}}I     {{\k}}I"), time_cs);
        let sides = |frame: Vec<u8>| {
            let sung = columns(&frame, GREEN).expect("sung text");
            (sung.1, columns(&frame, RED).expect("unsung text").0)
        };
        let (sung, unsung) = sides(at(4));
        assert!(unsung <= sung + 1, "{tags}: inside the first I");
        let (sung, unsung) = sides(at(30));
        assert!(unsung > sung + 100, "{tags}: between the two");
    }
}

/// An underline starts left of the first letter, and so does its sweep.
#[test]
fn a_sweep_stands_at_the_same_place_however_it_is_drawn() {
    let edge = |tags: &str| {
        let frame = render(&format!(r"{{{tags}\kf100}}MMMMM"), 45);
        columns(&frame, GREEN).expect("sung text").1
    };
    for tags in PATHS {
        let sharp = edge(if tags.contains(r"\u1") { r"\u1" } else { "" });
        let edge = edge(tags);
        assert!(edge.abs_diff(sharp) <= 1, "{tags}: {edge} {sharp}");
    }
}

#[test]
fn sung_text_has_no_trace_of_the_unsung_colour() {
    for tags in PATHS {
        let frame = render(&format!(r"{{{tags}\kf100}}OOO"), 60);
        let (left, right) = columns(&frame, GREEN).expect("sung text");
        let sung = |i: usize| (left..right).contains(&(i % WIDTH));
        let mut pixels = frame.chunks_exact(4).enumerate();
        assert!(!pixels.any(|(i, px)| sung(i) && px[0] > 8), "{tags}");
    }
}

/// A drawing is drawn at the nearest eighth of a pixel, but it is swept from
/// where it belongs: the edge is at 109.507 here, not at 109.46.
#[test]
fn a_sweep_starts_where_the_drawing_belongs() {
    let square = r"{\an7\pos(100.05,20)\bord0\shad0\kf100\p1}m 0 0 l 22 0 22 20 0 20";
    let frame = render(square, 43);
    let sung = columns(&frame, GREEN).expect("sung");
    assert_eq!(sung, (100, 109));
}

/// Text turned by more than 90 and less than 270 degrees sweeps from right to
/// left, along its reading direction. libass compares the angle as it is.
#[test]
fn a_sweep_of_text_that_is_upside_down_runs_from_the_right() {
    let sides = |tags: &str| {
        let frame = render(&format!(r"{{{tags}\kf100}}HHHHH"), 30);
        let green = columns(&frame, GREEN).expect("sung text");
        (green, columns(&frame, RED).expect("unsung text"))
    };
    for tags in [
        r"\frz180",
        r"\frz135",
        r"\frz540",
        r"\frz180\blur0.6",
        r"\frz180\u1",
    ] {
        let (sung, unsung) = sides(tags);
        assert!(unsung.1 <= sung.0, "{tags}: {sung:?} {unsung:?}");
        assert!(
            unsung.1 - unsung.0 > sung.1 - sung.0,
            "{tags}: 30 % is sung"
        );
    }
    for tags in [r"\frz0", r"\frz45", r"\frz-180", r"\frz315"] {
        let (sung, unsung) = sides(tags);
        assert!(sung.1 <= unsung.0, "{tags}: {sung:?} {unsung:?}");
    }
}

/// libass only sweeps 1 562 500 pixels to the right of the leftmost point of a
/// syllable, and a point behind the camera is further to the left than that.
#[test]
fn a_swept_syllable_that_reaches_behind_the_camera_stays_unsung() {
    let turned = |karaoke, origin| {
        let text = format!(r"{{\{karaoke}10\org({origin},180)\fry60}}Text HiHi");
        let frame = render(&text, 50);
        [GREEN, RED].map(|channel| columns(&frame, channel).is_some())
    };
    assert_eq!(turned("K", 450), [true, false], "before the camera");
    assert_eq!(turned("K", 600), [false, true]);
    assert_eq!(turned("kf", 600), [false, true]);
    assert_eq!(turned("k", 600), [true, false], "not swept");
    assert_eq!(turned("ko", 600), [true, false], "not swept");
}
