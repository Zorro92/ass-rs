//! What the text of an event says about each of its runs.
//!
//! Characters that many scripts use, such as digits, belong to the script of the
//! letters before them, even if those are in another style run.
//!
//! The reading direction is only worked out over the whole event if a script
//! asks for it with the `Encoding` -1 of a style or of `\fe`, which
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
use super::face_runs::is_ignorable;
use super::script_runs::scripts_of;
use crate::pipeline::TextPart;

/// How many characters next to a piece the shaper looks at.
const CONTEXT: usize = 5;

/// The place that a run, or a piece of one, has in the text of its event.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextFlow {
    /// The script of the first character if many scripts use that one.
    script: Script,
    /// The direction of a piece, or `None` for a run whose directions are worked
    /// out on its own.
    piece: Option<PieceFlow>,
}

/// The place of a text that reads in one direction.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct PieceFlow {
    /// The embedding level, odd when it reads right to left.
    level: u8,
    /// The characters right before and after.
    around: [String; 2],
    /// The character before the piece in whose face the invisible ones at its
    /// start are.
    follows: Option<char>,
}

impl TextFlow {
    pub(super) fn script(&self) -> Script {
        self.script
    }

    pub(super) fn piece(&self) -> Option<&PieceFlow> {
        self.piece.as_ref()
    }
}

impl PieceFlow {
    pub(super) fn direction(&self) -> Direction {
        if self.level % 2 == 1 {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        }
    }

    pub(super) fn follows(&self) -> Option<char> {
        self.follows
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
    /// Its runs of one embedding level, if its directions are worked out.
    levels: Vec<(Range<usize>, u8)>,
}

impl EventText {
    /// The `text` of an event whose directions are worked out in each run.
    pub(crate) fn new(text: String) -> Self {
        Self {
            scripts: scripts_of(&text),
            levels: Vec::new(),
            text,
        }
    }

    /// The `text` of an event whose directions are worked out over all of it.
    pub(crate) fn with_directions(text: String) -> Self {
        Self {
            levels: level_runs(&text),
            ..Self::new(text)
        }
    }

    /// The place of the run that starts at the byte `start` of the text.
    pub(crate) fn run(&self, start: usize) -> TextFlow {
        let first = self.scripts.partition_point(|&(at, _)| at < start);
        let script = self.scripts.get(first);
        TextFlow {
            script: script.map_or(Script::Common, |&(_, script)| script),
            piece: None,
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
            (!range.is_empty()).then(|| (range.clone(), self.flow(part.start, &range, *level)))
        })
    }

    /// The place of a `piece` of the run that starts at the byte `run`.
    fn flow(&self, run: usize, piece: &Range<usize>, level: u8) -> TextFlow {
        let (before, after) = (&self.text[..piece.start], &self.text[piece.end..]);
        TextFlow {
            piece: Some(PieceFlow {
                level,
                around: [last_chars(before).into(), first_chars(after).into()],
                follows: self.letter_before(run, piece.start),
            }),
            ..self.run(piece.start)
        }
    }

    /// The character in whose face the one at the byte `mark` is because that is
    /// invisible: the last visible one of the run that starts at the byte `run`,
    /// if all of them up to there are in one script.
    fn letter_before(&self, run: usize, mark: usize) -> Option<char> {
        let index = |at| self.scripts.partition_point(|&(start, _)| start < at);
        let is_mark = |start: usize| self.text[start..].starts_with(is_ignorable);
        for pair in self.scripts[index(run)..=index(mark)].windows(2).rev() {
            let [(before, script), (mark, own)] = [pair[0], pair[1]];
            if !is_mark(mark) || script != own {
                return None;
            }
            if !is_mark(before) {
                return self.text[before..].chars().next();
            }
        }
        None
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

/// Text to shape: a part of a run, or of a piece of an event's whole text.
#[derive(Debug, Clone)]
pub struct RunText<'a> {
    /// The whole run, which is shaped before it is broken into lines.
    pub(crate) whole: &'a str,
    /// The bytes of it whose glyphs to give.
    pub(crate) part: Range<usize>,
    pub(crate) flow: Option<&'a TextFlow>,
}

impl<'a> RunText<'a> {
    /// The part `text` of a run that lies in `flow`.
    pub(crate) fn new(text: &'a TextPart, flow: Option<&'a TextFlow>) -> Self {
        Self {
            whole: text.whole(),
            part: text.range(),
            flow,
        }
    }
}

impl<'a> From<&'a str> for RunText<'a> {
    fn from(text: &'a str) -> Self {
        Self {
            whole: text,
            part: 0..text.len(),
            flow: None,
        }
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

    use super::super::test_font::{build, build_with_forms, Name};
    use super::super::{shape_text_with_style, ShapeStyle};
    use super::{EventText, RunText};
    use crate::pipeline::font_set::FontSet;

    /// The pieces of the bytes `part` of `text` and their levels.
    fn levels(text: &str, part: core::ops::Range<usize>) -> Vec<(String, u8)> {
        let event = EventText::with_directions(text.into());
        let pieces = event.pieces(part).collect::<Vec<_>>();
        let piece = |(range, flow): (core::ops::Range<usize>, super::TextFlow)| {
            (
                text[range].to_string(),
                flow.piece().expect("a piece").level,
            )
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
        let event = EventText::with_directions("123 אבגדהו 456789".into());
        let pieces: Vec<_> = event.pieces(0..23).collect();
        assert_eq!(pieces.len(), 3);
        let (range, flow) = &pieces[1];
        assert_eq!(
            (range.clone(), flow.piece().expect("a piece").level),
            (3..17, 1)
        );
        let text = " אבגדהו ";
        let around = |part| flow.piece().expect("a piece").around(text, &part);
        assert_eq!(around(0..text.len()), ["123", "45678"]);
        assert_eq!(around(0..1), ["123", "אבגדה45678"]);
        assert_eq!(around(13..14), ["123בגדהו", "45678"]);
        let scripts: Vec<Script> = pieces.iter().map(|(_, flow)| flow.script()).collect();
        assert_eq!(scripts, [Script::Hebrew; 3]);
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
        let event = EventText::with_directions(text.into());
        let mut glyphs = Vec::new();
        for (range, flow) in event.pieces(part) {
            let run = RunText {
                flow: Some(&flow),
                ..text[range].into()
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

    /// The glyphs of the bytes `part` of an event by whether they are in another
    /// font than `Main`, which only has the letter A.
    fn are_in_other_font(event: &EventText, part: core::ops::Range<usize>) -> Vec<bool> {
        let mut database = fontdb::Database::new();
        for (map, name) in [
            (&[(0x20, 1), (0x61, 2)][..], b"Main".as_slice()),
            (&[(0x20, 1), (0x62, 2), (0x2665, 2)], b"Other"),
        ] {
            let names: [Name<'_>; 2] = [(1, 0, 1, name), (1, 0, 6, name)];
            database.load_font_data(build(3, &[(3, 1, map)], &names));
        }
        let main = database.faces().next().expect("a font").id;
        let fonts = FontSet::new(database);
        let mut pieces: Vec<_> = event.pieces(part.clone()).collect();
        if pieces.is_empty() {
            pieces = vec![(part.clone(), event.run(part.start))];
        }
        let glyphs = pieces.into_iter().flat_map(|(range, flow)| {
            let run = RunText {
                flow: Some(&flow),
                ..event.text[range].into()
            };
            let style = ShapeStyle::default();
            let shaped = shape_text_with_style(run, "Main", 40.0, style, &fonts);
            shaped.expect("shape").glyphs
        });
        glyphs.map(|glyph| glyph.font_id != main).collect()
    }

    /// The marks after the letter are at the level of the paragraph, so they are a
    /// piece of their own. They have no width, but lines under them depend on their
    /// face.
    #[test]
    fn an_invisible_mark_stays_in_the_face_of_the_letter_before() {
        let event = EventText::with_directions("\u{202B}b\u{202C}\u{202C}".into());
        assert_eq!(event.pieces(0..10).count(), 3);
        let faces = |part| are_in_other_font(&event, part);
        assert_eq!(faces(0..10), [false, true, true, true]);
        assert_eq!(faces(4..10), [false, false]);
    }

    /// U+2665 belongs to no script of its own and U+FE0F to the one of the
    /// character before it, which are two scripts if no letter gives them one.
    #[test]
    fn an_invisible_mark_of_another_script_is_in_the_font_of_the_run() {
        for event in [EventText::new, EventText::with_directions] {
            let faces = |text: &str| are_in_other_font(&event(text.into()), 0..text.len());
            assert_eq!(faces("\u{2665}\u{FE0F}"), [true, false]);
            assert_eq!(faces("\u{2665}\u{FE0F}a"), [true, true, false]);
        }
    }

    /// The font has another form of its digit for Arabic text.
    #[test]
    fn digits_are_in_the_script_of_the_run_before() {
        let names: [Name<'_>; 2] = [(1, 0, 1, b"Digits"), (1, 0, 6, b"Digits")];
        let mut font = build_with_forms(&[(0x0031, 1)], &names, &[(*b"ccmp", 1, 2)]);
        let at = font.windows(4).position(|bytes| bytes == b"DFLT");
        let at = at.expect("the script of the forms");
        font[at..at + 4].copy_from_slice(b"arab");
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(font);
        let fonts = FontSet::new(fonts);
        let digit = |event: &str| {
            let start = event.find('1').expect("a digit");
            let flow = EventText::new(event.into()).run(start);
            let run = RunText {
                flow: Some(&flow),
                ..event[start..=start].into()
            };
            let style = ShapeStyle::default();
            let shaped = shape_text_with_style(run, "Digits", 40.0, style, &fonts);
            shaped.expect("shape").glyphs[0].glyph_id
        };
        assert_eq!([digit("1"), digit("a1"), digit("ب a 1")], [1; 3]);
        assert_eq!([digit("ب1"), digit("a ب. 1"), digit("1 ب")], [2; 3]);
    }
}
