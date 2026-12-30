//! Where a run's glyphs go around its anchor, the pen's start on the baseline:
//! they get their size, which is where the border grows, are sheared by
//! `\fax`/`\fay` one by one, each around its own origin, and then turned
//! together by `\frx`, `\fry` and `\frz` in front of a camera. The picture
//! this makes is stretched sideways last, if the frame's pixels are not
//! square.
//!
//! As in libass, every glyph starts at a whole 64th of a pixel of the screen,
//! once the run is stretched but before it is turned. Then
//! (`quantize_transform`) the middle of the run's first glyph that can be drawn
//! is moved to the nearest eighth of a pixel on the screen, and the other glyphs
//! are whole eighths away from it. So of the place on the screen only the part
//! of a pixel counts, and a run that moves comes back to the same placements.

use std::sync::Arc;

use crate::backends::stroker::{MAX_PLACE, PRECISION};
use crate::pipeline::outline::{GlyphPlace, PlacedOutline, SourceOutline};
use crate::pipeline::shaping::ShapedText;
use crate::utils::{to_64ths, RenderError};

use super::effects::{Rotation, RunEffects};
use super::glyph_map::{Extent, GlyphMap, MAX_STEPS, STEPS};
use super::glyph_mask::{GlyphMasks, GlyphShape, Outlines};
use super::matrix::Matrix;

/// What is drawn of a glyph, from the pixel of its run's [`Placement`].
pub(super) struct GlyphShapes {
    pub(super) fill: GlyphShape,
    pub(super) border: Option<GlyphShape>,
}

/// The glyph that a run is lined up by. The default one is at the start of the
/// run and has no outline.
#[derive(Clone, Copy, Default)]
pub(super) struct FirstGlyph {
    extent: Extent,
    place: GlyphPlace,
}

impl FirstGlyph {
    /// The glyph at `place` with this `outline`, or without one, such as a
    /// space.
    pub(super) fn new(place: GlyphPlace, outline: Option<&SourceOutline>) -> Self {
        let extent = outline.and_then(|outline| Extent::of([outline.path()]));
        Self {
            extent: extent.unwrap_or_default(),
            place,
        }
    }
}

/// The way from a run's shaped glyphs to their shapes on the screen.
pub(super) struct Placement {
    /// The pixel that the middle of the first glyph lies in, which the shapes
    /// are placed from.
    pub(super) pixel: (i32, i32),
    /// How many eighths of a pixel this middle is from the pixel's corner.
    eighths: (i32, i32),
    /// The column of the screen that this middle belongs at.
    column: f64,
    /// How far right the run starts of a whole 32nd of a pixel, in pixels.
    part: f64,
    /// The width of the frame's pixels over their height.
    aspect: f64,
    /// Where the `view` shows this middle.
    first: (f64, f64),
    /// The shear of the glyphs to the right.
    fax: f64,
    /// The shear of the glyphs.
    shear: Matrix,
    /// The turn of the run, up to a move on the screen.
    view: Matrix,
}

/// A [`Placement`] without its pixel, as bits.
pub(super) type PlacementKey = ([[[u64; 3]; 3]; 2], (i32, i32), [u64; 2]);

impl Placement {
    /// The placement of a run with its anchor at `anchor`, in a frame whose
    /// pixels are `aspect` times as wide as high. It is lined up by the first of
    /// the `glyphs`, in the order of the text, that is not too far away or too
    /// large to be drawn. Without such a glyph there is nothing to place.
    pub(super) fn new(
        run: &RunEffects,
        shaped: &ShapedText,
        anchor: (f64, f64),
        aspect: f64,
        glyphs: impl IntoIterator<Item = Result<FirstGlyph, RenderError>>,
    ) -> Result<Option<Self>, RenderError> {
        let (fax, fay) = run.shear;
        let (column, part) = split_column(anchor.0 * aspect, aspect);
        let row = to_64ths(anchor.1);
        let mut placement = Self {
            pixel: (0, 0),
            eighths: (0, 0),
            column,
            part,
            aspect,
            first: (0.0, 0.0),
            fax,
            shear: Matrix::shear(fax, fay),
            view: view(run.rotation, shaped, anchor, aspect),
        };
        let first = glyphs.into_iter().find_map(|glyph| {
            let shown = |glyph| Some((glyph, placement.middle(&glyph, (column, row))?));
            glyph.map(shown).transpose()
        });
        let Some((first, from_anchor)) = first.transpose()? else {
            return Ok(None);
        };
        placement.column += from_anchor.0;
        let eighths = (
            nearest_eighth(placement.column),
            nearest_eighth(row + from_anchor.1),
        );
        placement.pixel = (eighths.0 >> 3, eighths.1 >> 3);
        placement.eighths = (eighths.0 & 7, eighths.1 & 7);
        let Matrix([across, down, depth]) = &mut placement.view;
        if (depth[0], depth[1]) == (0.0, 0.0) {
            across[2] = 0.0;
            down[2] = 0.0;
        }
        let matrix = placement.matrix(&first.place);
        placement.first = matrix.point(first.extent.middle);
        Ok(Some(placement))
    }

    /// Where the view shows the middle of `glyph`, or `None` when a run with its
    /// anchor at `anchor` has it too far away or too large to be drawn.
    fn middle(&self, glyph: &FirstGlyph, anchor: (f64, f64)) -> Option<(f64, f64)> {
        let map = GlyphMap::new(&self.matrix(&glyph.place), glyph.extent)?;
        let middle = map.centre();
        let is_near = |anchor: f64, way: f64| ((anchor + way) * STEPS).abs() < MAX_STEPS;
        let is_drawn = is_near(anchor.0, middle.0) && is_near(anchor.1, middle.1);
        (is_drawn && map.steps().is_some()).then_some(middle)
    }

    /// The way from the outline of a glyph at `place` to the view. The line at
    /// the glyph's ascent stays in place when it is sheared.
    fn matrix(&self, place: &GlyphPlace) -> Matrix {
        let start = f64::from(place.pen.x);
        let lean = self.fax * f64::from(place.ascent);
        let pen = (start + lean, place.pen.y.into());
        let sized = Matrix::scale(place.scale, place.offset);
        let placed = self.shear.then(&Matrix::translation(pen));
        let stretched = start * self.aspect;
        let nudge = to_64ths(self.part + stretched) - stretched;
        let turned = sized.then(&placed).then(&self.view);
        turned.then(&Matrix::translation((nudge, 0.0)))
    }

    /// The column of the screen that a karaoke sweep starts at if the run
    /// starts `left` pixels from the middle of its first glyph.
    pub(super) fn sweep_start(&self, left: f64) -> f64 {
        to_64ths(self.column + left)
    }

    /// How far right of the middle of the run's first glyph the `glyph` starts
    /// before anything is rounded, in pixels.
    pub(super) fn left(&self, glyph: &PlacedOutline) -> f64 {
        let matrix = self.matrix(&glyph.place);
        let points = glyph.outline.path().points().iter();
        let columns = points.map(|point| matrix.point((point.x.into(), point.y.into())).0);
        columns.fold(f64::INFINITY, f64::min) - self.first.0
    }

    /// The shape of the `glyph`, with a border if it has one of this width
    /// across and down. The border grows before the glyph is sheared and
    /// turned. It comes from the `kept` ones if it can.
    pub(super) fn shapes(
        &self,
        glyph: &PlacedOutline,
        border: Option<(f64, f64)>,
        kept: &mut GlyphMasks,
    ) -> Option<GlyphShapes> {
        let matrix = self.matrix(&glyph.place);
        let outlines = Outlines::Glyph(Arc::clone(&glyph.outline));
        let map = GlyphMap::new(&matrix, outlines.extent()?)?;
        let fill = self.shape(outlines, &map)?;
        let border = border.and_then(|width| {
            let scale = glyph.place.scale;
            let width = (width.0 / scale.0, width.1 / scale.1);
            let powers = map.border_powers(width);
            let steps = (steps(width.0, powers.0)?, steps(width.1, powers.1)?);
            if steps == (0, 0) {
                return Some(fill.clone());
            }
            let outlines = Outlines::border(&glyph.outline, (powers, steps), kept);
            let smaller = |power: i32| 2.0_f64.powi(-power);
            let unit = (smaller(powers.0), smaller(powers.1));
            let matrix = Matrix::scale(unit, (0.0, 0.0)).then(&matrix);
            let map = GlyphMap::new(&matrix, outlines.extent()?)?;
            self.shape(outlines, &map)
        });
        Some(GlyphShapes { fill, border })
    }

    /// The shape of `outlines` with this `map`.
    fn shape(&self, outlines: Outlines, map: &GlyphMap) -> Option<GlyphShape> {
        let place = self.place(map)?;
        Some(GlyphShape::new(outlines, map.extent(), map.steps()?, place))
    }

    /// The eighths of a pixel from the corner of the pixel to the middle of a
    /// glyph with this `map`, or `None` when it is too far away to be drawn.
    fn place(&self, map: &GlyphMap) -> Option<(i32, i32)> {
        let along = |eighths: i32, middle: f64, first: f64| {
            let place = (f64::from(eighths) + (middle - first) * STEPS).round_ties_even();
            (place.abs() < f64::from(i32::MAX)).then_some(place as i32)
        };
        let middle = map.centre();
        Some((
            along(self.eighths.0, middle.0, self.first.0)?,
            along(self.eighths.1, middle.1, self.first.1)?,
        ))
    }

    /// The bits of everything the outlines depend on, for a cache key.
    pub(super) fn key(&self) -> PlacementKey {
        let maps = [self.shear.key(), self.view.key()];
        let start = [self.part, self.aspect].map(f64::to_bits);
        (maps, self.eighths, start)
    }
}

/// A border `width` units wide in steps of the stroker, whose units are smaller
/// by this `power` of two, or `None` when it is too wide to be drawn.
fn steps(width: f64, power: i32) -> Option<i32> {
    let width = width * 2.0_f64.powi(power);
    (width < f64::from(MAX_PLACE)).then(|| (width / f64::from(PRECISION)).round_ties_even() as i32)
}

/// The turn of a run around its anchor in front of the camera, as in libass
/// (`calc_transform_matrix`): about Z, X and Y, then the division by the
/// distance from the camera. A rotation without an origin turns the run about
/// its own middle.
fn view(
    rotation: Option<Rotation>,
    shaped: &ShapedText,
    anchor: (f64, f64),
    aspect: f64,
) -> Matrix {
    let stretched = |[across, down, depth]: [[f64; 3]; 3]| {
        Matrix([across.map(|value| value * aspect), down, depth])
    };
    let Some(Rotation {
        x,
        y,
        z,
        origin,
        camera,
    }) = rotation
    else {
        return stretched(Matrix::translation((0.0, 0.0)).0);
    };
    let (cx, cy) = origin.map_or_else(
        || {
            let middle = shaped.height / 2.0 - shaped.baseline;
            (f64::from(shaped.width / 2.0), f64::from(middle))
        },
        |(x, y)| (x - anchor.0, y - anchor.1),
    );
    let turn = |degrees: f64| degrees.to_radians().sin_cos();
    let ((sin_x, cos_x), (sin_y, cos_y), (sin_z, cos_z)) = (turn(x), turn(y), turn(z));
    let flat = Matrix([[cos_z, sin_z, 0.0], [-sin_z, cos_z, 0.0], [0.0, 0.0, 1.0]]);
    let depth = [sin_y / camera, -sin_x * cos_y / camera, 1.0];
    let seen = |centre: f64, way: [f64; 2]| {
        [
            centre * depth[0] + way[0],
            centre * depth[1] + way[1],
            centre,
        ]
    };
    let tilted = stretched([
        seen(cx, [cos_y, sin_x * sin_y]),
        seen(cy, [0.0, cos_x]),
        depth,
    ]);
    Matrix::translation((-cx, -cy)).then(&flat).then(&tilted)
}

/// The screen's `column` that a run starts at as whole 32nds of a pixel, which
/// do not change what its glyphs are rounded to, and the rest. In a frame of
/// square pixels all glyphs are whole 64ths from the start, so a run with the
/// same shape has the same rest unless it starts halfway between two of them.
fn split_column(column: f64, aspect: f64) -> (f64, f64) {
    let steps = column.clamp(-1e9, 1e9) * 64.0;
    let is_half = steps - steps.floor() == 0.5;
    if aspect == 1.0 && !is_half {
        return (steps.round() / 64.0, 0.0);
    }
    let whole = (steps / 2.0).floor() * 2.0;
    (whole / 64.0, (steps - whole) / 64.0)
}

/// The nearest whole eighth of a pixel.
fn nearest_eighth(place: f64) -> i32 {
    (place * STEPS).round_ties_even() as i32
}

#[cfg(test)]
mod tests;
