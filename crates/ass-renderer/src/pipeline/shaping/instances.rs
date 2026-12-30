//! The named styles inside variable fonts, such as the bold one of a font file
//! that holds every weight.
//!
//! As with fontconfig and `FreeType`, a named style is a face of its own. Its
//! index has the number of the style, counted from 1, in the upper 16 bits.
//! Installed fonts are listed with their styles; of a font that comes with a
//! script libass uses only the default style.

#[cfg(feature = "nostd")]
use alloc::{format, string::String, vec::Vec};

use fontdb::{Database as FontDatabase, FaceInfo, Weight};
use ttf_parser::{Face, Language, Tag};

const WEIGHT_AXIS: Tag = Tag::from_bytes(b"wght");

/// The start of the `PostScript` names of a variable font's styles.
const POST_SCRIPT_PREFIX: u16 = 25;

/// A named style of a variable font.
struct Instance {
    /// Its number, counted from 1.
    number: u16,
    /// The id of its name.
    name_id: u16,
    /// Where it is on the axes of the font.
    place: Vec<(Tag, f32)>,
}

/// Parse the face `index` of a font file, in its named style if the index has
/// one.
pub(super) fn parse_face(data: &[u8], index: u32) -> Option<Face<'_>> {
    let mut face = Face::parse(data, index & 0xFFFF).ok()?;
    if is_instance(index) {
        let place = instance_of(&face, index)?.place;
        set_place(&mut face, &place)?;
    }
    Some(face)
}

/// Put `made`, which has the axes of `face`, in the named style `index` of
/// that, if it is one.
pub(super) fn set_instance(made: &mut Face<'_>, face: &Face<'_>, index: u32) {
    if let Some(style) = instance_of(face, index) {
        set_place(made, &style.place);
    }
}

fn set_place(face: &mut Face<'_>, place: &[(Tag, f32)]) -> Option<()> {
    for (axis, value) in place {
        face.set_variation(*axis, *value)?;
    }
    Some(())
}

/// Whether `index` stands for a named style of a variable font.
pub(super) const fn is_instance(index: u32) -> bool {
    index >> 16 != 0
}

/// The name that the named style `index` of `face` has as a font of its own:
/// the family and the style.
pub(super) fn full_name(face: &Face<'_>, index: u32, family: &str) -> Option<String> {
    let style = name(face, instance_of(face, index)?.name_id)?;
    Some(format!("{family} {style}"))
}

/// List the named styles of the variable fonts in `database` as faces.
pub(crate) fn add_instances(database: &mut FontDatabase) {
    let mut found = Vec::new();
    for info in database.faces() {
        let styles = database.with_face_data(info.id, |data, index| {
            let face = Face::parse(data, index).ok()?;
            let is_default = |style: &Instance| {
                let axes = face.variation_axes().into_iter();
                axes.zip(&style.place)
                    .all(|(axis, (_, value))| axis.def_value == *value)
            };
            let styles = instances(&face);
            let others = styles.iter().filter(|style| !is_default(style));
            let infos = others.map(|style| style_info(info, &face, style));
            Some(infos.collect::<Vec<_>>())
        });
        found.extend(styles.flatten().unwrap_or_default());
    }
    for info in found {
        database.push_face_info(info);
    }
}

/// `info`, which is about the default style of `face`, for another `style`.
fn style_info(info: &FaceInfo, face: &Face<'_>, style: &Instance) -> FaceInfo {
    let mut info = info.clone();
    info.index |= u32::from(style.number) << 16;
    let weight = style.place.iter().find(|(axis, _)| *axis == WEIGHT_AXIS);
    if let Some((_, weight)) = weight {
        info.weight = Weight(weight.round() as u16);
    }
    let prefix = name(face, POST_SCRIPT_PREFIX).or_else(|| {
        let family = &info.families.first()?.0;
        Some(family.replace(' ', ""))
    });
    if let (Some(prefix), Some(name)) = (prefix, name(face, style.name_id)) {
        info.post_script_name = format!("{prefix}-{}", name.replace(' ', ""));
    }
    info
}

/// The named style that `index` stands for.
fn instance_of(face: &Face<'_>, index: u32) -> Option<Instance> {
    let number = index >> 16;
    instances(face)
        .into_iter()
        .find(|instance| u32::from(instance.number) == number)
}

/// The named styles of `face`, from its `fvar` table.
fn instances(face: &Face<'_>) -> Vec<Instance> {
    let table = face.raw_face().table(Tag::from_bytes(b"fvar"));
    table
        .and_then(|table| read_instances(table, face))
        .unwrap_or_default()
}

/// The records behind the axes in an `fvar` table: the id of a name, flags
/// and a place on every axis as a 16.16 number.
fn read_instances(table: &[u8], face: &Face<'_>) -> Option<Vec<Instance>> {
    let word = |at: usize| Some(u16::from_be_bytes(*table.get(at..)?.first_chunk()?));
    let [axes, axis_count, axis_size, count, size] = [4, 8, 10, 12, 14].map(word);
    let start = usize::from(axes?) + usize::from(axis_count?) * usize::from(axis_size?);
    let records = table.get(start..)?.chunks_exact(usize::from(size?).max(4));
    let instance = |(number, record): (u16, &[u8])| {
        let values = record[4..].chunks_exact(4).filter_map(<[u8]>::first_chunk);
        let axes = face.variation_axes().into_iter();
        let place = axes
            .zip(values.map(|value| i32::from_be_bytes(*value) as f32 / 65536.0))
            .map(|(axis, value)| (axis.tag, value));
        Instance {
            number,
            name_id: u16::from_be_bytes([record[0], record[1]]),
            place: place.collect(),
        }
    };
    Some((1..=count?).zip(records).map(instance).collect())
}

/// The name `id` of `face`, in English if it has that.
fn name(face: &Face<'_>, id: u16) -> Option<String> {
    let names = face.names().into_iter().filter(|name| name.name_id == id);
    let mut names = names.filter_map(|name| Some((name.language(), name.to_string()?)));
    let (language, first) = names.next()?;
    if language == Language::English_UnitedStates {
        return Some(first);
    }
    let english = names.find(|(language, _)| *language == Language::English_UnitedStates);
    Some(english.map_or(first, |(_, name)| name))
}

#[cfg(test)]
mod tests {
    use fontdb::Database as FontDatabase;
    use ttf_parser::Tag;

    use super::super::faces::LoadedFace;
    use super::super::find_font;
    use super::super::test_font::{build_variable, Name};
    use super::add_instances;
    use crate::pipeline::font_set::FontSet;

    /// A font with weights from 100 to 900, 400 unless told otherwise, and
    /// three named ones.
    fn variable_font() -> FontDatabase {
        let utf16 = |text: &str| text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let names: Vec<(u16, Vec<u8>)> = [
            (1, "Flexible Sans"),
            (4, "Flexible Sans Regular"),
            (6, "FlexibleSans-Regular"),
            (256, "Extra Light"),
            (257, "Regular"),
            (258, "Bold"),
        ]
        .map(|(id, text)| (id, utf16(text)))
        .to_vec();
        let names: Vec<Name<'_>> = names
            .iter()
            .map(|(id, name)| (3, 1, *id, &name[..]))
            .collect();
        let styles = [(256, 200), (257, 400), (258, 700)];
        let mut database = FontDatabase::new();
        database.load_font_data(build_variable(&names, (*b"wght", [100, 400, 900]), &styles));
        database
    }

    #[test]
    fn named_styles_are_faces_of_their_own() {
        let mut database = variable_font();
        add_instances(&mut database);
        let faces = database.faces();
        let mut faces: Vec<_> = faces
            .map(|face| (face.index, face.weight.0, face.post_script_name.as_str()))
            .collect();
        faces.sort_unstable();
        assert_eq!(
            faces,
            [
                (0, 400, "FlexibleSans-Regular"),
                (0x1_0000, 200, "FlexibleSans-ExtraLight"),
                (0x3_0000, 700, "FlexibleSans-Bold"),
            ]
        );
    }

    #[test]
    fn the_closest_style_is_used() {
        let mut database = variable_font();
        add_instances(&mut database);
        let fonts = FontSet::new(database);
        let place = |family, weight| {
            let id = find_font(&fonts, family, weight, false).expect("font");
            let face = LoadedFace::load(&fonts, id).expect("load");
            let parsed = face.ttf().expect("parse");
            let shapers = face.shapers(&fonts, &parsed);
            let shaper = shapers.of(None);
            assert_eq!(
                parsed.variation_coordinates(),
                shaper.variation_coordinates()
            );
            parsed.variation_coordinates()[0].get()
        };
        assert_eq!(place("Flexible Sans", 400), 0);
        assert!(place("Flexible Sans", 700) > 0);
        assert!(place("Flexible Sans", 200) < 0);
        assert!(place("flexible sans extra light", 400) < 0);
        assert_eq!(place("Flexible Sans Regular", 700), 0);
    }

    #[test]
    fn fonts_without_named_styles_stay_as_they_are() {
        let mut database = FontDatabase::new();
        let names: [Name<'_>; 2] = [(1, 0, 1, b"Plain"), (1, 0, 6, b"Plain")];
        database.load_font_data(super::super::test_font::build(2, &[], &names));
        add_instances(&mut database);
        assert_eq!(database.len(), 1);
        let face = database.faces().next().expect("face");
        let axes = database.with_face_data(face.id, |data, index| {
            let face = super::parse_face(data, index).expect("parse");
            face.raw_face().table(Tag::from_bytes(b"fvar")).is_some()
        });
        assert_eq!(axes, Some(false));
    }
}
