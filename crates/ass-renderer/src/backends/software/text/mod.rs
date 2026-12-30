//! Text runs for the software backend.
//!
//! A run becomes up to three kinds of bitmap, its shadow, its border and its
//! fill, for the three passes that draw its event ([`passes`]). Their coverage
//! comes from the masks of [`run_masks`], which are cached by the run's shape;
//! its colours, position, karaoke and clips are applied here in every frame.

use std::sync::Arc;

use crate::backends::coverage::clip::{clip_bitmap, split_bitmap, ClipRect};
use crate::backends::coverage::{ops::Positioned, RenderBitmap};
use crate::pipeline::outline::PlacedOutline;
use crate::pipeline::shaping::{shape_text_cached, RunText, ShapeStyle, ShapedText};
use crate::pipeline::{DrawPass, TextData};
use crate::utils::RenderError;

mod clip_masks;
mod effects;
mod glyph_map;
mod glyph_mask;
mod matrix;
mod passes;
mod placement;
mod run_masks;
mod step_map;
mod window;

use clip_masks::{clip_mask, ClipMasks};
use effects::{Colour, RunEffects};
use glyph_mask::GlyphMasks;
pub(super) use passes::EventPasses;
use placement::{FirstGlyph, Placement};
use run_masks::{RunCache, RunKey, RunMasks};
use window::Window;

/// The masks kept between frames.
#[derive(Default)]
pub(super) struct TextMasks {
    glyphs: GlyphMasks,
    runs: RunCache,
    clips: ClipMasks,
}

impl super::SoftwareBackend {
    /// Add the bitmaps of a text run to the `passes` of its event.
    ///
    /// The background of `BorderStyle: 4` is already cut to whole pixels
    /// in the frame. Like libass's `add_background`, fill it solid.
    pub(super) fn draw_run(
        &mut self,
        data: &TextData,
        passes: &mut EventPasses,
    ) -> Result<(), RenderError> {
        if let (DrawPass::Shadow, Some(shape)) = (data.fill_pass, &data.drawing) {
            let width = shape.advance as u32;
            let height = (shape.ascent + shape.descent) as u32;
            let background = RenderBitmap::Coverage {
                width,
                height,
                coverage: Arc::new(vec![255; width as usize * height as usize]),
                x: data.x as i32,
                y: (data.y as i32).saturating_add(data.shift),
                color: data.color,
            };
            passes.extend(DrawPass::Shadow, [background]);
            return Ok(());
        }
        let run = RunEffects::of(data);
        let shaped = self.shaped_run(data, &run)?;
        let baseline = data.y + f64::from(shaped.baseline);
        let anchor = (data.x, baseline);
        let Some(placement) = self.placement(data, &run, &shaped, anchor)? else {
            return Ok(());
        };
        let masks = self.run_masks(data, &run, &shaped, &placement)?;

        let pixel = placement.pixel;
        let sweep_width = || {
            let width = shaped.spaced_width(data.spacing) - data.spacing;
            f64::from(width) * data.pixel_aspect
        };
        if let Some((colour, x, y)) = run.shadow {
            let shadow = masks.shadow((x, y), data.shadow_under_fill);
            let bitmap = shadow.map(|mask| coloured(&mask, pixel, colour));
            passes.extend(DrawPass::Shadow, self.clipped(bitmap, &run));
        }
        if let Some((colour, _, _)) = run.border {
            let border = masks.border(data.border_under_fill);
            let bitmap = border.map(|mask| coloured(mask, pixel, colour));
            passes.extend(DrawPass::Border, self.clipped(bitmap, &run));
        }
        if let Some(mask) = &masks.fill {
            let fill = |colour| coloured(mask, pixel, colour);
            let (sung, unsung) = match run.karaoke {
                Some((progress, unsung)) if progress <= 0.0 => (None, Some(fill(unsung))),
                Some((progress, unsung)) if progress < 1.0 => {
                    let left = match masks.left.get() {
                        Some(left) => *left,
                        None => {
                            let glyphs = self.run_glyphs(data, &run, &shaped)?;
                            let left = glyphs.iter().map(|glyph| placement.left(glyph));
                            let left = left.fold(0.0, f64::min);
                            *masks.left.get_or_init(|| left)
                        }
                    };
                    let start = placement.sweep_start(left);
                    let column = (start + f64::from(progress) * sweep_width()).round() as i32;
                    let sung = split_bitmap(fill(data.color), column).0;
                    (sung, split_bitmap(fill(unsung), column).1)
                }
                _ => (Some(fill(data.color)), None),
            };
            let bitmaps = sung.into_iter().chain(unsung);
            passes.extend(data.fill_pass, self.clipped(bitmaps, &run));
        }
        Ok(())
    }

    /// The run's glyphs, from the cache that the pipeline filled while it laid
    /// out the text.
    fn shaped_run(&self, data: &TextData, run: &RunEffects) -> Result<ShapedText, RenderError> {
        if let Some(shape) = &data.drawing {
            return Ok(shape.shaped());
        }
        let style = ShapeStyle {
            weight: run.weight,
            italic: run.italic,
            kerning: data.kerning,
            language: data.language,
            spaced: data.spaced,
        };
        let text = RunText {
            text: &data.text,
            flow: data.flow.as_deref(),
        };
        shape_text_cached(text, &data.font_family, data.font_size, style, &self.fonts)
    }

    /// Where the run with its anchor at `anchor` goes, lined up by its first
    /// glyph, which can be a space if it has a box, or by its drawing. `None`
    /// when nothing is drawn of it.
    fn placement(
        &mut self,
        data: &TextData,
        run: &RunEffects,
        shaped: &ShapedText,
        anchor: (f64, f64),
    ) -> Result<Option<Placement>, RenderError> {
        let boxed = data.boxes.is_some();
        let aspect = data.pixel_aspect;
        if let Some(shape) = &data.drawing {
            let drawing = match shape.outlines().first() {
                Some(outline) => Some(FirstGlyph::new(outline.place, Some(&outline.outline))),
                None => boxed.then(FirstGlyph::default),
            };
            return Placement::new(run, shaped, anchor, aspect, drawing.map(Ok));
        }
        let pens = shaped.pens(data.spacing, run.shear.1);
        let fonts = self.fonts.database();
        let glyph_renderer = &mut self.glyph_renderer;
        let glyphs = glyph_renderer.in_text_order(pens, fonts, data.lines(), boxed);
        let glyphs = glyphs.map(|glyph| {
            let (place, outline) = glyph?;
            Ok(FirstGlyph::new(place, outline.as_deref()))
        });
        Placement::new(run, shaped, anchor, aspect, glyphs)
    }

    /// The run's masks, from the cache or made now.
    fn run_masks(
        &mut self,
        data: &TextData,
        run: &RunEffects,
        shaped: &ShapedText,
        placement: &Placement,
    ) -> Result<Arc<RunMasks>, RenderError> {
        let key = RunKey::new(self.fonts.id(), data, run, placement);
        let frame = (self.pixmap.width(), self.pixmap.height());
        let window = Window::new(run, placement.pixel, frame);
        if let Some(masks) = self.text_masks.runs.get(&key, &window) {
            return Ok(masks);
        }
        let masks = if let Some(sharp_key) = key.sharp() {
            let sharp = match self.text_masks.runs.get(&sharp_key, &window) {
                Some(sharp) => sharp,
                None => {
                    let sharp = self.sharp_masks(data, run, shaped, placement, &window)?;
                    let sharp = Arc::new(sharp);
                    self.text_masks.runs.store(sharp_key, &sharp);
                    sharp
                }
            };
            sharp.softened(run)
        } else {
            self.sharp_masks(data, run, shaped, placement, &window)?
        };
        let masks = Arc::new(masks);
        self.text_masks.runs.store(key, &masks);
        Ok(masks)
    }

    /// The masks of the run without its `\blur` and `\be`, rasterized now.
    fn sharp_masks(
        &mut self,
        data: &TextData,
        run: &RunEffects,
        shaped: &ShapedText,
        placement: &Placement,
        window: &Window,
    ) -> Result<RunMasks, RenderError> {
        let glyphs = self.run_glyphs(data, run, shaped)?;
        let boxes = data.boxes.as_ref().map(|boxes| boxes.outlines());
        let kept = &mut self.text_masks.glyphs;
        Ok(RunMasks::new(&glyphs, boxes, run, placement, window, kept))
    }

    /// The outlines of the run's glyphs, or of its drawing.
    fn run_glyphs(
        &mut self,
        data: &TextData,
        run: &RunEffects,
        shaped: &ShapedText,
    ) -> Result<Vec<PlacedOutline>, RenderError> {
        match &data.drawing {
            Some(shape) => Ok(shape.outlines().to_vec()),
            None => self.glyph_renderer.outlines(
                shaped.pens(data.spacing, run.shear.1),
                self.fonts.database(),
                data.lines(),
            ),
        }
    }

    /// What the run's clips keep of its `bitmaps`, moved clear of other events.
    /// Of a run that moves, only what was in the frame before is kept.
    fn clipped(
        &mut self,
        bitmaps: impl IntoIterator<Item = RenderBitmap>,
        run: &RunEffects,
    ) -> Vec<RenderBitmap> {
        let mut bitmaps: Vec<_> = bitmaps.into_iter().collect();
        let frame = (self.pixmap.width(), self.pixmap.height());
        let whole = ClipRect::from_corners(0.0, 0.0, frame.0 as f32, frame.1 as f32, false);
        let clip = run.clip.or_else(|| (run.shift != 0).then_some(whole));
        if let Some(clip) = &clip {
            bitmaps = bitmaps
                .into_iter()
                .flat_map(|bitmap| clip_bitmap(bitmap, clip, frame))
                .collect();
        }
        let shape = run.clip_shape.as_ref();
        let clips = &mut self.text_masks.clips;
        if let Some((shape, mask)) =
            shape.and_then(|shape| Some((shape, clip_mask(shape, frame, clips)?)))
        {
            bitmaps = bitmaps
                .into_iter()
                .filter_map(|bitmap| mask.clip_bitmap(bitmap, shape.inverse))
                .collect();
        }
        for bitmap in &mut bitmaps {
            bitmap.move_down(run.shift);
        }
        bitmaps
    }
}

/// A run's `mask` in one colour, placed from `pixel`.
fn coloured((tile, x, y): &Positioned, pixel: (i32, i32), color: Colour) -> RenderBitmap {
    RenderBitmap::Coverage {
        width: tile.width,
        height: tile.height,
        coverage: tile.data.clone(),
        x: pixel.0 + x,
        y: pixel.1 + y,
        color,
    }
}
