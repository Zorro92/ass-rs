//! Glyph outlines as paths.

use tiny_skia::{Path, PathBuilder};
use ttf_parser::{Face, GlyphId};

use super::hinted_advance::outline_steps;

/// The outline of `glyph` with its origin at `(0, 0)` and y pointing down, at
/// `scale` pixels per font unit. As in libass, the points are at whole 64ths
/// of a pixel at the size it shapes text at. `None` for a glyph without ink.
pub(super) fn glyph_outline(face: &Face<'_>, glyph: GlyphId, scale: f32) -> Option<Path> {
    face.glyph_bounding_box(glyph)?;
    let steps = outline_steps(face);
    let mut outline = Outline {
        builder: PathBuilder::new(),
        steps,
        step: (f64::from(scale) / steps) as f32,
    };
    face.outline_glyph(glyph, &mut outline);
    outline.builder.finish()
}

struct Outline {
    builder: PathBuilder,
    /// Steps between the places a point can be at per font unit.
    steps: f64,
    /// The length of a step in pixels.
    step: f32,
}

impl Outline {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        let place = |units: f32| (f64::from(units) * self.steps).round() as f32 * self.step;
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

    use super::super::test_font::build_with_boxes;
    use super::glyph_outline;

    /// The font's lines are 1000 units high, so at a size of 256 a unit is
    /// 16.384 steps.
    #[test]
    fn points_are_whole_64ths_at_the_shaping_size() {
        let font = build_with_boxes(1, &[], &[], None, &[[1, 0, 101, 500]]);
        let face = Face::parse(&font, 0).expect("face");
        let edges = |size: f32| {
            let outline = glyph_outline(&face, GlyphId(0), size / 1000.0);
            let bounds = outline.expect("outline").bounds();
            [bounds.left(), bounds.right(), bounds.top()]
        };
        let is_close = |edges: [f32; 3], steps: [f32; 3]| {
            let mut pairs = edges.iter().zip(steps);
            pairs.all(|(edge, steps)| (edge * 64.0 - steps).abs() < 1e-3)
        };
        assert!(is_close(edges(256.0), [16.0, 1655.0, -8192.0]));
        assert!(is_close(edges(32.0), [2.0, 1655.0 / 8.0, -1024.0]));
    }
}
