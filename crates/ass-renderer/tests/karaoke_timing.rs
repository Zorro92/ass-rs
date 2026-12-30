//! Karaoke is timed as in libass: a syllable runs from its tag to the next
//! change of the text's look or the next line, and what follows without a
//! karaoke tag of its own starts when it ends.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const FORMATS: &str = "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding";

/// Render a centred event starting at 0 with `text` at `time_cs` on a
/// 1280×720 frame. Sung text is white, unsung text red; with `\\k` a
/// syllable is sung from its start.
fn render(text: &str, time_cs: u32) -> Vec<u8> {
    let script_text = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\n{FORMATS}\nStyle: Default,Arial,48,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script_text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(1280, 720)).expect("renderer");
    renderer
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

/// Pixels of unsung (red) text.
fn unsung(frame: &[u8]) -> usize {
    frame
        .chunks_exact(4)
        .filter(|px| px[3] > 200 && px[0] > 200 && px[1] < 60)
        .count()
}

/// Pixels of sung (white) text.
fn sung(frame: &[u8]) -> usize {
    frame
        .chunks_exact(4)
        .filter(|px| px[3] > 200 && px[0] > 200 && px[1] > 200)
        .count()
}

#[test]
fn a_syllable_split_by_a_tag_block_is_timed_once() {
    let frame = render("{\\k100}ab{\\i0}cd{\\k100}ef", 50);
    let only_ef = render("{\\k100}{\\alpha&HFF&}abcd{\\alpha&H00&\\k100}ef", 50);
    assert!(sung(&frame) > 0, "\"abcd\" is sung");
    assert_eq!(
        unsung(&frame),
        unsung(&only_ef),
        "only \"ef\" is unsung: \"cd\" belongs to the first syllable"
    );
}

#[test]
fn a_syllable_split_by_a_reset_is_timed_once() {
    let frame = render("{\\k100}ab{\\r}cd{\\k100}ef", 50);
    let only_ef = render("{\\k100}{\\alpha&HFF&}abcd{\\alpha&H00&\\k100}ef", 50);
    assert_eq!(
        unsung(&frame),
        unsung(&only_ef),
        "\\r keeps the running syllable"
    );
}

#[test]
fn syllables_on_later_lines_continue_the_timing() {
    let text = "{\\k100}ab\\N{\\k100}cd";
    let second_line = |time_cs| unsung(&render(text, time_cs)[1280 * 360 * 4..]);
    assert!(
        second_line(50) > 0,
        "the second line's syllable starts at 1 s, so it is unsung at 0.5 s"
    );
    assert_eq!(second_line(150), 0, "and sung once it starts");
}

#[test]
fn every_karaoke_tag_starts_a_syllable() {
    for tag in ["k", "K", "kf", "ko"] {
        let text = format!("{{\\bord3\\{tag}100}}ab{{\\{tag}100}}cd");
        assert!(
            render(&text, 50) != render(&text, 250),
            "\\{tag}: the second syllable changes once it is sung"
        );
    }
}

/// The columns of a frame that hold unsung text, first and last.
fn unsung_columns(frame: &[u8]) -> Option<(usize, usize)> {
    let mut columns: Vec<usize> = frame
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, px)| px[3] > 200 && px[0] > 200 && px[1] < 60)
        .map(|(i, _)| i % 1280)
        .collect();
    columns.sort_unstable();
    Some((*columns.first()?, *columns.last()?))
}

/// Whether text is unsung just before `start_cs` and sung from then on.
fn is_sung_from(text: &str, start_cs: u32) -> bool {
    unsung(&render(text, start_cs - 1)) > 0 && unsung(&render(text, start_cs)) == 0
}

#[test]
fn a_syllable_is_sung_at_its_very_start() {
    assert!(unsung(&render(r"{\k100}ab", 0)) == 0);
    assert!(is_sung_from(r"{\k100}ab{\k100}cd", 100));
}

#[test]
fn text_that_looks_different_starts_when_the_syllable_ends() {
    for tag in [r"\i1", r"\1c&HFEFEFE&", r"\fs47", r"\bord1", r"\u1"] {
        let text = format!("{{\\k100}}ab{{{tag}}}cd");
        assert!(is_sung_from(&text, 100), "{tag}");
    }
}

#[test]
fn a_line_break_ends_a_syllable() {
    assert!(is_sung_from(r"{\k100}ab\Ncd", 100));
    let long = "word ".repeat(60);
    assert!(is_sung_from(&format!(r"{{\k100}}{long}"), 100), "wrapped");
}

/// Tags that give a syllable no time belong to it only on its line.
#[test]
fn text_on_a_new_line_starts_when_the_tags_before_it_say() {
    for (text, start) in [
        (r"{\k50}ab\N{\k30\k0}cd", 80),
        (r"{\k50}ab\N{\kt200}cd", 200),
        (r"{\k50}ab\N {\k30\k0}cd{\k10}", 80),
        (r"{\k50}ab\N{\k30\k0} cd{\k10}", 80),
        (r"{\k50}ab{\k30\k0}\Ncd", 80),
        (r"{\k50}ab\N{\k30\k0}c{\k20\k0}d{\k10}ef", 100),
    ] {
        assert!(is_sung_from(text, start), "{text}");
    }
}

/// libass counts such a wait after the first syllable.
#[test]
fn a_wait_before_the_first_syllable_comes_after_it() {
    assert!(is_sung_from(r"ab{\kt100}cd{\k50}ef{\k10}gh", 100));
    assert!(is_sung_from(r"{\kt100}ab{\k50}cd{\k10}ef", 50));
}

#[test]
fn a_leading_space_takes_the_syllable_with_it() {
    assert!(is_sung_from(r"{\k100} ab", 100));
    assert!(is_sung_from(r"{\k50}ab\N{\k100} cd", 150));
}

#[test]
fn kt_sets_the_time_the_next_syllable_starts() {
    for (text, start) in [
        (r"{\k100}ab{\kt200\k10}cd", 200),
        (r"{\k100}ab{\k100}cd{\kt50\k10}ef", 100),
        (r"{\k100}ab{\kt200}{\k100\k10}cd", 300),
        (r"{\k100}ab{\k70\kt200}cd{\k10}ef", 200),
        (r"{\k100}a{\kt200}b{\k10}cd", 200),
        (r"{\k100}a{\kt200}b{\kt50}c{\k10}de", 50),
    ] {
        assert!(is_sung_from(text, start), "{text}");
    }
    assert!(unsung(&render(r"{\k100}ab{\kt\k10}cd", 0)) == 0);
}

#[test]
fn karaoke_times_are_read_as_numbers() {
    for (text, start) in [
        (r"{\k}ab{\k}cd", 100),
        (r"{\k 50x}ab{\k10}cd", 50),
        (r"{\k19.99}ab{\k10}cd", 20),
        (r"{\k100}ab{\k-50}cd{\k10}ef", 100),
        (r"{\k100}ab{\k100\k-50}cd", 200),
    ] {
        assert!(is_sung_from(text, start), "{text}");
    }
}

#[test]
fn a_syllable_sweeps_as_one_across_tags_that_change_nothing() {
    let split = render(r"{\kf100}wide{\i0}{\kt50}wide", 50);
    let whole = render(r"{\kf100}widewide", 50);
    assert_eq!(unsung_columns(&split), unsung_columns(&whole));
}

/// The dots are wider than the letter below them. Only next to the karaoke tag
/// does a sweep start with them.
#[test]
fn a_sweep_does_not_start_at_the_marks_of_later_letters() {
    let first_unsung = |text: &str| {
        let frame = render(&format!(r"{{\fs300\kf100}}{text}"), 5);
        unsung_columns(&frame).expect("an unsung part").0
    };
    assert_eq!(first_unsung("\u{a0}l\u{308}"), first_unsung("\u{a0}l"));
    assert!(first_unsung("l\u{308}") < first_unsung("l"));
    let after_later_tag = first_unsung("\u{a0}{\\kf0}l\u{308}");
    assert!(after_later_tag < first_unsung("\u{a0}l"));
}
