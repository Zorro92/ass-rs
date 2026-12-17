//! Bidirectional text is shaped in display order the way libass shapes it:
//! each run is resolved with a left-to-right base direction, so numbers in
//! right-to-left text keep their order and right-to-left words inside
//! left-to-right text are reversed in place.
#![cfg(feature = "software-backend")]

use ass_renderer::pipeline::font_loader::shared_system_fonts;
use ass_renderer::pipeline::shaping::shape_text;

/// The characters of `text` in the order its glyphs are drawn, left to
/// right. Glyph order does not depend on which font covers the script, so
/// this holds whatever fonts the system has.
fn display_order(text: &str) -> String {
    let shaped = shape_text(text, "Arial", 40.0, &shared_system_fonts()).expect("shape");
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
