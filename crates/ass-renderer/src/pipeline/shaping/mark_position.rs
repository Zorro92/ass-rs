//! Marks in fonts without layout tables, ordered and placed as HarfBuzz's
//! fallback shaping does it: each mark is centred on its letter's advance,
//! above or below the letter's outline with a gap of 1/16 em, and marks of
//! the same kind stack. Marks after a ligature go over its last letter.
//!
//! Ported from rustybuzz's `fallback.rs` and HarfBuzz's
//! `hb-ot-shape-fallback.cc`, and kept under their notices:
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
//!
//! `hb-ot-shape-fallback.cc`:
//!
//! Copyright © 2011,2012  Google, Inc.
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

use ttf_parser::{Face, GlyphId};

use super::arabic_joining::Unit;
use super::legacy_layout::GlyphUnits;

/// The combining class of marks below their letter.
const BELOW: u8 = 220;

/// A glyph's outline box in font units: left edge, top, width, and height
/// (negative, downwards from the top).
#[derive(Clone, Copy)]
struct Extents {
    x: i32,
    top: i32,
    width: i32,
    height: i32,
}

fn extents(face: &Face<'_>, glyph: u32) -> Option<Extents> {
    let bbox = face.glyph_bounding_box(GlyphId(u16::try_from(glyph).ok()?))?;
    Some(Extents {
        x: i32::from(bbox.x_min),
        top: i32::from(bbox.y_max),
        width: i32::from(bbox.x_max) - i32::from(bbox.x_min),
        height: i32::from(bbox.y_min) - i32::from(bbox.y_max),
    })
}

/// Whether a mark of modified combining class `class` goes below its
/// letter: kasratan, kasra and the below class; every other Arabic mark goes
/// above.
fn is_below(class: u8) -> bool {
    matches!(class, 30 | 33 | BELOW)
}

/// Sort each run of marks by combining class, keeping the order of marks
/// of the same class, as Unicode normalization does.
pub(super) fn order_marks(units: &mut [Unit]) {
    for run in units.split_mut(|unit| unit.mark.is_none()) {
        run.sort_by_key(|unit| unit.mark);
    }
}

/// Place the marks of `units` (in logical order) in `glyphs`, which match
/// them one to one; `forward` is false for right-to-left runs.
pub(super) fn position_marks(
    face: &Face<'_>,
    units: &[Unit],
    glyphs: &mut [GlyphUnits],
    forward: bool,
) {
    let mut base = 0;
    while base < units.len() {
        let end = base
            + 1
            + units[base + 1..]
                .iter()
                .take_while(|unit| unit.mark.is_some())
                .count();
        if units[base].mark.is_none() {
            around_base(face, &units[base..end], &mut glyphs[base..end], forward);
        }
        base = end;
    }
}

fn around_base(face: &Face<'_>, units: &[Unit], glyphs: &mut [GlyphUnits], forward: bool) {
    let (base_glyph, _, [_, _, advance, _]) = glyphs[0];
    let Some(mut base) = extents(face, base_glyph) else {
        return;
    };
    base.x = 0;
    base.width = advance;
    let letters = units[0].letters;
    let last = if forward { letters - 1 } else { 0 };
    base.x += last * base.width / letters;
    base.width /= letters;
    let x_shift = if forward { -advance } else { 0 };
    let gap = i32::from(face.units_per_em()) / 16;
    let mut last_below = None;
    let mut stack = base;
    for (unit, glyph) in units[1..].iter().zip(&mut glyphs[1..]) {
        let below = unit.mark.is_some_and(is_below);
        if last_below != Some(below) {
            last_below = Some(below);
            stack = base;
        }
        let (x, y) =
            extents(face, glyph.0).map_or((0, 0), |mark| place(mark, &mut stack, below, gap));
        glyph.2 = [x + x_shift, y, 0, 0];
    }
}

/// The offset of a mark with `mark` extents on `stack`, the box of its
/// letter and the marks already placed there, which grows by the mark. No
/// mark moves towards its letter; one drawn above its place moves halfway.
fn place(mark: Extents, stack: &mut Extents, below: bool, gap: i32) -> (i32, i32) {
    let x = stack.x + (stack.width - mark.width) / 2 - mark.x;
    if below {
        stack.height -= gap;
        let y = stack.top + stack.height - mark.top;
        let lift = y.max(0);
        stack.height += mark.height - lift;
        (x, y - lift)
    } else {
        stack.top += gap;
        let y = stack.top - (mark.top + mark.height);
        let correction = (-y / 2).max(0);
        stack.top += correction - mark.height;
        (x, y + correction)
    }
}

#[cfg(test)]
mod tests {
    use super::super::arabic_joining::Unit;
    use super::super::test_font::build_with_boxes;
    use super::{order_marks, position_marks};
    use ttf_parser::Face;

    /// Units of one letter each, with these mark classes (0 for a letter).
    fn units(classes: &[u8]) -> Vec<Unit> {
        let unit = |&class: &u8| Unit {
            mark: (class > 0).then_some(class),
            ..Unit::plain('x', 0)
        };
        classes.iter().map(unit).collect()
    }

    /// Offsets of `glyphs` after placing the marks. Glyph 1 is a 500 by 400
    /// letter advancing 200; glyphs 2, 3 and 4 are 100 by 50 marks at x 10,
    /// drawn on the baseline, high above it and below it.
    fn placed(units: &[Unit], glyphs: &[u32], forward: bool) -> Vec<(i32, i32)> {
        let boxes = [
            [0; 4],
            [0, 0, 500, 400],
            [10, 0, 110, 50],
            [10, 700, 110, 750],
            [10, -300, 110, -250],
        ];
        let font = build_with_boxes(5, &[], &[], None, &boxes);
        let face = Face::parse(&font, 0).expect("font");
        let advance = |glyph: u32| if glyph == 1 { 200 } else { 0 };
        let mut out: Vec<_> = glyphs
            .iter()
            .map(|&g| (g, 0, [0, 0, advance(g), 0]))
            .collect();
        position_marks(&face, units, &mut out, forward);
        out.iter().map(|g| (g.2[0], g.2[1])).collect()
    }

    #[test]
    fn marks_are_centred_and_stacked_on_their_letter() {
        let stacked = units(&[0, 27, 31, 33]);
        let expected = [(0, 0), (40, 462), (40, 574), (40, -112)];
        assert_eq!(placed(&stacked, &[1, 2, 2, 2], false), expected);
        let forward = placed(&stacked, &[1, 2, 2, 2], true);
        assert_eq!(forward[1..], [(-160, 462), (-160, 574), (-160, -112)]);
        let below = placed(&units(&[0, 220, 30]), &[1, 2, 2], false);
        assert_eq!(below[1..], [(40, -112), (40, -224)]);
    }

    #[test]
    fn marks_drawn_away_from_their_place_move_only_away_from_the_letter() {
        let high = placed(&units(&[0, 27, 31, 33]), &[1, 3, 3, 3], false);
        assert_eq!(high[1..], [(40, -119), (40, -4), (40, -812)]);
        let low = placed(&units(&[0, 220, 220, 27]), &[1, 4, 4, 4], false);
        assert_eq!(low[1..], [(40, 0), (40, -112), (40, 762)]);
    }

    #[test]
    fn marks_after_a_ligature_go_over_its_last_letter() {
        let mut ligature = units(&[0, 230]);
        ligature[0].letters = 2;
        assert_eq!(placed(&ligature, &[1, 2], false)[1], (-10, 462));
        assert_eq!(placed(&ligature, &[1, 2], true)[1], (-110, 462));
    }

    #[test]
    fn marks_without_a_drawn_letter_stay_put() {
        let marks = units(&[230, 0, 230]);
        assert_eq!(placed(&marks, &[2, 0, 2], false), [(0, 0); 3]);
        assert_eq!(placed(&marks[1..], &[1, 0], false), [(0, 0); 2]);
    }

    #[test]
    fn runs_of_marks_are_sorted_by_class() {
        let mut marks = units(&[31, 27, 0, 230, 220, 33, 0]);
        order_marks(&mut marks);
        let classes: Vec<_> = marks.iter().map(|unit| unit.mark.unwrap_or(0)).collect();
        assert_eq!(classes, [27, 31, 0, 33, 220, 230, 0]);
    }
}
