//! Where a run's glyphs go around its anchor, the pen's start on the baseline:
//! they are stretched by `\fscx`, which is where the border grows, and then
//! turned by `\fax`/`\fay` and `\frz` as an affine transform and by `\frx` and
//! `\fry` as a projection. Of the anchor's own place on the screen only the
//! part of a pixel counts, in eighths as in libass, so a run that moves comes
//! back to the same placements.

use tiny_skia::{Path, Point, Transform};

use crate::backends::geometry::{merge_transformed, run_shear};
use crate::pipeline::shaping::ShapedText;

use super::effects::{Rotation, RunEffects};
use super::tilt::Tilt;

/// How far from its middle the edges of a glyph can lie for libass to draw it,
/// in pixels (`quantize_transform`).
pub(super) const REACH: f32 = 125_000.0;

/// How far from the run's pixel a glyph is drawn: beyond this, coordinates
/// no longer tell one pixel from the next. libass draws nothing at 125,000
/// pixels from the frame's corner, where no glyph within `REACH` shows.
const FARTHEST: f32 = 16_777_216.0;

/// The way from a run's shaped glyphs to their shapes around the pixel that
/// the anchor lies in.
#[derive(Clone, Copy)]
pub(super) struct Placement {
    /// The pixel.
    pub(super) pixel: (i32, i32),
    /// How much wider the glyphs are drawn, before the rest.
    stretch: f32,
    flat: Transform,
    tilt: Option<Tilt>,
}

/// A [`Placement`] without its pixel, as bits.
pub(super) type PlacementKey = ([u32; 7], Option<[u32; 4]>);

/// The pixel that `position` lies in, rounded to an eighth of a pixel, and how
/// far into it.
fn split_pixel(position: f32) -> (i32, f32) {
    let eighths = (position * 8.0).round() as i32;
    (eighths >> 3, (eighths & 7) as f32 / 8.0)
}

impl Placement {
    /// The placement of a run with its anchor at `anchor` on the screen. A
    /// rotation without an origin turns the run about its own middle.
    pub(super) fn new(run: &RunEffects, shaped: &ShapedText, anchor: (f32, f32)) -> Self {
        let ((column, right), (row, down)) = (split_pixel(anchor.0), split_pixel(anchor.1));
        let pixel = (column, row);
        let stretch = run.stretch;
        let (fax, fay) = run.shear;
        let sheared =
            run_shear(fax * stretch, fay / stretch, shaped.ascent).post_translate(right, down);
        let Some(Rotation { x, y, z, origin }) = run.rotation else {
            return Self {
                pixel,
                stretch,
                flat: sheared,
                tilt: None,
            };
        };
        let (x_off, y_off) = origin.map_or(
            (shaped.width / 2.0, shaped.height / 2.0 - shaped.baseline),
            |(x, y)| (x - anchor.0, y - anchor.1),
        );
        let centre = (x_off + right, y_off + down);
        let flat = if z == 0.0 {
            sheared
        } else {
            sheared.post_concat(Transform::from_rotate_at(-z, centre.0, centre.1))
        };
        Self {
            pixel,
            stretch,
            flat,
            tilt: Tilt::new(x, y, centre),
        }
    }

    /// The run's glyphs as one outline of the width they are drawn with, or
    /// `None` when there is nothing to draw. Glyphs beyond libass's limits are
    /// left out.
    pub(super) fn stretched(&self, glyphs: &[Path]) -> Option<Path> {
        if self.stretch == 0.0 {
            return None;
        }
        let within_limits = glyphs.iter().filter(|glyph| self.is_within_limits(glyph));
        merge_transformed(within_limits, Transform::from_scale(self.stretch, 1.0))
    }

    /// Whether libass draws `glyph` at this size. The place on the screen does
    /// not count, as masks are kept without it.
    fn is_within_limits(&self, glyph: &Path) -> bool {
        let bounds = glyph.bounds();
        let middle = |from: f32, to: f32| from / 2.0 + to / 2.0;
        let mut centre = Point::from_xy(
            middle(bounds.left(), bounds.right()) * self.stretch,
            middle(bounds.top(), bounds.bottom()),
        );
        self.flat.map_point(&mut centre);
        let seen = match &self.tilt {
            Some(tilt) => tilt.in_view(centre),
            None => Some(centre),
        };
        let is_near = |Point { x, y }| x.abs().max(y.abs()) < FARTHEST;
        let across = bounds.width() / 2.0 * self.stretch + 1.0;
        let down = bounds.height() / 2.0 + 1.0;
        let Transform { sx, ky, kx, sy, .. } = self.flat;
        let is_small = [sx * across, ky * across, kx * down, sy * down]
            .iter()
            .all(|side| side.abs() < REACH);
        is_small && seen.is_some_and(is_near)
    }

    /// The outline of stretched glyphs, or of their border, around the pixel.
    pub(super) fn turned(&self, outline: Path) -> Option<Path> {
        let flat = outline.transform(self.flat)?;
        match &self.tilt {
            Some(tilt) => tilt.path(&flat),
            None => Some(flat),
        }
    }

    /// The bits of everything the outlines depend on, for a cache key.
    pub(super) fn key(&self) -> PlacementKey {
        let Transform {
            sx,
            kx,
            ky,
            sy,
            tx,
            ty,
        } = self.flat;
        let flat = [self.stretch, sx, kx, ky, sy, tx, ty];
        (flat.map(f32::to_bits), self.tilt.as_ref().map(Tilt::key))
    }
}
