//! A run as it was shaped, before its glyphs get their size. As in libass, text
//! is shaped at one size whatever size it is drawn at, so one that grows or
//! shrinks in every frame is only shaped once.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use core::ops::Range;

use fontdb::ID as FontId;

use super::ink::ink_extents;
use super::shaped_run::{FaceHeight, ShapedRun};
use super::{GlyphSize, ShapedGlyph, ShapedText, SyntheticStyle};

/// A face of a run.
pub(super) struct UnscaledFace {
    pub(super) id: FontId,
    /// What the face lacks of the style asked for.
    pub(super) synthetic: SyntheticStyle,
    /// How high a font unit is, and how many of them the em is.
    pub(super) em: (f64, f32),
    /// How far the face reaches above the baseline.
    pub(super) ascent: i64,
    /// How far it reaches below, which is negative.
    pub(super) descent: i64,
}

impl UnscaledFace {
    /// The height of the em in pixels at `size`.
    fn em_size(&self, size: GlyphSize) -> f32 {
        let (unit, units) = self.em;
        (size.units().1 * unit) as f32 * units
    }
}

/// A glyph of a run. Its lengths are across and up.
pub(super) struct UnscaledGlyph {
    pub(super) glyph_id: u32,
    /// Where its letter starts in the text.
    pub(super) cluster: u32,
    /// The number of its face.
    pub(super) face: usize,
    pub(super) offset: (i32, i32),
    pub(super) advance: (i32, i32),
    /// Whether the glyph is turned a quarter turn, as in vertical text.
    pub(super) turned: bool,
    /// The left and right edge of its outline, if it has one.
    pub(super) ink: Option<(i64, i64)>,
}

/// A run that was shaped as a whole. All lengths are in 64ths of a pixel at the
/// shaping size.
pub(crate) struct UnscaledRun {
    /// The glyphs from left to right.
    pub(super) glyphs: Vec<UnscaledGlyph>,
    /// The faces, first the one of the font asked for.
    pub(super) faces: Vec<UnscaledFace>,
    /// The bytes of the text that are in one face each, and its number.
    pub(super) parts: Vec<(Range<usize>, usize)>,
    /// Whether some of the text reads right to left.
    pub(super) is_mixed: bool,
}

impl UnscaledRun {
    /// The run with glyphs of this `size`. Fonts count up and pixels down, so
    /// offsets and advances that are not across change sign.
    pub(super) fn at(&self, size: GlyphSize) -> ShapedRun {
        let of_face = |face: &UnscaledFace| ShapedGlyph {
            glyph_id: 0,
            x_position: 0.0,
            y_position: 0.0,
            x_offset: 0.0,
            y_offset: 0.0,
            x_advance: 0.0,
            room: 0.0,
            y_advance: 0.0,
            cluster: 0,
            font_id: face.id,
            font_size: face.em_size(size),
            size,
            ascent: size.y(face.ascent),
            descent: size.y(face.descent),
            turned: false,
            synthetic: face.synthetic,
            ink: None,
        };
        let faces: smallvec::SmallVec<[ShapedGlyph; 1]> = self.faces.iter().map(of_face).collect();
        let mut cursor = (0.0, 0.0);
        let place = |glyph: &UnscaledGlyph| {
            let across = |(x, _): (i32, i32)| size.x(x.into());
            let down = |(_, y): (i32, i32)| -size.y(y.into());
            let (x_offset, y_offset) = (across(glyph.offset), down(glyph.offset));
            let (x_advance, y_advance) = (across(glyph.advance), down(glyph.advance));
            let placed = ShapedGlyph {
                glyph_id: glyph.glyph_id,
                x_position: cursor.0 + x_offset,
                y_position: cursor.1 + y_offset,
                x_offset,
                y_offset,
                x_advance,
                y_advance,
                cluster: glyph.cluster,
                turned: glyph.turned,
                ink: glyph.ink.map(|(left, right)| (size.x(left), size.x(right))),
                ..faces[glyph.face].clone()
            };
            cursor.0 += x_advance;
            cursor.1 += y_advance;
            placed
        };
        let glyphs: Vec<_> = self.glyphs.iter().map(place).collect();
        let width = cursor.0;

        // `height` is the ascent+descent box (Windows metrics) of the faces used,
        // matching libass, which takes each line's ascent and descent from the
        // faces of its glyphs; the line-to-line advance is computed in the pipeline.
        let heights: Vec<FaceHeight> = self
            .parts
            .iter()
            .map(|(range, face)| FaceHeight {
                range: range.clone(),
                ascent: faces[*face].ascent,
                descent: faces[*face].descent,
            })
            .collect();
        let (ascent, descent) = heights
            .iter()
            .map(|face| (face.ascent, face.descent))
            .reduce(|a, b| (a.0.max(b.0), a.1.min(b.1)))
            .unwrap_or((faces[0].ascent, faces[0].descent));
        let (ink_min, ink_max) = ink_extents(&glyphs).unwrap_or((0.0, width));
        let whole = ShapedText {
            width,
            height: ascent - descent,
            baseline: ascent,
            font_size: faces[0].font_size,
            glyphs,
            ascent,
            descent,
            ink_min,
            ink_max,
        };
        ShapedRun {
            whole,
            heights,
            is_mixed: self.is_mixed,
        }
    }

    /// The memory that the run takes, in bytes.
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + size_of_val(self.glyphs.as_slice())
            + size_of_val(self.faces.as_slice())
            + size_of_val(self.parts.as_slice())
    }
}
