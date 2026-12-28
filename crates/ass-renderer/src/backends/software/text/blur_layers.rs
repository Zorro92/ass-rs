//! Layered rasterization of a blurred-text tile, as libass builds it: the
//! fill, the bordered glyph and the shadow are rasterized as separate coverage
//! masks, softened with `\blur` and `\be`, and have the fill cut out where
//! libass cuts it ([`BlurMasks`], which hold no colour and so can be cached);
//! only then are they coloured and stacked (shadow, border, fill).

use std::sync::Arc;

use tiny_skia::{FillRule, Mask, Path, Rect, Transform};

use crate::backends::be_blur;
use crate::backends::blur::gaussian_blur_channels;
use crate::backends::coverage::{ops, CoverageTile};
use crate::backends::geometry::stroke_outline;

use super::blur_karaoke::SweepSpan;
use super::TextRun;

/// What a blurred tile's masks are built from, besides the run's own glyphs
/// and effects.
pub(super) struct BlurredTileSpec {
    /// Keep the border under the fill (an opaque, non-fading fill).
    pub(super) border_under_fill: bool,
    /// Keep the shadow under the fill (a fill that is not fully transparent).
    pub(super) shadow_under_fill: bool,
    /// Margin around the transformed glyphs, in pixels.
    pub(super) margin: u32,
    /// Places the run's glyph paths relative to the run's anchor (its pen
    /// start on the baseline): scale, rotation and shear, without the
    /// anchor's screen position.
    pub(super) local: Transform,
}

/// The uncoloured layers of a blurred tile: each a tile-sized coverage mask,
/// already softened and cut, plus where the tile sits.
pub(super) struct BlurMasks {
    /// The shadow, already moved by the shadow offset.
    pub(super) shadow: Option<CoverageTile>,
    /// The border (the whole bordered glyph, cut unless it stays under the fill).
    pub(super) outline: Option<CoverageTile>,
    /// The fill: sharp under a border, softened without one.
    pub(super) fill: CoverageTile,
    /// Where a karaoke sweep runs across the fill.
    pub(super) span: SweepSpan,
    /// Offset of the tile's top-left pixel from the run's anchor (its pen start
    /// on the baseline).
    pub(super) offset: (i32, i32),
}

/// Rasterizes the coverage layers of one tile from the run's glyphs.
struct LayerRaster<'a> {
    run: &'a TextRun,
    /// The glyph paths, already placed with the spec's `local` transform.
    paths: Vec<Path>,
    size: (u32, u32),
}

impl LayerRaster<'_> {
    /// Coverage of the glyphs placed with `transform`, together with their
    /// border stroke when `border` gives its width.
    fn coverage(&self, transform: Transform, border: Option<(f32, f32)>) -> Option<Vec<u8>> {
        let mut mask = Mask::new(self.size.0, self.size.1)?;
        for path in &self.paths {
            let Some(placed) = path.clone().transform(transform) else {
                continue;
            };
            if let Some(stroke) = border.and_then(|(wx, wy)| stroke_outline(&placed, wx, wy)) {
                mask.fill_path(&stroke, FillRule::Winding, true, Transform::identity());
            }
            mask.fill_path(&placed, FillRule::Winding, true, Transform::identity());
        }
        Some(mask.data().to_vec())
    }

    fn sharp(&self, transform: Transform) -> Option<CoverageTile> {
        Some(self.tile(self.coverage(transform, None)?))
    }

    /// The layer softened with the run's `\blur` and then its `\be` passes.
    fn softened(&self, transform: Transform, border: Option<(f32, f32)>) -> Option<CoverageTile> {
        let mut data = self.coverage(transform, border)?;
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        let radius = self.run.blur_radius.unwrap_or(0.0);
        gaussian_blur_channels(&mut data, width, height, 1, radius * blur_radius_scale());
        be_blur::blur(&mut data, width, height, 1, self.run.edge_blur);
        Some(self.tile(data))
    }

    fn tile(&self, data: Vec<u8>) -> CoverageTile {
        CoverageTile {
            width: self.size.0,
            height: self.size.1,
            data: Arc::new(data),
        }
    }
}

/// libass's `blur_radius_scale`, `2 / sqrt(ln 256)`: maps a `\blur` radius in
/// screen pixels to the Gaussian's standard deviation.
fn blur_radius_scale() -> f32 {
    2.0 / 256.0_f32.ln().sqrt()
}

/// `border` with `fill`'s coverage cut out (libass `ass_fix_outline`), or
/// `border` unchanged when the fill stays under it.
fn cut_unless(keep: bool, border: CoverageTile, fill: &CoverageTile) -> CoverageTile {
    if keep {
        return border;
    }
    ops::cut_fill(&(border, 0, 0), &(fill.clone(), 0, 0)).0
}

/// The smallest rectangle holding every path, or `None` without paths.
fn paths_bounds(paths: &[Path]) -> Option<Rect> {
    paths.iter().map(Path::bounds).reduce(|a, b| {
        Rect::from_ltrb(
            a.left().min(b.left()),
            a.top().min(b.top()),
            a.right().max(b.right()),
            a.bottom().max(b.bottom()),
        )
        .unwrap_or(a)
    })
}

/// Build the uncoloured layers of a blurred text run.
///
/// The glyphs are scaled, rotated and sheared with `spec.local` before they
/// are stroked, blurred and offset by the shadow, so the border keeps its
/// width and the shadow its direction, as in libass. With a border, the
/// border (the whole bordered glyph) and the shadow are blurred and the fill
/// stays sharp; without one, the fill is blurred and the shadow is the
/// blurred fill. The fill is cut out of the border unless
/// `border_under_fill`, and out of a bordered shadow unless
/// `shadow_under_fill`; a borderless run casts no shadow without
/// `shadow_under_fill`. These are libass's `FILTER_FILL_IN_BORDER` and
/// `FILTER_FILL_IN_SHADOW` rules.
pub(super) fn render_blurred_masks(run: &TextRun, spec: &BlurredTileSpec) -> Option<BlurMasks> {
    let paths: Vec<Path> = run
        .paths
        .iter()
        .filter_map(|path| path.clone().transform(spec.local))
        .collect();
    let bounds = paths_bounds(&paths)?;
    let margin = i32::try_from(spec.margin).ok()?;
    let offset = (
        bounds.left().floor() as i32 - margin,
        bounds.top().floor() as i32 - margin,
    );
    let width = u32::try_from(bounds.right().ceil() as i32 + margin - offset.0).ok()?;
    let height = u32::try_from(bounds.bottom().ceil() as i32 + margin - offset.1).ok()?;
    let origin = Transform::from_translate(-offset.0 as f32, -offset.1 as f32);
    let raster = LayerRaster {
        run,
        paths,
        size: (width, height),
    };
    let border = run.outline_info.map(|(_, wx, wy)| (wx, wy));

    let fill = if border.is_some() {
        raster.sharp(origin)?
    } else {
        raster.softened(origin, None)?
    };
    let shadow = run.shadow_info.and_then(|(_, sx, sy)| {
        let shifted = origin.post_translate(sx, sy);
        match border {
            Some(_) => {
                let shadow = raster.softened(shifted, border)?;
                Some(cut_unless(
                    spec.shadow_under_fill,
                    shadow,
                    &raster.sharp(shifted)?,
                ))
            }
            None if spec.shadow_under_fill => raster.softened(shifted, None),
            None => None,
        }
    });
    let outline = match border {
        Some(_) => Some(cut_unless(
            spec.border_under_fill,
            raster.softened(origin, border)?,
            &fill,
        )),
        None => None,
    };
    let span = SweepSpan {
        left: bounds.left() - offset.0 as f32,
        width: run.shaped.width * spec.local.sx.hypot(spec.local.ky),
    };
    Some(BlurMasks {
        shadow,
        outline,
        fill,
        span,
        offset,
    })
}
