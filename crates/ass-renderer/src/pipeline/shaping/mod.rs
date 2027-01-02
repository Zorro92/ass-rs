//! Text shaping module using harfrust

pub(crate) mod added_faces;
mod aliases;
mod arabic_charset;
mod arabic_pua;
pub(crate) mod bidi;
mod cff_outline;
mod charmap;
mod double_byte_map;
mod edge;
mod embolden;
mod encodings;
pub(crate) mod face_names;
mod face_runs;
pub(crate) mod faces;
pub(crate) mod fallback;
pub(crate) mod font_file;
mod font_measures;
mod font_metrics;
mod font_names;
mod font_outline;
mod font_queries;
pub(crate) mod font_select;
mod glyph_measures;
mod glyph_outline;
mod glyph_renderer;
mod glyph_size;
mod glyph_variations;
mod hinted_advance;
pub(crate) mod hinter;
mod ink;
pub(crate) mod instances;
mod joiners;
mod letter_part;
mod open_font;
#[cfg(feature = "hinting")]
mod resized_font;
mod run_width;
mod script_language;
mod script_runs;
mod shape;
mod shape_key;
mod shape_style;
mod shaped_run;
pub(crate) mod shaped_texts;
pub(crate) mod shaping_fonts;
mod sized_face;
mod source;
#[cfg(feature = "hinting")]
mod still_style;
mod style_place;
#[cfg(feature = "hinting")]
mod style_scales;
mod synthetic_style;
#[cfg(test)]
pub(crate) mod test_font;
#[cfg(test)]
mod test_variations;
mod text_flow;
mod text_lines;
pub(crate) mod turned_glyphs;
mod unscaled_run;
mod vertical;

pub(crate) use aliases::with_aliases;
pub use font_metrics::FontMetrics;
pub use font_select::{find_font, find_font_for_char};
pub use glyph_renderer::GlyphRenderer;
pub use glyph_size::GlyphSize;
pub(crate) use glyph_size::GlyphSizeKey;
pub(crate) use run_width::SungWidth;
pub(crate) use script_language::language_code;
pub(crate) use shape::shared_text;
pub use shape::{shape_text, shape_text_cached, shape_text_with_style};
pub use shape_style::ShapeStyle;
pub(crate) use shape_style::{BOLD, REGULAR};
pub(crate) use shaped_run::RunGlyphs;
pub use synthetic_style::SyntheticStyle;
pub(crate) use text_flow::EventText;
pub use text_flow::{RunText, TextFlow};
pub use text_lines::TextLines;

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

/// Shaped glyph representation
#[derive(Debug, Clone)]
pub struct ShapedGlyph {
    /// Glyph ID in the font
    pub glyph_id: u32,
    /// X position
    pub x_position: f32,
    /// Y position
    pub y_position: f32,
    /// X offset
    pub x_offset: f32,
    /// Y offset
    pub y_offset: f32,
    /// Horizontal advance
    pub x_advance: f32,
    /// Room after the glyph besides its advance, which it needs where its slant
    /// reaches over upright text.
    pub room: f32,
    /// Vertical advance
    pub y_advance: f32,
    /// Cluster index in original text
    pub cluster: u32,
    /// Font face the glyph comes from; differs from the run's requested font
    /// when the character falls back to another font.
    pub font_id: fontdb::ID,
    /// Em size in pixels of the glyph's face.
    pub font_size: f32,
    /// The ASS font size: the height from ascender to descender.
    pub size: GlyphSize,
    /// Ascender of the glyph's face in pixels, above the baseline.
    pub ascent: f32,
    /// Descender of the glyph's face in pixels, negative below the baseline.
    pub descent: f32,
    /// Whether the glyph is turned a quarter turn anticlockwise, as an `@`
    /// font (vertical text) turns the glyphs of characters from U+02F1 up.
    pub turned: bool,
    /// What is done to the outline because the face lacks the style.
    pub synthetic: SyntheticStyle,
    /// Left and right edge of the outline in pixels, from the glyph's own
    /// position. `None` for a glyph without ink, such as a space.
    pub ink: Option<(f32, f32)>,
}

/// Shaped text result
#[derive(Debug, Clone)]
pub struct ShapedText {
    /// Shaped glyphs
    pub glyphs: Vec<ShapedGlyph>,
    /// Total width
    pub width: f32,
    /// Total height (line height)
    pub height: f32,
    /// Baseline position
    pub baseline: f32,
    /// Em size in pixels of the requested font. It differs from the requested
    /// ASS font size, which sets the ascender-to-descender height instead.
    /// Glyphs from fallback fonts carry their own em size.
    pub font_size: f32,
    /// Font ascent (for underline/strikeout positioning)
    pub ascent: f32,
    /// Font descent (for underline/strikeout positioning)
    pub descent: f32,
    /// Left edge of the inked glyph outlines (the first glyph's left side bearing).
    pub ink_min: f32,
    /// Right edge of the inked glyph outlines.
    pub ink_max: f32,
}

impl ShapedText {
    /// Get the total horizontal advance of the shaped text
    pub fn total_advance(&self) -> Option<f32> {
        if self.glyphs.is_empty() {
            return Some(0.0);
        }

        // Calculate the total advance by summing up all glyph advances
        let mut total = 0.0;
        for glyph in &self.glyphs {
            total += glyph.x_advance + glyph.room;
        }
        Some(total)
    }
}
