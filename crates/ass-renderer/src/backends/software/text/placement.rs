//! The places and shapes of a run's glyphs on the screen, in the steps that
//! libass keeps them in.
//!
//! The middle of the first glyph that is drawn is moved to the nearest eighth
//! of a pixel, and the other glyphs, all borders and boxes are whole eighths
//! away from it. So of the place on the screen only the part of a pixel counts,
//! and a run that moves comes back to the same shapes.
//!
//! Ported from libass's `ass_render.c` (`get_bitmap_glyph`), which has this
//! notice:
//!
//! Copyright (C) 2006 Evgeniy Stepanov <eugeni.stepanov@gmail.com>
//!
//! Permission to use, copy, modify, and distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above
//! copyright notice and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
//! OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

use crate::pipeline::outline::PlacedOutline;

use super::glyph_map::GlyphMap;
use super::glyph_mask::{GlyphMasks, GlyphShape, MaskKey, Outlines};
use super::matrix::Matrix;
use super::run_projection::RunProjection;

/// A glyph of a run and the box behind it, if it has one.
#[derive(Clone)]
pub(super) struct RunGlyph {
    /// Where its letter starts in the text of its piece.
    pub(super) cluster: u32,
    pub(super) glyph: PlacedOutline,
    pub(super) backdrop: Option<PlacedOutline>,
    /// Whether a karaoke sweep may start at this glyph.
    pub(super) starts_sweep: bool,
}

impl RunGlyph {
    /// Move the glyph this many pixels to the right and down.
    pub(super) fn move_by(&mut self, (right, down): (f32, f32)) {
        let outlines = [Some(&mut self.glyph), self.backdrop.as_mut()];
        for outline in outlines.into_iter().flatten() {
            outline.place.pen.x += right;
            outline.place.pen.y += down;
        }
    }
}

/// What is drawn of a glyph, from the pixel of its run's [`Placement`].
pub(super) struct GlyphShapes {
    pub(super) fill: Option<GlyphShape>,
    /// The bordered glyph, or its box.
    pub(super) border: Option<GlyphShape>,
}

/// Everything that the masks of a glyph depend on, and their pixels.
pub(super) type ShapesKey = [Option<(MaskKey, (i32, i32))>; 2];

impl GlyphShapes {
    fn shapes(&self) -> [Option<&GlyphShape>; 2] {
        [self.fill.as_ref(), self.border.as_ref()]
    }

    /// The shapes as a part of a cache key.
    pub(super) fn key(&self) -> ShapesKey {
        self.shapes()
            .map(|shape| shape.map(|shape| (shape.key(), shape.pixel)))
    }

    fn move_back(&mut self, pixel: (i32, i32)) {
        for shape in [&mut self.fill, &mut self.border].into_iter().flatten() {
            shape.pixel = (shape.pixel.0 - pixel.0, shape.pixel.1 - pixel.1);
        }
    }
}

/// The shapes of a run's glyphs, in the order of the text.
#[derive(Default)]
pub(super) struct Placement {
    /// The pixel that the shapes are placed from.
    pub(super) pixel: (i32, i32),
    /// The glyphs that are drawn, often a single drawing.
    pub(super) shapes: Vec<GlyphShapes>,
}

impl Placement {
    /// The memory that is kept for the shapes of the next run, in bytes.
    pub(super) fn kept_bytes(&self) -> usize {
        self.shapes.capacity() * size_of::<GlyphShapes>()
    }

    /// Hold the shapes that the `projection` makes of `glyphs` instead of those
    /// of another run, or return `None` when it makes none. Glyphs without a box
    /// have a border if it has a `width` across and down, in pixels of the
    /// frame. Borders come from the `kept` ones if they can.
    pub(super) fn place(
        &mut self,
        glyphs: &[RunGlyph],
        projection: &RunProjection,
        width: Option<(f64, f64)>,
        kept: &mut GlyphMasks,
    ) -> Option<()> {
        let mut placer = Placer {
            projection,
            width,
            kept,
            rest: (0.0, 0.0),
        };
        let shapes = &mut self.shapes;
        shapes.clear();
        shapes.reserve(glyphs.len());
        for glyph in glyphs {
            shapes.extend(placer.place(glyph, shapes.is_empty()));
        }
        let [fill, border] = shapes.first()?.shapes();
        let pixel = fill.or(border)?.pixel;
        for glyph in shapes {
            glyph.move_back(pixel);
        }
        self.pixel = pixel;
        Some(())
    }
}

/// Places the glyphs of a run one after the other.
struct Placer<'a> {
    projection: &'a RunProjection,
    width: Option<(f64, f64)>,
    kept: &'a mut GlyphMasks,
    /// How far the first glyph was from the eighth of a pixel that it is moved
    /// to, in eighths.
    rest: (f64, f64),
}

impl Placer<'_> {
    /// The shapes of a glyph, if any of it is drawn. All glyphs are the first
    /// one until then.
    fn place(&mut self, run_glyph: &RunGlyph, is_first: bool) -> Option<GlyphShapes> {
        let glyph = &run_glyph.glyph;
        let matrix = self.projection.matrix(&glyph.place);
        let outlines = glyph.outline.clone().map(Outlines::Glyph);
        let extent = outlines.as_ref().and_then(Outlines::extent);
        let map = GlyphMap::new(&matrix, extent.unwrap_or_default())?;
        let rest = if is_first { (0.0, 0.0) } else { self.rest };
        let (place, steps) = (map.place(rest)?, map.steps()?);
        if is_first {
            self.rest = map.rest(place);
        }
        let outlines = outlines.filter(|_| steps.is_visible());
        let fill = outlines.map(|fill| GlyphShape::new(fill, map.extent(), steps, place));
        let border = match &run_glyph.backdrop {
            Some(PlacedOutline { outline, place }) => outline.clone().and_then(|outline| {
                let matrix = self.projection.matrix(place);
                self.shape(Outlines::Glyph(outline), &matrix)
            }),
            None => self.border(glyph, &matrix, &map, fill.as_ref()),
        };
        (fill.is_some() || border.is_some()).then_some(GlyphShapes { fill, border })
    }

    /// The shape that `matrix` makes of `outlines`.
    fn shape(&self, outlines: Outlines, matrix: &Matrix) -> Option<GlyphShape> {
        let map = GlyphMap::new(matrix, outlines.extent()?)?;
        let (place, steps) = (map.place(self.rest)?, map.steps()?);
        Some(GlyphShape::new(outlines, map.extent(), steps, place))
    }

    /// The shape of `glyph`, which has this `matrix` and `map`, with its border.
    /// The border grows before the glyph is sheared and turned. One that is too
    /// thin to be seen leaves the glyph's own shape, its `fill`.
    fn border(
        &mut self,
        glyph: &PlacedOutline,
        matrix: &Matrix,
        map: &GlyphMap,
        fill: Option<&GlyphShape>,
    ) -> Option<GlyphShape> {
        let (width, outline) = (self.width?, glyph.outline.as_ref()?);
        let scale = glyph.place.scale;
        let across = width.0 / scale.0 / self.projection.aspect();
        let (powers, steps) = map.border_steps((across, width.1 / scale.1))?;
        if steps == (0, 0) {
            return fill.cloned();
        }
        let outlines = Outlines::border(outline, (powers, steps), self.kept);
        let smaller = |power: i32| 2.0_f64.powi(-power);
        let unit = (smaller(powers.0), smaller(powers.1));
        self.shape(outlines, &matrix.sized(unit, (0.0, 0.0)))
    }
}

#[cfg(test)]
mod tests;
