//! Where a run's glyphs go around its anchor, the pen's start on the baseline:
//! they are stretched by `\fscx`, which is where the border grows, sheared by
//! `\fax`/`\fay` one by one, each around its own origin, and then turned
//! together by `\frx`, `\fry` and `\frz` in front of a camera. The picture
//! this makes is stretched sideways last, if the frame's pixels are not
//! square.
//!
//! As in libass (`quantize_transform`), the middle of the run's first glyph is
//! moved to the nearest eighth of a pixel on the screen, and the other glyphs
//! are whole eighths away from it. So of the place on the screen only the part
//! of a pixel counts, and a run that moves comes back to the same placements.

use std::sync::Arc;

use crate::backends::stroker::{MAX_PLACE, PRECISION};
use crate::pipeline::outline::PlacedOutline;
use crate::pipeline::shaping::ShapedText;

use super::effects::{Rotation, RunEffects};
use super::glyph_map::{Extent, GlyphMap, STEPS};
use super::glyph_mask::{GlyphShape, Outlines};
use super::matrix::Matrix;

/// What is drawn of a glyph, from the pixel of its run's [`Placement`].
pub(super) struct GlyphShapes {
    pub(super) fill: GlyphShape,
    pub(super) border: Option<GlyphShape>,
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
    /// Where the `view` shows this middle.
    first: (f64, f64),
    /// How much wider the glyphs are drawn, before the rest.
    stretch: f64,
    /// The shear of the stretched glyphs.
    shear: Matrix,
    /// The turn of the run, up to a move on the screen.
    view: Matrix,
}

/// A [`Placement`] without its pixel, as bits.
pub(super) type PlacementKey = ([[[u64; 3]; 3]; 2], u64, (i32, i32));

impl Placement {
    /// The placement of a run with its anchor at `anchor`, whose `first` glyph
    /// is this one, in a frame whose pixels are `aspect` times as wide as high.
    pub(super) fn new(
        run: &RunEffects,
        shaped: &ShapedText,
        anchor: (f32, f32),
        aspect: f32,
        first: Option<&PlacedOutline>,
    ) -> Self {
        let aspect = f64::from(aspect);
        let stretch = f64::from(run.stretch);
        let (fax, fay) = (f64::from(run.shear.0), f64::from(run.shear.1));
        let mut placement = Self {
            pixel: (0, 0),
            eighths: (0, 0),
            column: 0.0,
            first: (0.0, 0.0),
            stretch,
            shear: if stretch == 0.0 {
                Matrix::shear(0.0, 0.0)
            } else {
                Matrix::shear(fax * stretch, fay / stretch)
            },
            view: view(run.rotation, shaped, anchor, aspect),
        };
        let from_anchor = placement.middle(first);
        let anchor = (
            to_64ths(f64::from(anchor.0) * aspect),
            to_64ths(f64::from(anchor.1)),
        );
        placement.column = anchor.0 + from_anchor.0;
        let eighths = (
            nearest_eighth(placement.column),
            nearest_eighth(anchor.1 + from_anchor.1),
        );
        placement.pixel = (eighths.0 >> 3, eighths.1 >> 3);
        placement.eighths = (eighths.0 & 7, eighths.1 & 7);
        let Matrix([across, down, depth]) = &mut placement.view;
        if (depth[0], depth[1]) == (0.0, 0.0) {
            across[2] = 0.0;
            down[2] = 0.0;
        }
        placement.first = placement.middle(first);
        placement
    }

    /// Where the view shows the middle of the `first` glyph.
    fn middle(&self, first: Option<&PlacedOutline>) -> (f64, f64) {
        let shown = first.and_then(|glyph| {
            let middle = Extent::of([glyph.outline.path()])?.middle;
            let shown = self.matrix(glyph).point(middle);
            (shown.0.is_finite() && shown.1.is_finite()).then_some(shown)
        });
        shown.unwrap_or_default()
    }

    /// The way from the outline of `glyph` to the view.
    fn matrix(&self, glyph: &PlacedOutline) -> Matrix {
        let pen = (f64::from(glyph.pen.x) * self.stretch, glyph.pen.y.into());
        let sized = Matrix::scale(
            self.scale(glyph),
            (glyph.offset.0 * self.stretch, glyph.offset.1),
        );
        let placed = self.shear.then(&Matrix::translation(pen));
        sized.then(&placed).then(&self.view)
    }

    /// The size of the units of the stretched `glyph`.
    fn scale(&self, glyph: &PlacedOutline) -> (f64, f64) {
        (glyph.scale.0 * self.stretch, glyph.scale.1)
    }

    /// The column of the screen that a karaoke sweep starts at if the run
    /// starts `left` pixels from the middle of its first glyph.
    pub(super) fn sweep_start(&self, left: f64) -> f64 {
        to_64ths(self.column + left)
    }

    /// How far right of the middle of the run's first glyph the `glyph` starts
    /// before anything is rounded, in pixels.
    pub(super) fn left(&self, glyph: &PlacedOutline) -> f64 {
        let matrix = self.matrix(glyph);
        let points = glyph.outline.path().points().iter();
        let columns = points.map(|point| matrix.point((point.x.into(), point.y.into())).0);
        columns.fold(f64::INFINITY, f64::min) - self.first.0
    }

    /// The shape of the `glyph`, with a border if it has one of this width
    /// across and down. The border grows before the glyph is sheared and
    /// turned.
    pub(super) fn shapes(
        &self,
        glyph: &PlacedOutline,
        border: Option<(f32, f32)>,
    ) -> Option<GlyphShapes> {
        let matrix = self.matrix(glyph);
        let outlines = Outlines::Glyph(Arc::clone(&glyph.outline));
        let map = GlyphMap::new(&matrix, outlines.extent()?)?;
        let fill = self.shape(outlines, &map)?;
        let border = border.and_then(|width| {
            let scale = self.scale(glyph);
            let width = (f64::from(width.0) / scale.0, f64::from(width.1) / scale.1);
            let powers = map.border_powers(width);
            let steps = (steps(width.0, powers.0)?, steps(width.1, powers.1)?);
            if steps == (0, 0) {
                return Some(fill.clone());
            }
            let outlines = Outlines::border(&glyph.outline, (powers, steps));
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
        (maps, self.stretch.to_bits(), self.eighths)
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
    anchor: (f32, f32),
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
    let centre = origin.map_or(
        (shaped.width / 2.0, shaped.height / 2.0 - shaped.baseline),
        |(x, y)| (x - anchor.0, y - anchor.1),
    );
    let (cx, cy) = (f64::from(centre.0), f64::from(centre.1));
    let turn = |degrees: f32| f64::from(degrees).to_radians().sin_cos();
    let ((sin_x, cos_x), (sin_y, cos_y), (sin_z, cos_z)) = (turn(x), turn(y), turn(z));
    let camera = f64::from(camera);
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

/// The nearest whole eighth of a pixel.
fn nearest_eighth(place: f64) -> i32 {
    (place * STEPS).round_ties_even() as i32
}

/// The nearest 64th of a pixel to `place`.
fn to_64ths(place: f64) -> f64 {
    (place * 64.0).round_ties_even() / 64.0
}

#[cfg(test)]
mod tests;
