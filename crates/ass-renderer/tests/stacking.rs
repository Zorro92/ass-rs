//! Events that would cover each other are moved apart, as in libass
//! (`fix_collisions`): each one keeps clear of the boxes of the events
//! placed before it, in whole pixels and without a gap.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// An event: layer, start and end in seconds, tags. It draws a red, green or
/// blue box of 100 by 40 pixels, by its place in the script.
type Line<'a> = (u32, u32, u32, &'a str);

const COLOURS: [&str; 3] = [r"\c&H0000FF&", r"\c&H00FF00&", r"\c&HFF0000&"];

/// A script with a margin of 10 pixels all around and no borders.
fn script_of(lines: &[Line]) -> String {
    let mut script = String::from(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&HFF000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );
    for ((layer, start, end, tags), colour) in lines.iter().zip(COLOURS.iter().cycle()) {
        script.push_str(&format!(
            "Dialogue: {layer},0:00:{start:02}.00,0:00:{end:02}.00,Default,,0,0,0,,{{{colour}{tags}\\p1}}m 0 0 l 100 0 100 40 0 40\n"
        ));
    }
    script
}

fn new_renderer(scale: u32) -> Renderer {
    let context = RenderContext::new(640 * scale, 360 * scale);
    Renderer::new(BackendType::Software, context).expect("renderer")
}

/// The first and last row plus one of each colour at `seconds`.
fn rows_at(renderer: &mut Renderer, script: &str, seconds: u32) -> [Option<(usize, usize)>; 3] {
    let script = Script::parse(script).expect("parse");
    let frame = renderer
        .render_frame(&script, seconds * 100)
        .expect("render");
    let row_bytes = frame.width() as usize * 4;
    [0, 1, 2].map(|colour| {
        let mut rows = frame
            .data()
            .chunks_exact(row_bytes)
            .enumerate()
            .filter(|(_, row)| row.chunks_exact(4).any(|pixel| pixel[colour] > 128))
            .map(|(y, _)| y);
        let first = rows.next()?;
        Some((first, rows.next_back().unwrap_or(first) + 1))
    })
}

/// The rows of each colour in a new renderer at one second.
fn rows(lines: &[Line]) -> [Option<(usize, usize)>; 3] {
    rows_at(&mut new_renderer(1), &script_of(lines), 1)
}

/// The rows of events that all show at once, with `tags` each.
fn rows_of<const N: usize>(tags: [&str; N]) -> [Option<(usize, usize)>; 3] {
    rows(&tags.map(|tags| (0, 0, 5, tags)))
}

#[test]
fn events_stack_without_a_gap() {
    let up = [Some((310, 350)), Some((270, 310)), Some((230, 270))];
    assert_eq!(rows_of(["", "", ""]), up);
    let down = [Some((10, 50)), Some((50, 90)), Some((90, 130))];
    assert_eq!(rows_of([r"\an8"; 3]), down);
    let middle = [Some((160, 200)), Some((200, 240)), Some((240, 280))];
    assert_eq!(rows_of([r"\an5"; 3]), middle);
}

/// The alignment that says where an event goes also says which way it moves.
#[test]
fn the_first_alignment_says_which_way_an_event_moves() {
    let rows = rows_of([r"\an8\an2", r"\a6\an2", ""]);
    assert_eq!(rows, [Some((10, 50)), Some((50, 90)), Some((310, 350))]);
}

/// The border counts as whole pixels, halves rounded up, whether it can be
/// seen or not.
#[test]
fn borders_keep_events_apart() {
    for (border, up) in [("5", 5), ("4.5", 5), ("4.4", 4)] {
        let tags = format!(r"\bord{border}");
        let rows = rows_of([&tags, ""]);
        assert_eq!(rows[1], Some((270 - up, 310 - up)), "{tags} below");
        let rows = rows_of(["", &tags]);
        assert_eq!(rows[1], Some((270 - up, 310 - up)), "{tags} above");
    }
    assert_eq!(rows_of([r"\xbord20", ""])[1], Some((270, 310)));
    assert_eq!(rows_of([r"\ybord20", ""])[1], Some((250, 290)));
}

/// Of the boxes at 10..110 and 270..370, the borders have to fill the 160
/// pixels between them, and one more, to push one of them away.
#[test]
fn borders_count_sideways_too() {
    let (beside, above) = (Some((310, 350)), Some((270, 310)));
    assert_eq!(rows_of([r"\xbord160", r"\an1"])[1], beside);
    assert_eq!(rows_of([r"\xbord161", r"\an1"])[1], above);
    assert_eq!(rows_of([r"\an1\xbord10", r"\xbord150"])[1], beside);
    assert_eq!(rows_of([r"\an1\xbord10", r"\xbord151"])[1], above);
}

#[test]
fn placed_and_animated_events_do_not_stack() {
    let bottom = Some((310, 350));
    for tags in [
        r"\pos(320,350)",
        r"\move(320,350,320,350)",
        r"\org(0,0)",
        r"\t(\fscx100)",
        r"\t(0,1,2,3,\fscx100)",
    ] {
        assert_eq!(rows_of(["", tags])[1], bottom, "{tags}");
        assert_eq!(rows_of([tags, ""])[1], bottom, "after {tags}");
    }
    assert_ne!(rows_of(["", r"\pos(9)"])[1], bottom, "no place");
}

#[test]
fn an_event_without_a_size_takes_no_room() {
    let bottom = Some((310, 350));
    assert_eq!(rows_of([r"\fscx0", ""])[1], bottom);
    assert_eq!(rows_of([r"\bord3\fscx0", ""])[1], Some((267, 307)));
}

/// Neither the spaces of a line nor empty lines keep other events away.
#[test]
fn a_blank_event_takes_no_room() {
    let shown = script_of(&[(0, 0, 5, "")]);
    let event = shown.lines().last().expect("event");
    for text in ["{\\bord3}   ", "{\\bord3}\\N\\N"] {
        let blank = format!("Dialogue: 0,0:00:00.00,0:00:05.00,Default,,0,0,0,,{text}");
        let script = shown.replace(event, &format!("{blank}\n{event}"));
        let rows = rows_at(&mut new_renderer(1), &script, 1);
        assert_eq!(rows[0], Some((310, 350)), "{text}");
    }
}

#[test]
fn events_on_different_layers_do_not_stack() {
    let rows = rows(&[(0, 0, 5, ""), (1, 0, 5, r"\an3"), (1, 0, 5, r"\an3")]);
    assert_eq!(rows, [Some((310, 350)), Some((310, 350)), Some((270, 310))]);
}

/// Events that show for the first time in the same frame are placed in the
/// order of the script, not of their start.
#[test]
fn new_events_are_placed_in_script_order() {
    let rows = rows(&[(0, 1, 5, ""), (0, 0, 5, "")]);
    assert_eq!(rows, [Some((310, 350)), Some((270, 310)), None]);
}

/// What does not fit in the frame is cut off: the ninth box half, the tenth
/// all of it.
#[test]
fn events_stack_past_the_edge_of_the_frame() {
    let lines = [(0, 0, 5, ""); 10];
    let nine = [Some((70, 350)), Some((30, 310)), Some((0, 270))];
    assert_eq!(rows(&lines[..9]), nine);
    assert_eq!(rows(&lines), nine);
}

const LOWER_ENDS_FIRST: [Line; 3] = [(0, 0, 5, ""), (0, 2, 20, ""), (0, 8, 20, "")];

/// An event keeps its place when the one it made room for ends, and a later
/// one takes the free room.
#[test]
fn events_keep_their_place_while_they_show() {
    let script = script_of(&LOWER_ENDS_FIRST);
    let (bottom, second) = (Some((310, 350)), Some((270, 310)));
    let renderer = &mut new_renderer(1);
    assert_eq!(rows_at(renderer, &script, 1), [bottom, None, None]);
    assert_eq!(rows_at(renderer, &script, 3), [bottom, second, None]);
    assert_eq!(rows_at(renderer, &script, 6), [None, second, None]);
    assert_eq!(rows_at(renderer, &script, 9), [None, second, bottom]);
    assert_eq!(rows_at(renderer, &script, 3), [bottom, second, None]);
    let renderer = &mut new_renderer(1);
    assert_eq!(rows_at(renderer, &script, 6), [None, bottom, None]);
}

/// Its place goes with what the event says, not with the script around it.
#[test]
fn events_keep_their_place_when_the_script_grows() {
    let grown = script_of(&LOWER_ENDS_FIRST);
    let script = script_of(&LOWER_ENDS_FIRST[..2]);
    let renderer = &mut new_renderer(1);
    rows_at(renderer, &script, 3);
    assert_eq!(rows_at(renderer, &grown, 6)[1], Some((270, 310)));
}

/// Two events that say the same are two events.
#[test]
fn equal_events_stack_and_keep_their_places() {
    let script = script_of(&[(0, 0, 5, "")]);
    let line = script.lines().last().expect("event").to_owned();
    let script = format!("{script}{line}\n");
    let renderer = &mut new_renderer(1);
    for seconds in [1, 2] {
        let rows = rows_at(renderer, &script, seconds);
        assert_eq!(rows[0], Some((270, 350)));
    }
}

#[test]
fn a_new_frame_size_places_every_event_anew() {
    let script = script_of(&LOWER_ENDS_FIRST);
    let renderer = &mut new_renderer(1);
    rows_at(renderer, &script, 3);
    renderer.set_context(RenderContext::new(1280, 720));
    let (bottom, second) = (Some((620, 700)), Some((540, 620)));
    assert_eq!(rows_at(renderer, &script, 3), [bottom, second, None]);
    renderer.set_context(RenderContext::new(640, 360));
    assert_eq!(rows_at(renderer, &script, 6)[1], Some((310, 350)));
}

/// Letter spacing can put the end of a letter to the left of its start.
#[test]
fn events_that_end_before_they_start_stack_too() {
    let rows = |spacing: i32| {
        let mut script = script_of(&[(0, 0, 5, "")]);
        script.push_str(&format!(
            "Dialogue: 0,0:00:00.00,0:00:05.00,Default,,0,0,0,,{{\\c&HFF00&\\fsp{spacing}}}H\n"
        ));
        rows_at(&mut new_renderer(1), &script, 1)
    };
    for spacing in [0, -60] {
        let [red, green, _] = rows(spacing);
        assert_eq!(red, Some((310, 350)));
        assert!(green.is_some_and(|(_, end)| end <= 310), "{green:?}");
    }
}
