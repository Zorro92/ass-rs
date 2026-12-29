//! Fonts and graphics embedded in a script, in the encoding ASS files use:
//! three bytes as four characters from `!` to `` ` ``, without the line
//! lengths of real uuencoding.

use ass_core::parser::{Script, Section};

/// `data` as an ASS file holds it, in lines of 80 characters.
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

fn decode(section: &str) -> Vec<(String, Option<Vec<u8>>)> {
    let source = format!("[Script Info]\nTitle: t\n\n{section}\n[Events]\n");
    let script = Script::parse(&source).expect("parse");
    script
        .sections()
        .iter()
        .flat_map(|section| match section {
            Section::Fonts(fonts) => fonts
                .iter()
                .map(|font| (font.filename.to_string(), font.decode_data().ok()))
                .collect(),
            Section::Graphics(graphics) => graphics
                .iter()
                .map(|graphic| (graphic.filename.to_string(), graphic.decode_data().ok()))
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn font(name: &str, data: &[u8]) -> (String, Option<Vec<u8>>) {
    (name.to_string(), Some(data.to_vec()))
}

#[test]
fn a_known_font_header_is_decoded() {
    let found = decode("[Fonts]\nfontname: a.ttf\n!!%!!!!0!)!!!Q\"Q\n");
    let header = [0, 1, 0, 0, 0, 15, 0, 128, 0, 3, 0, 112];
    assert_eq!(found, [font("a.ttf", &header)]);
}

#[test]
fn any_length_is_decoded() {
    for len in 1..200_u8 {
        let data: Vec<u8> = (0..len).map(|i| i.wrapping_mul(37)).collect();
        let section = format!("[Fonts]\nfontname: a.ttf\n{}\n", encode(&data));
        assert_eq!(decode(&section), [font("a.ttf", &data)], "{len} bytes");
    }
}

#[test]
fn groups_run_on_from_line_to_line() {
    assert_eq!(
        decode("[Fonts]\nfontname: a.ttf\n1W\n&U1\nW&U\n"),
        [font("a.ttf", b"CatCat")]
    );
}

#[test]
fn a_lone_last_character_is_an_error() {
    assert_eq!(
        decode("[Fonts]\nfontname: a.ttf\n1W&U1\n"),
        [("a.ttf".to_string(), None)]
    );
}

#[test]
fn graphics_are_decoded_too() {
    assert_eq!(
        decode("[Graphics]\nfilename: a.bmp\n1W&U\n"),
        [font("a.bmp", b"Cat")]
    );
}

/// Data lines may start with any character of the encoding, also with those
/// that start a comment or a section elsewhere.
#[test]
fn lines_that_look_like_comments_or_sections_are_data() {
    for first in ['!', '#', ';', '[', ']', '\\', '`'] {
        for line in [
            format!("{first}W&U"),
            format!("{first}!!!"),
            format!("{first}:!!"),
        ] {
            let rest = "1W&U";
            let section = format!("[Fonts]\nfontname: a.ttf\n{rest}\n{line}\n{rest}\n");
            let found = decode(&section);
            let data = found[0].1.as_ref().expect("decoded");
            assert_eq!((found.len(), data.len()), (1, 9), "{line}");
            assert_eq!((&data[..3], &data[6..]), (&b"Cat"[..], &b"Cat"[..]));
        }
    }
}

#[test]
fn a_font_ends_where_the_next_one_starts() {
    let found = decode("[Fonts]\nfontname: a.ttf\n1W&U\nfontname: b.ttf\n1W&U1W&U\n");
    assert_eq!(found, [font("a.ttf", b"Cat"), font("b.ttf", b"CatCat")]);
}

#[test]
fn data_ends_at_the_next_section() {
    let found = decode("[Fonts]\nfontname: a.ttf\n1W&U\n[Graphics]\nfilename: b.bmp\n1W&U\n");
    assert_eq!(found, [font("a.ttf", b"Cat"), font("b.bmp", b"Cat")]);
}
