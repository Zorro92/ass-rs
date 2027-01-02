//! Text runs for the software backend.
//!
//! A run becomes up to three kinds of bitmap, its shadow, its border and its
//! fill, for the three passes that draw its event ([`passes`]). Their coverage
//! comes from the masks of [`run_masks`], which are cached by the run's shape;
//! its colours, position, karaoke and clips are applied here in every frame.

use std::sync::Arc;

use crate::backends::cascade_blur::BlurMemory;
use crate::backends::coverage::clip::{for_each_piece, split_bitmap, ClipRect};
use crate::backends::coverage::{ops::Positioned, RenderBitmap};
use crate::pipeline::shaping::{
    shared_text, RunGlyphs, RunText, ShapeStyle, ShapedText, SungWidth,
};
use crate::pipeline::{DrawPass, TextData};
use crate::utils::{to_64ths, RenderError};

mod clip_masks;
mod composed;
mod effects;
mod glyph_map;
mod glyph_mask;
mod matrix;
mod passes;
mod placement;
mod run_masks;
mod run_projection;
mod step_map;
mod sweep;
mod window;

use clip_masks::{clip_mask, ClipMasks};
use effects::{Colour, RunEffects};
use glyph_mask::GlyphMasks;
pub(super) use passes::EventPasses;
use placement::{Placement, RunGlyph};
use run_masks::{RunCache, RunKey, RunMasks};
use run_projection::RunProjection;
use sweep::{start_at_letters, sweep_column, WHOLE_SWEEP};
use window::Window;

/// The lists of a run are kept for the next one if it has no more glyphs than
/// this.
const KEPT_GLYPHS: usize = 128;

/// The memory that masks are made in is given back if it takes more than this
/// part of all memory.
const LARGE_PART: usize = 8;

/// The masks kept between frames, and the memory to blur them in.
#[derive(Default)]
pub(super) struct TextMasks {
    glyphs: GlyphMasks,
    runs: RunCache,
    clips: ClipMasks,
    blurs: BlurMemory,
    /// Empty between runs, as are the next two.
    placed: Vec<RunGlyph>,
    placement: Placement,
    key: RunKey,
}

impl TextMasks {
    /// The bytes that the masks take, with the memory that they are made in.
    pub(super) fn kept_bytes(&self) -> usize {
        self.mask_bytes() + self.other_bytes()
    }

    /// The bytes of the memory that masks are made in.
    fn other_bytes(&self) -> usize {
        self.list_bytes() + self.blurs.kept_bytes() + self.glyphs.raster.memory.kept_bytes()
    }

    fn mask_bytes(&self) -> usize {
        self.glyphs.kept_bytes() + self.runs.kept_bytes() + self.clips.kept_bytes()
    }

    /// The bytes that the outlines on the screen and the lists of a run take.
    fn list_bytes(&self) -> usize {
        self.glyphs.raster.kept_bytes()
            + self.placed.capacity() * size_of::<RunGlyph>()
            + self.placement.kept_bytes()
            + self.key.kept_bytes()
    }

    /// Drop masks if they take more than their limit, as is due between frames.
    pub(super) fn trim(&mut self) {
        self.glyphs.trim();
        self.runs.trim();
        self.clips.trim();
        self.glyphs.raster.memory.next_frame();
    }

    /// Drop the masks used longest ago, so that this `share` of all memory is
    /// left. What masks are made in goes only where it takes a large part of that,
    /// because the next frame needs it again.
    pub(super) fn drop_oldest(&mut self, share: f64) {
        let left = (self.kept_bytes() as f64 * share) as usize;
        if self.list_bytes() > left / LARGE_PART {
            self.glyphs.raster.drop_lists();
            self.placed = Vec::new();
            self.placement = Placement::default();
            self.key = RunKey::default();
        }
        if self.blurs.kept_bytes() > left / LARGE_PART {
            self.blurs.drop_unused();
        }
        let room = left / LARGE_PART;
        self.glyphs.raster.memory.limit(room);
        let left = left.saturating_sub(self.other_bytes()) as f64;
        let share = left / self.mask_bytes().max(1) as f64;
        self.glyphs.drop_oldest(share);
        self.runs.drop_oldest(share);
        self.clips.drop_oldest(share);
        self.glyphs.raster.memory.limit(room);
    }
}

impl super::SoftwareBackend {
    /// Add the bitmaps of a text run, which is made of `pieces`, to the `passes`
    /// of its event.
    ///
    /// The background of `BorderStyle: 4` is already cut to whole pixels
    /// in the frame. Like libass's `add_background`, fill it solid.
    pub(super) fn draw_run(
        &mut self,
        pieces: &[&TextData],
        passes: &mut EventPasses,
    ) -> Result<(), RenderError> {
        let Some(data) = pieces.first() else {
            return Ok(());
        };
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
        let mut glyphs = core::mem::take(&mut self.text_masks.placed);
        let mut placement = core::mem::take(&mut self.text_masks.placement);
        let result = self.draw_pieces(data, pieces, passes, &mut glyphs, &mut placement);
        if placement.shapes.capacity() <= KEPT_GLYPHS {
            placement.shapes.clear();
            self.text_masks.placement = placement;
        }
        if glyphs.capacity() <= KEPT_GLYPHS {
            glyphs.clear();
            self.text_masks.placed = glyphs;
        }
        result
    }

    /// Place all pieces from the first one and draw their masks together.
    fn draw_pieces(
        &mut self,
        data: &TextData,
        pieces: &[&TextData],
        passes: &mut EventPasses,
        glyphs: &mut Vec<RunGlyph>,
        placement: &mut Placement,
    ) -> Result<(), RenderError> {
        let run = RunEffects::of(data);
        let mut sung_width = SungWidth::default();
        for piece in pieces {
            let shaped = self.shaped_run(piece, &run)?;
            let first = glyphs.len();
            self.run_glyphs(piece, &run, &shaped, glyphs)?;
            let placed = &mut glyphs[first..];
            let [start, end] = [&data.view, &piece.view].map(|view| view.pen);
            let way = ((end.0 - start.0) as f32, (end.1 - start.1) as f32);
            if way != (0.0, 0.0) {
                placed.iter_mut().for_each(|glyph| glyph.move_by(way));
            }
            if run.karaoke.is_some() {
                sung_width.add(&piece.text, &shaped, data.spacing);
            }
        }
        let projection = RunProjection::new(&data.view, data.pixel_aspect, &run);
        let border = run.border.filter(|_| run.is_bordered());
        let border = border.map(|(_, across, down)| (across, down));
        let kept = &mut self.text_masks.glyphs;
        if placement.place(glyphs, &projection, border, kept).is_none() {
            return Ok(());
        }
        let masks = self.run_masks(&run, placement);

        let pixel = placement.pixel;
        if let Some((colour, ..)) = run.shadow {
            let shadow = masks.shadow(run.shadow_place(), run.under_fill.1);
            let bitmap = shadow.map(|mask| coloured(&mask, pixel, colour));
            self.push_clipped(bitmap, &run, DrawPass::Shadow, passes);
        }
        if let Some((colour, _, _)) = run.border {
            let border = masks.border(run.under_fill.0);
            let bitmap = border.map(|mask| coloured(mask, pixel, colour));
            self.push_clipped(bitmap, &run, DrawPass::Border, passes);
        }
        if let Some(mask) = &masks.fill {
            let fill = |colour| coloured(mask, pixel, colour);
            let (sung, unsung) = match run.karaoke {
                Some((f64::NEG_INFINITY, unsung)) => (None, Some(fill(unsung))),
                Some((progress, unsung)) => {
                    let sung = if progress.is_finite() {
                        to_64ths(sung_width.pixels * progress)
                    } else {
                        WHOLE_SWEEP
                    };
                    let column = sweep_column(glyphs, &projection, sung);
                    let sung = split_bitmap(fill(data.color), column).0;
                    (sung, split_bitmap(fill(unsung), column).1)
                }
                None => (Some(fill(data.color)), None),
            };
            let bitmaps = sung.into_iter().chain(unsung);
            self.push_clipped(bitmaps, &run, data.fill_pass, passes);
        }
        Ok(())
    }

    /// The run's glyphs, from the cache that the pipeline filled while it laid
    /// out the text.
    fn shaped_run(&self, data: &TextData, run: &RunEffects) -> Result<RunGlyphs, RenderError> {
        if let Some(shape) = &data.drawing {
            return Ok(RunGlyphs::Owned(shape.shaped()));
        }
        let style = ShapeStyle {
            weight: run.weight,
            italic: run.italic,
            kerning: data.kerning,
            language: data.language,
            spaced: data.spaced,
            lines: data.lines(),
        };
        let text = RunText::new(&data.text, data.flow.as_deref());
        let (family, size) = (&data.font_family, data.font_size);
        let shaped = shared_text(text, family, size, style, &self.fonts)?;
        Ok(shaped.with_room(data.roomy_letter, data.spacing))
    }

    /// The glyphs of a piece of the run in the order of the text, or its
    /// drawing, with the boxes behind them.
    fn run_glyphs(
        &mut self,
        data: &TextData,
        run: &RunEffects,
        shaped: &ShapedText,
        glyphs: &mut Vec<RunGlyph>,
    ) -> Result<(), RenderError> {
        let boxes = data.boxes.iter().flat_map(|boxes| boxes.outlines());
        let mut boxes = boxes.cloned();
        let mut with_box = |glyph, cluster| RunGlyph {
            cluster,
            glyph,
            backdrop: boxes.next(),
            starts_sweep: true,
        };
        if let Some(shape) = &data.drawing {
            let outlines = shape.outlines().iter().cloned();
            glyphs.extend(outlines.map(|outline| with_box(outline, 0)));
            return Ok(());
        }
        let line = data.view.pen.1;
        let pens = shaped.pens(data.spacing, run.shear.climb(), line);
        let first = glyphs.len();
        glyphs.reserve(shaped.glyphs.len());
        for (glyph, pen) in pens {
            let renderer = &mut self.glyph_renderer;
            let outline = renderer.placed(glyph, pen, &self.fonts, data.lines())?;
            glyphs.push(with_box(outline, glyph.cluster));
        }
        let piece = &mut glyphs[first..];
        if !piece.is_sorted_by_key(|glyph| glyph.cluster) {
            piece.sort_by_key(|glyph| glyph.cluster);
        }
        if run.karaoke.is_some() {
            start_at_letters(piece, &data.karaoke_letters);
        }
        Ok(())
    }

    /// The masks of a run's shapes, from the cache or made now.
    fn run_masks(&mut self, run: &RunEffects, placement: &Placement) -> Arc<RunMasks> {
        let frame = self.size;
        let window = Window::new(run, placement.pixel, frame);
        let TextMasks {
            glyphs,
            runs,
            blurs,
            key,
            ..
        } = &mut self.text_masks;
        key.set(run, placement);
        if let Some(masks) = runs.get(key, run, &window) {
            key.clear();
            return masks;
        }
        let mut sharp = || Arc::new(RunMasks::new(&placement.shapes, run, &window, glyphs));
        let masks = if let Some(sharp_key) = key.sharp() {
            let sharp = runs.get(&sharp_key, run, &window).unwrap_or_else(|| {
                let sharp = sharp();
                if sharp.cut.is_some() {
                    runs.store(sharp_key, run, &sharp);
                }
                sharp
            });
            Arc::new(sharp.softened(run, blurs, &mut glyphs.raster.memory))
        } else {
            sharp()
        };
        runs.store(key.clone(), run, &masks);
        key.clear();
        masks
    }

    /// Add what the run's clips keep of its `bitmaps`, moved clear of other
    /// events, to what `pass` draws. Of a run that moves, only what was in the
    /// frame before is kept.
    fn push_clipped(
        &mut self,
        bitmaps: impl IntoIterator<Item = RenderBitmap>,
        run: &RunEffects,
        pass: DrawPass,
        passes: &mut EventPasses,
    ) {
        if run.clip.is_none() && run.clip_shape.is_none() && run.shift == 0 {
            passes.extend(pass, bitmaps);
            return;
        }
        let frame = self.size;
        let whole = ClipRect::from_corners(0.0, 0.0, frame.0 as f32, frame.1 as f32, false);
        let clip = run.clip.or_else(|| (run.shift != 0).then_some(whole));
        let TextMasks { clips, glyphs, .. } = &mut self.text_masks;
        let raster = &mut glyphs.raster;
        let mask = run
            .clip_shape
            .as_ref()
            .and_then(|shape| Some((shape, clip_mask(shape, frame, clips, raster)?)));
        let mut draw = |mut bitmap: RenderBitmap| {
            if let Some((shape, mask)) = &mask {
                let part = mask.clip_bitmap(bitmap, shape.inverse, &mut raster.memory);
                let Some(part) = part else {
                    return;
                };
                bitmap = part;
            }
            bitmap.move_down(run.shift);
            passes.extend(pass, [bitmap]);
        };
        for bitmap in bitmaps {
            if let Some(clip) = &clip {
                for_each_piece(bitmap, clip, frame, &mut draw);
            } else {
                draw(bitmap);
            }
        }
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
