//! Text is drawn with the fonts a script brings and those the caller gives,
//! and not only with the installed ones.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::pipeline::font_loader::shared_system_fonts;
use ass_renderer::renderer::{RenderContext, Renderer};

const SIZE: (u32, u32) = (640, 360);
const TEXTS: [&str; 2] = ["Willow", "{\\blur2}Willow"];

/// The file of an installed font, with `from` in its names replaced by `to`.
fn renamed_font(family: &str, from: &str, to: &str) -> Vec<u8> {
    renamed_face(family, fontdb::Weight::NORMAL, from, to)
}

fn renamed_face(family: &str, weight: fontdb::Weight, from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len(), "the file's layout must not change");
    let fonts = shared_system_fonts();
    let query = fontdb::Query {
        families: &[fontdb::Family::Name(family)],
        weight,
        ..fontdb::Query::default()
    };
    let id = fonts.query(&query).expect("the font is installed");
    let mut file = fonts
        .with_face_data(id, |data, _| data.to_vec())
        .expect("font file");
    let utf16 = |name: &str| name.bytes().flat_map(|b| [0, b]).collect::<Vec<_>>();
    for (from, to) in [
        (from.as_bytes().to_vec(), to.as_bytes().to_vec()),
        (utf16(from), utf16(to)),
    ] {
        for start in 0..file.len() - from.len() {
            if file[start..].starts_with(&from) {
                file[start..start + from.len()].copy_from_slice(&to);
            }
        }
    }
    file
}

/// `data` as a `[Fonts]` section holds it, in lines of 80 characters.
fn encode(data: &[u8]) -> String {
    let mut encoded = String::new();
    for group in data.chunks(3) {
        let mut bytes = [0; 3];
        bytes[..group.len()].copy_from_slice(group);
        let bits = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for i in 0..=group.len() {
            let value = u8::try_from(bits >> (18 - 6 * i) & 63).expect("6 bits");
            encoded.push(char::from(value + 33));
            if encoded.len() % 81 == 80 {
                encoded.push('\n');
            }
        }
    }
    encoded
}

fn script(family: &str, text: &str, font: Option<&[u8]>) -> String {
    let fonts = font.map_or_else(String::new, |file| {
        format!("[Fonts]\nfontname: font.ttf\n{}\n\n", encode(file))
    });
    format!("[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,{family},64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,2,5,10,10,10,1\n\n{fonts}[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n")
}

fn renderer(context: RenderContext) -> Renderer {
    Renderer::new(BackendType::Software, context).expect("renderer")
}

fn render(renderer: &mut Renderer, script: &str) -> Vec<u8> {
    let script = Script::parse(script).expect("parse");
    let frame = renderer.render_frame(&script, 100).expect("render");
    frame.data().to_vec()
}

/// `text` in an installed font.
fn drawn_in(family: &str, text: &str) -> Vec<u8> {
    let mut renderer = renderer(RenderContext::new(SIZE.0, SIZE.1));
    render(&mut renderer, &script(family, text, None))
}

#[test]
fn a_script_is_drawn_with_its_fonts() {
    let font = renamed_font("Liberation Mono", "Liberation", "Embedded00");
    let mut renderer = renderer(RenderContext::new(SIZE.0, SIZE.1));
    for text in TEXTS {
        let drawn = render(&mut renderer, &script("Embedded00 Mono", text, Some(&font)));
        assert!(drawn == drawn_in("Liberation Mono", text), "{text}");
    }
}

#[test]
fn an_embedded_font_wins_over_an_installed_one_of_its_name() {
    let font = renamed_font("Liberation Mono", "Mono", "Sans");
    let mut renderer = renderer(RenderContext::new(SIZE.0, SIZE.1));
    for text in TEXTS {
        let drawn = render(&mut renderer, &script("Liberation Sans", text, Some(&font)));
        assert!(drawn == drawn_in("Liberation Mono", text), "{text}");
        let plain = render(&mut renderer, &script("Liberation Sans", text, None));
        assert!(plain == drawn_in("Liberation Sans", text), "{text}");
    }
}

/// Scripts whose fonts have the same name and size, one after the other.
#[test]
fn a_font_does_not_stay_for_the_next_script() {
    let mut mono = renamed_font("Liberation Mono", "Liberation Mono", "Embedded Family");
    let mut sans = renamed_font("Liberation Sans", "Liberation Sans", "Embedded Family");
    let len = mono.len().max(sans.len());
    mono.resize(len, 0);
    sans.resize(len, 0);
    let mut renderer = renderer(RenderContext::new(SIZE.0, SIZE.1));
    for text in TEXTS {
        for (font, family) in [
            (&mono, "Liberation Mono"),
            (&sans, "Liberation Sans"),
            (&mono, "Liberation Mono"),
        ] {
            let drawn = render(&mut renderer, &script("Embedded Family", text, Some(font)));
            assert!(drawn == drawn_in(family, text), "{text} in {family}");
        }
    }
}

#[test]
fn the_fonts_of_the_context_are_used() {
    let mut fonts = fontdb::Database::new();
    fonts.load_font_data(renamed_font("Liberation Mono", "Liberation", "Embedded00"));
    let context = RenderContext::with_font_database(SIZE.0, SIZE.1, fonts);
    let mut renderer = renderer(context);
    for text in TEXTS {
        let drawn = render(&mut renderer, &script("Embedded00 Mono", text, None));
        assert!(drawn == drawn_in("Liberation Mono", text), "{text}");
    }
}

#[test]
fn a_font_added_between_frames_is_used() {
    let mut renderer = renderer(RenderContext::new(SIZE.0, SIZE.1));
    for text in TEXTS {
        renderer.set_context(RenderContext::new(SIZE.0, SIZE.1));
        let script = script("Embedded00 Mono", text, None);
        let before = render(&mut renderer, &script);
        let font = renamed_font("Liberation Mono", "Liberation", "Embedded00");
        renderer
            .context_mut()
            .font_database_mut()
            .load_font_data(font);
        let after = render(&mut renderer, &script);
        assert!(after != before, "{text}");
        assert!(after == drawn_in("Liberation Mono", text), "{text}");
    }
}

#[test]
fn an_added_font_wins_over_an_installed_one_of_its_name() {
    let font = renamed_font("Liberation Mono", "Mono", "Sans");
    let mut context = RenderContext::new(SIZE.0, SIZE.1);
    context.add_fonts([b"not a font".to_vec(), font]);
    let mut renderer = renderer(context);
    for text in TEXTS {
        let drawn = render(&mut renderer, &script("Liberation Sans", text, None));
        assert!(drawn == drawn_in("Liberation Mono", text), "{text}");
    }
}

#[test]
fn a_font_is_found_by_its_full_name() {
    let bold = renamed_face(
        "Liberation Mono",
        fontdb::Weight::BOLD,
        "Liberation",
        "Embedded00",
    );
    let mut renderer = renderer(RenderContext::new(SIZE.0, SIZE.1));
    let expected = drawn_in("Liberation Mono", "{\\b1}Willow");
    for (family, font) in [
        ("Embedded00 Mono Bold", Some(&bold[..])),
        ("Liberation Mono Bold", None),
    ] {
        let drawn = render(&mut renderer, &script(family, "Willow", font));
        assert!(drawn == expected, "{family}");
    }
}

/// libass uses the PostScript names of `PostScript` outlines only.
#[test]
fn a_truetype_font_is_not_found_by_its_postscript_name() {
    let mut renderer = renderer(RenderContext::new(SIZE.0, SIZE.1));
    let drawn = render(&mut renderer, &script("LiberationMono", "Willow", None));
    assert!(drawn == drawn_in("Arial", "Willow"));
}
