//! Arabic joining for fonts without layout tables, as HarfBuzz's fallback
//! shaping does it: each letter takes the presentation form its neighbours
//! call for, and lam followed by alef becomes one ligature, wherever the
//! font has a glyph for the result.
//!
//! Ported from rustybuzz's Arabic shaper, a port of HarfBuzz, and kept
//! under rustybuzz's notice:
//!
//! rustybuzz `LICENSE`:
//!
//! The MIT License (MIT)
//!
//! Copyright (c) HarfBuzz developers
//! Copyright (c) 2020 Evgeniy Reizner
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use super::arabic_forms::{forms, joining, mark_class, Joining, FINAL, INITIAL, ISOLATED, MEDIAL};
use super::mark_position::order_marks;

const LAM: char = '\u{0644}';
/// Alef variants and their lam-alef ligatures, isolated and final.
const LAM_ALEF: [(char, char, char); 4] = [
    ('\u{0622}', '\u{FEF5}', '\u{FEF6}'),
    ('\u{0623}', '\u{FEF7}', '\u{FEF8}'),
    ('\u{0625}', '\u{FEF9}', '\u{FEFA}'),
    ('\u{0627}', '\u{FEFB}', '\u{FEFC}'),
];

/// A character to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Unit {
    /// The character to look up.
    pub(super) ch: char,
    /// Its byte offset in the run.
    pub(super) offset: usize,
    /// Its modified combining class when it is a mark.
    pub(super) mark: Option<u8>,
    /// How many letters it stands for: 2 for a lam-alef ligature.
    pub(super) letters: i32,
}

impl Unit {
    /// The unit for `ch`, a single character at `offset`.
    pub(super) fn plain(ch: char, offset: usize) -> Self {
        Self {
            ch,
            offset,
            mark: None,
            letters: 1,
        }
    }
}

/// The form each character takes from its neighbours, if any.
fn form_columns(chars: &[(usize, char)]) -> Vec<Option<usize>> {
    let mut columns = vec![None; chars.len()];
    let mut previous: Option<(usize, Joining)> = None;
    for (index, &(_, ch)) in chars.iter().enumerate() {
        let kind = joining(ch);
        match kind {
            Joining::Transparent => continue,
            Joining::None => {}
            _ => match previous {
                Some((before, Joining::Dual | Joining::Causing)) => {
                    columns[index] = Some(FINAL);
                    columns[before] = match columns[before] {
                        Some(ISOLATED) => Some(INITIAL),
                        Some(FINAL) => Some(MEDIAL),
                        other => other,
                    };
                }
                _ => columns[index] = Some(ISOLATED),
            },
        }
        previous = Some((index, kind));
    }
    columns
}

/// The units of `text`, a run in logical order, where `has` says whether
/// the font has a glyph for a character.
pub(super) fn arabic_units(text: &str, has: impl Fn(char) -> bool) -> Vec<Unit> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let columns = form_columns(&chars);
    let shaped = |index: usize| {
        let (_, ch) = chars[index];
        columns[index]
            .and_then(|column| forms(ch)?.get(column).copied())
            .and_then(|form| char::from_u32(u32::from(form)))
            .filter(|&form| has(form))
    };
    let mut units = Vec::with_capacity(chars.len());
    let mut index = 0;
    while let Some(&(offset, ch)) = chars.get(index) {
        let ligature = (ch == LAM)
            .then(|| lam_alef(&chars, &columns, index))
            .flatten()
            .filter(|&ligature| {
                has(ligature) && shaped(index).is_some() && shaped(index + 1).is_some()
            });
        if let Some(ligature) = ligature {
            units.push(Unit {
                letters: 2,
                ..Unit::plain(ligature, offset)
            });
            index += 2;
            continue;
        }
        units.push(Unit {
            mark: mark_class(ch),
            ..Unit::plain(shaped(index).unwrap_or(ch), offset)
        });
        index += 1;
    }
    order_marks(&mut units);
    units
}

/// The lam-alef ligature for the lam at `index`, when an alef in final form
/// follows it.
fn lam_alef(chars: &[(usize, char)], columns: &[Option<usize>], index: usize) -> Option<char> {
    let &(_, next) = chars.get(index + 1)?;
    let &(_, isolated, final_form) = LAM_ALEF.iter().find(|(alef, ..)| *alef == next)?;
    match columns[index] {
        Some(INITIAL) => Some(isolated),
        Some(MEDIAL) => Some(final_form),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::arabic_units;

    fn drawn(text: &str, missing: &[char]) -> String {
        arabic_units(text, |ch| !missing.contains(&ch))
            .into_iter()
            .map(|unit| unit.ch)
            .collect()
    }

    #[test]
    fn letters_take_the_forms_their_neighbours_call_for() {
        assert_eq!(drawn("ج", &[]), "\u{FE9D}");
        assert_eq!(drawn("بجد", &[]), "\u{FE91}\u{FEA0}\u{FEAA}");
        assert_eq!(drawn("داب", &[]), "\u{FEA9}\u{FE8D}\u{FE8F}");
        assert_eq!(drawn("A ب", &[]), "A \u{FE8F}");
    }

    #[test]
    fn marks_are_looked_through_and_flagged() {
        let units: Vec<_> = arabic_units("بَج", |_| true)
            .into_iter()
            .map(|unit| (unit.ch, unit.offset, unit.mark))
            .collect();
        assert_eq!(
            units,
            [
                ('\u{FE91}', 0, None),
                ('\u{064E}', 2, Some(31)),
                ('\u{FE9E}', 4, None)
            ]
        );
        assert_eq!(
            drawn("مَّبِّ", &[]),
            "\u{FEE3}\u{0651}\u{064E}\u{FE90}\u{0651}\u{0650}"
        );
    }

    #[test]
    fn joiners_and_non_joiners_steer_joining() {
        assert_eq!(drawn("بـ", &[]), "\u{FE91}\u{0640}");
        assert_eq!(drawn("ب\u{200D}", &[]), "\u{FE91}\u{200D}");
        assert_eq!(drawn("ب\u{200C}ب", &[]), "\u{FE8F}\u{200C}\u{FE8F}");
        assert_eq!(drawn("ءب", &[]), "\u{0621}\u{FE8F}");
    }

    #[test]
    fn lam_and_alef_form_a_ligature() {
        let ligature = arabic_units("لا", |_| true);
        assert_eq!(ligature.len(), 1);
        assert_eq!((ligature[0].ch, ligature[0].letters), ('\u{FEFB}', 2));
        assert_eq!(drawn("بلا", &[]), "\u{FE91}\u{FEFC}");
        assert_eq!(drawn("لآ", &[]), "\u{FEF5}");
        assert_eq!(drawn("لب", &[]), "\u{FEDF}\u{FE90}");
        assert_eq!(drawn("ل", &[]), "\u{FEDD}");
    }

    #[test]
    fn missing_glyphs_keep_the_plain_letter() {
        assert_eq!(drawn("ج", &['\u{FE9D}']), "ج");
        assert_eq!(drawn("لا", &['\u{FEFB}']), "\u{FEDF}\u{FE8E}");
        assert_eq!(drawn("لا", &['\u{FEDF}']), "\u{0644}\u{FE8E}");
        assert_eq!(drawn("لا", &['\u{FE8E}']), "\u{FEDF}\u{0627}");
    }
}
