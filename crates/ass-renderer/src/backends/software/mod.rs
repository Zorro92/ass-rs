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
use fontdb::Database as FontDatabase;
use smallvec::{smallvec, SmallVec};

mod drawing_cache;
mod text;
mod vector;

use drawing_cache::DrawingMasks;
use text::{EventPasses, TextMasks};

/// Software rendering backend using tiny-skia
pub struct SoftwareBackend {
    /// The width and height of the frame
    size: (u32, u32),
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
        let size = (context.width(), context.height());
        frame_bytes(size)?;

        Ok(Self {
            size,
            fonts: context.fonts().clone(),
            glyph_renderer: crate::pipeline::shaping::GlyphRenderer::new(),
            text_masks: TextMasks::default(),
            drawing_masks: DrawingMasks::default(),
            #[cfg(feature = "backend-metrics")]
            metrics: super::BackendMetrics::new(),
        })
    }

    /// Create a backend without fonts, which come with the context of each frame
    pub(crate) fn without_fonts(width: u32, height: u32) -> Result<Self, RenderError> {
        let fonts = FontDatabase::new();
        Self::new(&RenderContext::with_font_database(width, height, fonts))
    }

    /// Draw frames of another size from now on
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        frame_bytes((width, height))?;
        self.size = (width, height);
        Ok(())
    }

    /// Match the frame to the size of `context` and draw with its fonts.
    fn prepare(&mut self, context: &RenderContext) -> Result<(), RenderError> {
        self.resize(context.width(), context.height())?;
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
        self.text_masks.trim();
        self.drawing_masks.trim();
        let frame = self.size;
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
}

/// The bytes of a frame of this width and height, with four for a pixel.
fn frame_bytes((width, height): (u32, u32)) -> Result<usize, RenderError> {
    let row = i32::try_from(width)
        .ok()
        .and_then(|width| usize::try_from(width.checked_mul(4)?).ok());
    let rows = i32::try_from(height)
        .ok()
        .and_then(|height| usize::try_from(height).ok());
    row.zip(rows)
        .and_then(|(row, rows)| row.checked_mul(rows))
        .filter(|bytes| *bytes > 0)
        .ok_or(RenderError::InvalidDimensions)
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
        self.prepare(context)?;
        let (width, height) = self.size;
        let mut frame = vec![0; frame_bytes(self.size)?];
        for bitmap in self.bitmaps(layers)? {
            composite_bitmap(&mut frame, width, height, &bitmap);
        }
        Ok(frame)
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

    #[test]
    fn the_fonts_of_the_context_replace_none() {
        let mut backend = SoftwareBackend::without_fonts(8, 8).expect("backend");
        assert!(backend.fonts.database().is_empty());
        let context = RenderContext::new(8, 8);
        backend.prepare(&context).expect("prepare");
        assert_eq!(backend.fonts.id(), context.fonts().id());
    }

    #[test]
    fn frames_without_pixels_or_with_too_many_are_refused() {
        for (width, height) in [(0, 8), (8, 0), (u32::MAX, 1), (1, u32::MAX), (1 << 30, 1)] {
            assert!(SoftwareBackend::new(&RenderContext::new(width, height)).is_err());
        }
        assert_eq!(frame_bytes((8, 4)).ok(), Some(128));
    }

    /// A frame starts empty and has the size of its context.
    #[test]
    fn frames_have_the_size_of_the_context() {
        let mut backend = SoftwareBackend::new(&RenderContext::new(8, 8)).expect("backend");
        let mut frame = |width, height| {
            let context = RenderContext::new(width, height);
            backend.composite_layers(&[], &context).expect("frame")
        };
        assert_eq!(frame(8, 8), [0; 256]);
        assert_eq!(frame(4, 2), [0; 32]);
    }
}
