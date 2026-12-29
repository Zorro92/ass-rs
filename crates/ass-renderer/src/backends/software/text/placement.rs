//! Where a run's glyphs go around its anchor, the pen's start on the baseline:
//! they are stretched by `\fscx`, which is where the border grows, and then
//! turned by `\fax`/`\fay` and `\frz` as an affine transform and by `\frx` and
//! `\fry` as a projection. Of the anchor's own place on the screen only the
//! part of a pixel counts, in eighths as in libass, so a run that moves comes
//! back to the same placements.

use tiny_skia::{Path, Transform};

use crate::backends::geometry::{merge_transformed, project_path_3d, run_shear};
use crate::pipeline::shaping::ShapedText;

use super::effects::{Rotation, RunEffects};

/// libass's distance between the camera and the text, in pixels.
const CAMERA_DISTANCE: f32 = 20000.0 / 64.0;

/// A turn out of the picture's plane.
#[derive(Clone, Copy)]
struct Tilt {
    /// `\frx` in radians.
    x: f32,
    /// `\fry` in radians.
    y: f32,
    /// The point it turns about, from the anchor's pixel.
    centre: (f32, f32),
}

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
        let tilt = (x != 0.0 || y != 0.0).then(|| Tilt {
            x: x.to_radians(),
            y: y.to_radians(),
            centre,
        });
        Self {
            pixel,
            stretch,
            flat,
            tilt,
        }
    }

    /// The run's glyphs as one outline of the width they are drawn with, or
    /// `None` when there is nothing to draw.
    pub(super) fn stretched(&self, glyphs: &[Path]) -> Option<Path> {
        if self.stretch == 0.0 {
            return None;
        }
        merge_transformed(glyphs, Transform::from_scale(self.stretch, 1.0))
    }

    /// The outline of stretched glyphs, or of their border, around the pixel.
    pub(super) fn turned(&self, outline: Path) -> Option<Path> {
        let flat = outline.transform(self.flat)?;
        let Some(Tilt { x, y, centre }) = self.tilt else {
            return Some(flat);
        };
        project_path_3d(&flat, x, y, centre.0, centre.1, CAMERA_DISTANCE)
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
        let tilt = self.tilt.map(|Tilt { x, y, centre }| {
            let (cx, cy) = centre;
            [x, y, cx, cy].map(f32::to_bits)
        });
        let flat = [self.stretch, sx, kx, ky, sy, tx, ty];
        (flat.map(f32::to_bits), tilt)
    }
}
