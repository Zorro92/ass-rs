//! Software (CPU) rendering backend using tiny-skia

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, format, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{boxed::Box, vec::Vec};

use crate::backends::coverage::{composite_bitmap, RenderBitmap};
use crate::backends::{BackendType, RenderBackend};
use crate::pipeline::font_set::FontSet;
use crate::pipeline::{IntermediateLayer, Pipeline, SoftwarePipeline};
use crate::renderer::RenderContext;
use crate::utils::RenderError;
use tiny_skia::Pixmap;

mod drawing_cache;
mod mask_cache;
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
            self.fonts = fonts.clone();
            self.glyph_renderer = crate::pipeline::shaping::GlyphRenderer::new();
        }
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
        for layer in layers {
            let next = match layer {
                IntermediateLayer::Text(run) => Some(run.event),
                _ => None,
            };
            if event != next {
                passes.finish(&mut bitmaps);
                event = next;
            }
            match layer {
                IntermediateLayer::Text(run) => self.draw_run(run, &mut passes)?,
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

    #[cfg(feature = "backend-metrics")]
    fn metrics(&self) -> Option<super::BackendMetrics> {
        Some(self.metrics.clone())
    }
}
