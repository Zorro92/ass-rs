//! Rules for Arabic text in fonts that have the forms of the letters and none
//! of their own rules.
//!
//! In such a font HarfBuzz draws each letter in the form that its neighbours
//! call for, and then ligatures, as far as Unicode has characters for them and
//! the font has glyphs for those. rustybuzz leaves this part out, but it
//! follows the rules in a font's `GSUB` table, so here is one with these.
//!
//! Ported from HarfBuzz's `hb-ot-shaper-arabic-fallback.hh`, and kept under its
//! notice:
//!
//! Copyright © 2012  Google, Inc.
//!
//!  This is part of HarfBuzz, a text shaping library.
//!
//! Permission is hereby granted, without written agreement and without
//! license or royalty fees, to use, copy, modify, and distribute this
//! software and its documentation for any purpose, provided that the
//! above copyright notice and the following two paragraphs appear in
//! all copies of this software.
//!
//! IN NO EVENT SHALL THE COPYRIGHT HOLDER BE LIABLE TO ANY PARTY FOR
//! DIRECT, INDIRECT, SPECIAL, INCIDENTAL, OR CONSEQUENTIAL DAMAGES
//! ARISING OUT OF THE USE OF THIS SOFTWARE AND ITS DOCUMENTATION, EVEN
//! IF THE COPYRIGHT HOLDER HAS BEEN ADVISED OF THE POSSIBILITY OF SUCH
//! DAMAGE.
//!
//! THE COPYRIGHT HOLDER SPECIFICALLY DISCLAIMS ANY WARRANTIES, INCLUDING,
//! BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND
//! FITNESS FOR A PARTICULAR PURPOSE.  THE SOFTWARE PROVIDED HEREUNDER IS
//! ON AN "AS IS" BASIS, AND THE COPYRIGHT HOLDER HAS NO OBLIGATION TO
//! PROVIDE MAINTENANCE, SUPPORT, UPDATES, ENHANCEMENTS, OR MODIFICATIONS.
//!
//! Google Author(s): Behdad Esfahbod

#[cfg(feature = "nostd")]
use alloc::{vec, vec::Vec};
use core::ops::RangeInclusive;

use super::arabic_forms::{FINAL, FORMS, INITIAL, ISOLATED, MEDIAL, ROW};
use super::arabic_ligatures::{MARKS, THREE_LETTERS, TWO_LETTERS};

/// Kinds of rules: one glyph for another, and one for several.
const SINGLE: u16 = 1;
const LIGATURE: u16 = 4;
/// Says that a rule looks through marks.
const IGNORE_MARKS: u16 = 8;

/// The features with the rules, in the order of their names. HarfBuzz turns on
/// `Buzz` for every text, after the ones for the forms.
const FEATURES: [([u8; 4], &[usize]); 5] = [
    (*b"Buzz", &[4, 5, 6]),
    (*b"fina", &[2]),
    (*b"init", &[0]),
    (*b"isol", &[3]),
    (*b"medi", &[1]),
];

/// A `GSUB` table for a font whose glyph for a character is `glyph`, unless
/// the font has no forms of Arabic letters.
pub(super) fn arabic_rules(glyph: impl Fn(u16) -> Option<u16>) -> Option<Vec<u8>> {
    let form = |column| form_rules(column, &glyph);
    let rules = [
        form(INITIAL),
        form(MEDIAL),
        form(FINAL),
        form(ISOLATED),
        ligature_rules(THREE_LETTERS, IGNORE_MARKS, &glyph),
        ligature_rules(TWO_LETTERS, IGNORE_MARKS, &glyph),
        ligature_rules(MARKS, 0, &glyph),
    ];
    if rules.iter().all(Option::is_none) {
        return None;
    }
    let count = FEATURES.len() as u16;
    let language = [vec![0, 0xFFFF, count], (0..count).collect()].concat();
    let script = table(vec![Table(language), Number(0)]);
    let [ar, ab] = [*b"ar", *b"ab"].map(|half| Number(u16::from_be_bytes(half)));
    let scripts = table(vec![Number(1), ar, ab, Table(script)]);
    let mut features = vec![Number(count)];
    for ([a, b, c, d], lookups) in FEATURES {
        let lookups = lookups.iter().filter(|&&at| rules[at].is_some());
        let lookups: Vec<u16> = lookups.map(|&at| at as u16).collect();
        features.extend([[a, b], [c, d]].map(|half| Number(u16::from_be_bytes(half))));
        features.push(Table([vec![0, lookups.len() as u16], lookups].concat()));
    }
    let count = Number(rules.len() as u16);
    let rules = rules.map(|rules| Table(rules.unwrap_or_else(|| vec![SINGLE, 0, 0])));
    let rules = table([count].into_iter().chain(rules).collect());
    let gsub = vec![
        Number(1),
        Number(0),
        Table(scripts),
        Table(table(features)),
        Table(rules),
    ];
    Some(table(gsub).into_iter().flat_map(u16::to_be_bytes).collect())
}

/// The rules that draw letters in one of the forms in [`FORMS`].
fn form_rules(column: usize, glyph: impl Fn(u16) -> Option<u16>) -> Option<Vec<u16>> {
    let form = |row: &[u16]| Some((glyph(row[0])?, glyph(row[column])?));
    let rows = FORMS.chunks_exact(ROW).filter(|row| row[column] != 0);
    let forms = rows.filter_map(form);
    let forms = found_rows(forms.filter(|(letter, form)| letter != form).collect());
    if forms.is_empty() {
        return None;
    }
    let (letters, forms): (Vec<u16>, Vec<u16>) = forms.into_iter().unzip();
    let mut words = vec![
        Number(2),
        Table(coverage(&letters)),
        Number(forms.len() as u16),
    ];
    words.extend(forms.into_iter().map(Number));
    Some(lookup(SINGLE, IGNORE_MARKS, table(words)))
}

/// The rules that draw `ligatures`, which are listed by their first letter.
fn ligature_rules<const N: usize>(
    ligatures: &[([u16; N], u16)],
    flags: u16,
    glyph: impl Fn(u16) -> Option<u16>,
) -> Option<Vec<u16>> {
    let rule = |(letters, ligature): &([u16; N], u16)| {
        let ligature = glyph(*ligature)?;
        let others: Option<Vec<u16>> = letters[1..].iter().map(|&other| glyph(other)).collect();
        Some(Table([vec![ligature, N as u16], others?].concat()))
    };
    let of_one_letter = ligatures.chunk_by(|one, next| one.0[0] == next.0[0]);
    let sets = of_one_letter.filter_map(|set| {
        let rules: Vec<_> = set.iter().filter_map(rule).collect();
        Some((glyph(set[0].0[0])?, rules))
    });
    let sets = found_rows(sets.collect());
    if sets.iter().all(|(_, rules)| rules.is_empty()) {
        return None;
    }
    let letters: Vec<u16> = sets.iter().map(|(letter, _)| *letter).collect();
    let mut words = vec![
        Number(1),
        Table(coverage(&letters)),
        Number(sets.len() as u16),
    ];
    words.extend(sets.into_iter().map(|(_, mut rules)| {
        rules.insert(0, Number(rules.len() as u16));
        Table(table(rules))
    }));
    Some(lookup(LIGATURE, flags, table(words)))
}

fn lookup(kind: u16, flags: u16, rules: Vec<u16>) -> Vec<u16> {
    table(vec![Number(kind), Number(flags), Number(1), Table(rules)])
}

fn coverage(glyphs: &[u16]) -> Vec<u16> {
    [&[1, glyphs.len() as u16], glyphs].concat()
}

/// `rows` in the order of their glyphs. Characters can share a glyph; of the
/// rows for one glyph, only the one that HarfBuzz finds is left.
fn found_rows<T>(mut rows: Vec<(u16, T)>) -> Vec<(u16, T)> {
    rows.sort_by_key(|(glyph, _)| *glyph);
    let glyphs: Vec<u16> = rows.iter().map(|(glyph, _)| *glyph).collect();
    let mut places = 0..;
    rows.retain(|(glyph, _)| place(&glyphs, *glyph) == places.next());
    rows
}

/// Where HarfBuzz finds `glyph` in the coverage table that it makes of sorted
/// `glyphs`, which is a list of glyphs or, if that is shorter, of ranges.
fn place(glyphs: &[u16], glyph: u16) -> Option<usize> {
    let mut ranges: Vec<(u16, u16, usize)> = Vec::new();
    for (at, &next) in glyphs.iter().enumerate() {
        match ranges.last_mut() {
            Some((_, last, _)) if last.checked_add(1) == Some(next) => *last = next,
            _ => ranges.push((next, next, at)),
        }
    }
    if glyphs.len() <= 3 * ranges.len() {
        return search(glyphs.len(), |at| glyphs[at]..=glyphs[at], glyph);
    }
    ranges.sort_unstable();
    let range = search(ranges.len(), |at| ranges[at].0..=ranges[at].1, glyph)?;
    let (first, _, place) = ranges[range];
    Some(place + usize::from(glyph - first))
}

/// Which of `count` sorted `ranges` a binary search finds `glyph` in.
fn search(
    count: usize,
    ranges: impl Fn(usize) -> RangeInclusive<u16>,
    glyph: u16,
) -> Option<usize> {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = (low + high - 1) / 2;
        let range = ranges(middle);
        if glyph < *range.start() {
            high = middle;
        } else if glyph > *range.end() {
            low = middle + 1;
        } else {
            return Some(middle);
        }
    }
    None
}

/// What a table of a font has in one of its places.
enum Word {
    Number(u16),
    /// A table, which follows, and here its distance from the start of this one.
    Table(Vec<u16>),
}

use Word::{Number, Table};

/// The table with these words, followed by its parts.
fn table(words: Vec<Word>) -> Vec<u16> {
    let count = words.len();
    let (mut table, mut parts) = (Vec::with_capacity(count), Vec::new());
    for word in words {
        table.push(match word {
            Number(word) => word,
            Table(_) => ((count + parts.len()) * 2) as u16,
        });
        if let Table(part) = word {
            parts.extend(part);
        }
    }
    table.extend(parts);
    table
}
