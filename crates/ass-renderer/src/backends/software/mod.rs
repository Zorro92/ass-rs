//! Software (CPU) rendering backend using tiny-skia

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, format, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{boxed::Box, vec::Vec};

use crate::backends::coverage::{composite_bitmap, RenderBitmap};
use crate::backends::{BackendType, RenderBackend};
use crate::cache::KeptBytes;
use crate::pipeline::font_set::FontSet;
use crate::pipeline::{IntermediateLayer, Pipeline, SoftwarePipeline, TextData};
use crate::renderer::RenderContext;
use crate::utils::RenderError;
use smallvec::{smallvec, SmallVec};
use tiny_skia::Pixmap;

mod drawing_cache;
mod text;
mod vector;

use drawing_cache::DrawingMasks;
use text::{EventPasses, TextMasks};

/// Software rendering backend using tiny-skia
pub struct SoftwareBackend {
    pixmap: Pixmap,
    /// Fonts of the last context drawn with
    fonts: FontSet,
    glyph_renderer: crate::pipeline::shaping::GlyphRenderer,
    text_masks: TextMasks,
    drawing_masks: DrawingMasks,
    #[cfg(feature = "backend-metrics")]
    metrics: super::BackendMetrics,
}

impl SoftwareBackend {
    /// Create a new software backend
    pub fn new(context: &RenderContext) -> Result<Self, RenderError> {
        let pixmap =
            Pixmap::new(context.width(), context.height()).ok_or(RenderError::InvalidDimensions)?;

        Ok(Self {
            pixmap,
            fonts: context.fonts().clone(),
            glyph_renderer: crate::pipeline::shaping::GlyphRenderer::new(),
            text_masks: TextMasks::default(),
            drawing_masks: DrawingMasks::default(),
            #[cfg(feature = "backend-metrics")]
            metrics: super::BackendMetrics::new(),
        })
    }

    /// Resize the backend pixmap
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        self.pixmap = Pixmap::new(width, height).ok_or(RenderError::InvalidDimensions)?;
        Ok(())
    }

    /// Match the frame to the size of `context` and draw with its fonts.
    fn prepare(&mut self, context: &RenderContext) -> Result<(), RenderError> {
        if self.pixmap.width() != context.width() || self.pixmap.height() != context.height() {
            self.resize(context.width(), context.height())?;
        }
        self.use_fonts(context.fonts());
        Ok(())
    }

    /// Draw with `fonts` from now on. Outlines are kept by font id, which
    /// stands for another font in another set.
    fn use_fonts(&mut self, fonts: &FontSet) {
        if self.fonts.id() != fonts.id() {
            self.glyph_renderer = crate::pipeline::shaping::GlyphRenderer::new();
        }
        self.fonts = fonts.clone();
    }

    /// The bitmaps of `layers` in the order they are drawn, as libass lists its
    /// `ASS_Image`s. Making one from a cached mask copies no pixels.
    fn bitmaps<'a>(
        &mut self,
        layers: impl IntoIterator<Item = &'a IntermediateLayer>,
    ) -> Result<Vec<RenderBitmap>, RenderError> {
        let frame = (self.pixmap.width(), self.pixmap.height());
        let mut bitmaps = Vec::new();
        let mut passes = EventPasses::default();
        let mut event = None;
        let mut layers = layers.into_iter().peekable();
        while let Some(layer) = layers.next() {
            let next = match layer {
                IntermediateLayer::Text(run) => Some(run.event),
                _ => None,
            };
            if event != next {
                passes.finish(&mut bitmaps);
                event = next;
            }
            match layer {
                IntermediateLayer::Text(run) => {
                    let mut pieces: SmallVec<[&TextData; 1]> = smallvec![&**run];
                    while let Some(IntermediateLayer::Text(piece)) = layers.next_if(
                        |layer| matches!(layer, IntermediateLayer::Text(piece) if piece.goes_on),
                    ) {
                        pieces.push(piece);
                    }
                    self.draw_run(&pieces, &mut passes)?;
                }
                IntermediateLayer::Vector(drawing) => {
                    bitmaps.extend(vector::vector_bitmaps(
                        drawing,
                        frame,
                        &mut self.drawing_masks,
                    ));
                }
                IntermediateLayer::Raster(image) => bitmaps.push(vector::raster_bitmap(image)?),
            }
        }
        passes.finish(&mut bitmaps);
        Ok(bitmaps)
    }

    /// Blend `layers` into the frame.
    fn blend<'a>(
        &mut self,
        layers: impl IntoIterator<Item = &'a IntermediateLayer>,
    ) -> Result<(), RenderError> {
        let (width, height) = (self.pixmap.width(), self.pixmap.height());
        for bitmap in self.bitmaps(layers)? {
            composite_bitmap(self.pixmap.data_mut(), width, height, &bitmap);
        }
        Ok(())
    }
}

impl RenderBackend for SoftwareBackend {
    fn backend_type(&self) -> BackendType {
        BackendType::Software
    }

    fn create_pipeline(&self) -> Result<Box<dyn Pipeline>, RenderError> {
        Ok(Box::new(SoftwarePipeline::new()))
    }

    fn composite_layers(
        &mut self,
        layers: &[IntermediateLayer],
        context: &RenderContext,
    ) -> Result<Vec<u8>, RenderError> {
        // The backend persists across frames, so the per-glyph outline cache and
        // font-data cache in `glyph_renderer` (and the pixmap allocation) survive
        // instead of being rebuilt each frame.
        self.prepare(context)?;
        self.pixmap.fill(tiny_skia::Color::TRANSPARENT);

        self.blend(layers)?;

        Ok(self.pixmap.data().to_vec())
    }

    fn render_layers_to_bitmaps(
        &mut self,
        layers: &[IntermediateLayer],
        context: &RenderContext,
    ) -> Result<Vec<RenderBitmap>, RenderError> {
        self.prepare(context)?;
        self.bitmaps(layers)
    }

    fn kept_bytes(&self) -> KeptBytes {
        self.text_masks.kept_bytes() + self.drawing_masks.kept_bytes()
    }

    fn drop_unused(&mut self) {
        self.text_masks.drop_unused();
        self.drawing_masks.drop_unused();
    }

    #[cfg(feature = "backend-metrics")]
    fn metrics(&self) -> Option<super::BackendMetrics> {
        Some(self.metrics.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pipeline shapes texts for the layout, and the backend must find them
    /// there instead of shaping them again.
    #[test]
    fn texts_shaped_for_the_layout_are_found() {
        let mut backend = SoftwareBackend::new(&RenderContext::new(8, 8)).expect("backend");
        let context = RenderContext::new(8, 8);
        backend.prepare(&context).expect("prepare");
        assert_eq!(backend.fonts.id(), context.fonts().id());
        let shaped = |fonts: &FontSet| std::ptr::from_ref(fonts.shaped());
        assert_eq!(shaped(&backend.fonts), shaped(context.fonts()));
    }
}
