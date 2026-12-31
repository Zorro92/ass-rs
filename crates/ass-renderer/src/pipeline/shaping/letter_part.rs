//! The glyphs of characters that shaping made a part of another letter, like
//! the end of a ligature. libass doesn't draw them, but measures text with them.

use super::charmap::Charmap;
use super::face_runs::is_ignorable;
use super::faces::LoadedFace;
use super::sized_face::SizedFace;
use super::{ShapeStyle, ShapedGlyph};
use crate::pipeline::font_set::FontSet;
use crate::utils::RenderError;

impl ShapedGlyph {
    /// The glyph that the character `ch` has by itself if this is the glyph of
    /// the letter it became a part of. An invisible character has the one for
    /// missing glyphs: libass looks for no other.
    pub(crate) fn of_part(
        &self,
        ch: char,
        style: ShapeStyle,
        fonts: &FontSet,
    ) -> Result<Self, RenderError> {
        let loaded = LoadedFace::load(fonts, self.font_id)?;
        let face = SizedFace::new(fonts, &loaded, self.size, style)?;
        let own = Charmap::of(&face.font.rules.tables()).glyph(ch);
        let id = own
            .filter(|_| !is_ignorable(ch))
            .and_then(super::font_queries::own_id)
            .unwrap_or_default();
        Ok(face.measured(id, self))
    }
}
