//! The faces that draw what the font of a text lacks. libass adds them to the
//! font as text needs them, and tries those it has before it looks for more.
//! So brackets are drawn with the font that the letters before them needed,
//! even if they were in an earlier line.

use std::sync::{Mutex, PoisonError};

use ahash::AHashMap;
use fontdb::ID as FontId;

/// How many faces a font can get, besides its own.
const MAX_ADDED: usize = 9;

/// What a font is asked for by: its family, weight and slant.
type Font = (String, u16, bool);

/// The faces that were added to the fonts of a set so far.
#[derive(Default)]
pub(crate) struct AddedFaces(Mutex<AHashMap<Font, Vec<FontId>>>);

impl AddedFaces {
    /// The face that draws a character that `font` lacks: the first one added
    /// to it that `has` the character, or the one that a `search` finds. `None`
    /// when there is no such face, or no room for another one.
    pub(super) fn face(
        &self,
        font: Font,
        has: impl Fn(FontId) -> bool,
        search: impl FnOnce() -> Option<FontId>,
    ) -> Option<FontId> {
        let mut fonts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let added = fonts.entry(font).or_default();
        let kept = added.iter().copied().find(|&face| has(face));
        if kept.is_some() || added.len() >= MAX_ADDED {
            return kept;
        }
        let face = search()?;
        if !added.contains(&face) {
            added.push(face);
        }
        Some(face)
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_font::build_with_boxes;
    use super::super::{shape_text, shape_text_with_style, ShapeStyle};
    use super::{AddedFaces, MAX_ADDED};
    use crate::backends::BackendType;
    use crate::pipeline::font_set::FontSet;
    use crate::pipeline::platform_fonts::PlatformFonts;
    use crate::renderer::{RenderContext, Renderer};
    use ass_core::parser::Script;

    /// Picks the font called like the character.
    struct Platform;

    impl PlatformFonts for Platform {
        fn substitutes(&self, family: &str) -> Vec<String> {
            vec![family.into()]
        }

        fn fallback(&self, _: &str, ch: Option<char>) -> Option<String> {
            ch.map(String::from)
        }
    }

    /// The fonts `Main` with an x, `A` with an A and a B, and `B` with a B.
    fn fonts() -> FontSet {
        let mut database = fontdb::Database::new();
        for (family, characters) in [("Main", "x"), ("A", "AB"), ("B", "B")] {
            let wide: Vec<u8> = family.bytes().flat_map(|byte| [0, byte]).collect();
            let names = [(3, 1, 1, &wide[..]), (1, 0, 6, family.as_bytes())];
            let map: Vec<_> = characters.bytes().map(|ch| (ch.into(), 1)).collect();
            let boxes = [[0; 4], [0, 0, 100, 100]];
            database.load_font_data(build_with_boxes(2, &[(3, 1, &map)], &names, None, &boxes));
        }
        FontSet::new(database).with_platform(Platform)
    }

    /// The names of the fonts that `text` in `Main` is drawn with.
    fn drawn_with(fonts: &FontSet, text: &str, style: ShapeStyle) -> Vec<String> {
        let shaped = shape_text_with_style(text, "Main", 40.0, style, fonts).expect("shape");
        let name = |id| {
            fonts
                .database()
                .face(id)
                .map(|face| face.families[0].0.clone())
        };
        let ids = shaped.glyphs.iter().map(|glyph| glyph.font_id);
        ids.filter_map(name).collect()
    }

    #[test]
    fn faces_added_by_earlier_text_are_tried_first() {
        let regular = ShapeStyle::default();
        let fonts = fonts();
        assert_eq!(drawn_with(&fonts, "xBA", regular), ["Main", "B", "A"]);
        assert_eq!(drawn_with(&fonts, "AB", regular), ["A", "B"]);
        let bold = ShapeStyle {
            weight: 700,
            ..regular
        };
        assert_eq!(drawn_with(&fonts, "AB", bold), ["A", "A"]);
        assert_eq!(drawn_with(&fonts, "B", bold), ["A"]);
        assert_eq!(drawn_with(&fonts, "B", regular), ["B"]);
    }

    /// A renderer starts without the faces that another one added.
    #[test]
    fn other_sets_of_the_same_fonts_have_their_own() {
        let first = fonts();
        assert_eq!(drawn_with(&first, "AB", ShapeStyle::default()), ["A", "A"]);
        let second = first.with_platform(Platform);
        assert_eq!(drawn_with(&second, "B", ShapeStyle::default()), ["B"]);
        let [first, second] = [FontSet::system(), FontSet::system()];
        assert!(!std::ptr::eq(first.added(), second.added()));
    }

    /// Whether a B was looked for before an A in a frame with these events, each
    /// given as its layer and text.
    fn is_b_first(events: &[(i32, &str)]) -> bool {
        let line = |(layer, text): &(i32, &str)| {
            format!("Dialogue: {layer},0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n")
        };
        let events: String = events.iter().map(line).collect();
        let source = format!(
            "[V4+ Styles]\nFormat: Name, Fontname, Fontsize\nStyle: Default,Main,40\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{events}"
        );
        let script = Script::parse(&source).expect("parse");
        let fonts = fonts();
        let mut context = RenderContext::new(320, 180);
        context.set_fonts(fonts.clone());
        let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
        renderer.render_frame(&script, 100).expect("render");
        let is_italic = source.contains("i1");
        let style = ShapeStyle {
            italic: is_italic,
            ..ShapeStyle::default()
        };
        drawn_with(&fonts, "B", style) == ["B"]
    }

    #[test]
    fn faces_are_added_in_the_order_of_the_script() {
        assert!(is_b_first(&[(0, "BA")]));
        assert!(!is_b_first(&[(0, "AB")]));
        assert!(is_b_first(&[(1, "B"), (0, "A")]), "layers");
        assert!(is_b_first(&[(0, r"{\i1}B{\u1}A{\i0}x")]), "italics");
        let from_the_right = "{\\q2\\fe-1}\u{5D0}B\u{5D0}A";
        assert!(is_b_first(&[(0, from_the_right)]), "directions");
    }

    #[test]
    fn a_font_gets_so_many_faces() {
        let system = FontSet::system();
        let shaped = shape_text("a", "Arial", 40.0, &system).expect("shape");
        let id = shaped.glyphs[0].font_id;
        let mut database = fontdb::Database::new();
        let info = system.database().face(id).expect("face");
        for _ in 0..=MAX_ADDED {
            database.push_face_info(info.clone());
        }
        let faces = AddedFaces::default();
        let font = || ("Main".to_string(), 400, false);
        let ids: Vec<_> = database.faces().map(|face| face.id).collect();
        for &face in &ids[..MAX_ADDED] {
            assert_eq!(faces.face(font(), |_| false, || Some(face)), Some(face));
        }
        let last = ids[MAX_ADDED];
        assert_eq!(faces.face(font(), |_| false, || Some(last)), None);
        let kept = faces.face(font(), |face| face == ids[4], || None);
        assert_eq!(kept, Some(ids[4]));
    }
}
