//! Splitting text into runs that each use one font face, as libass picks a
//! face per character before shaping.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use core::ops::Range;
use fontdb::ID as FontId;

/// A byte range of the text drawn with one face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FaceRun {
    /// Byte range in the shaped text.
    pub(super) range: Range<usize>,
    /// Face the range is shaped with.
    pub(super) face: FontId,
}

/// Split `text` into face runs. Characters the primary face has, and control
/// characters, use it; invisible format characters stay with the face before
/// them, or use the primary face when each character is a run of its own
/// (`spaced`). Any other character uses the first fallback face already chosen for
/// an earlier character that has it (`has` tells), as libass tries the faces
/// it added before looking further; else `fallback`'s face, or the primary
/// face (drawn as its missing-glyph box) when no font has it.
pub(super) fn face_runs(
    text: &str,
    spaced: bool,
    primary: FontId,
    primary_has: impl Fn(char) -> bool,
    has: impl Fn(FontId, char) -> bool,
    mut fallback: impl FnMut(char) -> Option<FontId>,
) -> Vec<FaceRun> {
    let mut runs: Vec<FaceRun> = Vec::new();
    let mut added: Vec<FontId> = Vec::new();
    for (start, ch) in text.char_indices() {
        let end = start + ch.len_utf8();
        let previous = runs.last().map(|run| run.face);
        let face = if is_ignorable(ch) {
            previous.filter(|_| !spaced).unwrap_or(primary)
        } else if u32::from(ch) < 0x20 || primary_has(ch) {
            primary
        } else if let Some(face) = added.iter().copied().find(|&face| has(face, ch)) {
            face
        } else if let Some(face) = fallback(ch) {
            added.push(face);
            face
        } else {
            primary
        };
        match runs.last_mut() {
            Some(run) if run.face == face => run.range.end = end,
            _ => runs.push(FaceRun {
                range: start..end,
                face,
            }),
        }
    }
    runs
}

/// Characters HarfBuzz treats as default-ignorable, which libass leaves out
/// of font selection.
pub(super) fn is_ignorable(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x00AD
            | 0x034F
            | 0x061C
            | 0x17B4..=0x17B5
            | 0x180B..=0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFF0..=0xFFF8
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}

#[cfg(test)]
mod tests {
    use super::face_runs;
    use core::ops::Range;
    use fontdb::ID;

    /// Ids of three faces: the primary and two fallbacks.
    fn ids() -> [ID; 3] {
        let mut db = fontdb::Database::new();
        for name in ["Primary", "A", "B"] {
            db.push_face_info(fontdb::FaceInfo {
                id: ID::dummy(),
                source: fontdb::Source::Binary(std::sync::Arc::new(Vec::<u8>::new())),
                index: 0,
                families: vec![(name.to_string(), fontdb::Language::English_UnitedStates)],
                post_script_name: name.to_string(),
                style: fontdb::Style::Normal,
                weight: fontdb::Weight::NORMAL,
                stretch: fontdb::Stretch::Normal,
                monospaced: false,
            });
        }
        let ids: Vec<ID> = db.faces().map(|face| face.id).collect();
        [ids[0], ids[1], ids[2]]
    }

    /// Runs of `text` where the primary face has ASCII only and fallback A
    /// has the characters `a_has` accepts.
    fn runs(text: &str, a_has: fn(char) -> bool) -> Vec<(Range<usize>, ID)> {
        let [primary, a, _] = ids();
        runs_with(text, false, a_has)
    }

    /// Like `runs`, with letter spacing if `spaced`.
    fn runs_with(text: &str, spaced: bool, a_has: fn(char) -> bool) -> Vec<(Range<usize>, ID)> {
        let [primary, a, _] = ids();
        let found = face_runs(
            text,
            spaced,
            primary,
            |ch| ch.is_ascii() || ch == '\u{200D}',
            |face, ch| face == a && a_has(ch),
            |ch| a_has(ch).then_some(a),
        );
        found.into_iter().map(|run| (run.range, run.face)).collect()
    }

    #[test]
    fn primary_covers_everything() {
        let [primary, ..] = ids();
        assert_eq!(runs("plain text", |_| true), [(0..10, primary)]);
    }

    #[test]
    fn missing_characters_use_the_fallback_face() {
        let [primary, a, _] = ids();
        let expected = [(0..3, primary), (3..11, a), (11..14, primary)];
        assert_eq!(runs("ab שלום 12", |_| true), expected);
    }

    #[test]
    fn ignorable_characters_stay_with_the_previous_face() {
        let [primary, a, _] = ids();
        assert_eq!(
            runs("é\u{200D}\u{FE0F}x", |ch| ch == 'é'),
            [(0..8, a), (8..9, primary)]
        );
        assert_eq!(runs("\u{200B}x", |_| true), [(0..4, primary)]);
    }

    #[test]
    fn spaced_ignorable_characters_use_the_primary_face() {
        let [primary, a, _] = ids();
        let runs = runs_with("é\u{200D}é", true, |ch| ch == 'é');
        assert_eq!(runs, [(0..2, a), (2..5, primary), (5..7, a)]);
    }

    #[test]
    fn uncovered_characters_keep_the_primary_face() {
        let [primary, ..] = ids();
        assert_eq!(runs("aé\tb", |_| false), [(0..5, primary)]);
    }

    #[test]
    fn control_characters_never_fall_back_but_spaces_do() {
        let [primary, a, _] = ids();
        let runs = face_runs(
            "\u{1} ",
            false,
            primary,
            |_| false,
            |_, _| true,
            |_| Some(a),
        );
        let runs: Vec<_> = runs.into_iter().map(|run| (run.range, run.face)).collect();
        assert_eq!(runs, [(0..1, primary), (1..2, a)]);
    }

    #[test]
    fn faces_chosen_earlier_are_tried_first() {
        let [primary, a, b] = ids();
        let pick = |ch| Some(if ch == 'é' { a } else { b });
        let split = |a_has_u: bool| {
            let runs = face_runs(
                "éü",
                false,
                primary,
                |_| false,
                |f, ch| f == a && (ch == 'é' || a_has_u),
                pick,
            );
            runs.into_iter()
                .map(|run| (run.range, run.face))
                .collect::<Vec<_>>()
        };
        assert_eq!(split(true), [(0..4, a)]);
        assert_eq!(split(false), [(0..2, a), (2..4, b)]);
    }
}
