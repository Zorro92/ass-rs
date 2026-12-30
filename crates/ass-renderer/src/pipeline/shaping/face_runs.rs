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
/// them, or use the primary face where a run of its own begins (`is_apart`, given
/// the place of the character). Any other character uses `fallback`'s face, or the primary face
/// (drawn as its missing-glyph box) when no font has it. The character `before`
/// the text, if any, is the one that invisible characters at its start stay with.
pub(super) fn face_runs(
    text: &str,
    before: Option<char>,
    is_apart: impl Fn(usize) -> bool,
    primary: FontId,
    primary_has: impl Fn(char) -> bool,
    mut fallback: impl FnMut(char) -> Option<FontId>,
) -> Vec<FaceRun> {
    let mut face_of = |ch: char| {
        if u32::from(ch) < 0x20 || primary_has(ch) {
            primary
        } else {
            fallback(ch).unwrap_or(primary)
        }
    };
    let mut previous = before.map_or(primary, &mut face_of);
    let mut runs: Vec<FaceRun> = Vec::new();
    for (start, ch) in text.char_indices() {
        let end = start + ch.len_utf8();
        let face = match is_ignorable(ch) {
            true if is_apart(start) => primary,
            true => previous,
            false => face_of(ch),
        };
        previous = face;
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

    /// Ids of two faces: the primary and a fallback.
    fn ids() -> [ID; 2] {
        let mut db = fontdb::Database::new();
        for name in ["Primary", "A"] {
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
        [ids[0], ids[1]]
    }

    /// Runs of `text` where the primary face has ASCII only and fallback A
    /// has the characters `a_has` accepts.
    fn runs(text: &str, a_has: fn(char) -> bool) -> Vec<(Range<usize>, ID)> {
        let [primary, a] = ids();
        runs_with(text, &[], a_has)
    }

    /// Like `runs`, where a run of its own begins at the places `apart`.
    fn runs_with(text: &str, apart: &[usize], a_has: fn(char) -> bool) -> Vec<(Range<usize>, ID)> {
        let [primary, a] = ids();
        let found = face_runs(
            text,
            None,
            |start| apart.contains(&start),
            primary,
            |ch| ch.is_ascii() || ch == '\u{200D}',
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
        let [primary, a] = ids();
        let expected = [(0..3, primary), (3..11, a), (11..14, primary)];
        assert_eq!(runs("ab שלום 12", |_| true), expected);
    }

    #[test]
    fn ignorable_characters_stay_with_the_previous_face() {
        let [primary, a] = ids();
        assert_eq!(
            runs("é\u{200D}\u{FE0F}x", |ch| ch == 'é'),
            [(0..8, a), (8..9, primary)]
        );
        assert_eq!(runs("\u{200B}x", |_| true), [(0..4, primary)]);
    }

    #[test]
    fn ignorable_characters_that_are_apart_use_the_primary_face() {
        let [primary, a] = ids();
        let runs = runs_with("é\u{200D}é", &[2, 5], |ch| ch == 'é');
        assert_eq!(runs, [(0..2, a), (2..5, primary), (5..7, a)]);
    }

    #[test]
    fn uncovered_characters_keep_the_primary_face() {
        let [primary, ..] = ids();
        assert_eq!(runs("aé\tb", |_| false), [(0..5, primary)]);
    }

    #[test]
    fn control_characters_never_fall_back_but_spaces_do() {
        let [primary, a] = ids();
        let runs = face_runs("\u{1} ", None, |_| false, primary, |_| false, |_| Some(a));
        let runs: Vec<_> = runs.into_iter().map(|run| (run.range, run.face)).collect();
        assert_eq!(runs, [(0..1, primary), (1..2, a)]);
    }
}
