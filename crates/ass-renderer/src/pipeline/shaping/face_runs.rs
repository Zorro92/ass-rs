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
/// them; any other character uses `fallback`'s face, or the primary face
/// (drawn as its missing-glyph box) when no font has it.
pub(super) fn face_runs(
    text: &str,
    primary: FontId,
    primary_has: impl Fn(char) -> bool,
    mut fallback: impl FnMut(char) -> Option<FontId>,
) -> Vec<FaceRun> {
    let mut runs: Vec<FaceRun> = Vec::new();
    for (start, ch) in text.char_indices() {
        let end = start + ch.len_utf8();
        let previous = runs.last().map(|run| run.face);
        let face = if u32::from(ch) < 0x20 || primary_has(ch) {
            primary
        } else if is_ignorable(ch) {
            previous.unwrap_or(primary)
        } else {
            fallback(ch).unwrap_or(primary)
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
fn is_ignorable(ch: char) -> bool {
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
    use super::{face_runs, FaceRun};
    use fontdb::ID;

    fn ids() -> (ID, ID) {
        let mut db = fontdb::Database::new();
        for name in ["Primary", "Fallback"] {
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
        (ids[0], ids[1])
    }

    fn runs(text: &str, fallback_has: fn(char) -> bool) -> Vec<FaceRun> {
        let (primary, other) = ids();
        face_runs(
            text,
            primary,
            |ch| ch.is_ascii(),
            |ch| fallback_has(ch).then_some(other),
        )
    }

    #[test]
    fn primary_covers_everything() {
        let (primary, _) = ids();
        assert_eq!(
            runs("plain text", |_| true),
            [FaceRun {
                range: 0..10,
                face: primary
            }]
        );
    }

    #[test]
    fn missing_characters_use_the_fallback_face() {
        let (primary, other) = ids();
        assert_eq!(
            runs("ab שלום 12", |_| true),
            [
                FaceRun {
                    range: 0..3,
                    face: primary
                },
                FaceRun {
                    range: 3..11,
                    face: other
                },
                FaceRun {
                    range: 11..14,
                    face: primary
                },
            ]
        );
    }

    #[test]
    fn ignorable_characters_stay_with_the_previous_face() {
        let (primary, other) = ids();
        assert_eq!(
            runs("é\u{200D}\u{FE0F}x", |ch| ch == 'é'),
            [
                FaceRun {
                    range: 0..8,
                    face: other
                },
                FaceRun {
                    range: 8..9,
                    face: primary
                }
            ]
        );
        assert_eq!(
            runs("\u{200B}x", |_| true),
            [FaceRun {
                range: 0..4,
                face: primary
            }]
        );
    }

    #[test]
    fn uncovered_characters_keep_the_primary_face() {
        let (primary, _) = ids();
        assert_eq!(
            runs("aé\tb", |_| false),
            [FaceRun {
                range: 0..5,
                face: primary
            }]
        );
    }

    #[test]
    fn control_characters_never_fall_back() {
        let (primary, other) = ids();
        let runs = face_runs("\u{1}", primary, |_| false, |_| Some(other));
        assert_eq!(
            runs,
            [FaceRun {
                range: 0..1,
                face: primary
            }]
        );
    }
}
