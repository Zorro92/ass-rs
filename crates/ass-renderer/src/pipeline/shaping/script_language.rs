//! The language that text is shaped in: a font can have other letter shapes
//! for it, such as those of Chinese characters in Japan. As in libass, it is
//! the one that the script's `Language` header names, or else the usual one of
//! the writing system.
//!
//! The table of languages is libass's (`script_to_language` in
//! `ass_shaper.c`) and keeps its notice:
//!
//! Copyright (C) 2011 Grigori Goronzy <greg@chown.ath.cx>
//!
//! Permission to use, copy, modify, and distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above
//! copyright notice and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
//! OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

use harfrust::{Language, Script};

/// Writing systems with a language that stands for them, by their ISO 15924
/// names. Chinese characters have none.
const USUAL_LANGUAGES: [([u8; 4], &str); 41] = [
    (*b"Arab", "ar"),
    (*b"Armn", "hy"),
    (*b"Beng", "bn"),
    (*b"Bugi", "bug"),
    (*b"Buhd", "bku"),
    (*b"Cans", "iu"),
    (*b"Cher", "chr"),
    (*b"Copt", "cop"),
    (*b"Cyrl", "ru"),
    (*b"Deva", "hi"),
    (*b"Ethi", "am"),
    (*b"Geor", "ka"),
    (*b"Grek", "el"),
    (*b"Gujr", "gu"),
    (*b"Guru", "pa"),
    (*b"Hang", "ko"),
    (*b"Hano", "hnn"),
    (*b"Hebr", "he"),
    (*b"Hira", "ja"),
    (*b"Kana", "ja"),
    (*b"Khmr", "km"),
    (*b"Knda", "kn"),
    (*b"Laoo", "lo"),
    (*b"Latn", "en"),
    (*b"Mlym", "ml"),
    (*b"Mong", "mn"),
    (*b"Mymr", "my"),
    (*b"Nkoo", "nko"),
    (*b"Orya", "or"),
    (*b"Sinh", "si"),
    (*b"Sylo", "syl"),
    (*b"Syrc", "syr"),
    (*b"Tagb", "tbw"),
    (*b"Taml", "ta"),
    (*b"Telu", "te"),
    (*b"Tglg", "tl"),
    (*b"Thaa", "dv"),
    (*b"Thai", "th"),
    (*b"Tibt", "bo"),
    (*b"Ugar", "uga"),
    (*b"Xpeo", "peo"),
];

/// The language to shape a run in `script` in, for a script file whose
/// `Language` header is `header`.
pub(super) fn run_language(header: Option<[u8; 2]>, script: Option<Script>) -> Option<Language> {
    if let Some(code) = header {
        return core::str::from_utf8(&code).ok()?.parse().ok();
    }
    let name = script?.tag().to_be_bytes();
    let at = USUAL_LANGUAGES
        .binary_search_by(|(script, _)| script.cmp(&name))
        .ok()?;
    USUAL_LANGUAGES[at].1.parse().ok()
}

/// The language that a `Language` header names: its first two letters.
pub(crate) fn language_code(header: &str) -> Option<[u8; 2]> {
    let code = header.trim_start().as_bytes().first_chunk()?;
    code.is_ascii().then_some(*code)
}

#[cfg(test)]
mod tests {
    use harfrust::Script;

    use super::super::test_font::{build_with_language_forms, Name};
    use super::super::{shape_text_with_style, ShapeStyle};
    use super::{language_code, run_language, USUAL_LANGUAGES};
    use crate::pipeline::font_set::FontSet;

    #[test]
    fn the_header_wins_over_the_writing_system() {
        let language = |header: Option<&[u8; 2]>, script| {
            run_language(header.copied(), script).map(|language| language.as_str().to_string())
        };
        assert_eq!(
            language(None, Some(Script::HIRAGANA)).as_deref(),
            Some("ja")
        );
        assert_eq!(language(None, Some(Script::THAANA)).as_deref(), Some("dv"));
        assert_eq!(language(None, Some(Script::HAN)), None);
        assert_eq!(language(None, None), None);
        assert_eq!(
            language(Some(b"ko"), Some(Script::HIRAGANA)).as_deref(),
            Some("ko")
        );
        assert_eq!(language(Some(b"ko"), None).as_deref(), Some("ko"));
    }

    #[test]
    fn the_table_is_sorted() {
        assert!(USUAL_LANGUAGES.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn a_header_counts_with_its_first_two_letters() {
        assert_eq!(language_code("  ja"), Some(*b"ja"));
        assert_eq!(language_code("zh-Hant"), Some(*b"zh"));
        assert_eq!(language_code(""), None);
        assert_eq!(language_code("é"), None);
    }

    /// The font has another shape of its one letter, glyph 2, for Japanese.
    #[test]
    fn fonts_draw_the_shapes_of_the_language() {
        let names: [Name<'_>; 2] = [(1, 0, 1, b"Forms"), (1, 0, 6, b"Forms")];
        let map = [(0x61, 1), (0x304B, 1)];
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(build_with_language_forms(&map, &names, *b"JAN "));
        let fonts = FontSet::new(fonts);
        let glyph = |text, language: Option<&[u8; 2]>| {
            let style = ShapeStyle {
                language: language.copied(),
                ..ShapeStyle::default()
            };
            let shaped = shape_text_with_style(text, "Forms", 40.0, style, &fonts).expect("shape");
            shaped.glyphs[0].glyph_id
        };
        assert_eq!(glyph("a", None), 1);
        assert_eq!(glyph("か", None), 2);
        assert_eq!(glyph("a", Some(b"ja")), 2);
        assert_eq!(glyph("か", Some(b"zh")), 1);
    }
}
