//! Bidirectional text, laid out the way libass lays out VSFilter-compatible
//! scripts.
//!
//! libass resolves every style run (text between override blocks that change
//! how it is drawn) as its own bidi paragraph with a left-to-right base
//! direction, splits it into runs of one embedding level, shapes each run in
//! its own direction and reorders the runs for display. Numbers inside
//! right-to-left text therefore keep their left-to-right order, and
//! right-to-left words inside left-to-right text are reversed in place. The
//! style runs themselves stay in logical order, so this module only works on
//! the text of one run.

use core::ops::Range;

use unicode_bidi::{BidiInfo, Level};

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

/// Split `text` into directional runs in display order (left to right on
/// screen), resolving it with a left-to-right base direction. Returns `None`
/// when the text has no right-to-left part, so it can be shaped as one run.
pub(super) fn visual_runs(text: &str) -> Option<Vec<DirectionalRun>> {
    let info = BidiInfo::new(text, Some(Level::ltr()));
    if !info.has_rtl() {
        return None;
    }
    let mut runs = Vec::new();
    for paragraph in &info.paragraphs {
        let (levels, level_runs) = info.visual_runs(paragraph, paragraph.range.clone());
        runs.extend(level_runs.into_iter().map(|range| DirectionalRun {
            rtl: levels[range.start].is_rtl(),
            range,
        }));
    }
    Some(runs)
}

#[cfg(test)]
mod tests {
    use super::{visual_runs, DirectionalRun};

    fn pieces(text: &str) -> Vec<(&str, bool)> {
        visual_runs(text)
            .unwrap_or_default()
            .into_iter()
            .map(|DirectionalRun { range, rtl }| (&text[range], rtl))
            .collect()
    }

    #[test]
    fn left_to_right_text_is_one_run() {
        assert_eq!(visual_runs("Hello world 123"), None);
        assert_eq!(visual_runs(""), None);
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
}
