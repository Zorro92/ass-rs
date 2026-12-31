//! Core renderer implementation

use crate::backends::RenderBackend;
use crate::cache::CacheLimits;
use crate::pipeline::script_res::ScriptResolution;
use crate::pipeline::{IntermediateLayer, Pipeline};
use crate::utils::{FrameTime, PerScript, RenderError};
use ass_core::parser::{Event, Script};

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::boxed::Box;

mod caches;
mod context;
mod event_selector;
mod frame;
mod frame_cache;
mod metrics;
mod probing;
mod script_fonts;
mod time_index;

pub use context::RenderContext;
pub use event_selector::{ActiveEvents, DirtyRegion, EventSelector};
pub use frame::Frame;
pub use metrics::{CacheStatistics, PerformanceMetrics};
pub use probing::BackendProber;

/// Main renderer that coordinates rendering pipeline
pub struct Renderer {
    context: RenderContext,
    backend: Box<dyn RenderBackend>,
    pipeline: Box<dyn Pipeline>,
    event_selector: event_selector::EventSelector,
    frame_cache: frame_cache::FrameCache,
    script_fonts: script_fonts::ScriptFonts,
    cache_limits: CacheLimits,
    play_res: PerScript<(u32, u32)>,
}

impl Renderer {
    /// Create a new renderer with the given backend type and context
    pub fn new(
        backend_type: crate::backends::BackendType,
        context: RenderContext,
    ) -> Result<Self, RenderError> {
        let backend =
            crate::backends::create_backend(backend_type, context.width(), context.height())?;
        let pipeline = backend.create_pipeline()?;

        Ok(Self {
            context,
            backend,
            pipeline,
            event_selector: event_selector::EventSelector::new(),
            frame_cache: frame_cache::FrameCache::default(),
            script_fonts: script_fonts::ScriptFonts::default(),
            cache_limits: CacheLimits::default(),
            play_res: PerScript::default(),
        })
    }

    /// Create a new renderer with a specific backend instance
    pub fn with_backend(
        context: RenderContext,
        backend: Box<dyn RenderBackend>,
    ) -> Result<Self, RenderError> {
        let pipeline = backend.create_pipeline()?;

        Ok(Self {
            context,
            backend,
            pipeline,
            event_selector: event_selector::EventSelector::new(),
            frame_cache: frame_cache::FrameCache::default(),
            script_fonts: script_fonts::ScriptFonts::default(),
            cache_limits: CacheLimits::default(),
            play_res: PerScript::default(),
        })
    }

    /// Create renderer with automatic backend detection
    #[cfg(feature = "backend-probing")]
    pub fn with_auto_backend(context: RenderContext) -> Result<Self, RenderError> {
        let prober = BackendProber::new();
        let backend = prober.probe_best_backend(&context)?;
        Self::with_backend(context, backend)
    }

    /// Record the script's playback resolution (with libass's defaults for
    /// missing `PlayResX`/`PlayResY`) in the context. The storage size stays
    /// whatever the caller set: `LayoutResX`/`LayoutResY` belong to the
    /// script and are read by the pipeline.
    fn update_playback_resolution(&mut self, script: &Script) {
        let play_res = || ScriptResolution::from_script(script).play_res;
        let (play_x, play_y) = *self.play_res.of(script, play_res);
        self.context.set_playback_resolution(play_x, play_y);
    }

    /// The context with the fonts embedded in the script before its own.
    fn script_context(&mut self, script: &Script) -> RenderContext {
        let mut context = self.context.clone();
        let fonts = self
            .script_fonts
            .with_embedded(script, self.context.fonts());
        context.set_fonts(fonts);
        context
    }

    /// Render a frame for the given script at the specified time: a number of
    /// centiseconds, or a `Duration` for times in between (see [`FrameTime`])
    pub fn render_frame(
        &mut self,
        script: &Script,
        time: impl Into<FrameTime>,
    ) -> Result<Frame, RenderError> {
        let time = time.into();
        self.update_playback_resolution(script);

        let events = self.event_selector.events_at(script, time);
        let (width, height) = (self.context.width(), self.context.height());
        if events.is_empty() {
            self.frame_cache.clear();
            return Ok(Frame::empty(width, height, time));
        }

        let context = self.script_context(script);
        let key = self.frame_cache.key(script, &events, &context);
        if let Some(frame) = self.frame_cache.frame(key, time) {
            return Ok(frame);
        }

        let layers = self.layers(script, &events, time, &context)?;
        let pixels = self.backend.composite_layers(&layers, &context)?;
        let frame = Frame::new(pixels, width, height, time);
        self.frame_cache.store_frame(key, &frame);
        Ok(frame)
    }

    /// Render the active subtitles at `time` to a positioned bitmap list
    /// (libass `ASS_Image` style) rather than a composited frame.
    ///
    /// The caller (typically a video player or GPU) composites the returned
    /// bitmaps. This skips the renderer's full-frame clear, the final composite
    /// blend and the frame-buffer copy — the model real integrations use, and the
    /// apples-to-apples shape of libass's own output. Requires a software backend.
    ///
    /// While nothing changes, the bitmaps of the last call are returned again.
    /// They share their pixels with those.
    #[cfg(feature = "software-backend")]
    pub fn render_frame_bitmaps(
        &mut self,
        script: &Script,
        time: impl Into<FrameTime>,
    ) -> Result<Vec<crate::backends::coverage::RenderBitmap>, RenderError> {
        let time = time.into();
        self.update_playback_resolution(script);

        let events = self.event_selector.events_at(script, time);
        if events.is_empty() {
            self.frame_cache.clear();
            return Ok(Vec::new());
        }

        let context = self.script_context(script);
        let key = self.frame_cache.key(script, &events, &context);
        if let Some(bitmaps) = self.frame_cache.bitmaps(key) {
            return Ok(bitmaps);
        }

        let layers = self.layers(script, &events, time, &context)?;
        let bitmaps = self.backend.render_layers_to_bitmaps(&layers, &context)?;
        self.frame_cache.store_bitmaps(key, &bitmaps);
        Ok(bitmaps)
    }

    /// The layers of `events`, which are those that `script` shows at `time`.
    ///
    /// The pipeline does not consume a `ScriptAnalysis`, so it is not computed
    /// here: analysing the whole script every frame was pathologically slow on
    /// large files (tens of seconds for a full episode).
    fn layers(
        &mut self,
        script: &Script,
        events: &[&Event],
        time: FrameTime,
        context: &RenderContext,
    ) -> Result<Vec<IntermediateLayer>, RenderError> {
        self.trim_caches();
        self.pipeline.prepare_script(script, None)?;
        self.pipeline.process_events(events, time, context)
    }

    /// Render the frame at `time` from `previous_frame`, which was drawn of the
    /// same script with the same settings. It shares the pixels of that frame if
    /// nothing has changed since.
    pub fn render_frame_incremental(
        &mut self,
        script: &Script,
        time: impl Into<FrameTime>,
        previous_frame: &Frame,
    ) -> Result<Frame, RenderError> {
        let time = time.into();
        let size = (self.context.width(), self.context.height());
        if (previous_frame.width(), previous_frame.height()) != size {
            return self.render_frame(script, time);
        }
        self.update_playback_resolution(script);

        let previous_time = previous_frame.time();
        let before = self.event_selector.events_at(script, previous_time);
        let events = self.event_selector.events_at(script, time);
        let shown = [before.as_slice(), events.as_slice()].concat();
        let dirty_regions = self
            .pipeline
            .compute_dirty_regions(&shown, time, previous_time)?;

        if dirty_regions.is_empty() {
            return Ok(previous_frame.with_timestamp(time));
        }

        self.frame_cache.clear();
        let context = self.script_context(script);
        let layers = self.layers(script, &events, time, &context)?;
        let frame_data = self.backend.composite_layers_incremental(
            &layers,
            &dirty_regions,
            previous_frame.data(),
            &context,
        )?;

        Ok(Frame::new(
            frame_data,
            self.context.width(),
            self.context.height(),
            time,
        ))
    }

    /// Get current backend type
    pub fn backend_type(&self) -> crate::backends::BackendType {
        self.backend.backend_type()
    }

    /// Get backend metrics if available
    #[cfg(feature = "backend-metrics")]
    pub fn backend_metrics(&self) -> Option<crate::backends::BackendMetrics> {
        self.backend.metrics()
    }

    /// Update render context
    pub fn set_context(&mut self, context: RenderContext) {
        self.context = context;
    }

    /// Get render context
    pub fn context(&self) -> &RenderContext {
        &self.context
    }

    /// Get mutable render context
    pub fn context_mut(&mut self) -> &mut RenderContext {
        &mut self.context
    }

    /// Set collision resolver for subtitle positioning
    pub fn set_collision_resolver(
        &mut self,
        _resolver: Box<dyn crate::collision::CollisionDetector>,
    ) {
        // TODO: Implement collision resolver integration
    }

    /// Get performance metrics if available
    pub fn metrics(&self) -> Option<PerformanceMetrics> {
        // TODO: Implement metrics collection
        None
    }

    /// Get cache statistics
    pub fn cache_stats(&self) -> CacheStatistics {
        CacheStatistics {
            glyph_hits: 0,
            font_entries: 0,
        }
    }
}
