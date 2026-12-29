//! A font without a bold or italic face is emboldened or slanted, with the
//! amounts libass uses. The fonts are embedded copies of a single face of an
//! installed family (Liberation Serif and Noto Sans CJK).
#![cfg(feature = "software-backend")]

use ass_renderer::pipeline::font_set::FontSet;
use ass_renderer::pipeline::shaping::{
    shape_text_with_style, GlyphRenderer, ShapeStyle, ShapedText, TextLines,
};
use tiny_skia::Rect;

/// Only the face of `family` with this weight and style.
fn single_face(family: &str, weight: u16, style: fontdb::Style) -> FontSet {
    let system = FontSet::system();
    let query = fontdb::Query {
        families: &[fontdb::Family::Name(family)],
        weight: fontdb::Weight(weight),
        style,
        ..fontdb::Query::default()
    };
    let id = system.database().query(&query).expect("installed font");
    let mut fonts = fontdb::Database::new();
    fonts.push_face_info(system.database().face(id).expect("face").clone());
    FontSet::new(fonts)
}

fn styled(fonts: &FontSet, text: &str, bold: bool, italic: bool) -> (ShapedText, Vec<Rect>) {
    let style = ShapeStyle {
        weight: if bold { 700 } else { 400 },
        italic,
        ..ShapeStyle::default()
    };
    let shaped = shape_text_with_style(text, "Any", 200.0, style, fonts).expect("shape");
    let paths = GlyphRenderer::new()
        .render_shaped_text(&shaped, fonts.database(), 0.0, TextLines::default())
        .expect("paths");
    let bounds = paths.iter().map(tiny_skia::Path::bounds).collect();
    (shaped, bounds)
}

fn assert_near(got: f32, expected: f32, what: &str) {
    assert!((got - expected).abs() < 0.05, "{what}: {got} {expected}");
}

/// An emboldened glyph grows to the right and upwards by 1/64 of the em, and
/// takes no more room on the line.
#[test]
fn a_font_without_bold_is_emboldened() {
    let fonts = single_face("Liberation Serif", 400, fontdb::Style::Normal);
    let (plain, thin) = styled(&fonts, "HO", false, false);
    let (bold, thick) = styled(&fonts, "HO", true, false);
    assert_near(bold.width, plain.width, "width");
    let grown = plain.font_size / 64.0;
    for (thin, thick) in thin.iter().zip(&thick) {
        assert_near(thick.left(), thin.left(), "left");
        assert_near(thick.bottom(), thin.bottom(), "bottom");
        assert_near(thick.right(), thin.right() + grown, "right");
        assert_near(thick.top(), thin.top() - grown, "top");
    }
    assert_near(bold.ink_max, plain.ink_max + grown, "ink");
}

/// A TrueType font is slanted by 0x5700 / 0x10000 and a `PostScript` one by
/// 10 degrees, about the baseline.
#[test]
fn a_font_without_italic_is_slanted() {
    for (family, slant) in [
        ("Liberation Serif", 0.339_84),
        ("Noto Sans CJK JP", 0.176_33),
    ] {
        let fonts = single_face(family, 400, fontdb::Style::Normal);
        let (plain, upright) = styled(&fonts, "H", false, false);
        let (italic, slanted) = styled(&fonts, "H", false, true);
        assert_near(italic.width, plain.width, "width");
        assert_near(slanted[0].left(), upright[0].left(), "left");
        assert_near(slanted[0].top(), upright[0].top(), "top");
        let right = upright[0].right() - upright[0].top() * slant;
        assert_near(slanted[0].right(), right, family);
        assert_near(italic.ink_max, right, "ink");
    }
}

#[test]
fn a_font_with_the_style_is_left_as_it_is() {
    let bold = single_face("Liberation Serif", 700, fontdb::Style::Normal);
    assert_eq!(
        styled(&bold, "H", true, false).1,
        styled(&bold, "H", false, false).1
    );
    let italic = single_face("Liberation Serif", 400, fontdb::Style::Italic);
    assert_eq!(
        styled(&italic, "H", false, true).1,
        styled(&italic, "H", false, false).1
    );
}
