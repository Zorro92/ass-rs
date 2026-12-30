//! Text whose reading direction is worked out over the whole event.
//!
//! A script asks for it with the `Encoding` -1 of a style or of `\fe`, which
//! libass has for text that was not written for `VSFilter`: subtitles in
//! Hebrew or Arabic converted from another format. Each paragraph then reads
//! in the direction of its first letter that has one, over all of its style
//! runs. The text is cut where the direction changes, and each piece is shaped
//! on its own but knows the characters around it, so letters join across the
//! pieces.

#[cfg(feature = "nostd")]
use alloc::{format, string::String, vec::Vec};

use core::ops::Range;

use harfrust::Direction;
use unicode_script::Script;

use super::bidi::level_runs;
use super::script_runs::{script_after, scripts_of};

/// How many characters next to a piece the shaper looks at.
const CONTEXT: usize = 5;

/// A piece of an event's text and its place in the whole of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextFlow {
    /// The embedding level of the piece, odd when it reads right to left.
    level: u8,
    /// The characters right before and after the piece.
    around: [String; 2],
    /// The script of the first character if many scripts use that one.
    script: Script,
}

impl TextFlow {
    pub(crate) fn level(&self) -> u8 {
        self.level
    }

    /// Leave out the text `dropped` at the start of the piece.
    pub(crate) fn cut_start(&mut self, dropped: &str) {
        self.script = script_after(dropped, self.script);
        let before = format!("{}{dropped}", self.around[0]);
        self.around[0] = last_chars(&before).into();
    }

    /// Leave out the text `dropped` at the end of the piece.
    pub(crate) fn cut_end(&mut self, dropped: &str) {
        let after = format!("{dropped}{}", self.around[1]);
        self.around[1] = first_chars(&after).into();
    }

    pub(super) fn direction(&self) -> Direction {
        if self.level % 2 == 1 {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        }
    }

    pub(super) fn script(&self) -> Script {
        self.script
    }

    /// The characters before and after the `part` of the piece's `text`.
    pub(super) fn around(&self, text: &str, part: &Range<usize>) -> [String; 2] {
        let [before, after] = &self.around;
        [
            format!("{before}{}", last_chars(&text[..part.start])),
            format!("{}{after}", first_chars(&text[part.end..])),
        ]
    }
}

/// The whole text of an event.
pub(crate) struct EventText {
    text: String,
    /// Where its characters start and the scripts they belong to.
    scripts: Vec<(usize, Script)>,
    /// Its runs of one embedding level.
    levels: Vec<(Range<usize>, u8)>,
}

impl EventText {
    pub(crate) fn new(text: String) -> Self {
        Self {
            scripts: scripts_of(&text),
            levels: level_runs(&text),
            text,
        }
    }

    /// The pieces of the bytes `part` of the text that read in one direction,
    /// in the order of the text.
    pub(crate) fn pieces(
        &self,
        part: Range<usize>,
    ) -> impl Iterator<Item = (Range<usize>, TextFlow)> + '_ {
        self.levels.iter().filter_map(move |(run, level)| {
            let range = part.start.max(run.start)..part.end.min(run.end);
            (!range.is_empty()).then(|| (range.clone(), self.flow(&range, *level)))
        })
    }

    fn flow(&self, piece: &Range<usize>, level: u8) -> TextFlow {
        let (before, after) = (&self.text[..piece.start], &self.text[piece.end..]);
        let first = self
            .scripts
            .partition_point(|&(start, _)| start < piece.start);
        TextFlow {
            level,
            around: [last_chars(before).into(), first_chars(after).into()],
            script: self.scripts[first].1,
        }
    }
}

/// The end of `text` that the shaper looks at from what follows.
fn last_chars(text: &str) -> &str {
    let first = text.char_indices().rev().take(CONTEXT).last();
    &text[first.map_or(0, |(at, _)| at)..]
}

/// The start of `text` that the shaper looks at from what comes before.
fn first_chars(text: &str) -> &str {
    let next = text.char_indices().nth(CONTEXT);
    &text[..next.map_or(text.len(), |(at, _)| at)]
}

/// Text to shape: a run on its own, or a piece of an event's whole text.
#[derive(Debug, Clone, Copy)]
pub struct RunText<'a> {
    pub(crate) text: &'a str,
    pub(crate) flow: Option<&'a TextFlow>,
}

impl<'a> From<&'a str> for RunText<'a> {
    fn from(text: &'a str) -> Self {
        Self { text, flow: None }
    }
}

impl<'a> From<&'a String> for RunText<'a> {
    fn from(text: &'a String) -> Self {
        text.as_str().into()
    }
}

#[cfg(test)]
mod tests {
    use unicode_script::Script;

    use super::super::test_font::{build_with_forms, Name};
    use super::super::{shape_text_with_style, ShapeStyle};
    use super::{EventText, RunText};
    use crate::pipeline::font_set::FontSet;

    /// The pieces of the bytes `part` of `text` and their levels.
    fn levels(text: &str, part: core::ops::Range<usize>) -> Vec<(String, u8)> {
        let pieces = EventText::new(text.into()).pieces(part).collect::<Vec<_>>();
        let piece = |(range, flow): (core::ops::Range<usize>, super::TextFlow)| {
            (text[range].to_string(), flow.level())
        };
        pieces.into_iter().map(piece).collect()
    }

    #[test]
    fn text_is_cut_where_its_direction_changes() {
        let owned = |pieces: &[(&str, u8)]| -> Vec<(String, u8)> {
            let owned = |&(text, level): &(&str, u8)| (text.to_string(), level);
            pieces.iter().map(owned).collect()
        };
        let text = "של Hi 12, ום!";
        let expected = [("של ", 1), ("Hi 12", 2), (", ום!", 1)];
        assert_eq!(levels(text, 0..text.len()), owned(&expected));
        assert_eq!(levels(text, 5..8), owned(&[("Hi ", 2)]));
        assert_eq!(levels(text, 2..7), owned(&[("ל ", 1), ("Hi", 2)]));
        let text = "a של\nשל a";
        let expected = [("a ", 0), ("של", 1), ("\n", 0), ("של ", 1), ("a", 2)];
        assert_eq!(levels(text, 0..text.len()), owned(&expected));
        assert_eq!(levels(text, 3..3), []);
    }

    #[test]
    fn a_piece_knows_what_is_around_it() {
        let event = EventText::new("123 אבגדהו 456789".into());
        let pieces: Vec<_> = event.pieces(0..23).collect();
        assert_eq!(pieces.len(), 3);
        let (range, flow) = &pieces[1];
        assert_eq!((range.clone(), flow.level()), (3..17, 1));
        assert_eq!(flow.around, ["123", "45678"]);
        let text = " אבגדהו ";
        assert_eq!(flow.around(text, &(0..1)), ["123", "אבגדה45678"]);
        assert_eq!(flow.around(text, &(13..14)), ["123בגדהו", "45678"]);
        let scripts: Vec<Script> = pieces.iter().map(|(_, flow)| flow.script()).collect();
        assert_eq!(scripts, [Script::Hebrew; 3]);
    }

    #[test]
    fn a_cut_piece_knows_what_was_around_it() {
        let text = "ab אב 12, גד cd";
        let event = EventText::new(text.into());
        let (range, mut flow) = event.pieces(3..text.len()).next().expect("a piece");
        assert_eq!(&text[range], "אב ");
        flow.cut_start("אב");
        assert_eq!(flow.around, ["ab אב", "12, ג"]);
        flow.cut_end(" ");
        assert_eq!(flow.around, ["ab אב", " 12, "]);
        let mut flow = EventText::new("12".into())
            .pieces(0..2)
            .next()
            .expect("a piece")
            .1;
        assert_eq!(flow.script(), Script::Common);
        flow.cut_start("1");
        assert_eq!(flow.script(), Script::Common);
        flow.cut_start("Жא 3");
        assert_eq!(flow.script(), Script::Hebrew);
        flow.cut_start(" 4");
        assert_eq!(flow.script(), Script::Hebrew);
    }

    /// The glyphs of the bytes `part` of `text` in a font whose Arabic letters
    /// are glyph 1 alone, 2 at the end of a word, 3 at its start and 4 inside.
    fn glyphs(text: &str, part: core::ops::Range<usize>, spaced: bool) -> Vec<u32> {
        let names: [Name<'_>; 2] = [(1, 0, 1, b"Joined"), (1, 0, 6, b"Joined")];
        let forms = [(*b"fina", 1, 2), (*b"init", 1, 3), (*b"medi", 1, 4)];
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(build_with_forms(&[(0x0628, 1)], &names, &forms));
        let fonts = FontSet::new(fonts);
        let style = ShapeStyle {
            spaced,
            ..ShapeStyle::default()
        };
        let event = EventText::new(text.into());
        let mut glyphs = Vec::new();
        for (range, flow) in event.pieces(part) {
            let run = RunText {
                text: &text[range],
                flow: Some(&flow),
            };
            let shaped = shape_text_with_style(run, "Joined", 40.0, style, &fonts).expect("shape");
            glyphs.extend(shaped.glyphs.iter().map(|glyph| glyph.glyph_id));
        }
        glyphs
    }

    #[test]
    fn letters_join_across_the_ends_of_a_run() {
        for spaced in [false, true] {
            assert_eq!(glyphs("ببب", 0..6, spaced), [2, 4, 3]);
            assert_eq!(glyphs("ببب", 0..2, spaced), [3]);
            assert_eq!(glyphs("ببب", 2..4, spaced), [4]);
            assert_eq!(glyphs("ببب", 4..6, spaced), [2]);
            assert_eq!(glyphs("ب ب", 0..2, spaced), [1]);
        }
    }
}
