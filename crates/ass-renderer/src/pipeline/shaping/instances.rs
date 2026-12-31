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
use read_fonts::tables::fvar::InstanceRecord;
use read_fonts::types::{Fixed, NameId, Tag};
use read_fonts::{FontRef, TableProvider};

use super::font_names::unicode_name;
use super::open_font::open_font;

const WEIGHT_AXIS: Tag = Tag::new(b"wght");

/// A named style of a variable font.
pub(super) struct Instance {
    /// Its number, counted from 1.
    number: u16,
    /// The id of its name.
    name_id: NameId,
    /// Where it is on the axes of the font.
    pub(super) place: Vec<(Tag, Fixed)>,
}

/// Whether `index` stands for a named style of a variable font.
pub(super) const fn is_instance(index: u32) -> bool {
    index >> 16 != 0
}

/// The name that the named style `index` of `font` has as a font of its own:
/// the family and the style.
pub(super) fn full_name(font: &FontRef<'_>, index: u32, family: &str) -> Option<String> {
    let style = unicode_name(font, instance_of(font, index)?.name_id)?;
    Some(format!("{family} {style}"))
}

/// List the named styles of the variable fonts in `database` as faces.
pub(crate) fn add_instances(database: &mut FontDatabase) {
    let mut found = Vec::new();
    for info in database.faces() {
        let styles = database.with_face_data(info.id, |data, index| {
            let font = open_font(data, index)?;
            let default = default_place(&font);
            let styles = instances(&font);
            let others = styles.iter().filter(|style| style.place != default);
            let infos = others.map(|style| style_info(info, &font, style));
            Some(infos.collect::<Vec<_>>())
        });
        found.extend(styles.flatten().unwrap_or_default());
    }
    for info in found {
        database.push_face_info(info);
    }
}

/// `info`, which is about the default style of `font`, for another `style`.
fn style_info(info: &FaceInfo, font: &FontRef<'_>, style: &Instance) -> FaceInfo {
    let mut info = info.clone();
    info.index |= u32::from(style.number) << 16;
    let weight = style.place.iter().find(|(axis, _)| *axis == WEIGHT_AXIS);
    if let Some((_, weight)) = weight {
        info.weight = Weight(weight.to_f64().round() as u16);
    }
    let prefix = unicode_name(font, NameId::VARIATIONS_POSTSCRIPT_NAME_PREFIX).or_else(|| {
        let family = &info.families.first()?.0;
        Some(family.replace(' ', ""))
    });
    if let (Some(prefix), Some(name)) = (prefix, unicode_name(font, style.name_id)) {
        info.post_script_name = format!("{prefix}-{}", name.replace(' ', ""));
    }
    info
}

/// The named style of `font` that `index` stands for.
pub(super) fn instance_of(font: &FontRef<'_>, index: u32) -> Option<Instance> {
    let number = index >> 16;
    instances(font)
        .into_iter()
        .find(|instance| u32::from(instance.number) == number)
}

/// Where `font` is on its axes when no style is asked for.
fn default_place(font: &FontRef<'_>) -> Vec<(Tag, Fixed)> {
    let axes = font.fvar().and_then(|table| table.axes());
    let axes = axes.unwrap_or_default().iter();
    axes.map(|axis| (axis.axis_tag(), axis.default_value()))
        .collect()
}

/// The named styles of `font`.
fn instances(font: &FontRef<'_>) -> Vec<Instance> {
    let Ok(table) = font.fvar().and_then(|table| table.axis_instance_arrays()) else {
        return Vec::new();
    };
    let instance = |(number, record): (u16, InstanceRecord<'_>)| {
        let axes = table.axes().iter().zip(record.coordinates);
        let place = axes.map(|(axis, value)| (axis.axis_tag(), value.get()));
        Instance {
            number,
            name_id: record.subfamily_name_id,
            place: place.collect(),
        }
    };
    let records = table.instances().iter().map_while(Result::ok);
    (1..=u16::MAX).zip(records).map(instance).collect()
}

#[cfg(test)]
mod tests {
    use fontdb::Database as FontDatabase;
    use read_fonts::TableProvider;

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
            let place = parsed.variation_coordinates()[0].get();
            let shaping_font = face.shaping_font(&fonts).expect("rules");
            let coordinates = shaping_font.rules.normalized_coords();
            let shaped_at = coordinates.first().map_or(0, |at| at.to_bits());
            assert!(place.abs_diff(shaped_at) <= 1, "but for the rounding");
            place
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
            let font = super::open_font(data, index).expect("font");
            font.fvar().is_ok()
        });
        assert_eq!(axes, Some(false));
    }
}
