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
pub(super) struct DirectionalRun {
    /// Byte range of the piece in the shaped text.
    pub(super) range: Range<usize>,
    /// Whether the piece reads right to left.
    pub(super) rtl: bool,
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

/// Split `text` into directional runs in display order (left to right on
/// screen), resolving it with a left-to-right base direction. A number in
/// Arabic digits is a run of its own.
pub(super) fn visual_runs(text: &str) -> Vec<DirectionalRun> {
    let info = BidiInfo::new_with_data_source(&UnpairedBrackets, text, Some(Level::ltr()));
    let mut runs = Vec::new();
    for paragraph in &info.paragraphs {
        let (levels, level_runs) = info.visual_runs(paragraph, paragraph.range.clone());
        runs.extend(level_runs.into_iter().map(|range| DirectionalRun {
            rtl: levels[range.start].is_rtl(),
            range,
        }));
    }
    runs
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
    use super::{single_runs, visual_runs, DirectionalRun};

    fn pieces(text: &str) -> Vec<(&str, bool)> {
        visual_runs(text)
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
}
