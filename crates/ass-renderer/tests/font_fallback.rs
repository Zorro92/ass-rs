//! Fonts are picked per character the way libass picks them: the requested
//! family, then the default family, then a system fallback font that has the
//! character. These tests use fonts commonly installed on Linux (Liberation
//! Sans, Noto Sans Hebrew, Noto Sans Arabic and a CJK font).
#![cfg(feature = "software-backend")]

use ass_renderer::pipeline::font_loader::shared_system_fonts;
use ass_renderer::pipeline::shaping::{
    find_font, find_font_for_char, shape_text, GlyphRenderer, ShapedText,
};
use fontdb::{Database, ID};

fn family(db: &Database, id: ID) -> String {
    db.face(id).expect("face").families[0].0.clone()
}

fn shape(text: &str, font: &str) -> ShapedText {
    shape_text(text, font, 40.0, &shared_system_fonts()).expect("shape")
}

/// The face of the glyph drawn for byte offset `cluster` of the text.
fn face_at(shaped: &ShapedText, cluster: u32) -> ID {
    shaped
        .glyphs
        .iter()
        .find(|glyph| glyph.cluster == cluster)
        .expect("glyph for cluster")
        .font_id
}

#[test]
fn missing_digits_come_from_the_default_family() {
    let db = shared_system_fonts();
    let shaped = shape("שלום 2024", "Noto Sans Hebrew");
    assert_eq!(family(&db, face_at(&shaped, 0)), "Noto Sans Hebrew");
    let digit = face_at(&shaped, 9);
    assert_eq!(digit, find_font(&db, "Arial", false, false).expect("Arial"));
    assert!(shaped.glyphs.iter().all(|glyph| glyph.glyph_id != 0));
}

#[test]
fn arial_resolves_to_a_metric_compatible_font() {
    let db = shared_system_fonts();
    let arial = family(&db, find_font(&db, "Arial", false, false).expect("Arial"));
    assert!(
        ["Arial", "Arimo", "Liberation Sans"].contains(&arial.as_str()),
        "{arial}"
    );
}

#[test]
fn unknown_families_use_the_default_family() {
    let db = shared_system_fonts();
    let unknown = find_font(&db, "No Such Font Name", false, false).expect("font");
    assert_eq!(
        unknown,
        find_font(&db, "Arial", false, false).expect("Arial")
    );
    let shaped = shape("The quick brown fox", "No Such Font Name");
    assert!(shaped.glyphs.iter().all(|glyph| glyph.font_id == unknown));
}

#[test]
fn the_closest_style_of_the_family_is_chosen() {
    let db = shared_system_fonts();
    let style = |bold, italic| {
        let id = find_font(&db, "Liberation Sans", bold, italic).expect("font");
        let face = db.face(id).expect("face");
        (face.weight.0, face.style)
    };
    assert_eq!(style(false, false), (400, fontdb::Style::Normal));
    assert_eq!(style(true, false), (700, fontdb::Style::Normal));
    assert_eq!(style(false, true), (400, fontdb::Style::Italic));
    assert_eq!(style(true, true), (700, fontdb::Style::Italic));
}

#[test]
fn postscript_names_select_that_face() {
    let db = shared_system_fonts();
    let id = find_font(&db, "LiberationSans-Bold", false, false).expect("font");
    assert_eq!(
        db.face(id).expect("face").post_script_name,
        "LiberationSans-Bold"
    );
}

#[test]
fn vertical_family_prefix_is_ignored() {
    let db = shared_system_fonts();
    let plain = find_font(&db, "Liberation Serif", false, false).expect("font");
    assert_eq!(
        find_font(&db, "@Liberation Serif", false, false).expect("font"),
        plain
    );
}

#[test]
fn characters_no_font_has_keep_the_requested_font() {
    let db = shared_system_fonts();
    assert_eq!(
        find_font_for_char(&db, "Liberation Sans", false, false, '\u{10FFFD}'),
        None
    );
    let shaped = shape("a\u{10FFFD}", "Liberation Sans");
    let primary = find_font(&db, "Liberation Sans", false, false).expect("font");
    assert!(shaped.glyphs.iter().all(|glyph| glyph.font_id == primary));
}

#[test]
fn arabic_in_a_latin_line_uses_a_font_with_arabic() {
    let db = shared_system_fonts();
    let text = "Hello عالم end";
    let shaped = shape(text, "Liberation Sans");
    let latin = find_font(&db, "Liberation Sans", false, false).expect("font");
    assert_eq!(face_at(&shaped, 0), latin);
    let arabic = face_at(&shaped, 6);
    assert_ne!(arabic, latin);
    assert_eq!(
        find_font_for_char(&db, "Liberation Sans", false, false, 'ع'),
        Some(arabic)
    );
    assert!(shaped.glyphs.iter().all(|glyph| glyph.glyph_id != 0));
}

#[test]
fn right_to_left_runs_place_their_faces_in_display_order() {
    let shaped = shape("עולם عالم", "Noto Sans Hebrew");
    let first = &shaped.glyphs[0];
    let last = shaped.glyphs.last().expect("glyphs");
    assert!(first.cluster >= 9, "Arabic word is drawn first (leftmost)");
    assert!(last.cluster < 8, "Hebrew word is drawn last (rightmost)");
    assert_ne!(first.font_id, last.font_id);
    assert!(shaped
        .glyphs
        .windows(2)
        .all(|w| w[0].x_position <= w[1].x_position));
}

#[test]
fn line_metrics_cover_every_face_used() {
    let latin = shape("a", "Liberation Sans");
    let cjk = shape("中", "Liberation Sans");
    let mixed = shape("a中", "Liberation Sans");
    assert!((latin.ascent - cjk.ascent).abs() > 0.1, "the faces differ");
    assert_eq!(mixed.ascent, latin.ascent.max(cjk.ascent));
    assert_eq!(mixed.descent, latin.descent.min(cjk.descent));
    assert_eq!(mixed.baseline, mixed.ascent);
    assert_eq!(mixed.height, mixed.ascent - mixed.descent);
    assert_eq!(mixed.font_size, latin.font_size);
    assert_ne!(mixed.glyphs[1].font_size, mixed.glyphs[0].font_size);
}

#[test]
fn empty_text_uses_the_requested_font_metrics() {
    let empty = shape("", "Liberation Sans");
    let latin = shape("a", "Liberation Sans");
    assert_eq!(empty.ascent, latin.ascent);
    assert_eq!(empty.height, latin.height);
    assert_eq!((empty.ink_min, empty.ink_max), (0.0, 0.0));
}

#[test]
fn fallback_glyph_outlines_come_from_their_own_face() {
    let db = shared_system_fonts();
    let shaped = shape("a中", "Liberation Sans");
    let paths = GlyphRenderer::new()
        .render_shaped_text(&shaped, &db, 0.0)
        .expect("paths");
    assert_eq!(paths.len(), 2);
    let cjk = paths[1].bounds();
    assert!(cjk.height() > 15.0 && cjk.width() > 15.0, "{cjk:?}");
    assert!(cjk.left() >= shaped.glyphs[1].x_position - 1.0);
}
