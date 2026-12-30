//! What rustybuzz is given in place of a font's own tables where it would not
//! read them as HarfBuzz does for libass.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};

use ahash::AHashMap;
use fontdb::ID as FontId;
use rustybuzz::script;
use ttf_parser::{Face, RawFaceTables, Tag};

use super::arabic_fallback::arabic_rules;
use super::charmap::Charmap;

/// The features that draw Arabic letters in the forms they take in a word. A
/// font with any of them has rules of its own.
const JOINING: [Tag; 4] = [
    Tag::from_bytes(b"isol"),
    Tag::from_bytes(b"fina"),
    Tag::from_bytes(b"medi"),
    Tag::from_bytes(b"init"),
];

/// The tables made for one face.
#[derive(Default)]
pub(super) struct ShapingTables {
    /// A Unicode character map, if the face has one that rustybuzz can't read.
    characters: Option<Vec<u8>>,
    /// Rules for Arabic text, if the face has none.
    arabic: Option<Vec<u8>>,
}

/// The faces that rustybuzz shapes text with.
pub(super) struct Shapers<'a> {
    any: rustybuzz::Face<'a>,
    arabic: Option<rustybuzz::Face<'a>>,
}

impl ShapingTables {
    fn of(face: &Face<'_>) -> Self {
        let charmap = Charmap::of(face);
        let glyph = |ch| Some(charmap.glyph(face, ch)?.0).filter(|glyph| *glyph != 0);
        let arabic = || arabic_rules(|code| glyph(char::from_u32(code.into())?));
        Self {
            characters: charmap.is_legacy().then(|| character_map(glyph)),
            arabic: (!has_arabic_rules(face)).then(arabic).flatten(),
        }
    }

    /// `face`, whose tables these are, for shaping. `styled` puts a copy of it
    /// in the style it has.
    pub(super) fn shapers<'a>(
        &'a self,
        face: &Face<'a>,
        styled: impl Fn(&mut Face<'a>),
    ) -> Shapers<'a> {
        let characters = self.characters.as_deref();
        let with = |rules: Option<&'a [u8]>| {
            let mut face = with_tables(face, characters, rules)?;
            styled(&mut face);
            Some(rustybuzz::Face::from_face(face))
        };
        Shapers {
            arabic: self.arabic.as_deref().and_then(|rules| with(Some(rules))),
            any: characters
                .and_then(|_| with(None))
                .unwrap_or_else(|| rustybuzz::Face::from_face(face.clone())),
        }
    }
}

impl<'a> Shapers<'a> {
    /// The face to shape text of `script` with.
    pub(super) fn of(&self, script: Option<rustybuzz::Script>) -> &rustybuzz::Face<'a> {
        let arabic = self.arabic.as_ref();
        arabic
            .filter(|_| script == Some(script::ARABIC))
            .unwrap_or(&self.any)
    }
}

/// Whether `face` has rules for joining Arabic letters, or has its rules in the
/// format of Apple, which HarfBuzz doesn't add any to.
fn has_arabic_rules(face: &Face<'_>) -> bool {
    let tables = face.tables();
    let Some(rules) = tables.gsub else {
        return tables.morx.is_some();
    };
    let scripts = [b"arab", b"DFLT", b"dflt", b"latn"];
    let mut scripts = scripts.iter().map(|tag| Tag::from_bytes(tag));
    let script = scripts.find_map(|tag| rules.scripts.find(tag));
    let has_joining = script.is_some_and(|script| {
        let languages = script.languages.into_iter().chain(script.default_language);
        languages
            .flat_map(|language| language.feature_indices)
            .filter_map(|index| rules.features.get(index))
            .any(|feature| JOINING.contains(&feature.tag))
    });
    has_joining || tables.morx.is_some()
}

/// `face` with these tables in place of its own, in its default style.
fn with_tables<'a>(
    face: &Face<'a>,
    characters: Option<&'a [u8]>,
    rules: Option<&'a [u8]>,
) -> Option<Face<'a>> {
    let table = |tag| face.raw_face().table(Tag::from_bytes(tag));
    let tables = RawFaceTables {
        head: table(b"head")?,
        hhea: table(b"hhea")?,
        maxp: table(b"maxp")?,
        cbdt: table(b"CBDT"),
        cblc: table(b"CBLC"),
        cff: table(b"CFF "),
        cmap: characters.or_else(|| table(b"cmap")),
        colr: table(b"COLR"),
        cpal: table(b"CPAL"),
        glyf: table(b"glyf"),
        hmtx: table(b"hmtx"),
        kern: table(b"kern"),
        loca: table(b"loca"),
        sbix: table(b"sbix"),
        vhea: table(b"vhea"),
        vmtx: table(b"vmtx"),
        vorg: table(b"VORG"),
        gdef: table(b"GDEF"),
        gpos: table(b"GPOS"),
        gsub: rules.or_else(|| table(b"GSUB")),
        ankr: table(b"ankr"),
        feat: table(b"feat"),
        kerx: table(b"kerx"),
        morx: table(b"morx"),
        trak: table(b"trak"),
        avar: table(b"avar"),
        cff2: table(b"CFF2"),
        fvar: table(b"fvar"),
        gvar: table(b"gvar"),
        hvar: table(b"HVAR"),
        mvar: table(b"MVAR"),
        vvar: table(b"VVAR"),
        ..RawFaceTables::default()
    };
    Face::from_raw_tables(tables).ok()
}

/// A `cmap` table that leads from Unicode characters to what `glyph` says.
fn character_map(glyph: impl Fn(char) -> Option<u16>) -> Vec<u8> {
    let mut groups: Vec<[u32; 3]> = Vec::new();
    for ch in '\0'..='\u{FFFF}' {
        let Some(glyph) = glyph(ch).map(u32::from) else {
            continue;
        };
        let code = u32::from(ch);
        match groups.last_mut() {
            Some([first, last, start]) if *last + 1 == code && *start + code - *first == glyph => {
                *last = code;
            }
            _ => groups.push([code, code, glyph]),
        }
    }
    let count = groups.len() as u32;
    let header = [1, 0x0003_000A, 12, 0x000C_0000, 16 + 12 * count, 0, count];
    let words = header.iter().chain(groups.as_flattened());
    words.flat_map(|word| word.to_be_bytes()).collect()
}

/// The tables made for the faces of a font set so far.
#[derive(Default)]
pub(crate) struct MadeTables(Mutex<AHashMap<FontId, Arc<ShapingTables>>>);

impl MadeTables {
    /// The tables for `face`, which has this `id`.
    pub(super) fn of(&self, id: FontId, face: &Face<'_>) -> Arc<ShapingTables> {
        let mut made = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let tables = made.entry(id);
        Arc::clone(tables.or_insert_with(|| Arc::new(ShapingTables::of(face))))
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build_with_boxes, build_with_charset, build_with_forms};
    use super::ShapingTables;
    use rustybuzz::{script, Direction, UnicodeBuffer};
    use ttf_parser::Face;

    /// The glyphs of Arabic `text` in display order: their ids, their clusters
    /// and their offsets.
    fn shaped(font: &[u8], text: &str) -> Vec<(u32, u32, [i32; 2])> {
        let face = Face::parse(font, 0).expect("font");
        let made = ShapingTables::of(&face);
        let shapers = made.shapers(&face, |_| ());
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.set_direction(Direction::RightToLeft);
        buffer.set_script(script::ARABIC);
        let glyphs = rustybuzz::shape(shapers.of(Some(script::ARABIC)), &[], buffer);
        let infos = glyphs.glyph_infos().iter();
        infos
            .zip(glyphs.glyph_positions())
            .map(|(info, at)| (info.glyph_id, info.cluster, [at.x_offset, at.y_offset]))
            .collect()
    }

    fn ids(font: &[u8], text: &str) -> Vec<u32> {
        shaped(font, text).iter().map(|(id, ..)| *id).collect()
    }

    /// A font with a glyph for each of `characters`, counted from 1.
    fn unicode(characters: &[u16]) -> Vec<u8> {
        let map: Vec<_> = characters.iter().copied().zip(1..).collect();
        build_with_charset(map.len() as u16 + 1, &[(3, 1, &map)], &[], None)
    }

    #[test]
    fn letters_take_the_forms_that_the_font_has() {
        let font = unicode(&[0x628, 0xFE8F, 0xFE90, 0xFE91, 0xFE92, 0x62F, 0xFEAA]);
        assert_eq!(ids(&font, "ب"), [2]);
        assert_eq!(ids(&font, "ببب"), [3, 5, 4]);
        assert_eq!(ids(&font, "بد"), [7, 4]);
        assert_eq!(ids(&font, "دب"), [2, 6]);
        assert_eq!(ids(&font, "ب\u{200C}ب"), [2, 2]);
    }

    #[test]
    fn letters_and_marks_form_ligatures() {
        let font = unicode(&[
            0x644, 0x627, 0xFEDF, 0xFEE0, 0xFE8E, 0xFEFB, 0xFEFC, 0x645, 0xFEE4, 0x62D, 0xFEA4,
            0xFD88, 0xFCCC, 0x64E, 0x651, 0xFC60,
        ]);
        assert_eq!(ids(&font, "لا"), [6]);
        assert_eq!(ids(&font, "للا"), [7, 3]);
        assert_eq!(ids(&font, "لمحل"), [1, 12]);
        assert_eq!(ids(&font, "لمم"), [8, 13]);
        assert_eq!(ids(&font, "لَّ"), [16, 1]);
        assert_eq!(ids(&font, "لَاّ"), [15, 14, 6]);
    }

    /// Lam at the start of a word and inside it share a glyph in the fonts for
    /// Simplified Arabic. HarfBuzz then finds the ligatures of one of the two
    /// for both.
    #[test]
    fn letters_that_share_a_glyph_share_the_rules_that_are_found() {
        let forms = [(0xF17C, 1), (0xF17B, 2), (0xF141, 3), (0xF142, 4)];
        let ligatures = [(0xF1BD, 5), (0xF1BC, 6)];
        let map = [&forms[..], &ligatures].concat();
        let font = build_with_charset(7, &[(3, 0, &map)], &[], Some(178));
        assert_eq!(ids(&font, "لا"), [5]);
        assert_eq!(ids(&font, "للا"), [5, 2]);
    }

    #[test]
    fn marks_go_over_their_letter_of_a_ligature() {
        let characters = [0x644, 0x627, 0xFEDF, 0xFE8E, 0xFEFB, 0x64E];
        let map: Vec<_> = characters.into_iter().zip(1..).collect();
        let mut boxes = [[0, 0, 400, 400]; 7];
        boxes[6] = [0, 0, 100, 50];
        let font = build_with_boxes(7, &[(3, 1, &map)], &[], None, &boxes);
        let x = |text| {
            let glyphs = shaped(&font, text);
            assert_eq!(glyphs.last().map(|glyph| glyph.0), Some(5));
            glyphs[0].2[0]
        };
        assert_eq!([x("لَا"), x("لاَ")], [400, 100]);
    }

    #[test]
    fn a_font_with_its_own_rules_keeps_them() {
        let map = [(0x628, 1), (0xFE8F, 2), (0xFE91, 2)];
        let font = build_with_forms(&map, &[], &[(*b"init", 1, 3), (*b"fina", 1, 3)]);
        assert_eq!(ids(&font, "ب"), [1]);
        let font = build_with_forms(&map, &[], &[(*b"smcp", 1, 3)]);
        assert_eq!(ids(&font, "ب"), [2]);
    }

    #[test]
    fn legacy_maps_are_read_through_the_charset() {
        let map = [
            (0xF14A, 1),
            (0xF149, 2),
            (0xF151, 3),
            (0xF150, 4),
            (0xF1C4, 5),
            (0x41, 6),
        ];
        let font = build_with_charset(7, &[(3, 0, &map)], &[], Some(178));
        assert_eq!(ids(&font, "بَج"), [4, 5, 2]);
        assert_eq!(ids(&font, "Aد"), [0, 6]);
        let font = build_with_charset(7, &[(3, 0, &map[2..])], &[], Some(178));
        assert_eq!(ids(&font, "بج"), [4, 0]);
    }

    #[test]
    fn right_to_left_text_mirrors_brackets_the_font_has() {
        let map = [(0x28, 1), (0x29, 2), (0x5B, 3)];
        let font = build_with_charset(4, &[(3, 2, &map)], &[], None);
        assert_eq!(ids(&font, "([«)"), [1, 0, 3, 2]);
    }
}
