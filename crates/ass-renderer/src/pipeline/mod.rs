//! Rendering pipeline for processing events into layers

use crate::renderer::RenderContext;
use crate::utils::{DirtyRegion, FrameTime, RenderError};
#[cfg(feature = "analysis-integration")]
use ass_core::analysis::ScriptAnalysis;
use ass_core::parser::{Event, Script};
use smallvec::SmallVec;

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{boxed::Box, string::String, sync::Arc, vec::Vec};

pub mod compositing;
pub mod drawing;
pub mod edge_blur;
pub mod font_loader;
pub mod font_set;
pub mod outline;
pub mod platform_fonts;
mod run_view;
pub mod script_res;
pub mod shaping;
pub mod tag_processor;
mod text_part;
pub mod text_segmenter;
pub mod validation;

mod build;
pub(crate) use build::is_animated;
pub use build::SoftwarePipeline;
pub use run_view::{RunView, Shear};
pub use text_part::TextPart;

/// Pipeline trait for processing events
pub trait Pipeline: Send + Sync {
    /// Prepare the pipeline with a script
    fn prepare_script(
        &mut self,
        script: &Script,
        #[cfg(feature = "analysis-integration")] analysis: Option<&ScriptAnalysis>,
        #[cfg(not(feature = "analysis-integration"))] _analysis: Option<()>,
    ) -> Result<(), RenderError>;

    /// Get the current script
    fn script(&self) -> Option<&Script<'_>>;

    /// Process events into intermediate layers
    fn process_events(
        &mut self,
        events: &[&Event],
        time: FrameTime,
        context: &RenderContext,
    ) -> Result<Vec<IntermediateLayer>, RenderError>;

    /// The parts of the frame at `time` that differ from the one at
    /// `previous_time`. The `events` are the ones that either of them shows.
    fn compute_dirty_regions(
        &self,
        events: &[&Event],
        time: FrameTime,
        previous_time: FrameTime,
    ) -> Result<Vec<DirtyRegion>, RenderError>;

    /// The memory that is taken by what is kept between frames.
    fn kept_bytes(&self) -> usize {
        0
    }

    /// Drop what is kept between frames and was used longest ago, so that this
    /// `share` of its memory is left, but nothing that was used since the last
    /// time.
    fn drop_oldest(&mut self, _share: f64) {}
}

/// Pipeline stage for processing
#[derive(Debug, Clone, Copy)]
pub enum PipelineStage {
    /// Text shaping stage
    Shaping,
    /// Drawing command processing
    Drawing,
    /// Effect application
    Effects,
    /// Layer compositing
    Compositing,
}

/// Intermediate layer representation
pub enum IntermediateLayer {
    /// Rasterized bitmap layer
    Raster(RasterData),
    /// Vector graphics layer
    Vector(VectorData),
    /// Text layer
    Text(Box<TextData>),
}

impl IntermediateLayer {
    /// Check if layer intersects with a dirty region
    pub fn intersects_region(&self, region: &DirtyRegion) -> bool {
        match self {
            Self::Raster(data) => {
                let layer_bounds = (data.x, data.y, data.x + data.width, data.y + data.height);
                region.intersects(layer_bounds)
            }
            Self::Vector(data) => {
                if let Some(bounds) = &data.bounds {
                    region.intersects(*bounds)
                } else {
                    true
                }
            }
            Self::Text(data) => {
                let left = data.x * data.pixel_aspect;
                let width = f64::from(data.approx_width()) * data.pixel_aspect;
                let top = data.y + f64::from(data.shift);
                let approx_bounds = (
                    left as u32,
                    top as u32,
                    (left + width.max(200.0)) as u32,
                    (top + data.font_size.down * 1.5) as u32,
                );
                region.intersects(approx_bounds)
            }
        }
    }
}

/// Raster layer data
pub struct RasterData {
    /// Pixel data (RGBA)
    pub pixels: Vec<u8>,
    /// Layer X position
    pub x: u32,
    /// Layer Y position
    pub y: u32,
    /// Layer width
    pub width: u32,
    /// Layer height
    pub height: u32,
    /// Opacity (0-255)
    pub opacity: u8,
}

/// Vector graphics layer data
pub struct VectorData {
    /// Path to draw
    pub path: Option<tiny_skia::Path>,
    /// Fill color (RGBA)
    pub color: [u8; 4],
    /// Stroke information
    pub stroke: Option<StrokeInfo>,
    /// Bounding box
    pub bounds: Option<(u32, u32, u32, u32)>,
    /// Rectangular `\clip` / `\iclip` in render coordinates as
    /// `(x1, y1, x2, y2, inverse)`; `None` when the drawing is unclipped.
    pub clip: Option<(f32, f32, f32, f32, bool)>,
    /// Gaussian blur radius in screen pixels (the `\blur` value already scaled by
    /// `blur_scale` = frame/PlayRes). `0.0` leaves the drawing sharp. Blur is
    /// applied to the filled-and-stroked shape, then clipped — matching libass,
    /// so soft `\p` glows (dust, sparkles, gradient banners) read correctly.
    pub blur: f32,
}

/// Stroke information for vector graphics
pub struct StrokeInfo {
    /// Stroke color (RGBA)
    pub color: [u8; 4],
    /// Stroke width
    pub width: f32,
}

/// The passes an event is drawn in, one after the other: a run's border never
/// covers the text of the run before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawPass {
    /// The shadows of all the event's runs
    Shadow,
    /// Their borders and opaque boxes
    Border,
    /// Their fills
    Fill,
}

/// Text layer data
pub struct TextData {
    /// Which of the frame's events the run belongs to, in drawing order. The
    /// neighbouring layers of an event are drawn together, by [`DrawPass`].
    pub event: usize,
    /// The pass that draws the run's fill: `Fill`, or `Shadow` for a box behind
    /// the event
    pub fill_pass: DrawPass,
    /// Text content
    pub text: TextPart,
    /// Font family, empty for a drawing
    pub font_family: String,
    /// Font size in pixels, scaled by `\fscx` and `\fscy`
    pub font_size: shaping::GlyphSize,
    /// Text color (RGBA)
    pub color: [u8; 4],
    /// X position in square pixels: `pixel_aspect` pixels of the frame each
    pub x: f64,
    /// Y position, where the run is drawn and cut to its clips and the frame
    pub y: f64,
    /// The place of the run's baseline and what the run is seen from, which
    /// text is drawn by
    pub view: RunView,
    /// How many pixels what is left of it is then moved down, or up if
    /// negative, to keep clear of other events
    pub shift: i32,
    /// The width of a pixel of the frame over its height, by which the run is
    /// stretched sideways once it is turned. The run's place and its size are
    /// in square pixels before that. The border, the offset of the shadow, the
    /// blur and the clips are in the frame's.
    pub pixel_aspect: f64,
    /// Text effects
    pub effects: SmallVec<[TextEffect; 3]>,
    /// Letter spacing in pixels, scaled by `\fscx`
    pub spacing: f32,
    /// Whether the run has letter spacing, however little: its letters are
    /// shaped one by one then.
    pub spaced: bool,
    /// Whether the script asks for kerning (its `Kerning` header).
    pub kerning: bool,
    /// The two-letter code of the script's `Language` header, if it has one.
    pub language: Option<[u8; 2]>,
    /// The place of the text in its event, if there is more text in that. With
    /// the `Encoding` -1, its direction is worked out over the whole event.
    pub flow: Option<Box<shaping::TextFlow>>,
    /// Whether this is more of the style run that the layer before is a piece
    /// of. The pieces of a run read in different directions but are drawn as
    /// one, in the look of the first one.
    pub goes_on: bool,
    /// Where the letter starts in the text that takes as much room as it covers,
    /// because upright text follows its slant.
    pub roomy_letter: Option<usize>,
    /// Where the letters are in the text that come right after a karaoke tag. A
    /// sweep starts at the leftmost point of those and of the first glyphs of others.
    pub karaoke_letters: Vec<usize>,
    /// Whether the border covers the area under the fill. When `false`, the
    /// fill's coverage is cut out of the border so a translucent or fading fill
    /// shows what is behind the text rather than the border, as in libass.
    pub border_under_fill: bool,
    /// Whether the shadow covers the area under the fill. When `false` (a fully
    /// transparent fill), the fill's coverage is cut out of the shadow too.
    pub shadow_under_fill: bool,
    /// A `\p` drawing drawn in place of the shaped `text`, or `None` for text.
    pub drawing: Option<drawing::DrawingShape>,
    /// The opaque boxes behind the glyphs of the run (`BorderStyle: 3`), which
    /// are drawn in place of the outline around them and cast its shadow.
    pub boxes: Option<Box<drawing::DrawingShape>>,
}

impl TextData {
    /// `shape` in `color` at the point `(x, y)` on the screen, drawn in
    /// `pass`, without effects.
    pub(crate) fn of_shape(
        shape: drawing::DrawingShape,
        color: [u8; 4],
        (x, y): (f64, f64),
        pass: DrawPass,
    ) -> Self {
        Self {
            event: 0,
            fill_pass: pass,
            text: TextPart::default(),
            font_family: String::new(),
            font_size: (shape.ascent + shape.descent).into(),
            color,
            x,
            y,
            view: RunView::default(),
            shift: 0,
            pixel_aspect: 1.0,
            effects: SmallVec::new(),
            spacing: 0.0,
            spaced: false,
            kerning: false,
            language: None,
            flow: None,
            goes_on: false,
            roomy_letter: None,
            karaoke_letters: Vec::new(),
            border_under_fill: true,
            shadow_under_fill: true,
            drawing: Some(shape),
            boxes: None,
        }
    }

    /// The underline and strikeout of the text.
    #[must_use]
    pub fn lines(&self) -> shaping::TextLines {
        let mut effects = self.effects.iter();
        shaping::TextLines {
            underline: effects
                .clone()
                .any(|effect| matches!(effect, TextEffect::Underline)),
            strikeout: effects.any(|effect| matches!(effect, TextEffect::Strikethrough)),
        }
    }

    /// How far the baseline climbs for every pixel to the right.
    pub(crate) fn climb(&self) -> f64 {
        let climb = self.effects.iter().find_map(|effect| match effect {
            TextEffect::Shear(shear) => Some(shear.climb()),
            _ => None,
        });
        climb.unwrap_or(0.0)
    }
}

impl TextData {
    /// The run's width: a drawing's advance, or half the font size per
    /// character of text.
    #[must_use]
    pub fn approx_width(&self) -> f32 {
        self.drawing.as_ref().map_or_else(
            || self.text.chars().count() as f32 * self.font_size.across as f32 * 0.5,
            |shape| shape.width(),
        )
    }
}

/// Text effect enumeration
#[derive(Clone, Debug)]
pub enum TextEffect {
    /// Font weight, where it is not the regular 400
    Weight(u16),
    /// Italic text
    Italic,
    /// Underline
    Underline,
    /// Strikethrough
    Strikethrough,
    /// Outline with color and per-axis width (`\bord`/`\xbord`/`\ybord`) in
    /// pixels of the frame. For the common symmetric case `width_x == width_y`.
    Outline {
        color: [u8; 4],
        width_x: f64,
        width_y: f64,
    },
    /// Shadow with color and offset
    Shadow {
        color: [u8; 4],
        x_offset: f64,
        y_offset: f64,
    },
    /// Blur (`\blur`), with its radius across and down in pixels of the frame.
    Blur { radius_x: f64, radius_y: f64 },
    /// Edge blur (`\be`): `radius` is the number of libass box-blur passes
    /// (a whole number, 1 to 127). Like `\blur`, it softens the border and
    /// shadow, and the fill only when the text has no border.
    EdgeBlur { radius: f64 },
    /// Karaoke effect. The left part of the run, as wide as `progress` (0 to 1)
    /// of it, has the layer's `color` and the rest `secondary`: the sung and
    /// the unsung colour, or the other way round for text that reads from
    /// the right. The `progress` is infinite before and after the run is sung,
    /// when all of it has the same colour.
    Karaoke {
        progress: f64,
        style: u8,
        secondary: [u8; 4],
    },
    /// 3D rotation (in degrees) about the point that the run's [`RunView`]
    /// says.
    Rotation { x: f64, y: f64, z: f64 },
    /// `\fax` and `\fay`
    Shear(Shear),
    /// Clip region
    Clip {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        inverse: bool,
    },
    /// Clip to a drawing, or to what lies outside it. Applies together with
    /// `Clip`.
    ClipDrawing(Arc<drawing::ClipShape>),
}
