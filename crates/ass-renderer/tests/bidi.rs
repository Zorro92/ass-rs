//! Bidirectional text is shaped in display order the way libass shapes it:
//! each run is resolved with a left-to-right base direction, so numbers in
//! right-to-left text keep their order and right-to-left words inside
//! left-to-right text are reversed in place.
#![cfg(feature = "software-backend")]

use ass_renderer::pipeline::font_set::FontSet;
use ass_renderer::pipeline::shaping::{shape_text, shape_text_with_style, ShapeStyle, ShapedText};

/// The characters of `text` in the order its glyphs are drawn, left to
/// right. Glyph order does not depend on which font covers the script, so
/// this holds whatever fonts the system has.
fn display_order(text: &str) -> String {
    let shaped = shape_text(text, "Arial", 40.0, &FontSet::system()).expect("shape");
    order_of(text, &shaped)
}

fn order_of(text: &str, shaped: &ShapedText) -> String {
    let mut order = String::new();
    let mut last = None;
    for glyph in &shaped.glyphs {
        if last == Some(glyph.cluster) {
            continue;
        }
        last = Some(glyph.cluster);
        let start = glyph.cluster as usize;
        order.extend(text[start..].chars().next());
    }
    order
}

#[test]
fn left_to_right_text_is_unchanged() {
    assert_eq!(display_order("Hello 123"), "Hello 123");
}

#[test]
fn numbers_in_hebrew_keep_their_order() {
    assert_eq!(display_order("שלום 2024 עולם"), "םלוע 2024 םולש");
}

#[test]
fn numbers_in_arabic_keep_their_order() {
    let order = display_order("بالعالم 123 والرقم 45");
    assert!(order.starts_with("45 "), "{order}");
    assert!(order.contains(" 123 "), "{order}");
}

#[test]
fn hebrew_inside_latin_is_reversed_in_place() {
    assert_eq!(
        display_order("Hello שלום world 123"),
        "Hello םולש world 123"
    );
}

#[test]
fn a_line_starting_in_hebrew_still_lays_out_left_to_right() {
    assert_eq!(display_order("שלום world"), "םולש world");
}

#[test]
fn hebrew_alone_is_reversed() {
    assert_eq!(display_order("שלום עולם"), "םלוע םולש");
}

/// Arabic with vowel marks: the font positions the marks with x and y
/// offsets, which shaping must apply at the pen position and scale with the
/// font size, to the nearest 64th of a pixel.
#[test]
fn mark_offsets_are_placed_at_the_pen_and_scaled() {
    let text = "بِسْمِ اللَّهِ";
    let fonts = FontSet::system();
    let small = shape_text(text, "Noto Sans Arabic", 40.0, &fonts).expect("shape");
    let large = shape_text(text, "Noto Sans Arabic", 80.0, &fonts).expect("shape");
    let mut pen = (0.0_f32, 0.0_f32);
    for glyph in &small.glyphs {
        assert!((glyph.x_position - (pen.0 + glyph.x_offset)).abs() < 1e-3);
        assert!((glyph.y_position - (pen.1 + glyph.y_offset)).abs() < 1e-3);
        pen.0 += glyph.x_advance;
        pen.1 += glyph.y_advance;
    }
    assert!((small.width - pen.0).abs() < 1e-3);
    for (s, l) in small.glyphs.iter().zip(&large.glyphs) {
        for (a, b) in [
            (s.x_offset, l.x_offset),
            (s.y_offset, l.y_offset),
            (s.x_advance, l.x_advance),
            (s.y_advance, l.y_advance),
        ] {
            let near = (a * 2.0 - b).abs() <= 1.5 / 64.0;
            assert!(near, "{a} at 40 px, {b} at 80 px");
        }
    }
}

/// The glyphs of `text` with letter spacing.
fn spaced(text: &str) -> ShapedText {
    let style = ShapeStyle {
        spaced: true,
        ..ShapeStyle::default()
    };
    shape_text_with_style(text, "Arial", 40.0, style, &FontSet::system()).expect("shape")
}

#[test]
fn letter_spacing_keeps_the_order_of_the_text() {
    for text in ["שלום 2024", "a שלום", "مرحبا"] {
        assert_eq!(order_of(text, &spaced(text)), text);
    }
}

#[test]
fn spaced_letters_do_not_join() {
    let glyphs = |text| {
        let shaped = spaced(text).glyphs;
        shaped.iter().map(|g| g.glyph_id).collect::<Vec<_>>()
    };
    assert_eq!(glyphs("بب"), [glyphs("ب"), glyphs("ب")].concat());
    let joined = shape_text("بب", "Arial", 40.0, &FontSet::system()).expect("shape");
    let joined: Vec<u32> = joined.glyphs.iter().map(|g| g.glyph_id).collect();
    assert_ne!(glyphs("بب"), joined);
}

/// The digits of Arabic (U+0660) and Persian (U+06F0) are written left to
/// right, also where there are no letters around them.
#[test]
fn numbers_in_arabic_digits_keep_their_order() {
    for text in ["٢٠٢٤", "۲۰۲۴", "in ٢٠٢٤ (end)", "(۲۰۲۴)"] {
        assert_eq!(display_order(text), text);
    }
}

#[test]
fn a_bracket_after_an_arabic_number_is_not_mirrored() {
    let last_glyph = |text: &str| {
        let shaped = shape_text(text, "Arial", 40.0, &FontSet::system()).expect("shape");
        shaped.glyphs.last().map(|glyph| glyph.glyph_id)
    };
    assert_eq!(last_glyph("(٣)"), last_glyph("(3)"));
}
