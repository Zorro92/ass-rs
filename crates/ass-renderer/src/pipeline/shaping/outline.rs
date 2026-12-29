//! Glyph outlines as paths.

use tiny_skia::{Path, PathBuilder};
use ttf_parser::{Face, GlyphId};

/// The outline of `glyph` with its origin at `(0, 0)` and y pointing down, in
/// 64ths of a pixel at the size that libass shapes text at, `steps` of which
/// are a font unit. As in libass, the points are at whole ones. `None` for a
/// glyph without ink.
pub(super) fn glyph_outline(face: &Face<'_>, glyph: GlyphId, steps: f64) -> Option<Path> {
    face.glyph_bounding_box(glyph)?;
    let mut outline = Outline {
        builder: PathBuilder::new(),
        steps,
    };
    face.outline_glyph(glyph, &mut outline);
    outline.builder.finish()
}

struct Outline {
    builder: PathBuilder,
    /// The 64ths of a pixel in a font unit.
    steps: f64,
}

impl Outline {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        let place = |units: f32| (f64::from(units) * self.steps).round() as f32;
        (place(x), -place(y))
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.builder.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.builder.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.point(x1, y1), self.point(x, y));
        self.builder.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2)) = (self.point(x1, y1), self.point(x2, y2));
        let (x, y) = self.point(x, y);
        self.builder.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.builder.close();
    }
}

#[cfg(test)]
mod tests {
    use ttf_parser::{Face, GlyphId};

    use super::super::hinted_advance::HintedAdvances;
    use super::super::test_font::build_with_boxes;
    use super::super::FontMetrics;
    use super::glyph_outline;

    /// The font's lines are 1000 units high, so at a size of 256 a unit is
    /// 16.384 steps.
    #[test]
    fn points_are_whole_64ths_at_the_shaping_size() {
        let font = build_with_boxes(1, &[], &[], None, &[[1, 0, 101, 500]]);
        let face = Face::parse(&font, 0).expect("face");
        let advances = HintedAdvances::of(&face, &FontMetrics::from_face(&face));
        let outline = glyph_outline(&face, GlyphId(0), advances.steps());
        let bounds = outline.expect("outline").bounds();
        let edges = [bounds.left(), bounds.right(), bounds.top()];
        assert_eq!(edges, [16.0, 1655.0, -8192.0]);
    }
}
