//! Text runs for the software backend.
//!
//! A run becomes up to three kinds of bitmap: its shadow, its border and its
//! fill. Their coverage comes from the masks of [`run_masks`], which are cached
//! by the run's shape; its colours, position, karaoke and clips are applied
//! here in every frame.

use std::rc::Rc;

use crate::backends::coverage::clip::{clip_bitmap, split_bitmap};
use crate::backends::coverage::{ops::Positioned, RenderBitmap};
use crate::pipeline::shaping::{shape_text_cached, ShapeStyle, ShapedText};
use crate::pipeline::TextData;
use crate::utils::RenderError;

use super::clip_masks::clip_mask;

mod effects;
mod placement;
mod run_masks;

use effects::{Colour, RunEffects};
use placement::Placement;
use run_masks::{RunKey, RunMasks};

impl super::SoftwareBackend {
    /// The bitmaps of a text run in the order they are drawn: its shadow, its
    /// border and its fill.
    pub(super) fn run_bitmaps(
        &mut self,
        data: &TextData,
    ) -> Result<Vec<RenderBitmap>, RenderError> {
        let run = RunEffects::of(data);
        let shaped = self.shaped_run(data, &run)?;
        let baseline = data.y + shaped.baseline;
        let placement = Placement::new(&run, &shaped, (data.x, baseline));
        let masks = self.run_masks(data, &run, &shaped, &placement)?;

        let anchor = (data.x.round() as i32, baseline.round() as i32);
        let sweep_width = || (shaped.spaced_width(data.spacing) - data.spacing) * run.stretch;
        let mut bitmaps = Vec::with_capacity(3);
        if let Some((colour, x, y)) = run.shadow {
            let shadow = masks.shadow((x, y), data.shadow_under_fill);
            bitmaps.extend(shadow.map(|mask| coloured(&mask, anchor, colour)));
        }
        if let Some((colour, _, _)) = run.border {
            let border = masks.border(data.border_under_fill);
            bitmaps.extend(border.map(|mask| coloured(mask, anchor, colour)));
        }
        if let Some(fill) = &masks.fill {
            let fill = |colour| coloured(fill, anchor, colour);
            match run.karaoke {
                Some((progress, unsung)) if progress <= 0.0 => bitmaps.push(fill(unsung)),
                Some((progress, unsung)) if progress < 1.0 => {
                    let reached = (masks.left + progress * sweep_width()).round() as i32;
                    let column = anchor.0.saturating_add(reached);
                    bitmaps.extend(split_bitmap(fill(data.color), column).0);
                    bitmaps.extend(split_bitmap(fill(unsung), column).1);
                }
                _ => bitmaps.push(fill(data.color)),
            }
        }
        Ok(self.clipped(bitmaps, &run))
    }

    /// The run's glyphs, from the cache that the pipeline filled while it laid
    /// out the text.
    fn shaped_run(&self, data: &TextData, run: &RunEffects) -> Result<ShapedText, RenderError> {
        if let Some(shape) = &data.drawing {
            return Ok(shape.shaped());
        }
        let style = ShapeStyle {
            bold: run.bold,
            italic: run.italic,
            kerning: data.kerning,
            spaced: data.spacing != 0.0,
        };
        shape_text_cached(
            &data.text,
            &data.font_family,
            data.font_size,
            style,
            &self.fonts,
        )
    }

    /// The run's masks, from the cache or rasterized now.
    fn run_masks(
        &mut self,
        data: &TextData,
        run: &RunEffects,
        shaped: &ShapedText,
        placement: &Placement,
    ) -> Result<Rc<RunMasks>, RenderError> {
        let key = RunKey::new(self.fonts.id(), data, run, placement);
        if let Some(masks) = run_masks::cached(&key) {
            return Ok(masks);
        }
        let glyphs = match &data.drawing {
            Some(shape) => placement.place(std::slice::from_ref(&shape.path)),
            None => placement.place(&self.glyph_renderer.render_shaped_text(
                shaped,
                self.fonts.database(),
                data.spacing,
                data.lines(),
            )?),
        };
        let masks =
            Rc::new(glyphs.map_or_else(RunMasks::default, |glyphs| RunMasks::new(&glyphs, run)));
        run_masks::store(key, &masks);
        Ok(masks)
    }

    /// What the run's clips keep of its `bitmaps`.
    fn clipped(&self, mut bitmaps: Vec<RenderBitmap>, run: &RunEffects) -> Vec<RenderBitmap> {
        let frame = (self.pixmap.width(), self.pixmap.height());
        if let Some(clip) = &run.clip {
            bitmaps = bitmaps
                .into_iter()
                .flat_map(|bitmap| clip_bitmap(bitmap, clip, frame))
                .collect();
        }
        if let Some(shape) = &run.clip_shape {
            let mask = clip_mask(shape, frame);
            bitmaps = bitmaps
                .into_iter()
                .filter_map(|bitmap| mask.clip_bitmap(bitmap, shape.inverse))
                .collect();
        }
        bitmaps
    }
}

/// A run's `mask` in one colour, with the run's anchor at `anchor`.
fn coloured((tile, x, y): &Positioned, anchor: (i32, i32), color: Colour) -> RenderBitmap {
    RenderBitmap::Coverage {
        width: tile.width,
        height: tile.height,
        coverage: tile.data.clone(),
        x: anchor.0 + x,
        y: anchor.1 + y,
        color,
    }
}
