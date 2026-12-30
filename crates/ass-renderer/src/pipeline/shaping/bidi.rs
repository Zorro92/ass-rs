//! Bidirectional text, laid out the way libass lays out VSFilter-compatible
//! scripts.
//!
//! libass resolves every style run (text between override blocks that change
//! how it is drawn) as its own bidi paragraph with a left-to-right base
//! direction, splits it into runs of one embedding level, shapes each run in
//! its own direction and reorders the runs for display. Numbers inside
//! right-to-left text therefore keep their left-to-right order, and
//! right-to-left words inside left-to-right text are reversed in place.
//! libass pairs brackets only when a player turns on its incompatible
//! extensions, so brackets here resolve like any other neutral character.
//! The style runs themselves stay in logical order, so this module only works
//! on the text of one run.
//!
//! In a run with letter spacing every character is a paragraph of its own, as
//! in VSFilter: the letters stay in logical order and do not join.

use core::ops::Range;

use unicode_bidi::data_source::BidiMatchedOpeningBracket;
use unicode_bidi::{BidiClass, BidiDataSource, BidiInfo, HardcodedBidiData, Level};

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

/// A piece of text with one direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DirectionalRun {
    /// Byte range of the piece in the shaped text.
    pub(crate) range: Range<usize>,
    /// Whether the piece reads right to left.
    pub(crate) rtl: bool,
}

/// Unicode's bidi classes, without bracket pairs.
struct UnpairedBrackets;

impl BidiDataSource for UnpairedBrackets {
    fn bidi_class(&self, c: char) -> BidiClass {
        HardcodedBidiData.bidi_class(c)
    }

    fn bidi_matched_opening_bracket(&self, _: char) -> Option<BidiMatchedOpeningBracket> {
        None
    }
}

/// Resolve `text`, whose paragraphs have the direction of `base`, for lines that
/// are cut out of them later. As in libass, marks that only set the direction of
/// others have the level of the character before them, even if that one is on
/// another line. At the end of a line they are like spaces, and marks around
/// isolated text are that only at the end of a paragraph.
fn resolve(text: &str, base: Option<Level>) -> BidiInfo<'_> {
    use BidiClass::{BN, FSI, LRE, LRI, LRO, ON, PDF, PDI, RLE, RLI, RLO, WS};
    let mut info = BidiInfo::new_with_data_source(&UnpairedBrackets, text, base);
    for paragraph in &info.paragraphs {
        let mut before = paragraph.level;
        for at in paragraph.range.clone() {
            let class = &mut info.original_classes[at];
            if matches!(class, LRE | RLE | LRO | RLO | PDF | BN) {
                *class = WS;
                info.levels[at] = before;
            }
            before = info.levels[at];
        }
    }
    let mut levels = Vec::with_capacity(text.len());
    for paragraph in &info.paragraphs {
        let range = paragraph.range.clone();
        let resolved = info.reordered_levels(paragraph, range.clone());
        levels.extend_from_slice(&resolved[range]);
    }
    info.levels = levels;
    for class in &mut info.original_classes {
        if matches!(class, FSI | LRI | RLI | PDI) {
            *class = ON;
        }
    }
    info
}

/// Split the line `line` of `text` into directional runs in display order (left
/// to right on screen), resolving the text with a left-to-right base direction.
/// A number in Arabic digits is a run of its own. As in libass, a run goes on after
/// a newline that is in it.
pub(super) fn visual_runs(text: &str, line: Range<usize>) -> Vec<DirectionalRun> {
    let info = resolve(text, Some(Level::ltr()));
    line_runs(&info, &line)
}

/// Split each of the `lines` of `text`, the whole text of an event, like
/// [`visual_runs`]. Each paragraph has the direction of its first character that
/// has one.
pub(crate) fn visual_lines(text: &str, lines: &[Range<usize>]) -> Vec<Vec<DirectionalRun>> {
    let info = resolve(text, None);
    lines.iter().map(|line| line_runs(&info, line)).collect()
}

fn line_runs(info: &BidiInfo<'_>, line: &Range<usize>) -> Vec<DirectionalRun> {
    let mut runs: Vec<DirectionalRun> = Vec::new();
    let mut newline = None;
    for paragraph in &info.paragraphs {
        let range = &paragraph.range;
        let line = range.start.max(line.start)..range.end.min(line.end);
        if line.is_empty() {
            continue;
        }
        let end = line.end;
        let (levels, mut level_runs) = info.visual_runs(paragraph, line);
        let goes_on = |run: &Range<usize>| newline == Some((run.start, levels[run.start]));
        if level_runs.first().is_some_and(goes_on) {
            if let Some(last) = runs.last_mut().filter(|run| !run.rtl) {
                last.range.end = level_runs.remove(0).end;
            }
        }
        newline = Some((end, levels[end - 1]));
        runs.extend(level_runs.into_iter().map(|range| DirectionalRun {
            rtl: levels[range.start].is_rtl(),
            range,
        }));
    }
    runs
}

/// Split `text`, the whole text of an event, into runs of one embedding level,
/// in the order of the text. Each paragraph has the direction of its first
/// character that has one.
pub(super) fn level_runs(text: &str) -> Vec<(Range<usize>, u8)> {
    let mut start = 0;
    let info = resolve(text, None);
    let runs = info.levels.chunk_by(|a, b| a == b).map(|run| {
        let range = start..start + run.len();
        start = range.end;
        (range, run[0].number())
    });
    runs.collect()
}

/// Split `text` into its characters, each with its own direction.
pub(super) fn single_runs(text: &str) -> Vec<DirectionalRun> {
    let run = |(start, ch): (usize, char)| DirectionalRun {
        range: start..start + ch.len_utf8(),
        rtl: matches!(
            UnpairedBrackets.bidi_class(ch),
            BidiClass::R | BidiClass::AL
        ),
    };
    text.char_indices().map(run).collect()
}

#[cfg(test)]
mod tests {
    use super::{single_runs, visual_lines, visual_runs, DirectionalRun};

    fn pieces(text: &str) -> Vec<(&str, bool)> {
        visual_runs(text, 0..text.len())
            .into_iter()
            .map(|DirectionalRun { range, rtl }| (&text[range], rtl))
            .collect()
    }

    #[test]
    fn left_to_right_text_is_one_run() {
        assert_eq!(pieces("Hello world 123"), vec![("Hello world 123", false)]);
        assert_eq!(pieces(""), vec![]);
    }

    #[test]
    fn numbers_in_arabic_digits_read_left_to_right() {
        assert_eq!(
            pieces("in ٢٠٢٤ (end)"),
            vec![("in ", false), ("٢٠٢٤", false), (" (end)", false)]
        );
    }

    #[test]
    fn numbers_in_right_to_left_text_keep_their_order() {
        assert_eq!(
            pieces("שלום 2024 עולם"),
            vec![(" עולם", true), ("2024", false), ("שלום ", true)]
        );
    }

    #[test]
    fn right_to_left_words_are_reversed_in_place() {
        assert_eq!(
            pieces("Hello שלום world"),
            vec![("Hello ", false), ("שלום", true), (" world", false)]
        );
    }

    #[test]
    fn the_base_direction_is_left_to_right() {
        assert_eq!(
            pieces("שלום world"),
            vec![("שלום", true), (" world", false)],
            "a line that starts right to left still lays out left to right"
        );
    }

    #[test]
    fn spaced_letters_keep_their_order() {
        let runs = single_runs("aש1ب");
        let is_rtl: Vec<bool> = runs.iter().map(|run| run.rtl).collect();
        assert_eq!(is_rtl, [false, true, false, true]);
        assert_eq!(runs[3].range, 4..6);
    }

    #[test]
    fn brackets_resolve_without_pairing() {
        assert_eq!(
            pieces("ب (ج)"),
            vec![("ب (ج", true), (")", false)],
            "the closing bracket takes the base direction at the end of the line"
        );
    }

    /// The runs of the two parts of `text`, which is broken into lines at `|`.
    fn broken(text: &str) -> [Vec<String>; 2] {
        let first = text.find('|').expect("a break");
        let text = text.replace('|', "");
        [0..first, first..text.len()].map(|line| {
            let runs = visual_runs(&text, line).into_iter();
            runs.map(|run| text[run.range].to_string()).collect()
        })
    }

    #[test]
    fn marks_follow_the_character_before_them() {
        let [_, line] = broken("אב |\u{202b}ab");
        assert_eq!(line, ["ab", "\u{202b}"]);
        let [line, _] = broken("אב\t\u{200b}גד| ab");
        assert_eq!(line, ["אב", "\t", "\u{200b}גד"]);
    }

    #[test]
    fn marks_at_the_end_of_a_line_are_spaces() {
        let [line, _] = broken("אב \u{202b}|גד");
        assert_eq!(line, ["אב", " \u{202b}"]);
    }

    #[test]
    fn marks_around_isolated_text_are_no_spaces_within_paragraphs() {
        let [line, _] = broken("אב \u{2067}|גד\u{2069} הו");
        assert_eq!(line, ["אב \u{2067}"]);
    }

    #[test]
    fn lines_read_in_the_direction_of_their_paragraph() {
        let text = "אב ab, גד\nab אב";
        let break_at = text.find('ג').expect("a letter");
        let newline = text.find('\n').expect("a newline") + 1;
        let lines = [0..break_at, break_at..newline, newline..text.len()];
        let lines: Vec<Vec<&str>> = visual_lines(text, &lines)
            .into_iter()
            .map(|line| line.into_iter().map(|run| &text[run.range]).collect())
            .collect();
        assert_eq!(
            lines,
            [vec![", ", "ab", "אב "], vec!["גד\n"], vec!["ab ", "אב"]]
        );
    }
}
