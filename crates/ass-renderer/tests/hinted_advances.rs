//! Text is as wide as libass lays it out: with the advances its glyphs have
//! when they are hinted at a size of 256.

use ass_renderer::pipeline::font_set::FontSet;
use ass_renderer::pipeline::shaping::{shape_text, ShapedText};
use harfrust::{Buffer, Font, ShapeOptions, ShaperFont};

fn shape(text: &str, font: &str, size: f32) -> ShapedText {
    shape_text(text, font, size, &FontSet::system()).expect("shape")
}

#[test]
fn advances_are_whole_pixels_at_size_256() {
    for font in ["Arial", "Times New Roman", "Courier New"] {
        for glyph in shape("Hamburgefonstiv 0123", font, 256.0).glyphs {
            assert_eq!(glyph.x_advance.fract(), 0.0, "{font}");
        }
    }
}

#[test]
fn smaller_text_has_the_same_proportions() {
    let large = shape("Hamburgefonstiv", "Arial", 256.0);
    let small = shape("Hamburgefonstiv", "Arial", 64.0);
    for (large, small) in large.glyphs.iter().zip(&small.glyphs) {
        assert_eq!(large.x_advance, small.x_advance * 4.0);
    }
    assert_eq!(large.width, small.width * 4.0);
}

/// A mark comes after the advance of its letter, but its place on the letter
/// is the font's, however the advance is rounded.
#[test]
fn marks_stay_on_their_letter() {
    for text in ["x\u{323}", "m\u{303}"] {
        let fonts = FontSet::system();
        let shaped = shape_text(text, "Arial", 256.0, &fonts).expect("shape");
        let [letter, mark] = shaped.glyphs.as_slice() else {
            panic!("a letter and a mark");
        };
        let place = fonts
            .database()
            .with_face_data(letter.font_id, |data, index| {
                let font = Font::new(data.to_vec(), index).expect("font");
                let mut buffer = Buffer::new();
                buffer.push_str(text);
                buffer.guess_segment_properties();
                let shaper = ShaperFont::new(&font);
                harfrust::shape(&shaper, &mut buffer, ShapeOptions::new()).expect("shape");
                let [letter, mark] = buffer.glyph_positions() else {
                    panic!("a letter and a mark");
                };
                (letter.x_advance + mark.x_offset) as f32 / font.units_per_em() as f32
            });
        let expected = place.expect("font data") * letter.font_size;
        let place = mark.x_position - letter.x_position;
        assert!((place - expected).abs() < 1.0 / 64.0);
    }
}
