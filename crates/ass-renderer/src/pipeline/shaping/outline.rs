//! Glyph outlines as paths.

use tiny_skia::{Path, PathBuilder};
use ttf_parser::{Face, GlyphId};

/// The outline of `glyph` with its origin at `(0, 0)` and y pointing down, at
/// `scale` pixels per font unit. `None` for a glyph without ink.
pub(super) fn glyph_outline(face: &Face<'_>, glyph: GlyphId, scale: f32) -> Option<Path> {
    face.glyph_bounding_box(glyph)?;
    let mut outline = Outline {
        builder: PathBuilder::new(),
        scale,
    };
    face.outline_glyph(glyph, &mut outline);
    outline.builder.finish()
}

struct Outline {
    builder: PathBuilder,
    scale: f32,
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.builder.move_to(x * self.scale, -y * self.scale);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.builder.line_to(x * self.scale, -y * self.scale);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.builder.quad_to(
            x1 * self.scale,
            -y1 * self.scale,
            x * self.scale,
            -y * self.scale,
        );
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.builder.cubic_to(
            x1 * self.scale,
            -y1 * self.scale,
            x2 * self.scale,
            -y2 * self.scale,
            x * self.scale,
            -y * self.scale,
        );
    }

    fn close(&mut self) {
        self.builder.close();
    }
}
