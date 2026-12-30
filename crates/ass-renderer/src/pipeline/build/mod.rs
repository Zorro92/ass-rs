//! Fixed software pipeline implementation with proper style resolution

#[cfg(feature = "nostd")]
use alloc::string::String;
#[cfg(not(feature = "nostd"))]
use std::string::String;

use crate::pipeline::font_set::FontSet;
use crate::pipeline::shaping::GlyphRenderer;
use ahash::AHashMap;

mod animated;
mod drawing;
mod margins;
mod position;
mod run;
mod scale;
mod stacking;
mod style;
mod style_numbers;
mod text;
mod transition;
pub(crate) use animated::is_animated;
use stacking::Stacking;
use style::OwnedStyle;

/// Software rendering pipeline with proper style inheritance
pub struct SoftwarePipeline {
    /// Fonts of the last [`RenderContext`](crate::renderer::RenderContext)
    fonts: FontSet,
    /// Glyph renderer
    #[allow(dead_code)] // Glyph rendering component - used in future rendering features
    glyph_renderer: GlyphRenderer,
    /// Keeps simultaneous events clear of each other
    stacking: Stacking,
    /// Render cache for performance
    cache: crate::cache::RenderCache,
    /// Current script styles map for quick lookup
    styles_map: AHashMap<String, OwnedStyle>,
    /// Default style for fallback
    default_style: Option<OwnedStyle>,
    /// Script playback resolution from PlayResX/PlayResY
    play_res_x: u32,
    play_res_y: u32,
    /// Script layout resolution from LayoutResX/LayoutResY, when both are set
    layout_res: Option<(u32, u32)>,
    /// Whether border and shadow widths scale with PlayRes (libass default:
    /// no, see `script_res`)
    scaled_border_and_shadow: bool,
    /// Script `WrapStyle` header (0 smart, 1 greedy, 2 none, 3 smart); the `\q`
    /// override takes precedence per event. Defaults to 0.
    wrap_style: u8,
    /// Script `Kerning` header: whether text is kerned (libass default: no).
    kerning: bool,
    /// Script `Language` header: the language that text is shaped in, as its
    /// two-letter code.
    language: Option<[u8; 2]>,
}

impl Default for SoftwarePipeline {
    fn default() -> Self {
        Self::new()
    }
}

impl SoftwarePipeline {
    /// Create a new fixed software pipeline
    pub fn new() -> Self {
        Self {
            fonts: FontSet::system(),
            glyph_renderer: GlyphRenderer::new(),
            stacking: Stacking::default(),
            cache: crate::cache::RenderCache::with_limits(5000, 2000),
            styles_map: AHashMap::new(),
            default_style: None,
            play_res_x: 1920, // Default resolution
            play_res_y: 1080, // Default resolution
            layout_res: None,
            scaled_border_and_shadow: false,
            wrap_style: 0,
            kerning: false,
            language: None,
        }
    }

    /// Create with specific dimensions
    pub fn with_dimensions(width: f32, height: f32) -> Self {
        Self {
            fonts: FontSet::system(),
            glyph_renderer: GlyphRenderer::new(),
            stacking: Stacking::default(),
            cache: crate::cache::RenderCache::with_limits(5000, 2000),
            styles_map: AHashMap::new(),
            default_style: None,
            play_res_x: width.max(1.0) as u32, // Use provided dimensions as default
            play_res_y: height.max(1.0) as u32, // Use provided dimensions as default
            layout_res: None,
            scaled_border_and_shadow: false,
            wrap_style: 0,
            kerning: false,
            language: None,
        }
    }
}
