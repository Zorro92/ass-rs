//! Contexts that share their fonts read a font file only once.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::pipeline::font_loader::shared_system_fonts;
use ass_renderer::renderer::{RenderContext, Renderer};

const SCRIPT: &str = "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\n\
    Format: Name, Fontname, Fontsize, PrimaryColour\nStyle: Default,Liberation Mono,40,&H00FFFFFF\n\n\
    [Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:00.00,0:00:05.00,Default,Willow\n";

/// A list of one font, whose file is in the folder for temporary files.
fn listed_font(name: &str) -> (fontdb::Database, std::path::PathBuf) {
    let fonts = shared_system_fonts();
    let query = fontdb::Query {
        families: &[fontdb::Family::Name("Liberation Mono")],
        ..fontdb::Query::default()
    };
    let id = fonts.query(&query).expect("the font is installed");
    let file = fonts.with_face_data(id, |data, _| data.to_vec());
    let path = std::env::temp_dir().join(format!("{name}-{}.ttf", std::process::id()));
    std::fs::write(&path, file.expect("font file")).expect("write");
    let mut listed = fontdb::Database::new();
    listed.load_font_file(&path).expect("font");
    (listed, path)
}

/// The size of a frame of the script, and whether it shows anything.
fn drawn(context: RenderContext) -> Option<(usize, bool)> {
    let script = Script::parse(SCRIPT).expect("script");
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 100).ok()?;
    let is_shown = frame.data().iter().any(|value| *value != 0);
    Some((frame.data().len(), is_shown))
}

#[test]
fn a_context_of_another_size_shares_the_fonts() {
    let (listed, path) = listed_font("ass-shared-fonts");
    let mut first = RenderContext::with_font_database(640, 360, listed.clone());
    first.set_storage_resolution(1920, 1080);
    assert_eq!(drawn(first.clone()), Some((640 * 360 * 4, true)));
    std::fs::remove_file(&path).expect("remove");

    let other = RenderContext::with_fonts_of(&first, 320, 180);
    assert_eq!((other.width(), other.height()), (320, 180));
    assert_eq!((other.storage_res_x(), other.storage_res_y()), (0, 0));
    assert_eq!(drawn(other), Some((320 * 180 * 4, true)));

    let own = RenderContext::with_font_database(320, 180, listed);
    assert_ne!(drawn(own), Some((320 * 180 * 4, true)));
}
