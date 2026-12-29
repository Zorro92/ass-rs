//! Software (CPU) rendering backend using tiny-skia

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, format, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{boxed::Box, vec::Vec};

use crate::backends::coverage::{composite_bitmap, RenderBitmap};
use crate::backends::{BackendFeature, BackendType, RenderBackend};
use crate::pipeline::font_set::FontSet;
use crate::pipeline::{IntermediateLayer, Pipeline, SoftwarePipeline};
use crate::renderer::RenderContext;
use crate::utils::{DirtyRegion, RenderError};
use tiny_skia::Pixmap;

mod clip_masks;
mod drawing_cache;
mod mask_cache;
mod text;
mod vector;

use text::EventPasses;

/// Software rendering backend using tiny-skia
pub struct SoftwareBackend {
    pixmap: Pixmap,
    /// Fonts of the last context drawn with
    fonts: FontSet,
    glyph_renderer: crate::pipeline::shaping::GlyphRenderer,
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
                    bitmaps.extend(vector::vector_bitmaps(drawing, frame));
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

    fn composite_layers_incremental(
        &mut self,
        layers: &[IntermediateLayer],
        dirty_regions: &[DirtyRegion],
        previous_frame: &[u8],
        context: &RenderContext,
    ) -> Result<Vec<u8>, RenderError> {
        self.prepare(context)?;

        // Seed from the previous frame, then redraw only the dirty regions.
        if previous_frame.len() == self.pixmap.data().len() {
            self.pixmap.data_mut().copy_from_slice(previous_frame);
        } else {
            self.pixmap.fill(tiny_skia::Color::TRANSPARENT);
        }

        // Only redraw dirty regions
        for region in dirty_regions {
            // TODO: Create clip mask for dirty region
            // tiny_skia doesn't expose ClipMask publicly
            let _ = region; // TODO: Apply clipping

            // Composite layers within this region
            let touched = |layer: &&IntermediateLayer| layer.intersects_region(region);
            self.blend(layers.iter().filter(touched))?;
        }

        Ok(self.pixmap.data().to_vec())
    }

    fn supports_feature(&self, feature: BackendFeature) -> bool {
        match feature {
            BackendFeature::IncrementalRendering => true,
            BackendFeature::HardwareAcceleration => false,
            BackendFeature::ComputeShaders => false,
            BackendFeature::AsyncRendering => false,
        }
    }

    #[cfg(feature = "backend-metrics")]
    fn metrics(&self) -> Option<super::BackendMetrics> {
        Some(self.metrics.clone())
    }
}
