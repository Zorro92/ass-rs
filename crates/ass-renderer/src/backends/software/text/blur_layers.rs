//! Layered rasterization of a blurred-text tile, as libass builds it: the
//! fill, the bordered glyph and the shadow are rasterized as separate coverage
//! masks, softened with `\blur` and `\be`, have the fill cut out where libass
//! cuts it, and are only then coloured and stacked (shadow, border, fill).

use std::sync::Arc;

use tiny_skia::{FillRule, Mask, Pixmap, Transform};

use crate::backends::be_blur;
use crate::backends::blur::gaussian_blur_channels;
use crate::backends::coverage::{composite, ops, CoverageTile};
use crate::backends::geometry::stroke_outline;

use super::blur_karaoke::{karaoke_fill_layers, SweepSpan};
use super::TextRun;

/// What a blurred tile is built from, besides the run's own glyphs and effects.
pub(super) struct BlurredTileSpec {
    /// Straight RGBA fill colour.
    pub(super) fill: [u8; 4],
    /// Keep the border under the fill (an opaque, non-fading fill).
    pub(super) border_under_fill: bool,
    /// Keep the shadow under the fill (a fill that is not fully transparent).
    pub(super) shadow_under_fill: bool,
    /// Margin around the text box, in pixels.
    pub(super) margin: u32,
    /// Tile width and height.
    pub(super) size: (u32, u32),
}

/// Rasterizes the coverage layers of one tile from the run's glyphs.
struct LayerRaster<'a> {
    run: &'a TextRun,
    size: (u32, u32),
}

impl LayerRaster<'_> {
    /// Coverage of the glyphs placed with `transform`, together with their
    /// border stroke when `border` gives its width.
    fn coverage(&self, transform: Transform, border: Option<(f32, f32)>) -> Option<Vec<u8>> {
        let mut mask = Mask::new(self.size.0, self.size.1)?;
        for path in &self.run.paths {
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

/// Build the premultiplied RGBA tile of a blurred text run.
///
/// With a border, the border (the whole bordered glyph) and the shadow are
/// blurred and the fill stays sharp; without one, the fill is blurred and the
/// shadow is the blurred fill. The fill is cut out of the border unless
/// `border_under_fill`, and out of a bordered shadow unless
/// `shadow_under_fill`; a borderless run casts no shadow without
/// `shadow_under_fill`. These are libass's `FILTER_FILL_IN_BORDER` and
/// `FILTER_FILL_IN_SHADOW` rules. Karaoke colours the fill last, after any
/// blur (see [`karaoke_fill_layers`]).
pub(super) fn render_blurred_tile(run: &TextRun, spec: &BlurredTileSpec) -> Option<Pixmap> {
    let (width, height) = spec.size;
    let raster = LayerRaster {
        run,
        size: spec.size,
    };
    let margin = spec.margin as f32;
    let origin = Transform::from_translate(margin, margin + run.shaped.ascent);
    let border = run.outline_info.map(|(_, wx, wy)| (wx, wy));

    let fill = if border.is_some() {
        raster.sharp(origin)?
    } else {
        raster.softened(origin, None)?
    };
    let shadow = run.shadow_info.and_then(|(color, sx, sy)| {
        let shifted = origin.pre_translate(sx, sy);
        let tile = match border {
            Some(_) => {
                let shadow = raster.softened(shifted, border)?;
                cut_unless(spec.shadow_under_fill, shadow, &raster.sharp(shifted)?)
            }
            None if spec.shadow_under_fill => raster.softened(shifted, None)?,
            None => return None,
        };
        Some((tile, color))
    });
    let outline = match run.outline_info {
        Some((color, _, _)) => Some((
            cut_unless(
                spec.border_under_fill,
                raster.softened(origin, border)?,
                &fill,
            ),
            color,
        )),
        None => None,
    };

    let ink_left = run
        .paths
        .iter()
        .map(|path| path.bounds().left())
        .fold(f32::INFINITY, f32::min);
    let span = SweepSpan {
        left: margin + ink_left,
        width: run.shaped.width,
    };
    let fills = karaoke_fill_layers(fill, spec.fill, run.karaoke_info, span);

    let mut pixmap = Pixmap::new(width, height)?;
    for (tile, color) in [shadow, outline].into_iter().flatten().chain(fills) {
        composite(pixmap.data_mut(), width, height, &tile, 0, 0, color);
    }
    Some(pixmap)
}
