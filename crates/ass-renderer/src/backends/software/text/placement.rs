//! Where a run's glyphs go around its anchor, the pen's start on the baseline:
//! `\fscx`, `\fax`/`\fay` and `\frz` as an affine transform, then `\frx` and
//! `\fry` as a projection. The anchor's own place on the screen is left out,
//! so a run that only moves keeps its glyphs' placement.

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
    /// The point it turns about, from the anchor.
    centre: (f32, f32),
}

/// The way from a run's shaped glyphs to their shapes around the anchor.
#[derive(Clone, Copy)]
pub(super) struct Placement {
    flat: Transform,
    tilt: Option<Tilt>,
}

impl Placement {
    /// The placement of a run with its anchor at `anchor` on the screen. A
    /// rotation without an origin turns the run about its own middle.
    pub(super) fn new(run: &RunEffects, shaped: &ShapedText, anchor: (f32, f32)) -> Self {
        let (fax, fay) = run.shear;
        let sheared = run_shear(fax, fay, shaped.ascent).post_scale(run.stretch, 1.0);
        let Some(Rotation { x, y, z, origin }) = run.rotation else {
            return Self {
                flat: sheared,
                tilt: None,
            };
        };
        let centre = origin.map_or(
            (shaped.width / 2.0, shaped.height / 2.0 - shaped.baseline),
            |(x, y)| (x - anchor.0, y - anchor.1),
        );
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
        Self { flat, tilt }
    }

    /// The outline of the run's glyphs around the anchor, or `None` when they
    /// have none.
    pub(super) fn place(&self, glyphs: &[Path]) -> Option<Path> {
        let flat = merge_transformed(glyphs, self.flat)?;
        let Some(Tilt { x, y, centre }) = self.tilt else {
            return Some(flat);
        };
        project_path_3d(&flat, x, y, centre.0, centre.1, CAMERA_DISTANCE)
    }

    /// The bits of everything the placement depends on, for a cache key.
    pub(super) fn key(&self) -> ([u32; 6], Option<[u32; 4]>) {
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
        ([sx, kx, ky, sy, tx, ty].map(f32::to_bits), tilt)
    }
}
